//! ADS client subsystem owned by the runtime scan cycle.

use smol_str::SmolStr;
use trust_ads_core::{AdsRoute, QualityState};

use crate::ads::diagnostics::{
    AdsConnectionStatus, AdsConnectionStatusState, AdsStatusOverall, AdsStatusReport,
    ADS_DIAGNOSTICS_SCHEMA_VERSION,
};
use crate::ads::onboarding::ActiveAdsDeviceSnapshot;
use crate::ads::{
    AdsBinding, AdsBridgeError, AdsConnectionBridge, AdsConnectionState, AdsWorkerThread,
};
use crate::error::RuntimeError;

use super::bound_global::NotingPort;
use super::socket_subsystem::Written;
use super::{ProgramNames, UnfitVariable};

pub(super) struct AdsSubsystem {
    connections: Vec<AdsRuntimeConnection>,
    deployed_ads_config_hash: Option<String>,
}

struct AdsRuntimeConnection {
    name: SmolStr,
    route: AdsRoute,
    bridge: AdsConnectionBridge,
    worker: Option<AdsWorkerThread>,
}

impl AdsSubsystem {
    pub(super) fn new() -> Self {
        Self {
            connections: Vec::new(),
            deployed_ads_config_hash: None,
        }
    }

    /// The configured client connections, each a link to a device that is not simulated
    /// (specification 35 A2.4).
    pub(super) fn connection_count(&self) -> usize {
        self.connections.len()
    }

    pub(super) fn set_deployed_ads_config_hash(&mut self, hash: Option<String>) {
        self.deployed_ads_config_hash = hash;
    }

    pub(super) fn add_connection(
        &mut self,
        route: AdsRoute,
        bridge: AdsConnectionBridge,
        worker: AdsWorkerThread,
        port: &mut (impl super::GlobalPort + ?Sized),
    ) {
        let name = route.name.clone();
        self.connections.push(AdsRuntimeConnection {
            name: name.into(),
            route,
            bridge,
            worker: Some(worker),
        });
        self.note_starting_values(port);
    }

    pub(super) fn status_report(&self) -> AdsStatusReport {
        let connections: Vec<AdsConnectionStatus> =
            self.connections.iter().map(connection_status).collect();
        let overall = ads_status_overall(&connections);
        AdsStatusReport {
            schema_version: ADS_DIAGNOSTICS_SCHEMA_VERSION,
            role: crate::ads::diagnostics::DoctorRole::Client,
            overall,
            runtime_identity_hash: None,
            deployed_ads_config_hash: self.deployed_ads_config_hash.clone(),
            connections,
            summary: ads_status_summary(overall),
        }
    }

    pub(super) fn active_device_snapshot(
        &self,
        target: &crate::ads::diagnostics::TargetIdentity,
        local: Option<&crate::ads::diagnostics::LocalIdentity>,
    ) -> Option<ActiveAdsDeviceSnapshot> {
        self.connections
            .iter()
            .find(|connection| route_matches_target(&connection.route, target, local))
            .map(|connection| ActiveAdsDeviceSnapshot {
                connection_name: connection.name.to_string(),
                target: target_identity_from_route(&connection.route),
                local: local.cloned(),
                state: connection_state(connection.bridge.state()),
                point_statuses: connection.bridge.statuses(),
                symbol_version: None,
            })
    }

    /// Gives the program each point's quality and the values of the points that it reads, after its
    /// drivers read the inputs (specification 44 §13.3). With `record`, the globals whose value it
    /// changed, for a cycle trace (specification 48 RU-59).
    pub(super) fn apply_inputs_compiled(
        &mut self,
        variables: &mut dyn trust_runtime_core::native::variables::CompiledVariables,
        now_ms: u64,
        record: bool,
    ) -> Result<Vec<Written>, RuntimeError> {
        let mut changed = Vec::new();
        let mut port = NotingPort {
            variables,
            changed: record.then_some(&mut changed),
        };
        for connection in &mut self.connections {
            connection
                .bridge
                .apply_inputs_compiled(&mut port, now_ms)
                .map_err(|err| ads_runtime_error(&connection.name, err))?;
        }
        Ok(changed.into_iter().map(Written::Output).collect())
    }

    /// Each connection's bindings to `changed`, the program of an online change (specification 11
    /// §6.7.1).
    ///
    /// # Errors
    ///
    /// The refusal of the first connection whose points do not fit, as the start words it.
    pub(super) fn bindings_in(
        &self,
        changed: &ProgramNames<'_>,
    ) -> Result<Vec<Vec<AdsBinding>>, String> {
        self.connections
            .iter()
            .map(|connection| {
                connection
                    .bridge
                    .bindings_in(changed)
                    .map_err(|err| format!("ADS connection '{}': {err}", connection.name))
            })
            .collect()
    }

    /// The points that [`Self::bindings_in`] refuses, each bound alone.
    pub(super) fn unfit_in(&self, changed: &ProgramNames<'_>) -> Vec<UnfitVariable> {
        self.connections
            .iter()
            .flat_map(|connection| {
                let unfit = connection.bridge.unfit_in(changed);
                unfit.into_iter().map(|variable| UnfitVariable {
                    connection: connection.name.clone(),
                    variable,
                })
            })
            .collect()
    }

    /// Goes on with `bindings`, each connection's to the changed program.
    pub(super) fn rebind(&mut self, bindings: Vec<Vec<AdsBinding>>) {
        for (connection, bindings) in self.connections.iter_mut().zip(bindings) {
            connection.bridge.rebind(bindings);
        }
    }

    /// The program has started, including any restore of retained values.
    pub(super) fn program_started(&mut self, port: &mut (impl super::GlobalPort + ?Sized)) {
        for connection in &mut self.connections {
            connection.bridge.program_started(port);
        }
    }

    /// The program stopped or faulted.
    pub(super) fn program_stopped(&self) {
        for connection in &self.connections {
            connection.bridge.program_stopped();
        }
    }

    /// Only newly bound globals start here. Other points keep their commands.
    pub(super) fn note_starting_values(&mut self, port: &mut (impl super::GlobalPort + ?Sized)) {
        for connection in &mut self.connections {
            connection.bridge.note_starting_values(port);
        }
    }

    /// Takes what the program wrote into the globals of the writing points, after its scan.
    pub(super) fn capture_outputs_compiled(
        &mut self,
        variables: &mut dyn trust_runtime_core::native::variables::CompiledVariables,
        now_ms: u64,
    ) -> Result<(), RuntimeError> {
        for connection in &mut self.connections {
            connection
                .bridge
                .capture_outputs_compiled(variables, now_ms)
                .map_err(|err| ads_runtime_error(&connection.name, err))?;
        }
        Ok(())
    }

    pub(super) fn shutdown(&mut self) -> Result<(), RuntimeError> {
        let mut first_error = None;
        for connection in &mut self.connections {
            if let Some(worker) = connection.worker.take()
                && let Err(err) = worker.shutdown()
            {
                first_error.get_or_insert_with(|| ads_runtime_error(&connection.name, err));
            }
        }
        if let Some(error) = first_error {
            return Err(error);
        }
        Ok(())
    }
}

impl Drop for AdsSubsystem {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

fn ads_runtime_error(connection: &SmolStr, err: AdsBridgeError) -> RuntimeError {
    if let Some(error) = err.execution_cause() {
        return error.clone();
    }
    RuntimeError::IoTransport(format!("ADS connection '{connection}': {err}").into())
}

fn connection_status(connection: &AdsRuntimeConnection) -> AdsConnectionStatus {
    let point_statuses = connection.bridge.statuses();
    let point_count = point_statuses.len();
    let degraded_points = point_statuses
        .iter()
        .filter(|status| status.quality.state != QualityState::Good)
        .count();
    let last_good_value_ms = point_statuses
        .iter()
        .filter(|status| status.quality.state == QualityState::Good)
        .filter_map(|status| status.quality.last_update_ms)
        .max();
    let state = connection_state(connection.bridge.state());
    let points = connection.bridge.reports();
    // Why a point has no good value says more than how many have none.
    let summary = points
        .iter()
        .find_map(|point| point.problem.clone())
        .unwrap_or_else(|| format!("{point_count} point(s), {degraded_points} degraded"));

    AdsConnectionStatus {
        name: connection.name.to_string(),
        target: Some(target_identity_from_route(&connection.route)),
        state,
        point_count,
        degraded_points,
        last_good_value_ms,
        symbol_version: None,
        points,
        summary,
    }
}

fn connection_state(state: AdsConnectionState) -> AdsConnectionStatusState {
    match state {
        AdsConnectionState::Connected => AdsConnectionStatusState::Connected,
        AdsConnectionState::Connecting | AdsConnectionState::Reconnecting => {
            AdsConnectionStatusState::Reconnecting
        }
        AdsConnectionState::Faulted => AdsConnectionStatusState::Faulted,
        AdsConnectionState::Disconnected => AdsConnectionStatusState::Stale,
    }
}

fn ads_status_overall(connections: &[AdsConnectionStatus]) -> AdsStatusOverall {
    if connections.is_empty() {
        return AdsStatusOverall::Disabled;
    }
    if connections
        .iter()
        .any(|connection| connection.state == AdsConnectionStatusState::Faulted)
    {
        return AdsStatusOverall::Faulted;
    }
    if connections.iter().any(|connection| {
        connection.state != AdsConnectionStatusState::Connected || connection.degraded_points > 0
    }) {
        return AdsStatusOverall::Degraded;
    }
    AdsStatusOverall::Healthy
}

fn ads_status_summary(overall: AdsStatusOverall) -> String {
    match overall {
        AdsStatusOverall::Healthy => "ADS connections healthy.".to_string(),
        AdsStatusOverall::Degraded => "One or more ADS connections are degraded.".to_string(),
        AdsStatusOverall::NotReady => "ADS is not ready.".to_string(),
        AdsStatusOverall::Faulted => "One or more ADS connections are faulted.".to_string(),
        AdsStatusOverall::Disabled => "ADS is not configured.".to_string(),
        AdsStatusOverall::Unknown => "ADS status is unknown.".to_string(),
    }
}

fn target_identity_from_route(route: &AdsRoute) -> crate::ads::diagnostics::TargetIdentity {
    crate::ads::diagnostics::TargetIdentity {
        os_version: None,
        fingerprint: None,
        name: Some(route.name.clone()),
        ip: route.host.clone(),
        ams_net_id: route.target_net_id.0.clone(),
        ams_port: route.ams_port,
        tc_version: None,
    }
}

fn route_matches_target(
    route: &AdsRoute,
    target: &crate::ads::diagnostics::TargetIdentity,
    local: Option<&crate::ads::diagnostics::LocalIdentity>,
) -> bool {
    let target_matches = match route.host.parse::<std::net::IpAddr>() {
        Ok(route_host) => {
            target
                .ip
                .parse::<std::net::IpAddr>()
                .is_ok_and(|target_host| route_host == target_host)
                && route.ams_port == target.ams_port
                && (target.ams_net_id.is_empty() || route.target_net_id.0 == target.ams_net_id)
        }
        Err(_) => {
            route.host == target.ip
                || route.host == target.name.as_deref().unwrap_or_default()
                || route.target_net_id.0 == target.ams_net_id
        }
    };
    let local_matches = match (route.local_net_id.as_ref(), local) {
        (Some(route_local), Some(local)) => route_local.0 == local.ams_net_id,
        (Some(_), None) => true,
        (None, _) => true,
    };
    target_matches && local_matches
}

#[cfg(test)]
mod tests {
    use trust_ads_core::{AdsRoute, AdsSecurityPolicy, AmsNetId, TransportSecurity};

    use super::*;

    #[test]
    fn empty_ads_subsystem_reports_disabled_status() {
        let subsystem = AdsSubsystem::new();

        let report = subsystem.status_report();

        assert_eq!(report.overall, AdsStatusOverall::Disabled);
        assert!(report.connections.is_empty());
    }

    #[test]
    fn status_report_includes_deployed_ads_config_hash() {
        let mut subsystem = AdsSubsystem::new();
        subsystem.set_deployed_ads_config_hash(Some("sha256:ads-config".to_string()));

        let report = subsystem.status_report();

        assert_eq!(
            report.deployed_ads_config_hash.as_deref(),
            Some("sha256:ads-config")
        );
    }

    #[test]
    fn status_overall_reports_fault_before_degraded_or_healthy() {
        let status = AdsConnectionStatus {
            name: "line1".to_string(),
            target: None,
            state: AdsConnectionStatusState::Faulted,
            point_count: 1,
            degraded_points: 0,
            last_good_value_ms: None,
            symbol_version: None,
            points: Vec::new(),
            summary: "Faulted.".to_string(),
        };

        assert_eq!(ads_status_overall(&[status]), AdsStatusOverall::Faulted);
    }

    #[test]
    fn status_overall_reports_degraded_for_stale_or_degraded_points() {
        let stale = AdsConnectionStatus {
            name: "line1".to_string(),
            target: None,
            state: AdsConnectionStatusState::Stale,
            point_count: 1,
            degraded_points: 0,
            last_good_value_ms: None,
            symbol_version: None,
            points: Vec::new(),
            summary: "Stale.".to_string(),
        };
        let degraded = AdsConnectionStatus {
            state: AdsConnectionStatusState::Connected,
            degraded_points: 1,
            summary: "Degraded.".to_string(),
            ..stale.clone()
        };

        assert_eq!(ads_status_overall(&[stale]), AdsStatusOverall::Degraded);
        assert_eq!(ads_status_overall(&[degraded]), AdsStatusOverall::Degraded);
    }

    #[test]
    fn active_device_snapshot_matches_configured_route_without_socket_io() {
        let mut subsystem = AdsSubsystem::new();
        let bridge = AdsConnectionBridge::new(Vec::new()).expect("empty bridge");
        subsystem.add_connection_for_test(route(), bridge);
        let target = target();
        let local = local_identity();

        let snapshot = subsystem
            .active_device_snapshot(&target, Some(&local))
            .expect("active device");

        assert_eq!(snapshot.connection_name, "line1");
        assert_eq!(snapshot.target.ams_net_id, "5.23.91.12.1.1");
        assert_eq!(
            snapshot
                .local
                .as_ref()
                .map(|local| local.ams_net_id.as_str()),
            Some("192.168.10.20.1.1")
        );
    }

    #[test]
    fn active_device_snapshot_rejects_partial_target_matches() {
        let cases = [
            (
                "wrong host",
                AdsRoute {
                    host: "192.168.10.99".to_string(),
                    ..route()
                },
            ),
            (
                "wrong target AMS Net ID",
                AdsRoute {
                    target_net_id: AmsNetId::new("5.23.91.12.9.9"),
                    ..route()
                },
            ),
            (
                "wrong AMS port",
                AdsRoute {
                    ams_port: 852,
                    ..route()
                },
            ),
        ];
        let target = target();
        let local = local_identity();

        for (case, route) in cases {
            let mut subsystem = AdsSubsystem::new();
            let bridge = AdsConnectionBridge::new(Vec::new()).expect("empty bridge");
            subsystem.add_connection_for_test(route, bridge);

            assert!(
                subsystem
                    .active_device_snapshot(&target, Some(&local))
                    .is_none(),
                "{case} must not identify the requested active ADS device"
            );
        }

        let mut subsystem = AdsSubsystem::new();
        let bridge = AdsConnectionBridge::new(Vec::new()).expect("empty bridge");
        subsystem.add_connection_for_test(route(), bridge);
        let mismatched_local = crate::ads::diagnostics::LocalIdentity {
            ams_net_id: "192.168.10.20.9.9".to_string(),
            ..local_identity()
        };
        assert!(
            subsystem
                .active_device_snapshot(&target, Some(&mismatched_local))
                .is_none(),
            "wrong both-present local AMS identity must reject active ADS device reuse"
        );
    }

    #[test]
    fn active_device_snapshot_skips_partial_match_and_selects_later_exact_route() {
        let mut subsystem = AdsSubsystem::new();
        let partial_route = AdsRoute {
            name: "partial".to_string(),
            host: "192.168.10.99".to_string(),
            ..route()
        };
        let exact_route = AdsRoute {
            name: "exact".to_string(),
            ..route()
        };
        subsystem.add_connection_for_test(
            partial_route,
            AdsConnectionBridge::new(Vec::new()).expect("partial bridge"),
        );
        subsystem.add_connection_for_test(
            exact_route,
            AdsConnectionBridge::new(Vec::new()).expect("exact bridge"),
        );
        let target = target();
        let local = local_identity();

        let snapshot = subsystem
            .active_device_snapshot(&target, Some(&local))
            .expect("exact active device");

        assert_eq!(snapshot.connection_name, "exact");
    }

    impl AdsSubsystem {
        fn add_connection_for_test(&mut self, route: AdsRoute, bridge: AdsConnectionBridge) {
            let name = route.name.clone();
            self.connections.push(AdsRuntimeConnection {
                name: name.into(),
                route,
                bridge,
                worker: None,
            });
        }
    }

    fn route() -> AdsRoute {
        AdsRoute {
            name: "line1".to_string(),
            target_net_id: AmsNetId::new("5.23.91.12.1.1"),
            host: "192.168.10.5".to_string(),
            ams_port: 851,
            local_net_id: Some(AmsNetId::new("192.168.10.20.1.1")),
            security: AdsSecurityPolicy {
                transport: TransportSecurity::Plain,
                auto_add_route: false,
            },
        }
    }

    fn target() -> crate::ads::diagnostics::TargetIdentity {
        crate::ads::diagnostics::TargetIdentity {
            os_version: None,
            fingerprint: None,
            name: None,
            ip: "192.168.10.5".to_string(),
            ams_net_id: "5.23.91.12.1.1".to_string(),
            ams_port: 851,
            tc_version: None,
        }
    }

    fn local_identity() -> crate::ads::diagnostics::LocalIdentity {
        crate::ads::diagnostics::LocalIdentity {
            host_name: Some("line-controller-1".to_string()),
            chosen_ip: "192.168.10.20".to_string(),
            ams_net_id: "192.168.10.20.1.1".to_string(),
            nic: Some("eth0".to_string()),
            candidates: Vec::new(),
            classification: crate::ads::diagnostics::LocalNetworkClassification::Lan,
        }
    }
}
