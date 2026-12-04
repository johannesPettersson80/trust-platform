//! `POST /api/ide/sync-status`: the sync status of the active project with the program that the
//! connected runtime runs (specification 11, "Unified Web IDE program sync contract").

use super::*;

pub(super) fn handle_sync_status_route(
    mut request: tiny_http::Request,
    method: &Method,
    url: &str,
    ctx: &IdeRouteContext<'_>,
) -> IdeRouteOutcome {
    if *method != Method::Post || url != "/api/ide/sync-status" {
        return IdeRouteOutcome::NotHandled(request);
    }
    let Some(session_token) = ide_session_token(&request) else {
        let response = Response::from_string(
            json!({ "ok": false, "error": "missing X-Trust-Ide-Session" }).to_string(),
        )
        .with_status_code(StatusCode(401));
        let _ = request.respond(response);
        return IdeRouteOutcome::Handled;
    };
    let payload: IdeSyncRequest = match read_json_body(&mut request, MAX_JSON_REQUEST_BYTES) {
        Ok(payload) => payload,
        Err(error) => {
            let _ = request.respond(json_body_error_response(error));
            return IdeRouteOutcome::Handled;
        }
    };
    match ctx.ide_state.sync_status(session_token.as_str(), payload) {
        Ok(status) => {
            let response =
                Response::from_string(json!({ "ok": true, "result": status }).to_string())
                    .with_header(Header::from_bytes("Content-Type", "application/json").unwrap());
            let _ = request.respond(response);
        }
        Err(error) => {
            let _ = request.respond(ide_error_response(error));
        }
    }
    IdeRouteOutcome::Handled
}
