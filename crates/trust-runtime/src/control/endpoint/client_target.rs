//! The runtime that a tool of truST connects to, for every endpoint kind that the one control
//! client reaches (specification 11, 6.8.0a, 6.8.0b "One control client" and 6.8.1). Every tool
//! resolves its target here and opens its connection through [`ClientTarget::open`], so that no
//! tool refuses an endpoint kind that the client reaches.

use std::fmt;
use std::path::Path;

use anyhow::Context as _;
use trust_runtime_client::{ConnectFailed, ControlClient, ControlEndpoint as ClientEndpoint};

use super::{device_token, resolve_control_target, ControlTarget};
use crate::control::ControlEndpoint;

/// The runtime that a tool connects to: where it is, the token that each request carries, and the
/// certificate sum by which a `tls://` runtime is trusted.
#[derive(Clone)]
pub struct ClientTarget {
    /// The endpoint, as the client reaches it.
    pub endpoint: ClientEndpoint,
    /// The token that each request carries, or `None` when the endpoint needs none.
    pub auth_token: Option<String>,
    /// The SHA-256 sum of the certificate that a `tls://` runtime is trusted to present, 64
    /// lowercase hexadecimal digits: the sum that the tool was given, else the sum that the
    /// project's endpoint file names. Without it the client trusts the sum that truST's known
    /// runtimes record for the endpoint, else the computer's trusted roots (specification 11,
    /// 6.8.0b). `None` for every other endpoint.
    pub cert_sha256: Option<String>,
    /// How the project's runtime on this computer was found, which words a connection that nothing
    /// answers (specification 11, 6.8.0a); `None` for a chip's serial port or a runtime on another
    /// computer that the tool named.
    pub local: Option<ControlTarget>,
}

impl fmt::Debug for ClientTarget {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ClientTarget")
            .field("endpoint", &self.endpoint)
            .field(
                "auth_token",
                &self.auth_token.as_ref().map(|_| "<redacted>"),
            )
            .field("cert_sha256", &self.cert_sha256)
            .field("local", &self.local)
            .finish()
    }
}

impl ClientTarget {
    /// The endpoint as text: `tcp://`, `tls://` or `serial://` and its address or port, or
    /// `unix://` and a path.
    #[must_use]
    pub fn endpoint_text(&self) -> String {
        self.local.as_ref().map_or_else(
            || self.endpoint.to_string(),
            |local| local.endpoint_text.clone(),
        )
    }

    /// Opens the one control client's connection to the target (specification 11, 6.8.0b, "One
    /// control client"), with the waits of its endpoint and the target's token and certificate sum.
    ///
    /// # Errors
    /// The connection could not be made, worded as [`Self::connect_error`] words it.
    pub fn open(&self) -> anyhow::Result<ControlClient> {
        ControlClient::open(
            &self.endpoint,
            self.auth_token.as_deref(),
            self.cert_sha256.as_deref(),
        )
        .map_err(|failed| anyhow::anyhow!(self.connect_error(&failed)))
    }

    /// The message of a connection to the target that failed: for the project's runtime on this
    /// computer through the target that found it, which tells a runtime that is not running from
    /// another failure (specification 11, 6.8.0a); any other failure as it is.
    #[must_use]
    pub fn connect_error(&self, failed: &ConnectFailed) -> String {
        match &self.local {
            Some(local) => local.connect_error(&failed.error),
            None => failed.to_string(),
        }
    }
}

/// An endpoint that a tool was given: a runtime's socket on this computer, which the project's
/// resolver completes, or an endpoint elsewhere, which the client reaches as it is named.
enum GivenEndpoint {
    ThisComputer(ControlEndpoint),
    Elsewhere(ClientEndpoint),
}

/// Reads an endpoint that a tool was given (specification 11, 6.8.1): a `serial://` endpoint, a
/// `tls://` endpoint and a `tcp://` endpoint on another computer reach a chip or another computer;
/// every other endpoint is a runtime's socket on this computer. A `tls://` endpoint is passed on as
/// it was given: the client reaches one on the unspecified address at loopback (6.8.0b) and names
/// it as it was given (6.8.1).
fn given_endpoint(text: &str) -> anyhow::Result<GivenEndpoint> {
    if text.starts_with("tls://") {
        let tls = ClientEndpoint::parse(text).with_context(|| {
            format!("'{text}' is not a tls endpoint (tls://host:port, or tls://[::1]:port)")
        })?;
        return Ok(GivenEndpoint::Elsewhere(tls));
    }
    if text.starts_with("serial://") {
        let serial = ClientEndpoint::parse(text).with_context(|| {
            format!(
                "'{text}' is not a serial endpoint (serial:///dev/ttyACM0, or serial://COM5 on \
                 Windows)"
            )
        })?;
        return Ok(GivenEndpoint::Elsewhere(serial));
    }
    match ControlEndpoint::parse(text) {
        Ok(socket) => Ok(GivenEndpoint::ThisComputer(socket)),
        Err(local) => match text.strip_prefix("tcp://").map(str::trim) {
            Some(host) if !host.is_empty() => Ok(GivenEndpoint::Elsewhere(ClientEndpoint::Tcp(
                host.to_string(),
            ))),
            _ => Err(local.into()),
        },
    }
}

/// Resolves the runtime that a tool connects to (specification 11, 6.8.0a, 6.8.0b and 6.8.1).
/// `endpoint` is the endpoint that the tool was given, `token` the token that it was given, which
/// the caller has merged with `TRUST_CTL_TOKEN`, and `cert_sha256` the certificate sum that it was
/// given, 64 lowercase hexadecimal digits.
///
/// A `serial://` endpoint, a `tls://` endpoint and a `tcp://` endpoint on another computer reach a
/// chip or another computer: the project then supplies only a token that the tool was not given,
/// the `auth_token` of its runtime.toml, since its endpoint file names the project's own runtime on
/// this computer. Every other target is the project's runtime on this computer, which
/// [`resolve_control_target`] finds: the given endpoint, else the endpoint file, the configured
/// endpoint and the platform default. A `tls://` runtime is trusted by the sum that the tool was
/// given, else by the sum that the endpoint file names; without either, the client finds the sum
/// itself (specification 11, 6.8.0b).
///
/// # Errors
/// The given endpoint does not read, or the project's target cannot be resolved
/// ([`super::ControlTargetError`]).
pub fn resolve_client_target(
    project: Option<&Path>,
    endpoint: Option<&str>,
    token: Option<&str>,
    cert_sha256: Option<&str>,
) -> anyhow::Result<ClientTarget> {
    let explicit = match endpoint.map(given_endpoint).transpose()? {
        Some(GivenEndpoint::Elsewhere(endpoint)) => {
            let cert_sha256 = cert_sha256
                .filter(|_| matches!(endpoint, ClientEndpoint::Tls(_)))
                .map(str::to_string);
            return Ok(ClientTarget {
                auth_token: device_token(project, token)?,
                endpoint,
                cert_sha256,
                local: None,
            });
        }
        Some(GivenEndpoint::ThisComputer(socket)) => Some(socket),
        None => None,
    };
    let local = resolve_control_target(project, explicit, token)?;
    let cert_sha256 = match local.endpoint {
        ControlEndpoint::Tls(_) => cert_sha256
            .map(str::to_string)
            .or_else(|| local.cert_sha256.clone()),
        _ => None,
    };
    Ok(ClientTarget {
        endpoint: local.endpoint.client_endpoint(),
        auth_token: local.auth_token.clone(),
        cert_sha256,
        local: Some(local),
    })
}
