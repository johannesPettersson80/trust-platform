//! How a start ended stays with its runtime until the next start (specification 25 §5.1).

use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use trust_runtime::config::fleet_manifest::FleetStartFailure;

use super::DevicesEngine;
use crate::request::{
    DebugSessionFacts, DebugSessionKind, GatherMode, HostFacts, SimulatorFacts, ViewOptions,
    ViewRequest,
};
use crate::test_project::{runtime_toml, TempFolder};

/// The word on the card of the Simulator, once the panel has read the project.
fn word(engine: &DevicesEngine, project: &Path, host: &HostFacts, seq: &mut u64) -> String {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        *seq += 1;
        let reply = engine.view(ViewRequest {
            session: "starts".to_owned(),
            seq: *seq,
            gather: GatherMode::Auto,
            project: Some(project.to_path_buf()),
            workspace_folders: vec![project.to_path_buf()],
            view: ViewOptions::default(),
            host: host.clone(),
        });
        let view = reply.view.expect("a view");
        if view.project.root != project.to_string_lossy() {
            assert!(Instant::now() < until, "the project is shown");
            thread::sleep(Duration::from_millis(5));
            continue;
        }
        let shown = view
            .computers
            .iter()
            .flat_map(|computer| &computer.runtimes)
            .find(|runtime| runtime.name == "Simulator");
        if let Some(simulator) = shown.filter(|_| !engine.gathering("starts")) {
            return simulator.state.word.clone();
        }
        assert!(Instant::now() < until, "the project is read");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Catches a Simulator that says `Did not start` for ever, also after it ran, and the failure of one
/// project on the canvas of another.
#[test]
fn a_failed_start_of_the_simulator_stays_until_it_runs() {
    let project = TempFolder::new("starts");
    let toml = runtime_toml("plant", "unix:///tmp/trust-devices-starts.sock", None);
    project.write("runtime.toml", &toml);
    let other = TempFolder::new("starts-other");
    other.write("runtime.toml", &toml);
    let engine = DevicesEngine::new();
    let idle = HostFacts::default();
    let mut seq = 0;

    let failure = FleetStartFailure::because("undefined identifier 'Cuont'");
    engine.start_ended(&project.path, None, Some(failure));
    assert_eq!(
        word(&engine, &project.path, &idle, &mut seq),
        "Did not start"
    );
    assert_eq!(word(&engine, &other.path, &idle, &mut seq), "Stopped");

    let runs = HostFacts {
        debug_session: Some(DebugSessionFacts {
            kind: DebugSessionKind::Launch,
            endpoint: None,
            label: None,
            starting: false,
            failure: None,
        }),
        simulator: Some(SimulatorFacts {
            endpoint: "unix:///tmp/trust-devices-starts-none.sock".to_owned(),
            token: None,
            program: Some(project.join("src/config.st")),
        }),
        ..HostFacts::default()
    };
    assert_eq!(word(&engine, &project.path, &runs, &mut seq), "Running");
    assert_eq!(word(&engine, &project.path, &idle, &mut seq), "Stopped");
}
