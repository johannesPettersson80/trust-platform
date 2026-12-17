use super::*;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::ToString;

use crate::access::{is_debug_request, required_role_for_control_request};
use serde_json::json;

const VIEWER: &[&str] = &[
    "ads.discover",
    "ads.doctor.status",
    "ads.identity",
    "ads.route_plan",
    "ads.server.doctor.status",
    "ads.server.route_plan",
    "ads.server.status",
    "ads.server.symbols",
    "ads.status",
    "breakpoints.list",
    "capabilities",
    "comm.capabilities",
    "comm.compare",
    "comm.discover",
    "comm.schema",
    "comm.search.cancel",
    "comm.search.status",
    "config.get",
    "control.experiment.status",
    "control.pid.status",
    "control.parameters.status",
    "control.transfer.status",
    "control.search.status",
    "control.signals.inspect",
    "control.simulation.run.status",
    "control.recording.start",
    "control.recording.stop",
    "control.recording.release",
    "control.recording.status",
    "connectors.status",
    "debug.breakpoint_locations",
    "debug.scopes",
    "debug.stack",
    "debug.state",
    "debug.stops",
    "debug.variables",
    "events",
    "events.tail",
    "faults",
    "fleet.topology",
    "health",
    "historian.alerts",
    "historian.query",
    "io.list",
    "io.read",
    "hmi.read",
    "plant.capabilities",
    "plant.read",
    "plant.signals",
    "plant.status",
    "plant.topology",
    "plant.trace.read",
    "program.active",
    "program.sources",
    "service.heartbeat",
    "status",
    "tasks.stats",
    "var.forced",
    "variables.read",
];

const OPERATOR: &[&str] = &[
    "identify",
    "pair.claim",
    "pause",
    "plant.trace.clear",
    "restart",
    "resume",
];

const ENGINEER: &[&str] = &[
    "ads.import_symbols.remove",
    "ads.server.doctor",
    "ads.server.doctor.start",
    "breakpoints.clear",
    "breakpoints.clear_all",
    "breakpoints.clear_id",
    "breakpoints.set",
    "clock.set",
    "comm.apply",
    "comm.diagnose",
    "comm.test",
    "comm.traffic",
    "control.experiment.abort",
    "control.experiment.finish",
    "control.experiment.start",
    "control.pid.apply",
    "control.parameters.apply",
    "control.parameters.cancel",
    "control.transfer.apply",
    "control.transfer.cancel",
    "control.search.start",
    "control.simulation.run.start",
    "control.simulation.run.cancel",
    "control.search.cancel",
    "control.parameters.rollback",
    "control.pid.rollback",
    "cycle.step",
    "debug.evaluate",
    "debug.set",
    "device.get",
    "eval",
    "io.force",
    "io.unforce",
    "io.write",
    "method.call",
    "plant.edit",
    "plant.remove",
    "plant.save",
    "plant.validate",
    "set",
    "simulator.advance",
    "simulator.replay",
    "step_in",
    "step_out",
    "step_over",
    "trace.read",
    "trace.record",
    "trace.stop",
    "var.force",
    "var.unforce",
    "variables.write",
];

const ADMIN: &[&str] = &[
    "ads.route_add",
    "ads.route_remove",
    "bytecode.reload",
    "deployment.hold",
    "deployment.release",
    "device.reset",
    "device.set",
    "firmware.install",
    "pair.list",
    "pair.revoke",
    "pair.service",
    "pair.start",
    "program.install",
    "shutdown",
    "transfer.abort",
    "transfer.begin",
    "transfer.get",
    "transfer.part",
    "transfer.status",
];

const PARAMETER_SENSITIVE: &[(&str, RolePolicy)] = &[
    ("ads.doctor", RolePolicy::AdsDoctor),
    ("ads.doctor.start", RolePolicy::AdsDoctor),
    ("ads.import_symbols", RolePolicy::AdsImportSymbols),
    ("ads.import_symbols.apply", RolePolicy::AdsImportSymbols),
    ("comm.browse_symbols", RolePolicy::CommBrowseSymbols),
    ("comm.search.start", RolePolicy::CommSearchStart),
    ("config.set", RolePolicy::ConfigSet),
];

const DEBUG_SURFACE: &[&str] = &[
    "breakpoints.clear",
    "breakpoints.clear_all",
    "breakpoints.clear_id",
    "breakpoints.list",
    "breakpoints.set",
    "cycle.step",
    "debug.breakpoint_locations",
    "debug.evaluate",
    "debug.scopes",
    "debug.set",
    "debug.stack",
    "debug.state",
    "debug.stops",
    "debug.variables",
    "eval",
    "pause",
    "resume",
    "set",
    "step_in",
    "step_out",
    "step_over",
    "var.force",
    "var.forced",
    "var.unforce",
];

fn names_for_role(role: AccessRole) -> BTreeSet<&'static str> {
    OPERATION_POLICIES
        .iter()
        .filter_map(|policy| match policy.role {
            RolePolicy::Fixed(candidate) if candidate == role => Some(policy.kind),
            _ => None,
        })
        .collect()
}

fn expected_set(names: &'static [&'static str]) -> BTreeSet<&'static str> {
    names.iter().copied().collect()
}

#[test]
fn viewer_operation_set_matches_the_complete_normative_matrix() {
    assert_eq!(names_for_role(AccessRole::Viewer), expected_set(VIEWER));
}

#[test]
fn operator_operation_set_matches_the_complete_normative_matrix() {
    assert_eq!(names_for_role(AccessRole::Operator), expected_set(OPERATOR));
}

#[test]
fn engineer_operation_set_matches_the_complete_normative_matrix() {
    assert_eq!(names_for_role(AccessRole::Engineer), expected_set(ENGINEER));
}

#[test]
fn admin_operation_set_matches_the_complete_normative_matrix() {
    assert_eq!(names_for_role(AccessRole::Admin), expected_set(ADMIN));
}

#[test]
fn parameter_sensitive_operation_set_is_exact() {
    let actual = OPERATION_POLICIES
        .iter()
        .filter_map(|policy| match policy.role {
            RolePolicy::Fixed(_) => None,
            dynamic => Some((policy.kind, dynamic)),
        })
        .collect::<BTreeMap<_, _>>();
    let expected = PARAMETER_SENSITIVE
        .iter()
        .copied()
        .collect::<BTreeMap<_, _>>();
    assert_eq!(actual, expected);
}

#[test]
fn complete_registry_is_the_disjoint_union_of_reviewed_policy_groups() {
    let expected = VIEWER
        .iter()
        .chain(OPERATOR)
        .chain(ENGINEER)
        .chain(ADMIN)
        .copied()
        .chain(PARAMETER_SENSITIVE.iter().map(|(kind, _)| *kind))
        .collect::<BTreeSet<_>>();
    let actual = OPERATION_POLICIES
        .iter()
        .map(|policy| policy.kind)
        .collect::<BTreeSet<_>>();
    assert_eq!(actual, expected);
    assert_eq!(actual.len(), OPERATION_POLICIES.len());
}

/// Specification 39, decision 12: the legacy HMI and its control operations are removed.
#[test]
fn removed_legacy_hmi_operations_are_not_registered() {
    for kind in [
        "hmi.alarm.ack",
        "hmi.alarms.get",
        "hmi.descriptor.get",
        "hmi.descriptor.update",
        "hmi.scaffold.reset",
        "hmi.schema.get",
        "hmi.trends.get",
        "hmi.values.get",
        "hmi.write",
    ] {
        assert!(operation_policy(kind).is_none(), "kind={kind}");
    }
}

#[test]
fn lookup_accepts_only_exact_lowercase_wire_tokens() {
    for policy in OPERATION_POLICIES {
        assert_eq!(operation_policy(policy.kind), Some(*policy));
        assert_eq!(policy.kind, policy.kind.trim());
        assert_eq!(policy.kind, policy.kind.to_ascii_lowercase());
        assert!(operation_policy(&policy.kind.to_ascii_uppercase()).is_none());
        assert!(operation_policy(&format!(" {}", policy.kind)).is_none());
        assert!(operation_policy(&format!("{} ", policy.kind)).is_none());
    }
}

#[test]
fn debug_surface_set_is_exact_and_non_debug_mutations_stay_out() {
    let actual = OPERATION_POLICIES
        .iter()
        .filter(|policy| policy.debug_surface)
        .map(|policy| policy.kind)
        .collect::<BTreeSet<_>>();
    assert_eq!(actual, expected_set(DEBUG_SURFACE));
    for policy in OPERATION_POLICIES {
        assert_eq!(is_debug_request(policy.kind), actual.contains(policy.kind));
    }
    for kind in ["io.force", "io.write", "config.set", "bytecode.reload"] {
        assert!(!is_debug_request(kind), "kind={kind}");
    }
}

#[test]
fn every_fixed_policy_resolves_to_its_declared_minimum_role() {
    for (role, kinds) in [
        (AccessRole::Viewer, VIEWER),
        (AccessRole::Operator, OPERATOR),
        (AccessRole::Engineer, ENGINEER),
        (AccessRole::Admin, ADMIN),
    ] {
        for kind in kinds {
            assert_eq!(
                required_role_for_control_request(kind, None),
                role,
                "kind={kind}"
            );
        }
    }
}

#[test]
fn unclassified_and_spelling_variant_requests_fail_safe_to_admin() {
    for kind in [
        "",
        "STATUS",
        " status",
        "status ",
        "future.operation",
        "debug",
        "io",
    ] {
        assert_eq!(
            required_role_for_control_request(kind, None),
            AccessRole::Admin,
            "kind={kind:?}"
        );
    }
}

#[test]
fn ads_doctor_write_intent_is_the_only_role_escalation() {
    for kind in ["ads.doctor", "ads.doctor.start"] {
        for params in [
            None,
            Some(json!({})),
            Some(json!({"writes_enabled": false})),
            Some(json!({"writes_enabled": "false"})),
        ] {
            assert_eq!(
                required_role_for_control_request(kind, params.as_ref()),
                AccessRole::Viewer,
                "kind={kind}, params={params:?}"
            );
        }
        assert_eq!(
            required_role_for_control_request(kind, Some(&json!({"writes_enabled": true}))),
            AccessRole::Engineer,
            "kind={kind}"
        );
    }
}

#[test]
fn any_non_null_live_symbol_target_requires_engineer_even_with_snapshot() {
    for kind in ["ads.import_symbols", "comm.browse_symbols"] {
        for params in [
            json!({"target": {}}),
            json!({"target": {"host": "plc"}, "snapshot": {}}),
            json!({"target": "malformed", "snapshot": {"symbols": []}}),
        ] {
            assert_eq!(
                required_role_for_control_request(kind, Some(&params)),
                AccessRole::Engineer,
                "kind={kind}, params={params}"
            );
        }
        for params in [
            json!({}),
            json!({"target": null}),
            json!({"snapshot": {}}),
            json!({"target": null, "snapshot": {}}),
        ] {
            assert_eq!(
                required_role_for_control_request(kind, Some(&params)),
                AccessRole::Viewer,
                "kind={kind}, params={params}"
            );
        }
    }
}

#[test]
fn symbol_import_apply_is_always_engineer_because_it_writes() {
    for params in [
        None,
        Some(json!({})),
        Some(json!({"snapshot": {"symbols": []}})),
        Some(json!({"target": {"host": "plc"}})),
    ] {
        assert_eq!(
            required_role_for_control_request("ads.import_symbols.apply", params.as_ref()),
            AccessRole::Engineer,
            "params={params:?}"
        );
    }
}

#[test]
fn every_security_or_exposure_config_key_requires_admin() {
    let admin_keys = [
        "control.auth_token",
        "control.debug_enabled",
        "control.mode",
        "mesh.auth_token",
        "mesh.plugin_versions",
        "mesh.role",
        "mesh.zenohd_version",
        "runtime_cloud.links.transports",
        "runtime_cloud.profile",
        "runtime_cloud.wan.allow_write",
        "sockets.connect",
        "sockets.listen",
        "web.auth",
    ];
    for key in admin_keys {
        let mut object = serde_json::Map::new();
        object.insert(key.to_string(), json!("candidate"));
        let params = serde_json::Value::Object(object);
        assert_eq!(
            required_role_for_control_request("config.set", Some(&params)),
            AccessRole::Admin,
            "key={key}"
        );
    }
    let mixed = json!({
        "log.level": "debug",
        "control.mode": "debug"
    });
    assert_eq!(
        required_role_for_control_request("config.set", Some(&mixed)),
        AccessRole::Admin
    );
}

#[test]
fn ordinary_and_malformed_config_sets_require_at_least_engineer() {
    for params in [
        None,
        Some(json!(null)),
        Some(json!("not-an-object")),
        Some(json!({})),
        Some(json!({"log.level": "debug"})),
        Some(json!({"watchdog.enabled": false})),
    ] {
        assert_eq!(
            required_role_for_control_request("config.set", params.as_ref()),
            AccessRole::Engineer,
            "params={params:?}"
        );
    }
}
