//! The two runtimes that the IDE's deploy task reaches (specification 11, "Unified Web IDE deploy
//! contract"): the runtime that serves the IDE, in this process, and another runtime, through its web
//! interface with the credentials that the Online panel connected with.

use super::*;
use crate::hmi::access::config::HmiAccessConfig;
use crate::hmi::bundle::store::BundleStore;

/// How long another runtime may take to answer a control request.
const CONTROL_TIMEOUT_MS: u64 = 5_000;
/// How long another runtime may take to answer a deployment, as `POST /api/deploy` writes the
/// program before it answers.
const DEPLOY_TIMEOUT_MS: u64 = 30_000;

/// The result of the control response `response`, or its error.
fn result_of(response: &Value) -> Result<Value, String> {
    if response["ok"] == json!(true) {
        Ok(response["result"].clone())
    } else {
        Err(response["error"]
            .as_str()
            .unwrap_or("the runtime gave no reason")
            .to_string())
    }
}

/// The control request `request_type`, with `params` when it has any.
fn control_request(request_type: &str, params: Option<Value>) -> Value {
    let mut request = json!({ "id": 1, "type": request_type });
    if let Some(params) = params {
        request["params"] = params;
    }
    request
}

/// The runtime that serves the IDE, reached in this process with the web access of the request that
/// started the task.
pub(in crate::web) struct ThisRuntimeTarget {
    pub control_state: Arc<ControlState>,
    pub bundle_root: Option<PathBuf>,
    pub hmi_store: Arc<BundleStore>,
    pub hmi_access: Arc<HmiAccessConfig>,
    pub hmi_generation: Arc<AtomicU64>,
    pub request_token: Option<String>,
}

impl DeployTarget for ThisRuntimeTarget {
    fn control(&self, request_type: &str, params: Option<Value>) -> Result<Value, String> {
        let response = dispatch_control_request(
            control_request(request_type, params),
            &self.control_state,
            Some("web"),
            self.request_token.as_deref(),
        );
        let response = serde_json::to_value(response).map_err(|error| error.to_string())?;
        result_of(&response)
    }

    fn check(&self, request: Value) -> Result<Option<Value>, String> {
        let payload: DeployRequest =
            serde_json::from_value(request).map_err(|error| error.to_string())?;
        let (_status, body) = self.here().check(&payload);
        Ok(Some(body))
    }

    fn deploy(&self, request: Value) -> Result<Value, String> {
        let payload: DeployRequest =
            serde_json::from_value(request).map_err(|error| error.to_string())?;
        let (_status, body) = self.here().deploy(payload, self.request_token.as_deref());
        Ok(body)
    }
}

impl ThisRuntimeTarget {
    /// This runtime, as its web deployment reaches it.
    fn here(&self) -> crate::web::deploy_here::ThisRuntime<'_> {
        crate::web::deploy_here::ThisRuntime {
            control_state: &self.control_state,
            bundle_root: self.bundle_root.as_deref(),
            hmi_store: &self.hmi_store,
            hmi_access: &self.hmi_access,
            hmi_generation: &self.hmi_generation,
        }
    }
}

/// Another runtime, reached through its web interface with the access token of the request that
/// started the task and the credentials that the Online panel connected with, as
/// `/api/control/proxy` reaches it.
pub(in crate::web) struct RemoteRuntime {
    pub target: String,
    pub request_token: Option<String>,
    pub auth_basic: Option<ProxyBasicAuth>,
    pub peer_tls: ureq::tls::TlsConfig,
}

impl RemoteRuntime {
    /// The HTTP status and the answer of the runtime's `POST <path>` with `body`.
    fn post(&self, path: &str, body: &Value, timeout_ms: u64) -> Result<(u16, Value), String> {
        proxy_remote_post(
            &self.peer_tls,
            &self.target,
            path,
            self.request_token.as_deref(),
            self.auth_basic.as_ref(),
            body,
            timeout_ms,
        )
        .map_err(|error| error.to_string())
    }
}

impl DeployTarget for RemoteRuntime {
    fn control(&self, request_type: &str, params: Option<Value>) -> Result<Value, String> {
        let (status, answer) = self.post(
            "/api/control",
            &control_request(request_type, params),
            CONTROL_TIMEOUT_MS,
        )?;
        result_of(&normalize_proxy_response(status, answer))
    }

    /// The check does what the deployment does short of writing, so it has the deployment's time.
    fn check(&self, request: Value) -> Result<Option<Value>, String> {
        let (status, answer) = self.post("/api/deploy/check", &request, DEPLOY_TIMEOUT_MS)?;
        Ok(check_answer(status, answer))
    }

    fn deploy(&self, request: Value) -> Result<Value, String> {
        let (status, answer) = self.post("/api/deploy", &request, DEPLOY_TIMEOUT_MS)?;
        Ok(normalize_proxy_response(status, answer))
    }
}

/// The answer of another runtime to the check of a deployment with the HTTP status `status`, or
/// `None` when the runtime has no check: a runtime of an earlier release answers the route with 404,
/// which no answer of the check has (specification 11, "Unified Web IDE deploy contract", step 3).
pub(super) fn check_answer(status: u16, answer: Value) -> Option<Value> {
    (status != 404).then(|| normalize_proxy_response(status, answer))
}
