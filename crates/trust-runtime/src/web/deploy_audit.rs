//! The audit records of deployments and rollbacks through the web interface: of an HMI bundle
//! (`hmi.deploy`, `hmi.rollback`, specification 39 §16.4 item 4) and of a project (`deploy`,
//! `rollback`, specification 11, "A deployment through the web interface"). Each names who, the
//! outcome and, for one that did not succeed, the reason. It goes to the runtime's audit log as the
//! record of a control request does, so a record that the log cannot take becomes an
//! `AuditDropped` event (specification 11, "Runtime control audit and debug projection").

use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};
use smol_str::SmolStr;
use trust_runtime_services::ports::{AuditRecord, AuditSink};

use crate::control::ControlState;
use crate::hmi::bundle::store::BundleStore;

/// Who deploys and rolls back a project: the runtime's administrator access, which both need.
const ADMINISTRATOR: &str = "administrator";

/// Numbers the records of the web interface, as a control request's number does.
static SEQUENCE: AtomicU64 = AtomicU64::new(1);

/// What a deployment of a project through the web interface asked for.
pub(super) struct Asked {
    /// The restart that it asked for.
    pub(super) restart: Option<String>,
    /// Whether it brought an HMI bundle.
    pub(super) hmi: bool,
}

/// A bundle's version as the HMI shows it: its first 16 hexadecimal digits.
pub(super) fn short(version: &Option<String>) -> Value {
    version.as_ref().map_or(Value::Null, |version| {
        json!(version[..16.min(version.len())])
    })
}

/// The record of an HMI deployment or rollback (`kind`) by `who` that made the bundle of the short
/// version `active` the active one and kept `previous` as the previous one.
pub(super) fn hmi_activated(
    control_state: &ControlState,
    kind: &str,
    who: &str,
    active: Value,
    previous: Value,
) {
    let facts = json!({ "version": active, "previous": previous });
    record(control_state, kind, who, "activated", None, facts);
}

/// The record of an HMI deployment or rollback (`kind`) by `who` that activated nothing: its
/// `outcome`, `refused` or `failed`, its `reason`, the short version of the bundle that it brought,
/// once read, and the version that stays active.
pub(super) fn hmi_not_activated(
    control_state: &ControlState,
    store: &BundleStore,
    kind: &str,
    who: &str,
    version: Option<&str>,
    outcome: &str,
    reason: &str,
) {
    let facts = json!({ "version": version, "active": short(&store.versions().active) });
    record(control_state, kind, who, outcome, Some(reason), facts);
}

/// The records of a deployment of a project through the web interface that `answer` answered:
/// `deploy`, and for the HMI bundle that it brought, of the short version `bundle` once read,
/// `hmi.deploy` (specification 39 §16.4 item 4).
pub(super) fn deployment(
    control_state: &ControlState,
    store: &BundleStore,
    asked: &Asked,
    bundle: Option<&str>,
    answer: &Value,
) {
    let installed = answer["ok"] == json!(true);
    let reason = (!installed).then(|| reason_of(answer));
    let done = |fact: &str| {
        if installed {
            answer[fact].clone()
        } else {
            json!([])
        }
    };
    let facts = json!({
        "written": done("written"),
        "restart": asked.restart,
        "hmi": bundle,
        "accepted_broken_bindings": done("broken"),
    });
    let outcome = if installed { "installed" } else { "refused" };
    record(
        control_state,
        "deploy",
        ADMINISTRATOR,
        outcome,
        reason,
        facts,
    );
    if !asked.hmi {
        return;
    }
    let hmi = &answer["hmi"];
    let (kind, who) = ("hmi.deploy", ADMINISTRATOR);
    match (reason, hmi["error"].as_str()) {
        (Some(reason), _) => {
            hmi_not_activated(control_state, store, kind, who, bundle, "refused", reason);
        }
        (None, Some(error)) => {
            hmi_not_activated(control_state, store, kind, who, bundle, "failed", error);
        }
        (None, None) => {
            let (active, previous) = (hmi["active"].clone(), hmi["previous"].clone());
            hmi_activated(control_state, kind, who, active, previous);
        }
    }
}

/// The record of a rollback of a project through the web interface that `answer` answered,
/// `rollback`, with the deployments that are current and previous after it.
pub(super) fn rollback(control_state: &ControlState, answer: &Value) {
    let rolled_back = answer["ok"] == json!(true);
    let reason = (!rolled_back).then(|| reason_of(answer));
    let facts = json!({ "current": answer["current"], "previous": answer["previous"] });
    let outcome = if rolled_back {
        "rolled_back"
    } else {
        "refused"
    };
    record(
        control_state,
        "rollback",
        ADMINISTRATOR,
        outcome,
        reason,
        facts,
    );
}

/// The reason that a refusal's answer gives.
fn reason_of(answer: &Value) -> &str {
    answer["error"].as_str().unwrap_or("refused")
}

/// Writes the record `kind` of what `who` did through the web interface: its `outcome`, the
/// `reason` of one that did not succeed, and the `facts` of its kind.
fn record(
    control_state: &ControlState,
    kind: &str,
    who: &str,
    outcome: &str,
    reason: Option<&str>,
    facts: Value,
) {
    let time_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| {
            u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
        });
    let mut details =
        json!({ "time_ms": time_ms, "who": who, "outcome": outcome, "reason": reason });
    if let (Some(details), Value::Object(facts)) = (details.as_object_mut(), facts) {
        details.extend(facts);
    }
    control_state.record_audit(AuditRecord {
        request_id: SEQUENCE.fetch_add(1, Ordering::Relaxed),
        request_type: SmolStr::new(kind),
        correlation_id: None,
        ok: reason.is_none(),
        error: reason.map(SmolStr::new),
        auth_present: true,
        client: Some("web"),
        details: Some(details),
    });
}
