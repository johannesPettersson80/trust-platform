use serde::Deserialize;

use super::*;

/// The settings panel's request to drop one key from a runtime.toml text.
#[derive(Debug, Deserialize)]
struct RuntimeTomlKeyRemovalRequest {
    text: String,
    section: String,
    key: String,
}

/// The Hardware tab's request to set and remove keys of a runtime.toml text.
#[derive(Debug, Deserialize)]
struct RuntimeTomlEditRequest {
    text: String,
    #[serde(default)]
    set: Vec<crate::config::RuntimeTomlValue>,
    #[serde(default)]
    remove: Vec<crate::config::RuntimeTomlKey>,
}

/// The runtime.toml edits of the settings panel and the Hardware tab. Each returns the edited text
/// and writes nothing; the panel or tab saves it through its usual path.
pub(super) fn handle_settings_route(
    request: tiny_http::Request,
    method: &Method,
    url: &str,
    ctx: &IdeRouteContext<'_>,
) -> IdeRouteOutcome {
    if *method != Method::Post {
        return IdeRouteOutcome::NotHandled(request);
    }
    match url {
        "/api/ide/runtime-toml/remove-key" => remove_key(request, ctx),
        "/api/ide/runtime-toml/edit" => edit_keys(request, ctx),
        _ => IdeRouteOutcome::NotHandled(request),
    }
}

/// `POST /api/ide/runtime-toml/edit` returns the runtime.toml text with the values of `set` written
/// at their keys and the keys of `remove` removed, keeping every other line and comment, when the
/// result is a valid runtime.toml. The Hardware tab saves a communication link's fields this way
/// (specification 11, "Unified Web IDE hardware and settings interaction contract").
fn edit_keys(mut request: tiny_http::Request, ctx: &IdeRouteContext<'_>) -> IdeRouteOutcome {
    let Some(session_token) = ide_session_token(&request) else {
        let response = Response::from_string(
            json!({ "ok": false, "error": "missing X-Trust-Ide-Session" }).to_string(),
        )
        .with_status_code(StatusCode(401));
        let _ = request.respond(response);
        return IdeRouteOutcome::Handled;
    };
    let payload: RuntimeTomlEditRequest = match read_json_body(&mut request, MAX_JSON_REQUEST_BYTES)
    {
        Ok(value) => value,
        Err(error) => {
            let _ = request.respond(json_body_error_response(error));
            return IdeRouteOutcome::Handled;
        }
    };
    let answer = ctx.ide_state.edit_runtime_toml_keys(
        session_token.as_str(),
        payload.text.as_str(),
        &payload.set,
        &payload.remove,
    );
    respond_with_text(request, answer);
    IdeRouteOutcome::Handled
}

/// `POST /api/ide/runtime-toml/remove-key` returns the runtime.toml text without one key, so the
/// settings panel returns an optional setting, such as an empty Control Endpoint, to its default
/// instead of writing a value (spec 11, section 6.8.0a).
fn remove_key(mut request: tiny_http::Request, ctx: &IdeRouteContext<'_>) -> IdeRouteOutcome {
    let Some(session_token) = ide_session_token(&request) else {
        let response = Response::from_string(
            json!({ "ok": false, "error": "missing X-Trust-Ide-Session" }).to_string(),
        )
        .with_status_code(StatusCode(401));
        let _ = request.respond(response);
        return IdeRouteOutcome::Handled;
    };
    let mut body = String::new();
    if request.as_reader().read_to_string(&mut body).is_err() {
        let response =
            Response::from_string(json!({ "ok": false, "error": "invalid body" }).to_string())
                .with_status_code(StatusCode(400));
        let _ = request.respond(response);
        return IdeRouteOutcome::Handled;
    }
    let payload: RuntimeTomlKeyRemovalRequest = match serde_json::from_str(&body) {
        Ok(value) => value,
        Err(_) => {
            let response =
                Response::from_string(json!({ "ok": false, "error": "invalid json" }).to_string())
                    .with_status_code(StatusCode(400));
            let _ = request.respond(response);
            return IdeRouteOutcome::Handled;
        }
    };
    let answer = ctx.ide_state.remove_runtime_toml_key(
        session_token.as_str(),
        payload.text.as_str(),
        payload.section.as_str(),
        payload.key.as_str(),
    );
    respond_with_text(request, answer);
    IdeRouteOutcome::Handled
}

/// Answers an edit with its text, or with the IDE's error.
fn respond_with_text(request: tiny_http::Request, answer: Result<String, IdeError>) {
    let response = match answer {
        Ok(text) => {
            Response::from_string(json!({ "ok": true, "result": { "text": text } }).to_string())
                .with_header(Header::from_bytes("Content-Type", "application/json").unwrap())
        }
        Err(error) => ide_error_response(error),
    };
    let _ = request.respond(response);
}
