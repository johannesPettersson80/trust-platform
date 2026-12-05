//! The browser setup wizard's admission (specification 22, "Browser setup admission"). The wizard
//! is its own server in the `trust-runtime` binary and takes the runtime's request rules from here.

use super::auth_helpers::is_local_client;
use super::http_post_policy::{api_post_policy_check, json_body_error_response, read_json_body};
use super::*;

/// Admits a request to the browser setup wizard, or returns the response that refuses it. The
/// wizard asks before it routes a request:
///
/// - When setup needs no token, as with local access, it admits only a local client
///   (specification 11, §6.9.7): a loopback peer whose `Host`, when present, names this computer by
///   a loopback address or `localhost`. Anything else, such as a page of another site that renamed
///   itself to this computer's address (DNS rebinding), is refused with 403.
/// - Every `POST` takes the runtime's POST admission rules: a JSON body, and the setup page's own
///   `Origin`, which only a loopback client may omit. The wizard serves plain HTTP.
pub fn browser_setup_admission(
    request: &tiny_http::Request,
    token_required: bool,
) -> Result<(), Response<std::io::Cursor<Vec<u8>>>> {
    if !token_required && !is_local_client(request) {
        return Err(Response::from_string(
            json!({
                "ok": false,
                "denial_code": "permission_denied",
                "error": "open the setup page on this computer as localhost or 127.0.0.1",
            })
            .to_string(),
        )
        .with_status_code(StatusCode(403))
        .with_header(Header::from_bytes("Content-Type", "application/json").unwrap()));
    }
    if *request.method() == Method::Post {
        return api_post_policy_check(request, false, true);
    }
    Ok(())
}

/// Reads the JSON body of a request to the browser setup wizard as the runtime's routes read
/// theirs (specification 11, §6.9.7): at most 1 MiB, and no further than one byte beyond it. A
/// larger body is refused with 413, and an empty or malformed one with 400, each with
/// `contract_violation`.
pub fn browser_setup_body<T: DeserializeOwned>(
    request: &mut tiny_http::Request,
) -> Result<T, Response<std::io::Cursor<Vec<u8>>>> {
    read_json_body(request, MAX_JSON_REQUEST_BYTES).map_err(json_body_error_response)
}

#[cfg(test)]
mod contract_tests;
