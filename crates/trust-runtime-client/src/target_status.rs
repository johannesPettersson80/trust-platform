//! The status of a configured runtime target: whether a runtime answers on its control endpoint,
//! and whether it accepts the token (specification 25, 5.1).

use std::time::Duration;

use serde_json::Value;

use crate::{
    known_runtimes, tls, AuthFailure, ControlClient, ControlEndpoint, ControlError,
    RESPONSE_LINE_LIMIT,
};

/// How long a probe waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProbeTimeouts {
    /// The longest wait for the connection.
    pub connect: Duration,
    /// The longest wait for each read and write of the `status` request.
    pub status: Duration,
}

impl Default for ProbeTimeouts {
    /// 400 ms for the connection and 750 ms for `status`, the tools' budgets.
    fn default() -> Self {
        Self {
            connect: Duration::from_millis(400),
            status: Duration::from_millis(750),
        }
    }
}

/// What a probe found at a configured target.
#[derive(Debug, Clone, PartialEq)]
pub enum TargetProbe {
    /// No endpoint is configured, or the configured endpoint is disabled. Nothing was contacted.
    MissingEndpoint,
    /// The endpoint is not a control endpoint, nothing accepts the connection, or no valid answer
    /// to `status` arrived in time.
    Unreachable,
    /// A runtime answered and refused the token.
    AuthFailed(AuthFailure),
    /// A `tls://` runtime answered with a certificate that this computer does not trust (yet).
    /// Neither a request nor the token was sent.
    UnknownCertificate(UnknownCertificate),
    /// A runtime answered `status`; this is its result.
    Reachable(Value),
}

/// A runtime's certificate that this computer does not trust (specification 11, 6.8.0b).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnknownCertificate {
    sum: [u8; 32],
    /// Whether truST's known runtimes record another certificate for the endpoint: the runtime was
    /// set up again, or another computer answers in its place.
    pub changed: bool,
}

impl UnknownCertificate {
    /// The certificate of the SHA-256 sum `sum`, 64 hexadecimal digits; `None` for another text.
    #[must_use]
    pub fn new(sum: &str, changed: bool) -> Option<Self> {
        let digits = crate::parse_certificate_sha256(sum)?;
        let mut bytes = [0; 32];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&digits[2 * index..2 * index + 2], 16).ok()?;
        }
        Some(Self {
            sum: bytes,
            changed,
        })
    }

    /// Its SHA-256 sum as 64 lowercase hexadecimal digits, as known runtimes record it.
    #[must_use]
    pub fn sum(&self) -> String {
        self.sum
            .iter()
            .flat_map(|byte| [byte >> 4, byte & 15])
            .filter_map(|digit| char::from_digit(digit.into(), 16))
            .collect()
    }
}

impl TargetProbe {
    /// Whether a runtime answered: it served `status`, or it refused the token.
    #[must_use]
    pub fn answered(&self) -> bool {
        matches!(self, Self::Reachable(_) | Self::AuthFailed(_))
    }

    /// The probe that a run target names by its `status` and `authFailureKind`, the words
    /// `trust-lsp.runTargets` reports (specification 25, 5.1): `online_reachable` answered,
    /// `auth_failed` refused the token (`missing` when the request carried none, else a rejected
    /// token), `missing_endpoint` has no endpoint to contact, and every other status found nothing
    /// that answers. A run target does not carry the runtime's `status` result, so a reachable
    /// target's result is empty.
    #[must_use]
    pub fn from_run_target(status: &str, auth_failure_kind: Option<&str>) -> Self {
        match status {
            "online_reachable" => Self::Reachable(Value::Object(serde_json::Map::new())),
            "auth_failed" if auth_failure_kind == Some("missing") => {
                Self::AuthFailed(AuthFailure::Missing)
            }
            "auth_failed" => Self::AuthFailed(AuthFailure::Rejected),
            "missing_endpoint" => Self::MissingEndpoint,
            _ => Self::Unreachable,
        }
    }
}

/// Probes the target configured with `endpoint`: connects, sends `status` with `token`, and
/// names the outcome. A disabled or blank endpoint is never contacted, and a blank token is not
/// sent. A refusal is a credential failure only by its code; every other failure is
/// [`TargetProbe::Unreachable`].
#[must_use]
pub fn probe(
    endpoint: &str,
    enabled: bool,
    token: Option<&str>,
    timeouts: ProbeTimeouts,
) -> TargetProbe {
    let endpoint = endpoint.trim();
    if !enabled || endpoint.is_empty() {
        return TargetProbe::MissingEndpoint;
    }
    let Some(endpoint) = ControlEndpoint::parse(endpoint) else {
        return TargetProbe::Unreachable;
    };
    let status = ControlClient::connect(&endpoint, token, timeouts.connect)
        .map(|client| client.with_response_limit(RESPONSE_LINE_LIMIT))
        .and_then(|mut client| {
            client.set_timeout(timeouts.status)?;
            client.request("status", None)
        });
    match status {
        Ok(status) => TargetProbe::Reachable(status),
        Err(error) => error.auth_failure().map_or_else(
            || {
                unknown_certificate(&endpoint, &error, timeouts.connect)
                    .map_or(TargetProbe::Unreachable, TargetProbe::UnknownCertificate)
            },
            TargetProbe::AuthFailed,
        ),
    }
}

/// The certificate that the client refused with `error`, when that is why it did not connect.
fn unknown_certificate(
    endpoint: &ControlEndpoint,
    error: &ControlError,
    timeout: Duration,
) -> Option<UnknownCertificate> {
    let (ControlEndpoint::Tls(address), ControlError::Transport { kind, .. }) = (endpoint, error)
    else {
        return None;
    };
    if *kind != Some(std::io::ErrorKind::InvalidData) {
        return None;
    }
    let changed = known_runtimes::path()
        .is_some_and(|file| known_runtimes::recorded_in(&file, &endpoint.to_string()).is_some());
    UnknownCertificate::new(&tls::presented_certificate(address, timeout)?, changed)
}

#[cfg(test)]
mod tests;
