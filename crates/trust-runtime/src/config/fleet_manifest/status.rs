//! A managed runtime's status, read over its control endpoint, and the one control request that
//! the fleet commands send. A connection that nothing accepts is told apart from an exchange that
//! broke, so that a stop can tell a runtime that went away from a status that is unknown.

use std::fs;
use std::path::Path;

use anyhow::Context;
use serde::Serialize;
use trust_runtime_client::{ControlClient, ControlError};

use super::{
    lifecycle_paths, read_control_auth_token, runtime_project_path, FleetManifestRuntime,
    FleetStartFailure, FLEET_MANIFEST_SCHEMA_VERSION,
};

/// What the fleet commands report about a managed runtime: its status, and after a start or a
/// stop what the command reached.
#[derive(Debug, Clone, Serialize)]
pub struct FleetRuntimeLifecycleResponse {
    /// The schema version of the answer.
    pub schema_version: u32,
    /// The runtime's name.
    pub name: String,
    /// The runtime's project folder.
    pub path: String,
    /// The runtime's control endpoint.
    pub control_endpoint: String,
    /// `running`, `stopped`, `starting` or `stopping`.
    pub status: String,
    /// The process ID of the advisory PID file, when it holds one.
    pub pid: Option<u32>,
    /// The runtime's log file.
    pub log_path: String,
    /// What happened, in words.
    pub message: String,
    /// The runtime's answer to `status`, while it runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control_status: Option<serde_json::Value>,
    /// Why a start did not reach a running runtime.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<FleetStartFailure>,
}

/// Another program answers at a managed runtime's endpoint, while the fleet commands have not
/// started this one: a runtime that refuses this runtime's token, or a program that is no runtime.
/// The managed runtime's own state is unknown, never `stopped`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnotherProgram {
    /// The control endpoint at which the other program answers.
    pub endpoint: String,
    /// What it answered.
    pub answer: String,
}

impl std::fmt::Display for AnotherProgram {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "another program answers at {}: {}",
            self.endpoint, self.answer
        )
    }
}

impl std::error::Error for AnotherProgram {}

/// A runtime's refusal of the token, in its own words.
#[derive(Debug)]
struct TokenRefused(String);

impl std::fmt::Display for TokenRefused {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for TokenRefused {}

/// The status of `runtime`, registered under `fleet_root`: `running` when its control endpoint
/// answers `status`, and `stopped` when nothing accepts the connection.
///
/// # Errors
///
/// The runtime's `runtime.toml` cannot be read or is invalid, or a runtime accepted the
/// connection and its answer failed, was refused or is malformed: then the status is unknown,
/// never `stopped`. [`AnotherProgram`] is the answer of one that is not this runtime.
pub fn managed_status(
    fleet_root: &Path,
    runtime: &FleetManifestRuntime,
) -> anyhow::Result<FleetRuntimeLifecycleResponse> {
    let project_path = runtime_project_path(fleet_root, runtime.path.as_str());
    let paths = lifecycle_paths(fleet_root, runtime.name.as_str());
    let pid = read_pid(&paths.pid).ok();
    let log_path = paths.log.display().to_string();
    let auth = read_control_auth_token(&project_path)?;
    let answer = exchange_control(
        runtime.control_endpoint.as_str(),
        auth.as_deref(),
        "status",
        None,
    )
    .map_err(|error| {
        if another_program(&error) && !paths.pid.exists() {
            anyhow::Error::new(AnotherProgram {
                endpoint: runtime.control_endpoint.clone(),
                answer: format!("{error:#}"),
            })
        } else {
            error
        }
    })?;
    if let ControlExchange::Response(status) = &answer
        && !paths.pid.exists()
        && let Some(name) = status["resource"].as_str()
        && resource_name(&project_path).is_some_and(|own| own != name)
    {
        return Err(anyhow::Error::new(AnotherProgram {
            endpoint: runtime.control_endpoint.clone(),
            answer: format!("it is the runtime {name}"),
        }));
    }
    match answer {
        ControlExchange::Response(result) => Ok(FleetRuntimeLifecycleResponse {
            schema_version: FLEET_MANIFEST_SCHEMA_VERSION,
            name: runtime.name.clone(),
            path: project_path.display().to_string(),
            control_endpoint: runtime.control_endpoint.clone(),
            status: "running".to_string(),
            pid,
            log_path,
            message: "Runtime is reachable.".to_string(),
            control_status: Some(result),
            failure: None,
        }),
        ControlExchange::Unreachable(error) => Ok(FleetRuntimeLifecycleResponse {
            schema_version: FLEET_MANIFEST_SCHEMA_VERSION,
            name: runtime.name.clone(),
            path: project_path.display().to_string(),
            control_endpoint: runtime.control_endpoint.clone(),
            status: "stopped".to_string(),
            pid,
            log_path,
            message: format!("Runtime is not reachable: {error}"),
            control_status: None,
            failure: None,
        }),
    }
}

/// What the project at `project_path` calls its runtime.
fn resource_name(project_path: &Path) -> Option<String> {
    let text = fs::read_to_string(project_path.join("runtime.toml")).ok()?;
    let file: toml::Table = text.parse().ok()?;
    Some(file.get("resource")?.get("name")?.as_str()?.to_owned())
}

/// Whether a failed status read shows a program that is not the runtime asked for: it refuses the
/// runtime's own token, or what it says is no control response.
fn another_program(error: &anyhow::Error) -> bool {
    error.is::<TokenRefused>()
        || matches!(
            error.downcast_ref::<ControlError>(),
            Some(ControlError::Malformed(_))
        )
}

fn read_pid(path: &Path) -> anyhow::Result<u32> {
    let text = fs::read_to_string(path)?;
    text.trim()
        .parse::<u32>()
        .with_context(|| format!("failed to parse {}", path.display()))
}

/// Whether a failed status read broke off in transport after the connection was accepted, so
/// that a stop may ask again instead of failing (specification 11 §6.8.3): a connection reset,
/// broken pipe, aborted connection, end of the connection before an answer, or a read or write
/// that waited out. Only a failure of the control exchange counts; an I/O error of the same kind
/// elsewhere, reading the configuration for example, does not.
#[must_use]
pub fn interrupted_stop_probe(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause
            .downcast_ref::<ControlError>()
            .and_then(ControlError::io_kind)
            .is_some_and(|kind| {
                matches!(
                    kind,
                    std::io::ErrorKind::ConnectionReset
                        | std::io::ErrorKind::ConnectionAborted
                        | std::io::ErrorKind::BrokenPipe
                        | std::io::ErrorKind::UnexpectedEof
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::WouldBlock
                )
            })
    })
}

enum ControlExchange {
    Response(serde_json::Value),
    Unreachable(String),
}

/// Sends one control request of type `request_type` and returns its result.
///
/// # Errors
///
/// Nothing accepts the connection, the exchange fails, or the runtime refuses the request or
/// answers with a malformed response.
pub fn request_control(
    endpoint: &str,
    auth_token: Option<&str>,
    request_type: &str,
) -> anyhow::Result<serde_json::Value> {
    request_control_with_params(endpoint, auth_token, request_type, None)
}

/// Sends one control request of type `request_type` with `params`, and returns its result.
///
/// # Errors
///
/// As [`request_control`].
pub fn request_control_with_params(
    endpoint: &str,
    auth_token: Option<&str>,
    request_type: &str,
    params: Option<serde_json::Value>,
) -> anyhow::Result<serde_json::Value> {
    match exchange_control(endpoint, auth_token, request_type, params)? {
        ControlExchange::Response(response) => Ok(response),
        ControlExchange::Unreachable(error) => anyhow::bail!("{error}"),
    }
}

/// Sends one request over a new connection of the one control client, with the waits of the
/// runtime's endpoint, its response limit and its checks of a response (specification 11, 6.8.0b
/// and 6.8.1). The endpoint reads as the manifest's validation reads it, a relative `unix://` path
/// included; a `tls://` endpoint goes to the client as it is written, which reaches the unspecified
/// address at loopback (6.8.0b). A managed runtime at a `tls://` endpoint is trusted by the sum that truST's known
/// runtimes record for it. A connection that nothing accepts is `Unreachable`, not an error (spec
/// 11, section 6.8.0a); any other failed connection, a certificate that is not the runtime's among
/// them, is an error, so that a stop never takes a runtime that still answers for one that stopped.
fn exchange_control(
    endpoint: &str,
    auth_token: Option<&str>,
    request_type: &str,
    params: Option<serde_json::Value>,
) -> anyhow::Result<ControlExchange> {
    let endpoint =
        match crate::control::ControlEndpoint::parse(endpoint).map_err(anyhow::Error::msg)? {
            crate::control::ControlEndpoint::Tls(_) => {
                trust_runtime_client::ControlEndpoint::parse(endpoint.trim())
                    .ok_or_else(|| anyhow::anyhow!("{endpoint} is not a tls endpoint"))?
            }
            other => other.client_endpoint(),
        };
    let mut client = match ControlClient::open(&endpoint, auth_token, None) {
        Ok(client) => client,
        Err(failed) if crate::control::endpoint::nothing_listens(&failed.error) => {
            return Ok(ControlExchange::Unreachable(format!(
                "failed to connect to {}: {}",
                failed.endpoint, failed.error
            )));
        }
        // The client's error stays in the chain, so that a stop asks again after a transport
        // failure of a runtime that listens (`interrupted_stop_probe`, 6.8.3).
        Err(failed) => {
            return Err(anyhow::Error::new(failed.error)
                .context(format!("connect control endpoint {}", failed.endpoint)));
        }
    };
    let mut request = serde_json::json!({ "type": request_type });
    if let Some(params) = params {
        request["params"] = params;
    }
    let response = client.send(&request)?;
    if response
        .get("ok")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
    {
        return Ok(ControlExchange::Response(
            response
                .get("result")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({})),
        ));
    }
    let text = |key: &str| response.get(key).and_then(serde_json::Value::as_str);
    let message = text("error").unwrap_or("control request failed");
    if matches!(
        text("error_code"),
        Some("missing_auth_token" | "invalid_auth_token")
    ) {
        return Err(anyhow::Error::new(TokenRefused(message.to_owned())));
    }
    anyhow::bail!("{message}");
}

#[cfg(test)]
mod tests;
