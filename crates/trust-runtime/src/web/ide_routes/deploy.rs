//! `POST /api/ide/deploy`: the web IDE's deploy task, which deploys the active project to the runtime
//! that serves the IDE or to the runtime that the Online panel connected to (specification 11,
//! "Unified Web IDE deploy contract").

use super::*;
use crate::web::aux_routes::proxy_target_origin;
use crate::web::ide_deploy::{
    start_ide_deploy_job, DeployTarget, IdeDeployRequest, RemoteRuntime, ThisRuntimeTarget,
};

fn json_response(status: u16, body: &Value) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(body.to_string())
        .with_status_code(StatusCode(status))
        .with_header(Header::from_bytes("Content-Type", "application/json").unwrap())
}

pub(super) fn handle_deploy_route(
    mut request: tiny_http::Request,
    method: &Method,
    url: &str,
    ctx: &IdeRouteContext<'_>,
) -> IdeRouteOutcome {
    if *method != Method::Post || url != "/api/ide/deploy" {
        return IdeRouteOutcome::NotHandled(request);
    }
    // A deployment needs the web interface's Admin access, as `POST /api/deploy` does.
    let request_token = match check_auth(
        &request,
        ctx.auth_mode,
        ctx.auth_token,
        ctx.pairing,
        AccessRole::Admin,
    ) {
        Ok(token) => token,
        Err(error) => {
            let _ = request.respond(auth_error_response(error));
            return IdeRouteOutcome::Handled;
        }
    };
    let Some(session_token) = ide_session_token(&request) else {
        let body = json!({ "ok": false, "error": "missing X-Trust-Ide-Session" });
        let _ = request.respond(json_response(401, &body));
        return IdeRouteOutcome::Handled;
    };
    if let Err(error) = ctx.ide_state.require_editor_session(session_token.as_str()) {
        let _ = request.respond(ide_error_response(error));
        return IdeRouteOutcome::Handled;
    }
    let payload: IdeDeployRequest = match read_json_body(&mut request, MAX_JSON_REQUEST_BYTES) {
        Ok(payload) => payload,
        Err(error) => {
            let _ = request.respond(json_body_error_response(error));
            return IdeRouteOutcome::Handled;
        }
    };
    let Some(project_root) = ctx.ide_state.active_project_root() else {
        let body = json!({
            "ok": false,
            "error": "no active project selected; open a folder in the IDE first",
        });
        let _ = request.respond(json_response(400, &body));
        return IdeRouteOutcome::Handled;
    };
    let target: Box<dyn DeployTarget + Send> = match payload.target {
        Some(target) => {
            // Only the other runtime's web origin, so that each request reaches the route it names
            // (checklist G427b).
            let Some(target) = proxy_target_origin(&target) else {
                let body = json!({ "ok": false, "error": "invalid target" });
                let _ = request.respond(json_response(400, &body));
                return IdeRouteOutcome::Handled;
            };
            Box::new(RemoteRuntime {
                target,
                request_token,
                auth_basic: payload.auth_basic,
                peer_tls: ctx.peer_tls.clone(),
            })
        }
        None if ctx.mode == WebServerMode::StandaloneIde => {
            let body = json!({
                "ok": false,
                "error": "this IDE server runs no program: connect the Online panel to a runtime to deploy to it",
            });
            let _ = request.respond(json_response(409, &body));
            return IdeRouteOutcome::Handled;
        }
        None => Box::new(ThisRuntimeTarget {
            control_state: ctx.control_state.clone(),
            bundle_root: ctx.bundle_root.clone(),
            hmi_store: ctx.hmi_store.clone(),
            hmi_access: ctx.hmi_access.clone(),
            hmi_generation: ctx.hmi_generation.clone(),
            request_token,
        }),
    };
    // The deployment builds the saved files: none starts while an open tab holds other text
    // (specification 11, "Unified Web IDE task contract").
    if let Err(error) = ctx
        .ide_state
        .require_saved_tabs(&project_root, &payload.unsaved)
    {
        let _ = request.respond(ide_error_response(error));
        return IdeRouteOutcome::Handled;
    }
    // One deployment at a time: a request while one runs starts nothing.
    let answer = match start_ide_deploy_job(
        project_root,
        target,
        payload.accept_broken_bindings,
        ctx.ide_task_store.clone(),
        ctx.ide_task_seq.clone(),
    ) {
        Ok(snapshot) => json_response(200, &json!({ "ok": true, "result": snapshot })),
        Err(running) => json_response(
            409,
            &json!({
                "ok": false,
                "error": format!("deployment #{running} is running: deploy again when it has ended"),
            }),
        ),
    };
    let _ = request.respond(answer);
    IdeRouteOutcome::Handled
}
