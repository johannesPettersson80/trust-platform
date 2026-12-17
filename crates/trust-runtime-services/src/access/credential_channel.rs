//! The credential channel of a communication request: whether the secrets in its parameters
//! reached the runtime without leaving the host, or encrypted from an Admin over the `tls://`
//! endpoint (specification 11, §6.9.5 and §6.9.7).

use alloc::format;
use alloc::string::{String, ToString};
use core::net::SocketAddr;

use serde_json::json;

use super::AccessRole;
use crate::protocol::ControlRequest;

/// The channel of a client on this computer, which permits secrets.
pub const TRUSTED_SAME_HOST: &str = "trusted_same_host";
/// The channel of a client that signed in as Admin on the `tls://` endpoint from another computer,
/// which permits secrets too.
pub const TRUSTED_TLS_ADMIN: &str = "trusted_tls_admin";
/// The channel of every other client, which permits no secret.
pub const UNTRUSTED_REMOTE_PLAIN_TCP: &str = "untrusted_remote_plain_tcp";

/// The beginning of the identity of a client of the `tls://` endpoint, followed by its socket
/// address ([`tls_client`]).
const TLS_CLIENT: &str = "tls:";

/// The identity that the `tls://` endpoint gives the client at `peer`: `tls:<socket address>`.
#[must_use]
pub fn tls_client(peer: SocketAddr) -> String {
    format!("{TLS_CLIENT}{peer}")
}

/// Whether a communication request that came over `channel` may carry secrets: over
/// [`TRUSTED_SAME_HOST`] and [`TRUSTED_TLS_ADMIN`].
#[must_use]
pub fn channel_permits_secrets(channel: Option<&str>) -> bool {
    matches!(channel, Some(TRUSTED_SAME_HOST | TRUSTED_TLS_ADMIN))
}

/// Records in the parameters of a communication request which channel its secrets came over,
/// from the client's identity and the `role` that the request acts with.
///
/// It applies to `comm.apply`, `comm.test`, `comm.browse_symbols` and
/// `ads.import_symbols.apply`. The value replaces a `credential_channel` the caller supplied;
/// absent parameters become an object, and parameters that are not an object stay as they are.
#[allow(
    clippy::missing_panics_doc,
    reason = "the serde_json::json! conversions of these values cannot fail"
)]
pub fn stamp_credential_channel_param(
    request: &mut ControlRequest,
    client: Option<&str>,
    role: AccessRole,
) {
    if !matches!(
        request.r#type.as_str(),
        "comm.apply" | "comm.test" | "comm.browse_symbols" | "ads.import_symbols.apply"
    ) {
        return;
    }
    let channel = credential_channel_for_client(client, role);
    let params = request.params.get_or_insert_with(|| json!({}));
    if let Some(object) = params.as_object_mut() {
        object.insert("credential_channel".to_string(), json!(channel));
    }
}

/// The channel of a request of `client` that acts with `role`: [`TRUSTED_SAME_HOST`] for a client
/// on the same host, [`TRUSTED_TLS_ADMIN`] for an Admin on the `tls://` endpoint from another
/// computer, otherwise [`UNTRUSTED_REMOTE_PLAIN_TCP`].
///
/// A client is on the same host without a transport label, on the Unix socket (`unix`), with the
/// `loopback` label or with a loopback socket address, also on the `tls://` endpoint
/// (`tls:<socket address>`).
#[must_use]
pub fn credential_channel_for_client(client: Option<&str>, role: AccessRole) -> &'static str {
    let Some(client) = client else {
        return TRUSTED_SAME_HOST;
    };
    if client == "unix" || client == "loopback" {
        return TRUSTED_SAME_HOST;
    }
    let (tls, address) = match client.strip_prefix(TLS_CLIENT) {
        Some(address) => (true, address),
        None => (false, client),
    };
    match address.parse::<SocketAddr>() {
        Ok(address) if address.ip().is_loopback() => TRUSTED_SAME_HOST,
        Ok(_) if tls && role == AccessRole::Admin => TRUSTED_TLS_ADMIN,
        _ => UNTRUSTED_REMOTE_PLAIN_TCP,
    }
}

#[cfg(test)]
mod contract_tests;
