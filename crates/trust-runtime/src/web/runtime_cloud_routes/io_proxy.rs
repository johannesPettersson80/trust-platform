use super::*;
use crate::runtime_cloud::io_proxy_policy::{
    runtime_cloud_io_proxy_plan, RuntimeCloudIoProxyOperation, RuntimeCloudIoProxyPlan,
    RUNTIME_CLOUD_IO_PROXY_ACTOR,
};

fn json_response(status: u16, body: serde_json::Value) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(body.to_string())
        .with_status_code(StatusCode(status))
        .with_header(Header::from_bytes("Content-Type", "application/json").unwrap())
}

fn denied_preflight_response(
    preflight: RuntimeCloudActionPreflight,
) -> Response<std::io::Cursor<Vec<u8>>> {
    json_response(
        403,
        json!({
            "ok": false,
            "denial_code": preflight.denial_code,
            "denial_reason": preflight.denial_reason,
            "error": preflight.denial_reason.clone().unwrap_or_else(|| "runtime cloud preflight denied".to_string()),
            "preflight": preflight,
        }),
    )
}

fn runtime_cloud_io_preflight(
    ctx: &RuntimeCloudRouteContext<'_>,
    web_role: AccessRole,
    local_runtime: &str,
    action: &RuntimeCloudActionRequest,
) -> RuntimeCloudActionPreflight {
    let (preflight, _ha_request, _known_targets) = runtime_cloud_preflight_for_action(
        action,
        local_runtime,
        ctx.discovery.as_ref(),
        RuntimeCloudPreflightPolicy {
            site: ctx.site,
            role: web_role,
            local_supports_secure_transport: ctx.web_tls_enabled,
            profile: ctx.profile,
            wan_allow_write: ctx.wan_allow_write,
            auth_mode: ctx.auth_mode,
        },
        ctx.ha_state.as_ref(),
    );
    preflight
}

fn remote_io_config_url(
    ctx: &RuntimeCloudRouteContext<'_>,
    target_runtime: &str,
) -> Option<String> {
    runtime_cloud_target_web_base_url(
        ctx.discovery.as_ref(),
        target_runtime,
        ctx.site,
        ctx.profile.requires_secure_transport(),
    )
    .map(|base| format!("{base}/api/io/config"))
}

fn remote_agent(peer_tls: &ureq::tls::TlsConfig) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .tls_config(peer_tls.clone())
        .timeout_connect(Some(Duration::from_millis(500)))
        .timeout_recv_response(Some(Duration::from_millis(1500)))
        .http_status_as_error(false)
        .build();
    config.into()
}

pub(super) fn handle_get_io_config(
    request: tiny_http::Request,
    url: &str,
    ctx: &RuntimeCloudRouteContext<'_>,
) {
    let (web_role, request_token) = match check_auth_with_role(
        &request,
        ctx.auth_mode,
        ctx.auth_token,
        ctx.pairing,
        AccessRole::Viewer,
    ) {
        Ok(value) => value,
        Err(error) => {
            let _ = request.respond(auth_error_response(error));
            return;
        }
    };

    let local_runtime = local_runtime_id(ctx);
    let target_runtime = query_value(url, "target").unwrap_or_else(|| local_runtime.clone());
    let plan = match runtime_cloud_io_proxy_plan(
        RuntimeCloudIoProxyOperation::ReadConfig,
        RUNTIME_CLOUD_API_VERSION,
        RUNTIME_CLOUD_IO_PROXY_ACTOR,
        target_runtime.as_str(),
        local_runtime.as_str(),
        now_ns(),
    ) {
        Ok(plan) => plan,
        Err(error) => {
            let _ = request.respond(json_response(
                400,
                json!({
                    "ok": false,
                    "denial_code": error.code,
                    "error": error.message,
                }),
            ));
            return;
        }
    };

    let RuntimeCloudIoProxyPlan {
        target_runtime,
        action_type,
        action,
    } = plan;
    let preflight = runtime_cloud_io_preflight(ctx, web_role, local_runtime.as_str(), &action);
    if !preflight.allowed {
        let _ = request.respond(denied_preflight_response(preflight));
        return;
    }

    if target_runtime == local_runtime {
        let response = match load_io_config(ctx.bundle_root) {
            Ok(config) => json_response(200, redacted_io_config(&config)),
            Err(error) => json_response(
                500,
                json!({
                    "ok": false,
                    "denial_code": ReasonCode::TransportFailure,
                    "error": error.to_string(),
                }),
            ),
        };
        let _ = request.respond(response);
        return;
    }

    let Some(remote_url) = remote_io_config_url(ctx, target_runtime.as_str()) else {
        let _ = request.respond(json_response(
            503,
            json!({
                "ok": false,
                "denial_code": ReasonCode::TargetUnreachable,
                "error": format!("target runtime '{}' is not reachable", target_runtime),
            }),
        ));
        return;
    };

    let mut remote = remote_agent(ctx.peer_tls).get(remote_url.as_str());
    if let Some(token) = request_token.as_deref() {
        remote = remote.header("X-Trust-Token", token);
    }
    let response = match remote.call() {
        Ok(mut remote_response) => {
            let status = remote_response.status().as_u16();
            let text = remote_response
                .body_mut()
                .read_to_string()
                .unwrap_or_default();
            let (status, value) = remote_read_result(status, &text, &action_type);
            json_response(status, value)
        }
        Err(error) => json_response(
            503,
            json!({
                "ok": false,
                "denial_code": ReasonCode::TargetUnreachable,
                "error": error.to_string(),
            }),
        ),
    };
    let _ = request.respond(response);
}

pub(super) fn handle_post_io_config(
    mut request: tiny_http::Request,
    ctx: &RuntimeCloudRouteContext<'_>,
) {
    let (web_role, request_token) = match check_auth_with_role(
        &request,
        ctx.auth_mode,
        ctx.auth_token,
        ctx.pairing,
        AccessRole::Engineer,
    ) {
        Ok(value) => value,
        Err(error) => {
            let _ = request.respond(auth_error_response(error));
            return;
        }
    };
    if let Err(response) = api_post_policy_check(&request, ctx.web_tls_enabled, true) {
        let _ = request.respond(response);
        return;
    }
    let payload: RuntimeCloudIoConfigProxyRequest =
        match read_json_body(&mut request, MAX_JSON_REQUEST_BYTES) {
            Ok(value) => value,
            Err(error) => {
                let _ = request.respond(json_body_error_response(error));
                return;
            }
        };

    let local_runtime = local_runtime_id(ctx);
    let plan = match runtime_cloud_io_proxy_plan(
        RuntimeCloudIoProxyOperation::WriteConfig,
        payload.api_version.as_str(),
        payload.actor.as_str(),
        payload.target_runtime.as_str(),
        local_runtime.as_str(),
        now_ns(),
    ) {
        Ok(plan) => plan,
        Err(error) => {
            let _ = request.respond(json_response(
                400,
                json!({
                    "ok": false,
                    "denial_code": error.code,
                    "error": error.message,
                }),
            ));
            return;
        }
    };

    let RuntimeCloudIoProxyPlan {
        target_runtime,
        action_type,
        action,
    } = plan;
    let preflight = runtime_cloud_io_preflight(ctx, web_role, local_runtime.as_str(), &action);
    if !preflight.allowed {
        let _ = request.respond(denied_preflight_response(preflight));
        return;
    }

    let io_request = payload.to_io_config_request();
    if target_runtime == local_runtime {
        let response = match save_io_config(ctx.bundle_root, &io_request) {
            Ok(message) => json_response(200, json!({ "ok": true, "message": message })),
            Err(error) => {
                let error_text = error.to_string();
                json_response(
                    400,
                    json!({
                        "ok": false,
                        "denial_code": runtime_cloud_map_control_error(error_text.as_str(), action_type.as_str()),
                        "error": error_text,
                    }),
                )
            }
        };
        let _ = request.respond(response);
        return;
    }

    let Some(remote_url) = remote_io_config_url(ctx, target_runtime.as_str()) else {
        let _ = request.respond(json_response(
            503,
            json!({
                "ok": false,
                "denial_code": ReasonCode::TargetUnreachable,
                "error": format!("target runtime '{}' is not reachable", target_runtime),
            }),
        ));
        return;
    };

    let body = match serde_json::to_string(&io_request) {
        Ok(text) => text,
        Err(error) => {
            let _ = request.respond(json_response(
                400,
                json!({
                    "ok": false,
                    "denial_code": ReasonCode::ContractViolation,
                    "error": error.to_string(),
                }),
            ));
            return;
        }
    };

    let mut remote = post_to_runtime(&remote_agent(ctx.peer_tls), remote_url.as_str());
    if let Some(token) = request_token.as_deref() {
        remote = remote.header("X-Trust-Token", token);
    }
    let response = match remote.send(body) {
        Ok(mut remote_response) => {
            let status = remote_response.status().as_u16();
            let text = remote_response
                .body_mut()
                .read_to_string()
                .unwrap_or_default();
            let (status, value) = remote_write_result(status, &text, &action_type);
            json_response(status, value)
        }
        Err(error) => json_response(
            503,
            json!({
                "ok": false,
                "denial_code": ReasonCode::TargetUnreachable,
                "error": error.to_string(),
            }),
        ),
    };
    let _ = request.respond(response);
}

fn remote_read_result(status: u16, text: &str, action: &str) -> (u16, serde_json::Value) {
    if !(200..300).contains(&status) {
        return remote_error(status, action);
    }
    match serde_json::from_str::<IoConfigResponse>(text) {
        Ok(config) => (status, redacted_io_config(&config)),
        Err(_) => (
            502,
            json!({ "ok": false, "error": "invalid remote I/O response" }),
        ),
    }
}

fn remote_write_result(status: u16, text: &str, action: &str) -> (u16, serde_json::Value) {
    // A runtime refuses a configuration with `error: …` or `{"ok": false}`, answered 400, or 200 by
    // one from before checklist G527 (specification 11, I/O configuration routes).
    let rejected = text.trim().to_ascii_lowercase().starts_with("error:")
        || serde_json::from_str::<serde_json::Value>(text)
            .ok()
            .is_some_and(|value| value.get("ok") == Some(&json!(false)));
    let answered = (200..300).contains(&status);
    if !answered && !(status == 400 && rejected) {
        return remote_error(status, action);
    }
    if rejected {
        (
            400,
            json!({ "ok": false, "denial_code": ReasonCode::ContractViolation,
                     "error": "remote I/O configuration was rejected" }),
        )
    } else {
        (
            status,
            json!({ "ok": true, "message": "I/O config saved." }),
        )
    }
}

fn remote_error(status: u16, action: &str) -> (u16, serde_json::Value) {
    (
        status,
        json!({
            "ok": false,
            "denial_code": runtime_cloud_map_remote_http_status(status, action),
            "error": format!("remote I/O request failed with http status {status}"),
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_io_answers_never_forward_credentials_or_error_snippets() {
        let config = json!({
            "driver": "mqtt", "params": {"password": "stored-secret"},
            "drivers": [{"name": "mqtt", "params": {"password": "stored-secret"}}],
            "safe_state": [], "supported_drivers": ["mqtt"], "source": "project",
            "use_system_io": false, "error": "untrusted extra stored-secret"
        });
        let (status, body) = remote_read_result(200, &config.to_string(), "io.read");
        assert_eq!(status, 200);
        assert_eq!(body["params"]["password"], SECRET_MARKER);
        assert!(!body.to_string().contains("stored-secret"));
        for status in [200, 400, 500] {
            for text in [
                "error: stored-secret",
                "{\"ok\":false,\"error\":\"stored-secret\"}",
                "stored-secret",
            ] {
                assert!(!remote_read_result(status, text, "io.read")
                    .1
                    .to_string()
                    .contains("stored-secret"));
                assert!(!remote_write_result(status, text, "io.write")
                    .1
                    .to_string()
                    .contains("stored-secret"));
            }
        }
        assert_eq!(
            remote_write_result(200, "error: stored-secret", "io.write").0,
            400
        );
        assert_eq!(
            remote_write_result(200, "{\"ok\":false}", "io.write").0,
            400
        );
    }

    /// A remote runtime's answer gives each driver's `enabled`, which the proxy passes on; the
    /// answer of a runtime from before checklist G529, which gives none, is passed on without it,
    /// as nothing says whether such a driver is enabled (specification 11, I/O configuration
    /// routes). Wrong behaviour caught: a disabled remote driver passed on as enabled or without
    /// its flag, an older runtime's answer refused as invalid, and a flag that it did not give.
    #[test]
    fn remote_io_answers_pass_on_each_drivers_enabled_as_given() {
        let answer = |drivers: serde_json::Value| {
            json!({
                "driver": "mqtt", "params": {}, "drivers": drivers, "safe_state": [],
                "supported_drivers": ["modbus-tcp", "mqtt"], "source": "project",
                "use_system_io": false
            })
            .to_string()
        };
        let given = answer(json!([
            {"name": "mqtt", "params": {}, "enabled": true},
            {"name": "modbus-tcp", "params": {}, "enabled": false}
        ]));
        let (status, body) = remote_read_result(200, &given, "io.read");
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["drivers"][0]["enabled"], json!(true));
        assert_eq!(body["drivers"][1]["enabled"], json!(false));

        let older = answer(json!([{"name": "modbus-tcp", "params": {}}]));
        let (status, body) = remote_read_result(200, &older, "io.read");
        assert_eq!(status, 200, "{body}");
        assert!(body["drivers"][0].get("enabled").is_none(), "{body}");
    }

    /// A remote runtime's refusal of the configuration, answered 400 since checklist G527 and 200
    /// before, is a rejected configuration (`contract_violation`), while another 400 and a server
    /// error are failed requests. Wrong behaviour caught: a refusal reported as a transport
    /// failure once the remote answered it 400.
    #[test]
    fn a_remote_refusal_is_a_rejected_configuration_whatever_its_status() {
        for (status, text) in [
            (400, "error: mqtt: keep_alive_s: must be at most 65535"),
            (400, "{\"ok\":false,\"error\":\"invalid\"}"),
            (200, "error: mqtt: keep_alive_s: must be at most 65535"),
        ] {
            let (answer, body) = remote_write_result(status, text, "io.write");
            assert_eq!(answer, 400, "{status} {text}");
            assert_eq!(
                body["denial_code"],
                json!(ReasonCode::ContractViolation),
                "{status} {text}"
            );
        }
        for (status, text) in [(400, "bad request"), (500, "error: io.toml")] {
            let (answer, body) = remote_write_result(status, text, "io.write");
            assert_eq!(answer, status);
            assert_ne!(body["denial_code"], json!(ReasonCode::ContractViolation));
        }
    }
}
