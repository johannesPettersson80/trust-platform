//! Asking one target: the `status` probe, or a managed runtime's status from its
//! fleet root, and then the requests that a reachable runtime answers on one connection, each
//! with its own wait.

use std::io::ErrorKind;

use serde_json::Value;
use trust_runtime::config::fleet_manifest::{
    managed_status, port_clash, read_control_auth_token, runtime_project_path, AnotherProgram,
};
use trust_runtime::config::RuntimeConfig;
use trust_runtime::watchdog::RetainMode;
use trust_runtime_client::{
    probe, ControlClient, ControlEndpoint, ControlError, TargetProbe, RESPONSE_LINE_LIMIT,
};

use super::{Budget, LiveData, ManagedState, ManagedStatus, Reach, Reply};
use crate::plants;
use crate::request::Token;
use crate::targets::{ManagedTarget, Target, TargetOrigin};
use crate::view::status::RuntimeStatus;

/// Asks `target` for its status and, when its runtime answers, for its topology, its
/// connectors and its capabilities. The runtime of the project's endpoint and the simulator are
/// also asked for their catalog, and the selected runtime for its recent events.
pub(super) fn ask_target(target: &Target, budget: &Budget) -> (Reach, LiveData) {
    if let Some(managed) = &target.managed {
        return ask_managed(target, managed, budget);
    }
    let token = target.token.as_ref().map(Token::secret);
    let found = probe(&target.endpoint, target.enabled, token, budget.probe);
    let live = if let TargetProbe::Reachable(status) = &found {
        let program =
            target.origin != TargetOrigin::Simulator && RuntimeStatus::read(status).needs_program();
        read_live(target, token, budget, program)
    } else {
        LiveData::default()
    };
    (Reach::Probe(found), live)
}

/// A managed runtime answers through its fleet root, as `trust-runtime fleet runtime status`
/// reads it. A status that cannot be read is `Unavailable`, never `Stopped` (specification 25
/// §5.10).
fn ask_managed(target: &Target, managed: &ManagedTarget, budget: &Budget) -> (Reach, LiveData) {
    let project = runtime_project_path(&managed.fleet_root, &managed.runtime.path);
    let mut status = match managed_status(&managed.fleet_root, &managed.runtime) {
        Ok(report) => ManagedStatus {
            state: ManagedState::from_status(Some(report.status.as_str())),
            report: Some(report),
            error: None,
            ports: None,
            retains: false,
        },
        Err(error) => ManagedStatus {
            state: ManagedState::Unavailable,
            report: None,
            error: Some(format!("{error:#}")),
            ports: error
                .is::<AnotherProgram>()
                .then(|| {
                    port_clash(&managed.fleet_root, &managed.runtime)
                        .ok()
                        .flatten()
                })
                .flatten(),
            retains: false,
        },
    };
    let live = if status.state == ManagedState::Running {
        status.retains = RuntimeConfig::load(project.join("runtime.toml"))
            .is_ok_and(|config| config.retain_mode == RetainMode::File);
        let program = status
            .report
            .as_ref()
            .and_then(|report| report.control_status.as_ref())
            .is_some_and(|status| RuntimeStatus::read(status).needs_program());
        read_control_auth_token(&project).map_or_else(
            |_| LiveData::default(),
            |token| LiveData {
                token: token.as_deref().map(Token::new),
                ..read_live(target, token.as_deref(), budget, program)
            },
        )
    } else {
        LiveData::default()
    };
    (Reach::Managed(Box::new(status)), live)
}

fn read_live(target: &Target, token: Option<&str>, budget: &Budget, program: bool) -> LiveData {
    let primary = matches!(
        target.origin,
        TargetOrigin::Project | TargetOrigin::Simulator
    );
    let mut connection = Connection {
        endpoint: &target.endpoint,
        token,
        budget,
        client: None,
    };
    let program = program.then(|| connection.request("program.active"));
    let topology = connection.request("fleet.topology");
    let connectors = connection.request("connectors.status");
    let capabilities = connection.request("comm.capabilities");
    let schema = primary.then(|| connection.request("comm.schema"));
    let events = target.events.then(|| connection.request("events.tail"));
    let plants = target.plants.as_deref().and_then(|project| {
        connection
            .ask("plant.status", Some(plants::status_params(project)))
            .ok()
    });
    LiveData {
        program,
        topology: Some(topology),
        connectors: Some(connectors),
        capabilities: Some(capabilities),
        schema,
        events,
        plants,
        token: None,
        silent_for: None,
        platform: None,
    }
}

/// One connection for the requests after the status. After a request whose connection broke or
/// whose answer did not fit, the next request opens a new connection, because the old one may
/// still deliver the late answer.
struct Connection<'a> {
    endpoint: &'a str,
    token: Option<&'a str>,
    budget: &'a Budget,
    client: Option<ControlClient>,
}

impl Connection<'_> {
    fn request(&mut self, kind: &str) -> Reply {
        self.ask(kind, None)
    }

    fn ask(&mut self, kind: &str, params: Option<Value>) -> Reply {
        let mut client = if let Some(client) = self.client.take() {
            client
        } else {
            self.connect()?
        };
        let reply = client.request(kind, params);
        if !matches!(
            reply,
            Err(ControlError::Transport { .. } | ControlError::Malformed(_))
        ) {
            self.client = Some(client);
        }
        reply
    }

    fn connect(&self) -> Result<ControlClient, ControlError> {
        let endpoint = ControlEndpoint::parse(self.endpoint).ok_or_else(|| {
            ControlError::transport(format!("{} is not a control endpoint", self.endpoint))
        })?;
        let client = ControlClient::connect(&endpoint, self.token, self.budget.probe.connect)
            .map_err(gone)?
            .with_response_limit(RESPONSE_LINE_LIMIT);
        client.set_timeout(self.budget.request)?;
        Ok(client)
    }
}

/// Why a runtime that said its status a moment ago takes no connection any more: it went away. Windows
/// tries a refused connection again, so that the wait for it runs out there.
fn gone(error: ControlError) -> ControlError {
    match error {
        ControlError::Transport {
            message,
            kind: Some(ErrorKind::TimedOut | ErrorKind::WouldBlock),
        } => ControlError::Transport {
            message,
            kind: Some(ErrorKind::NotConnected),
        },
        error => error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Specification 25 §5.6. Catches a red bar at every restart on Windows, where a port that nobody listens on
    /// any more is a wait that ran out, and a certificate of another runtime that nobody is told about.
    #[test]
    fn a_runtime_that_takes_no_connection_after_its_status_has_gone() {
        let failed = |kind| {
            gone(ControlError::Transport {
                message: "connection timed out".to_owned(),
                kind: Some(kind),
            })
        };
        for kind in [ErrorKind::TimedOut, ErrorKind::ConnectionRefused] {
            assert!(failed(kind).broke_off(), "{kind:?}");
        }
        assert!(!failed(ErrorKind::InvalidData).broke_off());
        assert_eq!(
            failed(ErrorKind::TimedOut).to_string(),
            "connection timed out"
        );
    }
}
