//! Operational HTTP route handlers for pairing/deploy/control endpoints.

#![allow(missing_docs)]

use trust_runtime_services::access::PairingService;

use super::*;

pub(super) struct OpsRouteContext<'a> {
    pub auth_mode: WebAuthMode,
    pub auth_token: &'a Arc<Mutex<Option<SmolStr>>>,
    pub pairing: Option<&'a PairingStore>,
    pub web_url: &'a str,
    pub control_state: &'a Arc<ControlState>,
    pub bundle_root: &'a Option<PathBuf>,
    pub web_tls_enabled: bool,
    /// The HMI bundles, checked against a deployed program (specification 39, §16.3).
    pub hmi_store: &'a Arc<crate::hmi::bundle::store::BundleStore>,
    pub hmi_access: &'a Arc<crate::hmi::access::config::HmiAccessConfig>,
    pub hmi_generation: &'a Arc<std::sync::atomic::AtomicU64>,
}

pub(super) enum OpsRouteOutcome {
    Handled,
    NotHandled(tiny_http::Request),
}

pub(super) fn handle_ops_route(
    mut request: tiny_http::Request,
    method: &Method,
    url: &str,
    ctx: OpsRouteContext<'_>,
) -> OpsRouteOutcome {
    let auth = ctx.auth_mode;
    let auth_token = ctx.auth_token;
    let pairing = ctx.pairing;
    let web_url = ctx.web_url;
    let control_state = ctx.control_state;
    let bundle_root = ctx.bundle_root;
    let web_tls_enabled = ctx.web_tls_enabled;
    if *method == Method::Get && url == "/api/pairings" {
        let _request_token =
            match check_auth(&request, auth, auth_token, pairing, AccessRole::Admin) {
                Ok(token) => token,
                Err(error) => {
                    let _ = request.respond(auth_error_response(error));
                    return OpsRouteOutcome::Handled;
                }
            };
        let list = pairing
            .as_ref()
            .map(|store| store.list())
            .unwrap_or_default();
        let body = json!({ "items": list }).to_string();
        let response = Response::from_string(body)
            .with_header(Header::from_bytes("Content-Type", "application/json").unwrap());
        let _ = request.respond(response);
        return OpsRouteOutcome::Handled;
    }
    if *method == Method::Post && url == "/api/pair/start" {
        let _request_token =
            match check_auth(&request, auth, auth_token, pairing, AccessRole::Admin) {
                Ok(token) => token,
                Err(error) => {
                    let _ = request.respond(auth_error_response(error));
                    return OpsRouteOutcome::Handled;
                }
            };
        if let Err(response) = api_post_policy_check(&request, web_tls_enabled, false) {
            let _ = request.respond(response);
            return OpsRouteOutcome::Handled;
        }
        // The same rules and refusals as `pair.start` (specification 11 §6.9.6).
        let body = match pairing {
            Some(store) => match PairingService::start(store, store.now_secs()) {
                Ok(code) => json!({
                    "code": code.code,
                    "expires_at": code.expires_at,
                }),
                Err(error) => json!({ "error": error.to_string() }),
            },
            None => json!({ "error": "pairing unavailable" }),
        };
        let response = Response::from_string(body.to_string())
            .with_header(Header::from_bytes("Content-Type", "application/json").unwrap());
        let _ = request.respond(response);
        return OpsRouteOutcome::Handled;
    }
    if *method == Method::Post && url == "/api/pair/claim" {
        if let Err(response) = api_post_policy_check(&request, web_tls_enabled, true) {
            let _ = request.respond(response);
            return OpsRouteOutcome::Handled;
        }
        let payload: serde_json::Value = match read_json_body(&mut request, MAX_JSON_REQUEST_BYTES)
        {
            Ok(value) => value,
            Err(error) => {
                let _ = request.respond(json_body_error_response(error));
                return OpsRouteOutcome::Handled;
            }
        };
        // The same rules and refusals as `pair.claim` (specification 11 §6.9.6): a role that is
        // not one of the four is refused, not read as Operator.
        let code = payload.get("code").and_then(|value| value.as_str());
        let requested_role = match payload.get("role") {
            None | Some(serde_json::Value::Null) => Ok(None),
            Some(value) => value
                .as_str()
                .and_then(AccessRole::parse)
                .map(Some)
                .ok_or("invalid role"),
        };
        let body = match (pairing, code, requested_role) {
            (None, _, _) => json!({ "error": "pairing unavailable" }),
            (Some(_), None, _) => json!({ "error": "missing code" }),
            (Some(_), Some(_), Err(error)) => json!({ "error": error }),
            (Some(store), Some(code), Ok(role)) => {
                match PairingService::claim(store, code, role, store.now_secs()) {
                    Ok(token) => json!({ "token": token }),
                    Err(error) => json!({ "error": error.to_string() }),
                }
            }
        };
        let response = Response::from_string(body.to_string())
            .with_header(Header::from_bytes("Content-Type", "application/json").unwrap());
        let _ = request.respond(response);
        return OpsRouteOutcome::Handled;
    }
    if *method == Method::Get && url == "/api/invite" {
        let _request_token =
            match check_auth(&request, auth, auth_token, pairing, AccessRole::Admin) {
                Ok(token) => token,
                Err(error) => {
                    let _ = request.respond(auth_error_response(error));
                    return OpsRouteOutcome::Handled;
                }
            };
        let token = auth_token
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|value| value.to_string()));
        let body = json!({
            "endpoint": web_url,
            "token": token,
        })
        .to_string();
        let response = Response::from_string(body)
            .with_header(Header::from_bytes("Content-Type", "application/json").unwrap());
        let _ = request.respond(response);
        return OpsRouteOutcome::Handled;
    }
    if *method == Method::Get && url.starts_with("/api/events") {
        let request_token =
            match check_auth(&request, auth, auth_token, pairing, AccessRole::Viewer) {
                Ok(token) => token,
                Err(error) => {
                    let _ = request.respond(auth_error_response(error));
                    return OpsRouteOutcome::Handled;
                }
            };
        let limit = parse_limit(url).unwrap_or(50);
        let response = dispatch_control_request(
            json!({ "id": 1, "type": "events.tail", "params": { "limit": limit } }),
            control_state,
            Some("web"),
            request_token.as_deref(),
        );
        let body = serde_json::to_string(&response).unwrap_or_else(|_| "{}".into());
        let response = Response::from_string(body)
            .with_header(Header::from_bytes("Content-Type", "application/json").unwrap());
        let _ = request.respond(response);
        return OpsRouteOutcome::Handled;
    }
    if *method == Method::Get && url.starts_with("/api/faults") {
        let request_token =
            match check_auth(&request, auth, auth_token, pairing, AccessRole::Viewer) {
                Ok(token) => token,
                Err(error) => {
                    let _ = request.respond(auth_error_response(error));
                    return OpsRouteOutcome::Handled;
                }
            };
        let limit = parse_limit(url).unwrap_or(50);
        let response = dispatch_control_request(
            json!({ "id": 1, "type": "faults", "params": { "limit": limit } }),
            control_state,
            Some("web"),
            request_token.as_deref(),
        );
        let body = serde_json::to_string(&response).unwrap_or_else(|_| "{}".into());
        let response = Response::from_string(body)
            .with_header(Header::from_bytes("Content-Type", "application/json").unwrap());
        let _ = request.respond(response);
        return OpsRouteOutcome::Handled;
    }
    // A deployment, and its check, which takes the same body and answers as the deployment would
    // while the resource is Stopped, writing nothing (specification 11, "A deployment through the
    // web interface").
    if *method == Method::Post && (url == "/api/deploy" || url == "/api/deploy/check") {
        let request_token = match check_auth(&request, auth, auth_token, pairing, AccessRole::Admin)
        {
            Ok(token) => token,
            Err(error) => {
                let _ = request.respond(auth_error_response(error));
                return OpsRouteOutcome::Handled;
            }
        };
        if let Err(response) = api_post_policy_check(&request, web_tls_enabled, true) {
            let _ = request.respond(response);
            return OpsRouteOutcome::Handled;
        }
        let payload: DeployRequest = match read_json_body(&mut request, MAX_DEPLOY_REQUEST_BYTES) {
            Ok(value) => value,
            Err(error) => {
                let _ = request.respond(json_body_error_response(error));
                return OpsRouteOutcome::Handled;
            }
        };
        let here = super::deploy_here::ThisRuntime {
            control_state,
            bundle_root: bundle_root.as_deref(),
            hmi_store: ctx.hmi_store,
            hmi_access: ctx.hmi_access,
            hmi_generation: ctx.hmi_generation,
        };
        let (status, body) = if url == "/api/deploy/check" {
            here.check(&payload)
        } else {
            here.deploy(payload, request_token.as_deref())
        };
        let response = Response::from_string(body.to_string())
            .with_status_code(StatusCode(status))
            .with_header(Header::from_bytes("Content-Type", "application/json").unwrap());
        let _ = request.respond(response);
        return OpsRouteOutcome::Handled;
    }
    if *method == Method::Post && url == "/api/rollback" {
        let request_token = match check_auth(&request, auth, auth_token, pairing, AccessRole::Admin)
        {
            Ok(token) => token,
            Err(error) => {
                let _ = request.respond(auth_error_response(error));
                return OpsRouteOutcome::Handled;
            }
        };
        if let Err(response) = api_post_policy_check(&request, web_tls_enabled, false) {
            let _ = request.respond(response);
            return OpsRouteOutcome::Handled;
        }
        // A malformed body is refused before anything rolls back; an empty one asks for no
        // restart (specification 11 §6.8.2).
        let payload: RollbackRequest =
            match read_optional_json_body(&mut request, MAX_JSON_REQUEST_BYTES) {
                Ok(value) => value,
                Err(error) => {
                    let _ = request.respond(json_body_error_response(error));
                    return OpsRouteOutcome::Handled;
                }
            };
        // A rollback changes which program the runtime starts next, as a deployment does, so
        // another client's deployment hold refuses it once its body is read; a rollback that names
        // no hold holds the runtime itself until it has been answered, and its restart names the
        // hold it holds (specification 34 §11.2, "The deployment hold"). A refusal changes no link.
        let held = match admit_change(&**control_state, payload.hold.as_deref()) {
            Ok(held) => held,
            Err(refusal) => {
                let response = Response::from_string(refusal.to_string())
                    .with_header(Header::from_bytes("Content-Type", "application/json").unwrap());
                let _ = request.respond(response);
                return OpsRouteOutcome::Handled;
            }
        };
        let Some(bundle_root) = bundle_root.as_ref() else {
            let response = Response::from_string(
                json!({ "ok": false, "error": "project folder unavailable" }).to_string(),
            )
            .with_status_code(StatusCode(400));
            let _ = request.respond(response);
            return OpsRouteOutcome::Handled;
        };
        // A resource that is not Stopped refuses the rollback (decision Q11).
        if let Some(refusal) = refusal_unless_stopped(&**control_state) {
            let response = Response::from_string(refusal.to_string())
                .with_header(Header::from_bytes("Content-Type", "application/json").unwrap());
            let _ = request.respond(response);
            return OpsRouteOutcome::Handled;
        }
        let root = bundle_root
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| bundle_root.clone());
        let result = apply_rollback(&root);
        let body = match result {
            Ok(result) => {
                if let Some(restart) = payload.restart.as_ref() {
                    let _ = dispatch_control_request(
                        restart_request(restart, held.taken().or(payload.hold.as_deref())),
                        control_state,
                        Some("web"),
                        request_token.as_deref(),
                    );
                }
                json!({
                    "ok": true,
                    "current": result.current.display().to_string(),
                    "previous": result.previous.display().to_string(),
                })
            }
            Err(err) => json!({ "ok": false, "error": err.to_string() }),
        };
        let response = Response::from_string(body.to_string())
            .with_header(Header::from_bytes("Content-Type", "application/json").unwrap());
        let _ = request.respond(response);
        return OpsRouteOutcome::Handled;
    }
    if *method == Method::Post && url == "/api/control" {
        let request_token =
            match check_auth(&request, auth, auth_token, pairing, AccessRole::Viewer) {
                Ok(token) => token,
                Err(error) => {
                    let _ = request.respond(auth_error_response(error));
                    return OpsRouteOutcome::Handled;
                }
            };
        if let Err(response) = api_post_policy_check(&request, web_tls_enabled, true) {
            let _ = request.respond(response);
            return OpsRouteOutcome::Handled;
        }
        let payload: serde_json::Value = match read_json_body(&mut request, MAX_JSON_REQUEST_BYTES)
        {
            Ok(value) => value,
            Err(error) => {
                let _ = request.respond(json_body_error_response(error));
                return OpsRouteOutcome::Handled;
            }
        };
        let control_response = prepare_control_request(
            payload,
            control_state,
            Some("web"),
            request_token.as_deref(),
        );
        let mut control_responses = [control_response];
        let _ = write_then_complete_control_requests(
            &mut control_responses,
            control_state,
            |control_responses| {
                let body =
                    serde_json::to_string(&control_responses[0]).unwrap_or_else(|_| "{}".into());
                let response = Response::from_string(body)
                    .with_header(Header::from_bytes("Content-Type", "application/json").unwrap());
                request.respond(response)
            },
        );
        return OpsRouteOutcome::Handled;
    }
    OpsRouteOutcome::NotHandled(request)
}
