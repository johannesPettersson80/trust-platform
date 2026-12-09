//! `POST /api/config-ui/io/edit`: an edit of one driver's parameters of a runtime's `io.toml`, in
//! place, as the standalone IDE's Hardware canvas saves a module's field (specification 11, I/O
//! configuration routes; checklist G524).

use super::super::*;
use super::workspace::{io_write_response, missing_io_revision_response};

pub(in crate::web::config_ui_routes) fn handle_io_edit_route(
    mut request: tiny_http::Request,
    method: &Method,
    url: &str,
    ctx: &ConfigUiRouteContext<'_>,
) -> ConfigUiRouteOutcome {
    if *method != Method::Post || url != "/api/config-ui/io/edit" {
        return ConfigUiRouteOutcome::NotHandled(request);
    }
    let _request_token = match check_auth(
        &request,
        ctx.auth_mode,
        ctx.auth_token,
        ctx.pairing,
        AccessRole::Engineer,
    ) {
        Ok(token) => token,
        Err(error) => {
            let _ = request.respond(auth_error_response(error));
            return ConfigUiRouteOutcome::Handled;
        }
    };
    if let Err(response) = api_post_policy_check(&request, request.secure(), true) {
        let _ = request.respond(response);
        return ConfigUiRouteOutcome::Handled;
    }
    let payload: ConfigIoEditRequest = match read_json_body(&mut request, MAX_JSON_REQUEST_BYTES) {
        Ok(value) => value,
        Err(error) => {
            let _ = request.respond(json_body_error_response(error));
            return ConfigUiRouteOutcome::Handled;
        }
    };
    let Some(expected_revision) = payload
        .expected_revision
        .as_deref()
        .map(str::trim)
        .filter(|revision| !revision.is_empty())
    else {
        let _ = request.respond(missing_io_revision_response());
        return ConfigUiRouteOutcome::Handled;
    };
    let result = load_workspace_model(ctx.bundle_root).and_then(|workspace| {
        let runtime =
            resolve_runtime_target(&workspace, payload.runtime_id.as_deref(), ctx.control_state)?;
        // Without an io.toml, the edit starts from the configuration that this route's read
        // gives, which lists no driver.
        let edited =
            edit_io_config_at_revision(&runtime.root, &payload.edit, expected_revision, || {
                load_project_io_config_response(&runtime.root)
            })?;
        Ok(json!({
            "ok": true,
            "runtime_id": runtime.runtime_id,
            "revision": edited.revision,
            "message": "io.toml saved",
            "config": edited.config,
            "driver": edited.driver,
        }))
    });
    let _ = request.respond(io_write_response(result));
    ConfigUiRouteOutcome::Handled
}
