//! The HTTP transport of the OIP Live Link (specification 25 §6.11): one ureq agent for the fixed
//! desktop endpoint, through no proxy and no redirect, with a bounded answer and no automatic
//! retry. Only the request's mechanics live here; the protocol is in the parent module.

use std::io::{BufRead, BufReader, Read};
use std::time::Duration;

use serde_json::Value;

use super::{LiveLinkError, Reply, ENDPOINT};

/// The longest answer that a request other than the stream reads: 8 MiB.
const MAX_REPLY_BYTES: u64 = 8 * 1024 * 1024;

/// The longest SSE line that the stream reads, newline included: 1 MiB.
pub(super) const MAX_STREAM_LINE: usize = 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Method {
    Get,
    Post,
}

/// A ureq agent that never follows a redirect, uses no proxy and waits at most one timeout.
pub(super) struct Http {
    agent: ureq::Agent,
    /// The stream's agent. It waits to connect and to answer, but not for the stream's body: an
    /// observation stream stays open until it disconnects, and only its bounded lines end it.
    events: ureq::Agent,
}

impl Http {
    pub(super) fn new(timeout: Duration) -> Self {
        let build = || {
            ureq::Agent::config_builder()
                .http_status_as_error(false)
                .proxy(None)
                .max_redirects(0)
                .max_redirects_will_error(false)
                .timeout_connect(Some(timeout))
                .timeout_recv_response(Some(timeout))
        };
        let agent: ureq::Agent = build().timeout_global(Some(timeout)).build().into();
        let events: ureq::Agent = build().build().into();
        Self { agent, events }
    }

    pub(super) fn request(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<&Value>,
    ) -> Result<Reply, LiveLinkError> {
        let url = format!("{ENDPOINT}{path}");
        let authorization = token.map(|token| format!("Bearer {token}"));
        let response = match method {
            Method::Get => {
                let mut request = self.agent.get(&url).header("Accept", "application/json");
                if let Some(authorization) = &authorization {
                    request = request.header("Authorization", authorization.as_str());
                }
                request.call()
            }
            Method::Post => {
                let mut request = self.agent.post(&url).header("Accept", "application/json");
                if let Some(authorization) = &authorization {
                    request = request.header("Authorization", authorization.as_str());
                }
                request
                    .header("Content-Type", "application/json")
                    .send(body.map_or_else(String::new, Value::to_string))
            }
        }
        .map_err(|error| LiveLinkError::Transport {
            message: error.to_string(),
        })?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(LiveLinkError::Remote(status));
        }
        let text = read_body(response.into_body())?;
        let body: Value = serde_json::from_str(&text).map_err(|_| {
            LiveLinkError::Protocol(format!("OIP answered {status} with no JSON body"))
        })?;
        Ok(Reply { status, body })
    }

    pub(super) fn open_stream(
        &self,
        path: &str,
        token: &str,
        body: &Value,
    ) -> Result<Box<dyn BufRead + Send>, LiveLinkError> {
        let url = format!("{ENDPOINT}{path}");
        let response = self
            .events
            .post(&url)
            .header("Accept", "text/event-stream")
            .header("Content-Type", "application/json")
            .header("Authorization", format!("Bearer {token}").as_str())
            .send(body.to_string())
            .map_err(|error| LiveLinkError::Transport {
                message: error.to_string(),
            })?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(LiveLinkError::Remote(status));
        }
        let content_type = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.split(';').next())
            .unwrap_or_default()
            .trim();
        if !content_type.eq_ignore_ascii_case("text/event-stream") {
            return Err(LiveLinkError::Protocol("expected an event stream".into()));
        }
        let reader = BufReader::new(response.into_body().into_reader());
        Ok(Box::new(reader))
    }
}

fn read_body(body: ureq::Body) -> Result<String, LiveLinkError> {
    let mut text = String::new();
    body.into_reader()
        .take(MAX_REPLY_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|error| LiveLinkError::Transport {
            message: error.to_string(),
        })?;
    if u64::try_from(text.len()).unwrap_or(u64::MAX) > MAX_REPLY_BYTES {
        return Err(LiveLinkError::Protocol(format!(
            "OIP's answer is longer than {MAX_REPLY_BYTES} bytes"
        )));
    }
    Ok(text)
}
