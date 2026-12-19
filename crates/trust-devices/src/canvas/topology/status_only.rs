//! A runtime that can report its status but cannot serve fleet.topology (§5.6).
//! Pass only the facts it gives through the same ownership and lifecycle rules as a full report.

use serde_json::{json, Value};
use trust_runtime::fleet_topology::FLEET_TOPOLOGY_SCHEMA_VERSION;
use trust_runtime::io::link_protocol;
use trust_runtime_client::TargetProbe;

use super::{Answer, CanvasRuntime, RuntimeReport, RuntimeStatus};
use crate::texts::connections::protocol_name;
use crate::view::address;

fn unsupported(answer: Option<&Answer>) -> bool {
    matches!(answer, Some(Answer::Error(reason)) if reason.trim() == "unsupported request")
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

pub(super) fn include(runtime: &CanvasRuntime, report: &mut RuntimeReport) {
    if !matches!(report.probe, TargetProbe::Reachable(_))
        || report.endpoint.is_empty()
        || !unsupported(runtime.topology.as_ref())
    {
        return;
    }
    let Some(Answer::Ok(status)) = &runtime.control_status else {
        return;
    };
    let facts = RuntimeStatus::read(status);
    if facts.state.is_none() {
        return;
    }
    let resource = text(status, "resource").or_else(|| text(status, "plc_name"));
    let name = text(status, "plc_name")
        .or(resource)
        .unwrap_or(&report.label);
    let id = text(status, "runtime_id")
        .or(resource)
        .unwrap_or(&report.endpoint);
    let host = address::endpoint_host(&report.endpoint).unwrap_or_default();
    let drivers: Vec<_> = status["io_drivers"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(index, entry)| driver(index, entry))
        .collect();
    // The target's address scopes this frame until the runtime reports its own host.
    // The program state and the measured cycle come from the normal status projection.
    report.topology = Some(Ok(json!({
        "schema_version": FLEET_TOPOLOGY_SCHEMA_VERSION,
        "hosts": [{
            "host_id":format!("fleet:{}",report.endpoint), "hostname":host,
            "arch":"", "os":"", "source":"status",
            "runtimes":[{
                "runtime_id":id, "name":name, "source":"status",
                "mode":if facts.simulation_enabled { "simulate" } else { "unknown" },
                "cycle_ms":0, "health":"connected", "endpoints":drivers,
                "detail":"Status only. This runtime does not provide a topology."
            }]
        }]
    })));
    if unsupported(runtime.connectors.as_ref()) {
        report.connectors = None;
    }
}

/// A status entry proves that the driver exists, never that a particular field link is up.
fn driver(index: usize, entry: &Value) -> Option<Value> {
    let name = text(entry, "name")?;
    let protocol = link_protocol(name).unwrap_or(name);
    let state = match text(entry, "status") {
        Some("ok") => "OK",
        Some("degraded") => "degraded",
        Some("faulted") => "faulted",
        _ => "unknown",
    };
    Some(json!({
        "id":format!("driver:{index}:{protocol}"), "kind":"driver", "protocol":protocol,
        "name":protocol_name(protocol), "role":"owned_driver", "source":"status",
        "health":"unknown", "owned":false, "supports_test":false,
        "detail":format!("Driver status: {state}. Connection details unavailable.")
    }))
}
