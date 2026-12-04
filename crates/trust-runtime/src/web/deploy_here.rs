//! A deployment to the runtime that serves the web interface (specification 11, "A deployment
//! through the web interface"): the answer of `POST /api/deploy` once the client is authorized, which
//! the web IDE's deploy task gives a deployment to this runtime as well (specification 11, "Unified
//! Web IDE deploy contract").

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

use super::auth_helpers::dispatch_control_request;
use super::deploy::{apply_deploy, refusal_unless_stopped, DeployRequest};
use super::hmi_display::trends::share_trended_paths;
use super::hmi_program_check::{check_program_change, ProgramCheck};
use crate::control::hmi_ports::hmi_exchange;
use crate::control::ControlState;
use crate::hmi::access::config::HmiAccessConfig;
use crate::hmi::bundle::store::BundleStore;

/// What a deployment to this runtime reaches: its control state, its project folder and its HMI.
pub(super) struct ThisRuntime<'a> {
    pub control_state: &'a ControlState,
    pub bundle_root: Option<&'a Path>,
    pub hmi_store: &'a BundleStore,
    pub hmi_access: &'a HmiAccessConfig,
    pub hmi_generation: &'a AtomicU64,
}

impl ThisRuntime<'_> {
    /// The answer to the deployment `payload` of a client with the Admin access and
    /// `request_token`: its HTTP status and its body.
    pub(super) fn deploy(
        &self,
        payload: DeployRequest,
        request_token: Option<&str>,
    ) -> (u16, Value) {
        let Some(bundle_root) = self.bundle_root else {
            return (
                400,
                json!({ "ok": false, "error": "project folder unavailable" }),
            );
        };
        // The new program is checked against the HMI's bindings first (specification 39 §16.4
        // item 6), so a deployment that would break them is answered with them in any state.
        let exchange = hmi_exchange(self.control_state);
        let (hmi, broken) = match check_program_change(
            &payload,
            self.control_state.program_image().as_deref(),
            self.hmi_store,
            self.hmi_access,
            &exchange.remote_values.catalogue(),
        ) {
            ProgramCheck::Proceed { hmi, broken } => (hmi, broken),
            ProgramCheck::Refuse { status, body } => return (status, body),
        };
        // A deployment installs a program, so it is accepted only while the resource is Stopped,
        // as `program.install` is (specification 34 §11.2). A refusal writes nothing.
        if let Some(refusal) = refusal_unless_stopped(self.control_state) {
            return (200, refusal);
        }
        let result = match apply_deploy(bundle_root, payload) {
            Ok(result) => result,
            Err(error) => return (200, json!({ "ok": false, "error": error.to_string() })),
        };
        let hmi = hmi.map(|bundle| match self.hmi_store.activate(&bundle) {
            Ok(versions) => {
                self.hmi_generation.fetch_add(1, Ordering::AcqRel);
                share_trended_paths(self.hmi_store, &exchange);
                let short =
                    |version: Option<String>| version.map(|version| version[..16].to_string());
                json!({ "active": short(versions.active), "previous": short(versions.previous) })
            }
            Err(error) => {
                json!({ "error": format!("the HMI bundle could not be activated: {error}") })
            }
        });
        if let Some(restart) = result.restart.as_ref() {
            let _ = dispatch_control_request(
                json!({ "id": 1, "type": "restart", "params": { "mode": restart } }),
                self.control_state,
                Some("web"),
                request_token,
            );
        }
        (
            200,
            json!({
                "ok": true,
                "written": result.written,
                "restart": result.restart,
                "hmi": hmi,
                "broken": broken,
            }),
        )
    }
}
