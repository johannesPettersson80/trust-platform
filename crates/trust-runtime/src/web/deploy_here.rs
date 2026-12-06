//! A deployment to the runtime that serves the web interface (specification 11, "A deployment
//! through the web interface"): the answers of `POST /api/deploy`, of its check, `POST
//! /api/deploy/check`, and of `POST /api/rollback`, once the client is authorized, which the web
//! IDE's deploy task gives a deployment to this runtime as well (specification 11, "Unified Web IDE
//! deploy contract"). A deployment and a rollback go to the audit log, refused or done; a check
//! does not.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

use super::auth_helpers::dispatch_control_request;
use super::deploy::{
    admit_change, apply_deploy, apply_rollback, check_deploy, refusal_unless_stopped,
    restart_request, DeployRequest,
};
use super::deploy_audit::{self, short, Asked};
use super::hmi_display::trends::share_trended_paths;
use super::hmi_program_check::{check_program_change, ProgramCheck};
use super::models::RollbackRequest;
use crate::control::hmi_ports::{checked_image, hmi_exchange};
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

/// A deployment that this runtime refuses in any state of the resource: its answer, and the short
/// version of the HMI bundle that it brings, once that bundle is read.
struct Refused {
    answer: (u16, Value),
    hmi: Option<String>,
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
    /// `request_token`: its HTTP status and its body. It goes to the audit log, with the HMI bundle
    /// that it brings, refused or done.
    pub(super) fn deploy(
        &self,
        payload: DeployRequest,
        request_token: Option<&str>,
    ) -> (u16, Value) {
        let asked = Asked {
            restart: payload.restart.clone(),
            hmi: payload.hmi.is_some(),
        };
        let (bundle, answer) = self.deploy_unrecorded(payload, request_token);
        deploy_audit::deployment(
            self.control_state,
            self.hmi_store,
            &asked,
            bundle.as_deref(),
            &answer.1,
        );
        answer
    }

    /// The answer to the deployment `payload`, and the short version of the HMI bundle that it
    /// brings, once read.
    fn deploy_unrecorded(
        &self,
        payload: DeployRequest,
        request_token: Option<&str>,
    ) -> (Option<String>, (u16, Value)) {
        // Another client's deployment hold refuses the deployment once its body is read, before its
        // HMI and the state of the resource are checked, as it refuses `program.install`; a
        // deployment that names no hold holds the runtime itself until it has been answered, and
        // its restart names the hold it holds (specification 34 §11.2, "The deployment hold"). A
        // refusal writes nothing.
        let held = match admit_change(self.control_state, payload.hold.as_deref()) {
            Ok(held) => held,
            Err(refusal) => return (None, (200, refusal)),
        };
        let start_hold = held.taken().or(payload.hold.as_deref()).map(str::to_string);
        let Admitted {
            bundle_root,
            hmi,
            broken,
        } = match self.admitted(&payload) {
            Ok(admitted) => admitted,
            Err(refused) => return (refused.hmi, refused.answer),
        };
        let version = hmi.as_ref().map(HmiBundle::short_version);
        // A deployment installs a program, so it is accepted only while the resource is Stopped,
        // as `program.install` is (specification 34 §11.2). A refusal writes nothing.
        if let Some(refusal) = refusal_unless_stopped(self.control_state) {
            return (version, (200, refusal));
        }
        let result = match apply_deploy(bundle_root, payload) {
            Ok(result) => result,
            Err(error) => {
                let refusal = json!({ "ok": false, "error": error.to_string() });
                return (version, (200, refusal));
            }
        };
        let hmi = hmi.map(|bundle| match self.hmi_store.activate(&bundle) {
            Ok(versions) => {
                self.hmi_generation.fetch_add(1, Ordering::AcqRel);
                share_trended_paths(self.hmi_store, &hmi_exchange(self.control_state));
                json!({ "active": short(&versions.active), "previous": short(&versions.previous) })
            }
            Err(error) => {
                json!({ "error": format!("the HMI bundle could not be activated: {error}") })
            }
        });
        if let Some(restart) = result.restart.as_deref() {
            self.restart(restart, start_hold.as_deref(), request_token);
        }
        let answer = json!({
            "ok": true,
            "written": result.written,
            "restart": result.restart,
            "hmi": hmi,
            "broken": broken,
        });
        (version, (200, answer))
    }

    /// The answer to a check of the deployment `payload` (specification 11, `POST
    /// /api/deploy/check`): in any state of the resource, the answer that the deployment would get
    /// while the resource is Stopped, short of what writing the files can refuse. It writes nothing
    /// and restarts nothing.
    pub(super) fn check(&self, payload: &DeployRequest) -> (u16, Value) {
        match self.admitted(payload) {
            Ok(_) => (200, json!({ "ok": true })),
            Err(refused) => refused.answer,
        }
    }

    /// The answer to the rollback `payload` of a client with the Admin access and `request_token`
    /// (specification 11 §6.8.2): its HTTP status and its body. It goes to the audit log, refused
    /// or done.
    pub(super) fn rollback(
        &self,
        payload: &RollbackRequest,
        request_token: Option<&str>,
    ) -> (u16, Value) {
        let answer = self.rollback_unrecorded(payload, request_token);
        deploy_audit::rollback(self.control_state, &answer.1);
        answer
    }

    fn rollback_unrecorded(
        &self,
        payload: &RollbackRequest,
        request_token: Option<&str>,
    ) -> (u16, Value) {
        // A rollback changes which program the runtime starts next, as a deployment does, so
        // another client's deployment hold refuses it once its body is read; a rollback that names
        // no hold holds the runtime itself until it has been answered, and its restart names the
        // hold it holds (specification 34 §11.2, "The deployment hold"). A refusal changes no link.
        let held = match admit_change(self.control_state, payload.hold.as_deref()) {
            Ok(held) => held,
            Err(refusal) => return (200, refusal),
        };
        let Some(bundle_root) = self.bundle_root else {
            return (
                400,
                json!({ "ok": false, "error": "project folder unavailable" }),
            );
        };
        // A resource that is not Stopped refuses the rollback (decision Q11).
        if let Some(refusal) = refusal_unless_stopped(self.control_state) {
            return (200, refusal);
        }
        // The deployment that the rollback selects holds the HMI bundles that ran with it
        // (specification 39 §16.4 items 3 and 6): its links change under the lock that every HMI
        // read takes, and the open pages and the trends then learn of its bundle, as at an
        // activation.
        let rolled = self
            .hmi_store
            .switch_folder(|| apply_rollback(bundle_root.parent().unwrap_or(bundle_root)));
        match rolled {
            Ok(result) => {
                self.hmi_generation.fetch_add(1, Ordering::AcqRel);
                share_trended_paths(self.hmi_store, &hmi_exchange(self.control_state));
                if let Some(restart) = payload.restart.as_deref() {
                    let hold = held.taken().or(payload.hold.as_deref());
                    self.restart(restart, hold, request_token);
                }
                let answer = json!({
                    "ok": true,
                    "current": result.current.display().to_string(),
                    "previous": result.previous.display().to_string(),
                });
                (200, answer)
            }
            Err(error) => (200, json!({ "ok": false, "error": error.to_string() })),
        }
    }

    /// Asks the runtime for the restart `mode`, as the client with `request_token` would, naming the
    /// deployment hold `hold` when there is one, so that the start ends it (specification 34 §11.2).
    fn restart(&self, mode: &str, hold: Option<&str>, request_token: Option<&str>) {
        let _ = dispatch_control_request(
            restart_request(mode, hold),
            self.control_state,
            Some("web"),
            request_token,
        );
    }

    /// The deployment of `payload` as this runtime admits it, or its refusal in any state, in this
    /// order (specification 11, `POST /api/deploy`): a runtime without a project folder, an HMI
    /// bundle or a program image that cannot be read, the deployment's own checks
    /// ([`check_deploy`]: its configuration, the signature policy in force, its files and the
    /// admission of its program), and last a program that breaks the HMI's bindings, so that a
    /// deployment refused for another reason is refused for that reason (specification 39 §16.4
    /// item 6).
    fn admitted(&self, payload: &DeployRequest) -> Result<Admitted<'_>, Refused> {
        let refused = |status, body, hmi| Refused {
            answer: (status, body),
            hmi,
        };
        let Some(bundle_root) = self.bundle_root else {
            let body = json!({ "ok": false, "error": "project folder unavailable" });
            return Err(refused(400, body, None));
        };
        let hmi = match payload.hmi.as_ref().map(HmiBundle::from_json).transpose() {
            Ok(hmi) => hmi,
            Err(error) => {
                let body = json!({ "ok": false, "error": format!("the HMI bundle: {error}") });
                return Err(refused(400, body, None));
            }
        };
        let version = hmi.as_ref().map(HmiBundle::short_version);
        let bindings = match check_program_change(
            payload,
            hmi,
            &checked_image(self.control_state),
            self.hmi_store,
            self.hmi_access,
            &hmi_exchange(self.control_state).remote_values.catalogue(),
        ) {
            ProgramCheck::Unreadable { status, body } => {
                return Err(refused(status, body, version))
            }
            bindings => bindings,
        };
        if let Err(error) = check_deploy(bundle_root, payload) {
            let body = json!({ "ok": false, "error": error.to_string() });
            return Err(refused(200, body, version));
        }
        match bindings {
            ProgramCheck::Proceed { hmi, broken } => Ok(Admitted {
                bundle_root,
                hmi,
                broken,
            }),
            ProgramCheck::Unreadable { status, body } | ProgramCheck::Refuse { status, body } => {
                Err(refused(status, body, version))
            }
        }
    }
}
