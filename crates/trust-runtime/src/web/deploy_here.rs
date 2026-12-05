//! A deployment to the runtime that serves the web interface (specification 11, "A deployment
//! through the web interface"): the answers of `POST /api/deploy` and of its check, `POST
//! /api/deploy/check`, once the client is authorized, which the web IDE's deploy task gives a
//! deployment to this runtime as well (specification 11, "Unified Web IDE deploy contract").

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

use super::auth_helpers::dispatch_control_request;
use super::deploy::{
    admit_change, apply_deploy, check_deploy, refusal_unless_stopped, restart_request,
    DeployRequest,
};
use super::hmi_display::trends::share_trended_paths;
use super::hmi_program_check::{check_program_change, ProgramCheck};
use crate::control::hmi_ports::hmi_exchange;
use crate::control::ControlState;
use crate::hmi::access::config::HmiAccessConfig;
use crate::hmi::bundle::store::BundleStore;
use crate::hmi::bundle::HmiBundle;

/// A deployment that this runtime admits in any state of the resource: the project folder that it
/// goes to, and the updated HMI bundle and the broken bindings that it accepts.
struct Admitted<'a> {
    bundle_root: &'a Path,
    hmi: Option<HmiBundle>,
    broken: Vec<Value>,
}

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
        // Another client's deployment hold refuses the deployment once its body is read, before its
        // HMI and the state of the resource are checked, as it refuses `program.install`; a
        // deployment that names no hold holds the runtime itself until it has been answered, and
        // its restart names the hold it holds (specification 34 §11.2, "The deployment hold"). A
        // refusal writes nothing.
        let held = match admit_change(self.control_state, payload.hold.as_deref()) {
            Ok(held) => held,
            Err(refusal) => return (200, refusal),
        };
        let start_hold = held.taken().or(payload.hold.as_deref()).map(str::to_string);
        let Admitted {
            bundle_root,
            hmi,
            broken,
        } = match self.admitted(&payload) {
            Ok(admitted) => admitted,
            Err(refusal) => return refusal,
        };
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
                share_trended_paths(self.hmi_store, &hmi_exchange(self.control_state));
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
                restart_request(restart, start_hold.as_deref()),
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

    /// The answer to a check of the deployment `payload` (specification 11, `POST
    /// /api/deploy/check`): in any state of the resource, the answer that the deployment would get
    /// while the resource is Stopped, short of what writing the files can refuse. It writes nothing
    /// and restarts nothing.
    pub(super) fn check(&self, payload: &DeployRequest) -> (u16, Value) {
        let bundle_root = match self.admitted(payload) {
            Ok(admitted) => admitted.bundle_root,
            Err(refusal) => return refusal,
        };
        match check_deploy(bundle_root, payload) {
            Ok(()) => (200, json!({ "ok": true })),
            Err(error) => (200, json!({ "ok": false, "error": error.to_string() })),
        }
    }

    /// The deployment of `payload` as this runtime admits it, or the answer that refuses it in any
    /// state: a runtime without a project folder, or a program that breaks the HMI's bindings
    /// (specification 39 §16.4 item 6).
    fn admitted(&self, payload: &DeployRequest) -> Result<Admitted<'_>, (u16, Value)> {
        let Some(bundle_root) = self.bundle_root else {
            return Err((
                400,
                json!({ "ok": false, "error": "project folder unavailable" }),
            ));
        };
        match check_program_change(
            payload,
            self.control_state.program_image().as_deref(),
            self.hmi_store,
            self.hmi_access,
            &hmi_exchange(self.control_state).remote_values.catalogue(),
        ) {
            ProgramCheck::Proceed { hmi, broken } => Ok(Admitted {
                bundle_root,
                hmi,
                broken,
            }),
            ProgramCheck::Refuse { status, body } => Err((status, body)),
        }
    }
}
