//! The speed row and `controllerSpeed` against a runtime's control endpoint (specification 25
//! §6.1; specification 35, B9.2): the approved bar's `Simulation speed` changes the speed of the
//! runtime that the window connects to, and the Simulator's row shows the project's saved speed.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{json, Value};

use super::super::run_targets::fake_runtime::FakeRuntime;
use super::{answer, connect, speed};
use crate::state::ServerState;

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A project folder in a scratch folder of its own, removed when dropped.
struct Project {
    folder: PathBuf,
}

impl Project {
    fn new() -> Self {
        let folder = trust_test_support::unique_temp_path(&format!(
            "trust-lsp-controller-speed-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&folder).expect("project folder");
        std::fs::write(folder.join("runtime.toml"), "[resource]\nname = \"Cpu\"\n")
            .expect("runtime.toml");
        Self { folder }
    }

    fn saved(&self) -> Option<String> {
        std::fs::read_to_string(self.folder.join("simulation.toml")).ok()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// A simulated runtime whose program #3 runs at 1×, for a connection with the role `role`.
fn simulation(role: &'static str) -> FakeRuntime {
    FakeRuntime::start(move |request| {
        let result = match request["type"].as_str().unwrap_or_default() {
            "status" => json!({
                "state": "running",
                "runtime_id": "runtime-1",
                "access": { "role": role },
                "program_control": "keeps_control",
                "debug_enabled": true,
                "debug_hold": null,
                "fault": null,
                "simulation_enabled": true,
                "simulated": true,
                "simulation_time_scale": 1,
                "simulation_speed_text": "",
            }),
            "program.active" => json!({
                "active": {
                    "sequence": 3,
                    "program_sha256":
                        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
                }
            }),
            _ => json!({}),
        };
        Some(json!({ "id": request["id"], "ok": true, "result": result }).to_string())
    })
}

fn target(endpoint: &str, project: &Project) -> Value {
    json!({
        "owner": "session",
        "name": "Sorting Conveyor",
        "endpoint": endpoint,
        "folder": project.folder.display().to_string(),
    })
}

fn speed_requests(runtime: &FakeRuntime) -> Vec<Value> {
    runtime
        .requests()
        .into_iter()
        .filter(|request| request["type"] == "config.set")
        .map(|request| request["params"].clone())
        .collect()
}

fn connected(state: &ServerState, runtime: &FakeRuntime) {
    let reply = connect(state, json!({ "endpoint": runtime.endpoint })).expect("an answer");
    assert_eq!(reply["outcome"], "connected", "{reply}");
}

#[test]
fn the_speed_of_a_connected_simulation_is_set_at_once_then_saved() {
    // Catches a speed row that offers no change on a running simulation that the window connects
    // to, a speed saved but never sent to that runtime, and one sent twice.
    let state = ServerState::new();
    let project = Project::new();
    let runtime = simulation("engineer");
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint, &project)).expect("the bar");
    assert_eq!(shown["bar"]["speed"], json!({ "text": "1×", "scale": 1 }));
    let mut request = target(&runtime.endpoint, &project);
    request["expected"] = shown["expected"].clone();
    request["speed"] = json!(5);
    let reply = speed(&state, request).expect("the speed changed");
    assert_eq!(reply["message"], "The simulation runs at 5×.");
    assert_eq!(
        speed_requests(&runtime),
        [json!({ "simulation.time_scale": 5 })]
    );
    assert_eq!(
        project.saved().as_deref(),
        Some("[simulation]\ntime_scale = 5\n")
    );
}

#[test]
fn a_viewer_or_a_changed_target_gets_no_speed_request() {
    // Catches a speed sent for a connection whose role the runtime refuses, and one sent to a
    // target that changed since the bar was shown; neither saves the project's speed.
    let state = ServerState::new();
    let project = Project::new();
    let runtime = simulation("viewer");
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint, &project)).expect("the bar");
    assert_eq!(shown["bar"]["speed"]["reason"], "Engineer access required");
    let mut request = target(&runtime.endpoint, &project);
    request["expected"] = shown["expected"].clone();
    request["speed"] = json!(5);
    let refused = speed(&state, request.clone()).expect_err("refused");
    assert_eq!(refused, "Engineer access required");
    request["expected"] = json!({ "connected": false });
    let refused = speed(&state, request).expect_err("refused");
    assert_eq!(
        refused,
        "The target or its program changed since this was shown. Check it and try again."
    );
    assert!(speed_requests(&runtime).is_empty());
    assert_eq!(project.saved(), None);
}

#[test]
fn the_simulator_shows_the_speed_its_project_saves() {
    // Catches a Simulator speed row without a speed while it does not run: its next start runs at
    // the speed that `simulation.toml` saves.
    let state = ServerState::new();
    let project = Project::new();
    std::fs::write(
        project.folder.join("simulation.toml"),
        "[simulation]\ntime_scale = 10\n",
    )
    .expect("simulation.toml");
    let shown = answer(
        &state,
        json!({
            "owner": "simulator",
            "name": "Simulator",
            "process": "stopped",
            "folder": project.folder.display().to_string(),
        }),
    )
    .expect("the bar");
    assert_eq!(shown["bar"]["speed"], json!({ "text": "10×", "scale": 10 }));
}
