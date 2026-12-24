use serde::Deserialize;

use crate::ads::diagnostics::{CredentialChannelClassification, LocalIdentity, TargetIdentity};
use crate::ads::onboarding::{
    build_route_plan, build_route_remove_artifact, RouteAddRequest, RouteCredentials,
    RoutePlanRequest, RouteRemoveRequest,
};

use super::super::{ControlResponse, ControlState};

pub(in crate::control) fn handle_ads_route_plan(
    id: u64,
    params: Option<serde_json::Value>,
    _state: &ControlState,
) -> ControlResponse {
    let params: RoutePlanRequest = match params {
        Some(value) => match serde_json::from_value(value) {
            Ok(parsed) => parsed,
            Err(error) => return ControlResponse::error(id, format!("invalid params: {error}")),
        },
        None => return ControlResponse::error(id, "missing params".into()),
    };
    match serde_json::to_value(build_route_plan(params)) {
        Ok(value) => ControlResponse::ok(id, value),
        Err(error) => {
            ControlResponse::error(id, format!("ADS route plan serialization failed: {error}"))
        }
    }
}

pub(in crate::control) fn handle_ads_route_add(
    id: u64,
    params: Option<serde_json::Value>,
    _state: &ControlState,
) -> ControlResponse {
    let Some(params) = params else {
        return ControlResponse::error(id, "missing params".into());
    };
    match add_route(params) {
        Ok(value) => ControlResponse::ok(id, value),
        Err(RouteRefusal {
            message,
            code: Some(code),
        }) => ControlResponse::error_with_code(id, message, code),
        Err(RouteRefusal { message, .. }) => ControlResponse::error(id, message),
    }
}

/// Why a route was not created.
pub(in crate::control) struct RouteRefusal {
    pub(in crate::control) message: String,
    code: Option<&'static str>,
}

impl From<String> for RouteRefusal {
    fn from(message: String) -> Self {
        Self {
            message,
            code: None,
        }
    }
}

/// Creates the route from this computer to the TwinCAT system that `params` names, with the login
/// that they give, which is kept nowhere.
pub(in crate::control) fn add_route(
    params: serde_json::Value,
) -> Result<serde_json::Value, RouteRefusal> {
    let params: RouteAddControlParams =
        serde_json::from_value(params).map_err(|error| format!("invalid params: {error}"))?;
    if !params.channel.permits_credentials() {
        return Err(RouteRefusal {
            message: "automatic ADS route-add is disabled for this credential channel".to_string(),
            code: Some("untrusted_credential_channel"),
        });
    }
    let request = RouteAddRequest {
        route_name: params.route_name,
        target: params.target,
        local: params.local,
        credentials: RouteCredentials {
            username: params.credentials.username,
            password: params.credentials.password,
        },
    };

    #[cfg(feature = "ads-wire")]
    {
        let mut wire = crate::ads::onboarding::AdsRsOnboardingWire::default();
        crate::ads::onboarding::add_route_with_channel_policy(&mut wire, &request, params.channel)
            .map_err(|error| error.to_string())?;
        Ok(serde_json::json!({ "status": "route_added" }))
    }

    #[cfg(not(feature = "ads-wire"))]
    {
        let _ = request;
        Err("automatic ADS route-add needs an ads-wire build"
            .to_string()
            .into())
    }
}

pub(in crate::control) fn handle_ads_route_remove(
    id: u64,
    params: Option<serde_json::Value>,
    _state: &ControlState,
) -> ControlResponse {
    let params: RouteRemoveRequest = match params {
        Some(value) => match serde_json::from_value(value) {
            Ok(parsed) => parsed,
            Err(error) => return ControlResponse::error(id, format!("invalid params: {error}")),
        },
        None => return ControlResponse::error(id, "missing params".into()),
    };
    let artifact = build_route_remove_artifact(params.route_name.as_str());
    ControlResponse::ok(
        id,
        serde_json::json!({
            "status": "artifact",
            "route_name": params.route_name,
            "target": params.target,
            "artifact": artifact,
        }),
    )
}

#[derive(Deserialize)]
struct RouteAddControlParams {
    route_name: String,
    target: TargetIdentity,
    local: LocalIdentity,
    channel: CredentialChannelClassification,
    credentials: RouteAddCredentialsParams,
}

#[derive(Deserialize)]
struct RouteAddCredentialsParams {
    username: String,
    password: String,
}
