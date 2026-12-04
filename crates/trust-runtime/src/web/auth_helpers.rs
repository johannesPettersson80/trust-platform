//! Authentication, role resolution, and control dispatch helper functions.

#![allow(missing_docs)]

use super::*;

/// Why the web interface refuses a request (specification 11, §6.9.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AuthDenial {
    /// The request carries no authority: 401 `unauthorized`.
    Unauthorized,
    /// `local` authentication refuses a client that is not local: 401 `unauthorized` with
    /// [`LOCAL_CLIENT_HINT`] (checklist G425).
    NotLocalClient,
    /// The request's role is below the route's: 403 `forbidden`.
    Forbidden,
}

impl AuthDenial {
    /// The refusal's stable error text.
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Unauthorized | Self::NotLocalClient => "unauthorized",
            Self::Forbidden => "forbidden",
        }
    }
}

/// What a refusal of `local` authentication says to do (specification 11, §6.9.7).
pub(super) const LOCAL_CLIENT_HINT: &str = "local authentication admits only a browser or program \
    on the runtime's own computer that opens it as localhost or 127.0.0.1 with the same port; to \
    open it under another name or from another computer, set auth = \"token\" under \
    [runtime.web] in runtime.toml";

pub(super) fn check_auth(
    request: &tiny_http::Request,
    auth_mode: WebAuthMode,
    token: &Arc<Mutex<Option<smol_str::SmolStr>>>,
    pairing: Option<&PairingStore>,
    required_role: AccessRole,
) -> Result<Option<String>, AuthDenial> {
    check_auth_with_role(request, auth_mode, token, pairing, required_role)
        .map(|(_role, request_token)| request_token)
}

pub(super) fn check_auth_with_role(
    request: &tiny_http::Request,
    auth_mode: WebAuthMode,
    token: &Arc<Mutex<Option<smol_str::SmolStr>>>,
    pairing: Option<&PairingStore>,
    required_role: AccessRole,
) -> Result<(AccessRole, Option<String>), AuthDenial> {
    let (role, request_token) = resolve_web_role(request, auth_mode, token, pairing)?;
    if !role.allows(required_role) {
        return Err(AuthDenial::Forbidden);
    }
    Ok((role, request_token))
}

fn resolve_web_role(
    request: &tiny_http::Request,
    auth_mode: WebAuthMode,
    token: &Arc<Mutex<Option<smol_str::SmolStr>>>,
    pairing: Option<&PairingStore>,
) -> Result<(AccessRole, Option<String>), AuthDenial> {
    if matches!(auth_mode, WebAuthMode::Local) {
        if is_local_client(request) {
            return Ok((AccessRole::Admin, None));
        }
        return Err(AuthDenial::NotLocalClient);
    }
    resolve_token_role(request, token, pairing).ok_or(AuthDenial::Unauthorized)
}

/// The role that a request's `X-Trust-Token` grants in `token` authentication: Admin for the
/// primary token, the stored role for an enabled pairing token, and nothing otherwise, also when
/// the primary token cannot be read.
fn resolve_token_role(
    request: &tiny_http::Request,
    token: &Arc<Mutex<Option<smol_str::SmolStr>>>,
    pairing: Option<&PairingStore>,
) -> Option<(AccessRole, Option<String>)> {
    let expected = token.lock().ok()?.as_ref().cloned();
    let header = request
        .headers()
        .iter()
        .find(|header| header.field.equiv("X-Trust-Token"))
        .map(|header| header.value.as_str().to_string());
    if let Some(expected) = expected
        && let Some(provided) = header.as_deref()
        && constant_time_eq(expected.as_str(), provided)
    {
        return Some((AccessRole::Admin, header));
    }
    let header = header?;
    pairing
        .as_ref()
        .and_then(|store| store.validate_with_role(header.as_str()))
        .map(|role| (role, Some(header)))
}

/// Whether `local` authentication makes a request's client Admin (specification 11 §6.9.7): its
/// socket peer is a loopback address, and its `Host`, when it carries one, names the server by a
/// loopback address or as `localhost`. A web page whose own name an attacker has re-resolved to a
/// loopback address (DNS rebinding) connects from loopback, but its browser names the server by
/// the page's name, so the page is no local client.
pub(super) fn is_local_client(request: &tiny_http::Request) -> bool {
    request
        .remote_addr()
        .is_some_and(|addr| addr.ip().is_loopback())
        && header_value(request, "Host").is_none_or(|host| host_names_this_computer(&host))
}

/// Whether a `Host` value, with or without its port, names this computer: a loopback IPv4
/// address, the bracketed IPv6 loopback address or `localhost`. No other site's page is served
/// under these names, and a client of another computer that a forwarder on this one passes on
/// names the forwarder's own address instead.
fn host_names_this_computer(host: &str) -> bool {
    let is_port = |port: &str| {
        (1..=5).contains(&port.len()) && port.bytes().all(|byte| byte.is_ascii_digit())
    };
    if let Some(rest) = host.strip_prefix('[') {
        return rest.split_once(']').is_some_and(|(address, port)| {
            (port.is_empty() || port.strip_prefix(':').is_some_and(is_port))
                && address
                    .parse::<std::net::Ipv6Addr>()
                    .is_ok_and(|address| address.is_loopback())
        });
    }
    let name = match host.split_once(':') {
        Some((name, port)) if is_port(port) => name,
        Some(_) => return false,
        None => host,
    };
    name.eq_ignore_ascii_case("localhost")
        || name
            .parse::<std::net::Ipv4Addr>()
            .is_ok_and(|address| address.is_loopback())
}

pub(super) fn auth_error_response(error: AuthDenial) -> Response<std::io::Cursor<Vec<u8>>> {
    let status = match error {
        AuthDenial::Forbidden => StatusCode(403),
        AuthDenial::Unauthorized | AuthDenial::NotLocalClient => StatusCode(401),
    };
    let mut body = json!({ "ok": false, "error": error.as_str() });
    if error == AuthDenial::NotLocalClient {
        body["hint"] = json!(LOCAL_CLIENT_HINT);
    }
    Response::from_string(body.to_string())
        .with_status_code(status)
        .with_header(Header::from_bytes("Content-Type", "application/json").unwrap())
}

pub(super) fn dispatch_control_request(
    payload: serde_json::Value,
    control_state: &ControlState,
    client: Option<&str>,
    request_token: Option<&str>,
) -> crate::control::ControlResponse {
    let mut response = prepare_control_request(payload, control_state, client, request_token);
    complete_control_request(&mut response, control_state);
    response
}

pub(super) fn prepare_control_request(
    payload: serde_json::Value,
    control_state: &ControlState,
    client: Option<&str>,
    request_token: Option<&str>,
) -> crate::control::ControlResponse {
    let internal_token = if request_token.is_none() {
        control_state
            .auth_token
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|value| value.to_string()))
    } else {
        None
    };
    let effective_token = request_token.or(internal_token.as_deref());
    crate::control::dispatch_web_control_request_port(
        payload,
        control_state,
        client,
        effective_token,
    )
}

pub(super) fn complete_control_request(
    response: &mut crate::control::ControlResponse,
    control_state: &ControlState,
) {
    crate::control::complete_web_control_response_port(response, control_state);
}

pub(super) fn write_then_complete_control_requests<R>(
    responses: &mut [crate::control::ControlResponse],
    control_state: &ControlState,
    write: impl FnOnce(&[crate::control::ControlResponse]) -> R,
) -> R {
    crate::control::write_then_complete_web_control_responses_port(responses, control_state, write)
}

pub(super) fn ide_session_token(request: &tiny_http::Request) -> Option<String> {
    request
        .headers()
        .iter()
        .find(|header| header.field.equiv("X-Trust-Ide-Session"))
        .map(|header| header.value.as_str().to_string())
}

pub(super) fn ide_write_enabled(_control_state: &ControlState) -> bool {
    true
}

pub(super) fn ide_error_response(error: IdeError) -> Response<std::io::Cursor<Vec<u8>>> {
    let mut payload = json!({ "ok": false, "error": error.to_string() });
    if let Some(version) = error.current_version() {
        payload["current_version"] = json!(version);
    }
    Response::from_string(payload.to_string())
        .with_status_code(StatusCode(error.status_code()))
        .with_header(Header::from_bytes("Content-Type", "application/json").unwrap())
}

#[cfg(test)]
#[path = "auth_helpers/contract_tests.rs"]
mod contract_tests;
