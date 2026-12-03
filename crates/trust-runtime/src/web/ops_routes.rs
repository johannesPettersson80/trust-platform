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
    if *method == Method::Post && url == "/api/deploy" {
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
        let mut body = String::new();
        if request.as_reader().read_to_string(&mut body).is_err() {
            let response =
                Response::from_string(json!({ "ok": false, "error": "invalid body" }).to_string())
                    .with_status_code(StatusCode(400));
            let _ = request.respond(response);
            return OpsRouteOutcome::Handled;
        }
        let payload: DeployRequest = match serde_json::from_str(&body) {
            Ok(value) => value,
            Err(_) => {
                let response = Response::from_string(
                    json!({ "ok": false, "error": "invalid json" }).to_string(),
                )
                .with_status_code(StatusCode(400));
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
        // The new program is checked against the HMI's bindings first (specification 39 §16.4
        // item 6), so a deployment that would break them is answered with them in any state.
        let (hmi, broken) = match super::hmi_program_check::check_program_change(
            &payload,
            ctx.hmi_store,
            ctx.hmi_access,
            &ctx.control_state
                .resource
                .hmi_exchange()
                .remote_values
                .catalogue(),
        ) {
            super::hmi_program_check::ProgramCheck::Proceed { hmi, broken } => (hmi, broken),
            super::hmi_program_check::ProgramCheck::Refuse { status, body } => {
                let response = Response::from_string(body.to_string())
                    .with_status_code(StatusCode(status))
                    .with_header(Header::from_bytes("Content-Type", "application/json").unwrap());
                let _ = request.respond(response);
                return OpsRouteOutcome::Handled;
            }
        };
        // A deployment installs a program, so it is accepted only while the resource is Stopped,
        // as `program.install` is (specification 34 §11.2). A refusal writes nothing.
        if let Some(refusal) = refusal_unless_stopped(&**control_state) {
            let response = Response::from_string(refusal.to_string())
                .with_header(Header::from_bytes("Content-Type", "application/json").unwrap());
            let _ = request.respond(response);
            return OpsRouteOutcome::Handled;
        }
        let result = apply_deploy(bundle_root, payload);
        let body = match result {
            Ok(result) => {
                let hmi = hmi.map(|bundle| match ctx.hmi_store.activate(&bundle) {
                    Ok(versions) => {
                        ctx.hmi_generation.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                        super::hmi_display::trends::share_trended_paths(ctx.hmi_store, &crate::control::hmi_ports::hmi_exchange(ctx.control_state));
                        let short = |version: Option<String>| version.map(|version| version[..16].to_string());
                        json!({ "active": short(versions.active), "previous": short(versions.previous) })
                    }
                    Err(error) => json!({ "error": format!("the HMI bundle could not be activated: {error}") }),
                });
                if let Some(restart) = result.restart.as_ref() {
                    let _ = dispatch_control_request(
                        json!({ "id": 1, "type": "restart", "params": { "mode": restart } }),
                        control_state,
                        Some("web"),
                        request_token.as_deref(),
                    );
                }
                json!({ "ok": true, "written": result.written, "restart": result.restart, "hmi": hmi, "broken": broken })
            }
            Err(err) => json!({ "ok": false, "error": err.to_string() }),
        };
        let response = Response::from_string(body.to_string())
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
        let mut body = String::new();
        if request.as_reader().read_to_string(&mut body).is_err() {
            let response =
                Response::from_string(json!({ "ok": false, "error": "invalid body" }).to_string())
                    .with_status_code(StatusCode(400));
            let _ = request.respond(response);
            return OpsRouteOutcome::Handled;
        }
        let payload: RollbackRequest =
            serde_json::from_str(&body).unwrap_or(RollbackRequest { restart: None });
        let Some(bundle_root) = bundle_root.as_ref() else {
            let response = Response::from_string(
                json!({ "ok": false, "error": "project folder unavailable" }).to_string(),
            )
            .with_status_code(StatusCode(400));
            let _ = request.respond(response);
            return OpsRouteOutcome::Handled;
        };
        // A rollback changes which program the runtime starts next, as a deployment does, so it is
        // accepted only while the resource is Stopped (specification 34 §11.2, decision Q11). A
        // refusal changes no link.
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
                        json!({ "id": 1, "type": "restart", "params": { "mode": restart } }),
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
