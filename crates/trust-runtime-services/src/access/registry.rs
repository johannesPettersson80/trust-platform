//! The operation registry: the single classification of every control operation by its minimum
//! role and by whether it belongs to the debug surface. An operation missing from the registry
//! requires `Admin` (fail-safe).

use super::role::AccessRole;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RolePolicy {
    Fixed(AccessRole),
    AdsDoctor,
    AdsImportSymbols,
    CommBrowseSymbols,
    CommSearchStart,
    ConfigSet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OperationPolicy {
    pub(super) kind: &'static str,
    pub(super) role: RolePolicy,
    pub(super) debug_surface: bool,
}

const fn operation(kind: &'static str, role: RolePolicy, debug_surface: bool) -> OperationPolicy {
    OperationPolicy {
        kind,
        role,
        debug_surface,
    }
}

pub(super) const OPERATION_POLICIES: &[OperationPolicy] = &[
    operation("status", RolePolicy::Fixed(AccessRole::Viewer), false),
    operation("capabilities", RolePolicy::Fixed(AccessRole::Viewer), false),
    operation("health", RolePolicy::Fixed(AccessRole::Viewer), false),
    operation("tasks.stats", RolePolicy::Fixed(AccessRole::Viewer), false),
    operation("events.tail", RolePolicy::Fixed(AccessRole::Viewer), false),
    operation("events", RolePolicy::Fixed(AccessRole::Viewer), false),
    operation("faults", RolePolicy::Fixed(AccessRole::Viewer), false),
    operation("config.get", RolePolicy::Fixed(AccessRole::Viewer), false),
    operation(
        "connectors.status",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation("ads.discover", RolePolicy::Fixed(AccessRole::Viewer), false),
    operation("ads.identity", RolePolicy::Fixed(AccessRole::Viewer), false),
    operation(
        "ads.doctor.status",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "ads.route_plan",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation("ads.status", RolePolicy::Fixed(AccessRole::Viewer), false),
    operation(
        "ads.server.status",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "ads.server.symbols",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "ads.server.doctor.status",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "ads.server.route_plan",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "comm.capabilities",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation("comm.schema", RolePolicy::Fixed(AccessRole::Viewer), false),
    operation(
        "comm.discover",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "comm.search.status",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "comm.search.cancel",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation("comm.compare", RolePolicy::Fixed(AccessRole::Viewer), false),
    operation(
        "fleet.topology",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation("io.list", RolePolicy::Fixed(AccessRole::Viewer), false),
    operation(
        "control.simulation.run.status",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "control.signals.inspect",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "control.search.status",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "control.parameters.status",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "control.transfer.status",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation("io.read", RolePolicy::Fixed(AccessRole::Viewer), false),
    operation(
        "variables.read",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "service.heartbeat",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "variables.write",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation("hmi.read", RolePolicy::Fixed(AccessRole::Viewer), false),
    operation(
        "program.active",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "program.sources",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "control.recording.start",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "control.recording.stop",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "control.recording.release",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "control.recording.status",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "control.experiment.status",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "control.pid.status",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation("plant.read", RolePolicy::Fixed(AccessRole::Viewer), false),
    operation(
        "plant.capabilities",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation("plant.status", RolePolicy::Fixed(AccessRole::Viewer), false),
    operation(
        "plant.topology",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "plant.signals",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "plant.trace.read",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "plant.trace.clear",
        RolePolicy::Fixed(AccessRole::Operator),
        false,
    ),
    operation(
        "plant.validate",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation("plant.edit", RolePolicy::Fixed(AccessRole::Engineer), false),
    operation("plant.save", RolePolicy::Fixed(AccessRole::Engineer), false),
    operation(
        "plant.remove",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "historian.query",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation(
        "historian.alerts",
        RolePolicy::Fixed(AccessRole::Viewer),
        false,
    ),
    operation("debug.state", RolePolicy::Fixed(AccessRole::Viewer), true),
    operation("debug.stops", RolePolicy::Fixed(AccessRole::Viewer), true),
    operation("debug.stack", RolePolicy::Fixed(AccessRole::Viewer), true),
    operation("debug.scopes", RolePolicy::Fixed(AccessRole::Viewer), true),
    operation(
        "debug.variables",
        RolePolicy::Fixed(AccessRole::Viewer),
        true,
    ),
    operation(
        "debug.breakpoint_locations",
        RolePolicy::Fixed(AccessRole::Viewer),
        true,
    ),
    operation(
        "breakpoints.list",
        RolePolicy::Fixed(AccessRole::Viewer),
        true,
    ),
    operation("var.forced", RolePolicy::Fixed(AccessRole::Viewer), true),
    operation("pause", RolePolicy::Fixed(AccessRole::Operator), true),
    operation("resume", RolePolicy::Fixed(AccessRole::Operator), true),
    operation("restart", RolePolicy::Fixed(AccessRole::Operator), false),
    operation("identify", RolePolicy::Fixed(AccessRole::Operator), false),
    operation("pair.claim", RolePolicy::Fixed(AccessRole::Operator), false),
    operation("step_in", RolePolicy::Fixed(AccessRole::Engineer), true),
    operation("step_over", RolePolicy::Fixed(AccessRole::Engineer), true),
    operation("step_out", RolePolicy::Fixed(AccessRole::Engineer), true),
    operation(
        "breakpoints.set",
        RolePolicy::Fixed(AccessRole::Engineer),
        true,
    ),
    operation(
        "breakpoints.clear",
        RolePolicy::Fixed(AccessRole::Engineer),
        true,
    ),
    operation(
        "breakpoints.clear_all",
        RolePolicy::Fixed(AccessRole::Engineer),
        true,
    ),
    operation(
        "breakpoints.clear_id",
        RolePolicy::Fixed(AccessRole::Engineer),
        true,
    ),
    operation("eval", RolePolicy::Fixed(AccessRole::Engineer), true),
    operation("set", RolePolicy::Fixed(AccessRole::Engineer), true),
    operation("debug.set", RolePolicy::Fixed(AccessRole::Engineer), true),
    operation("cycle.step", RolePolicy::Fixed(AccessRole::Engineer), true),
    operation(
        "simulator.advance",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "simulator.replay",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "method.call",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "trace.record",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation("trace.read", RolePolicy::Fixed(AccessRole::Engineer), false),
    operation("trace.stop", RolePolicy::Fixed(AccessRole::Engineer), false),
    operation("var.force", RolePolicy::Fixed(AccessRole::Engineer), true),
    operation("var.unforce", RolePolicy::Fixed(AccessRole::Engineer), true),
    operation("io.write", RolePolicy::Fixed(AccessRole::Engineer), false),
    operation("clock.set", RolePolicy::Fixed(AccessRole::Engineer), false),
    operation(
        "control.experiment.start",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "control.experiment.abort",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "control.experiment.finish",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "control.pid.apply",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "control.pid.rollback",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "control.simulation.run.start",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "control.simulation.run.cancel",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "control.search.start",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "control.search.cancel",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "control.parameters.apply",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "control.transfer.apply",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "control.transfer.cancel",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "control.parameters.rollback",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "control.parameters.cancel",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation("io.force", RolePolicy::Fixed(AccessRole::Engineer), false),
    operation("io.unforce", RolePolicy::Fixed(AccessRole::Engineer), false),
    operation(
        "debug.evaluate",
        RolePolicy::Fixed(AccessRole::Engineer),
        true,
    ),
    operation("comm.apply", RolePolicy::Fixed(AccessRole::Engineer), false),
    operation("comm.test", RolePolicy::Fixed(AccessRole::Engineer), false),
    operation(
        "comm.traffic",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "comm.diagnose",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "ads.server.doctor",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation(
        "ads.server.doctor.start",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation("shutdown", RolePolicy::Fixed(AccessRole::Admin), false),
    operation(
        "deployment.hold",
        RolePolicy::Fixed(AccessRole::Admin),
        false,
    ),
    operation(
        "deployment.release",
        RolePolicy::Fixed(AccessRole::Admin),
        false,
    ),
    operation(
        "bytecode.reload",
        RolePolicy::Fixed(AccessRole::Admin),
        false,
    ),
    operation(
        "program.install",
        RolePolicy::Fixed(AccessRole::Admin),
        false,
    ),
    operation(
        "firmware.install",
        RolePolicy::Fixed(AccessRole::Admin),
        false,
    ),
    operation("device.get", RolePolicy::Fixed(AccessRole::Engineer), false),
    operation("device.set", RolePolicy::Fixed(AccessRole::Admin), false),
    operation("device.reset", RolePolicy::Fixed(AccessRole::Admin), false),
    operation(
        "transfer.begin",
        RolePolicy::Fixed(AccessRole::Admin),
        false,
    ),
    operation("transfer.part", RolePolicy::Fixed(AccessRole::Admin), false),
    operation(
        "transfer.status",
        RolePolicy::Fixed(AccessRole::Admin),
        false,
    ),
    operation("transfer.get", RolePolicy::Fixed(AccessRole::Admin), false),
    operation(
        "transfer.abort",
        RolePolicy::Fixed(AccessRole::Admin),
        false,
    ),
    operation("ads.route_add", RolePolicy::Fixed(AccessRole::Admin), false),
    operation(
        "ads.route_remove",
        RolePolicy::Fixed(AccessRole::Admin),
        false,
    ),
    operation("pair.start", RolePolicy::Fixed(AccessRole::Admin), false),
    operation("pair.list", RolePolicy::Fixed(AccessRole::Admin), false),
    operation("pair.revoke", RolePolicy::Fixed(AccessRole::Admin), false),
    operation("pair.service", RolePolicy::Fixed(AccessRole::Admin), false),
    operation("ads.doctor", RolePolicy::AdsDoctor, false),
    operation("ads.doctor.start", RolePolicy::AdsDoctor, false),
    operation("ads.import_symbols", RolePolicy::AdsImportSymbols, false),
    operation(
        "ads.import_symbols.apply",
        RolePolicy::AdsImportSymbols,
        false,
    ),
    operation(
        "ads.import_symbols.remove",
        RolePolicy::Fixed(AccessRole::Engineer),
        false,
    ),
    operation("comm.browse_symbols", RolePolicy::CommBrowseSymbols, false),
    operation("comm.search.start", RolePolicy::CommSearchStart, false),
    operation("config.set", RolePolicy::ConfigSet, false),
];

pub(super) fn operation_policy(kind: &str) -> Option<OperationPolicy> {
    OPERATION_POLICIES
        .iter()
        .copied()
        .find(|policy| policy.kind == kind)
}

#[cfg(test)]
mod contract_tests;

#[cfg(test)]
mod tests {
    use alloc::collections::BTreeSet;

    use super::*;

    #[test]
    fn reviewed_operation_registry_has_unique_names_and_default_deny_boundary() {
        let names = OPERATION_POLICIES
            .iter()
            .map(|policy| policy.kind)
            .collect::<BTreeSet<_>>();
        assert_eq!(names.len(), OPERATION_POLICIES.len());
        assert!(operation_policy("status").is_some());
        assert!(operation_policy("future.unclassified.operation").is_none());
    }

    #[test]
    fn debug_surface_classification_is_owned_by_the_operation_registry() {
        assert!(operation_policy("pause").is_some_and(|policy| policy.debug_surface));
        assert!(operation_policy("debug.evaluate").is_some_and(|policy| policy.debug_surface));
        assert!(!operation_policy("io.force").is_some_and(|policy| policy.debug_surface));
    }
}
