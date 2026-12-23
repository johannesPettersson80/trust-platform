//! The runtimes that a gather asks (specification 25 §5.6): the selected one, the Simulator, the
//! managed runtimes, the configured addresses and the open project's own.

use std::path::Path;

use trust_runtime::config::fleet_manifest::FleetManifestRuntime;

use super::{panel_targets, OwnRuntime, TargetOrigin};
use crate::request::{DebugSessionFacts, DebugSessionKind, HostFacts, HostSettings, RunMode};
use crate::request::{SimulatorFacts, Token};

fn host(mode: RunMode, additional: &[&str]) -> HostFacts {
    HostFacts {
        settings: HostSettings {
            mode,
            control_endpoint: " tcp://10.0.0.5:5680 ".to_string(),
            additional_endpoints: additional.iter().copied().map(String::from).collect(),
            ..HostSettings::default()
        },
        tokens: [
            ("tcp://10.0.0.5:5680".to_string(), Token::new("primary")),
            ("tcp://10.0.0.7:5680".to_string(), Token::new("peer")),
        ]
        .into(),
        endpoint_labels: [("tcp://10.0.0.7:5680".to_string(), "Line 2".to_string())].into(),
        debug_session: Some(DebugSessionFacts {
            kind: DebugSessionKind::Launch,
            endpoint: None,
            label: None,
            starting: false,
            failure: None,
        }),
        simulator: Some(SimulatorFacts {
            endpoint: "unix:///tmp/trust-debug-ab12cd34.sock".to_string(),
            token: Some(Token::new("simulator")),
            program: None,
        }),
        ..HostFacts::default()
    }
}

#[test]
fn panel_targets_trims_dedupes_and_drops_the_primary() {
    let additional = [
        " tcp://10.0.0.7:5680 ",
        "tcp://10.0.0.7:5680",
        "",
        "   ",
        "tcp://10.0.0.5:5680",
        "unix:///tmp/trust-debug-ab12cd34.sock",
        "tcp://10.0.0.8:5680",
    ];
    let managed = [FleetManifestRuntime {
        name: "cell".to_string(),
        path: "cell".to_string(),
        control_endpoint: "tcp://127.0.0.1:9910".to_string(),
        web_port: 18_080,
    }];
    let targets = panel_targets(
        &host(RunMode::Online, &additional),
        Some(Path::new("/plant/line1")),
        &managed,
        None,
    );
    let listed = targets
        .iter()
        .map(|target| (target.origin, target.endpoint.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        listed,
        [
            (TargetOrigin::Project, "tcp://10.0.0.5:5680"),
            (
                TargetOrigin::Simulator,
                "unix:///tmp/trust-debug-ab12cd34.sock"
            ),
            (TargetOrigin::Managed, "tcp://127.0.0.1:9910"),
            (TargetOrigin::Configured, "tcp://10.0.0.7:5680"),
            (TargetOrigin::Configured, "tcp://10.0.0.8:5680"),
        ]
    );
    // Each target carries the token and the name stored for its trimmed endpoint.
    let secret = |index: usize| targets[index].token.as_ref().map(Token::secret);
    assert_eq!(secret(0), Some("primary"));
    assert_eq!(secret(1), Some("simulator"));
    assert_eq!(
        secret(2),
        None,
        "a managed token comes from its runtime.toml"
    );
    assert_eq!(secret(3), Some("peer"));
    assert_eq!(secret(4), None);
    assert_eq!(targets[3].label.as_deref(), Some("Line 2"));
    let owner = targets[2].managed.as_ref().expect("the managed runtime");
    assert_eq!(owner.fleet_root, Path::new("/plant/line1"));
    assert_eq!(owner.runtime.name, "cell");
    assert!(targets
        .iter()
        .all(|target| target.enabled && !target.events));

    // In simulate mode the project's endpoint is no target of its own; the user added it, so it stays.
    let simulate = panel_targets(&host(RunMode::Simulate, &additional), None, &managed, None);
    let listed = simulate
        .iter()
        .map(|target| (target.origin, target.endpoint.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        listed,
        [
            (
                TargetOrigin::Simulator,
                "unix:///tmp/trust-debug-ab12cd34.sock"
            ),
            (TargetOrigin::Configured, "tcp://10.0.0.7:5680"),
            (TargetOrigin::Configured, "tcp://10.0.0.5:5680"),
            (TargetOrigin::Configured, "tcp://10.0.0.8:5680"),
        ],
        "without a fleet root nothing is managed"
    );

    // Without a debug session the simulator's endpoint is no target, and it is a peer again.
    let mut idle = host(RunMode::Simulate, &additional);
    idle.debug_session = None;
    let origins = panel_targets(&idle, None, &[], None)
        .iter()
        .map(|target| target.origin)
        .collect::<Vec<_>>();
    assert_eq!(origins, [TargetOrigin::Configured; 4]);
}

/// The project's own runtime is asked where it listens and with the token of the project's files. Catches a login
/// that asks the user for a token which their own project holds, a second question to a runtime that is asked
/// already, and a question to another computer that nobody named.
#[test]
fn the_projects_own_runtime_is_asked_once_with_its_own_token() {
    let own = |endpoint: &str| OwnRuntime {
        endpoint: endpoint.to_owned(),
        token: Some(Token::new("project-files")),
    };
    let asked = |host: &HostFacts, own: &OwnRuntime| {
        panel_targets(host, None, &[], Some(own))
            .iter()
            .map(|target| {
                let token = target.token.as_ref().map(|token| token.secret().to_owned());
                (target.origin, target.endpoint.clone(), token)
            })
            .collect::<Vec<_>>()
    };
    let own_token = Some("project-files".to_owned());
    let mut simulate = host(RunMode::Simulate, &[]);
    simulate.debug_session = None;
    let here = "unix:///plant/line1/control.sock";
    assert_eq!(
        asked(&simulate, &own(here)),
        [(TargetOrigin::Own, here.to_owned(), own_token.clone())]
    );
    assert_eq!(
        asked(&simulate, &own("tcp://192.168.1.20:9901")),
        [],
        "the files of a board's project name an address of the board"
    );

    // Added by the user, it is asked once.
    let loopback = "tcp://127.0.0.1:9901";
    simulate.settings.additional_endpoints = vec![loopback.to_owned()];
    assert_eq!(
        asked(&simulate, &own(loopback)),
        [(
            TargetOrigin::Configured,
            loopback.to_owned(),
            own_token.clone()
        )]
    );

    // Online without an endpoint, the run target follows the project.
    let mut online = host(RunMode::Online, &[]);
    online.debug_session = None;
    online.settings.control_endpoint = String::new();
    assert_eq!(
        asked(&online, &own(here)),
        [(TargetOrigin::Project, here.to_owned(), own_token)]
    );
}

/// Specification 25 §5.6: a runtime that the user put on the canvas stays there whatever runs the program.
/// Catches the run target that left the canvas when the Simulator was chosen.
#[test]
fn an_added_runtime_stays_when_the_simulator_is_chosen() {
    let press = "tcp://192.168.1.20:9901";
    let mut chosen = host(RunMode::Simulate, &[]);
    chosen.debug_session = None;
    chosen.settings.control_endpoint = press.to_owned();
    chosen.settings.additional_endpoints = vec![press.to_owned()];
    let asked = |host: &HostFacts| {
        panel_targets(host, None, &[], None)
            .iter()
            .map(|target| (target.origin, target.endpoint.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        asked(&chosen),
        [(TargetOrigin::Configured, press.to_owned())]
    );
    chosen.settings.mode = RunMode::Online;
    assert_eq!(asked(&chosen), [(TargetOrigin::Project, press.to_owned())]);
}
