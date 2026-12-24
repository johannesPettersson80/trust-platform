//! The sidebar's run targets and the selected target's status (specification 25 §5.1, §6.1 and
//! §6.5).

use serde_json::{json, Value};

use super::answer;

fn select(argument: Value) -> Value {
    answer(argument, &[]).expect("an answer")
}

fn snapshot(mode: &str, state: &str, endpoint: &str) -> Value {
    json!({
        "runtimeMode": mode,
        "runtimeState": state,
        "endpoint": endpoint,
        "endpointProbed": !endpoint.is_empty(),
        "endpointReachable": true,
        "starting": false,
    })
}

/// The name [`super::runtime_name`] gives the runtime of `snapshot`.
fn name(snapshot: Value, project_listed: bool) -> String {
    let snapshot: super::Snapshot = serde_json::from_value(snapshot).expect("a snapshot");
    super::runtime_name(&snapshot, project_listed)
}

fn ids(answer: &Value) -> Vec<String> {
    answer["options"]
        .as_array()
        .expect("options")
        .iter()
        .map(|option| option["id"].as_str().expect("an id").to_owned())
        .collect()
}

/// Specification 25 §5.1: a configured runtime has its name in Devices & Connections, and two of one
/// name are each followed by where they run. Catches a picker that names a runtime by its host when
/// the panel names it, and two entries that cannot be told apart.
#[test]
fn a_runtime_has_its_panel_name_and_two_of_one_name_show_where_they_run() {
    let names = [
        ("tcp://10.0.0.2:9901".to_owned(), "Line 3".to_owned()),
        ("tcp://10.0.0.3:9901".to_owned(), "LINE 3".to_owned()),
    ];
    let answer = answer(
        json!({
            "snapshot": snapshot("simulate", "stopped", ""),
            "fleetEndpoints": ["tcp://10.0.0.2:9901", "tcp://10.0.0.3:9901", "tcp://10.0.0.4:9901"],
        }),
        &names,
    )
    .expect("an answer");
    let labels: Vec<&str> = answer["options"]
        .as_array()
        .expect("options")
        .iter()
        .filter_map(|option| option["label"].as_str())
        .collect();
    assert_eq!(
        labels,
        [
            "Simulator",
            "Line 3 (10.0.0.2:9901)",
            "LINE 3 (10.0.0.3:9901)",
            "10.0.0.4:9901"
        ]
    );
}

/// The labels of the options of `answer`, in their order.
fn labels(answer: &Value) -> Vec<&str> {
    answer["options"]
        .as_array()
        .expect("options")
        .iter()
        .filter_map(|option| option["label"].as_str())
        .collect()
}

/// Specification 25 §5.1 (owner, 14 December 2026: "A project can have 10 runtimes"): the Target
/// list offers every runtime by its own name, the project's own runtime among them, and each one
/// selectable. Catches the project's runtime listed as "This project's runtime", which says
/// nothing once a project has several runtimes, and a runtime left out of the list.
#[test]
fn every_runtime_is_listed_by_its_own_name() {
    let names = [
        ("tcp://10.0.0.2:9901".to_owned(), "Conveyor PLC".to_owned()),
        ("tcp://10.0.0.3:9901".to_owned(), "Packaging PLC".to_owned()),
    ];
    let mut project = with_project(snapshot("simulate", "stopped", ""), true);
    project["projectEndpoint"] = json!("tcp://127.0.0.1:18080");
    let answer = answer(
        json!({
            "snapshot": project,
            "fleetEndpoints": ["tcp://10.0.0.2:9901", "tcp://10.0.0.3:9901"],
        }),
        &names,
    )
    .expect("an answer");
    assert_eq!(
        labels(&answer),
        ["Simulator", "Tank PLC", "Conveyor PLC", "Packaging PLC"]
    );
    assert_eq!(
        ids(&answer),
        [
            "simulator",
            "project",
            "tcp://10.0.0.2:9901",
            "tcp://10.0.0.3:9901"
        ]
    );
}

/// Specification 25 §5.1 (owner, 14 December 2026: "The names should come from Devices &
/// Connections"): a name the user typed in Devices & Connections, saved for this workspace by
/// control endpoint, names its runtime while no panel is open and before an open panel's name.
/// Catches names that the Target list forgets when Devices & Connections closes or VS Code
/// reloads, and a saved name that an open panel's resource name replaces.
#[test]
fn a_name_saved_in_devices_and_connections_names_its_runtime() {
    let saved = json!({
        "tcp://10.0.0.2:9901": "Conveyor PLC",
        "tcp://10.0.0.3:9901": "  Packaging PLC  ",
        "tcp://10.0.0.4:9901": "   ",
    });
    let argument = json!({
        "snapshot": snapshot("simulate", "stopped", ""),
        "fleetEndpoints": ["tcp://10.0.0.2:9901", "tcp://10.0.0.3:9901", "tcp://10.0.0.4:9901"],
        "endpointLabels": saved,
    });
    let closed = answer(argument.clone(), &[]).expect("an answer");
    assert_eq!(
        labels(&closed),
        [
            "Simulator",
            "Conveyor PLC",
            "Packaging PLC",
            "10.0.0.4:9901"
        ],
        "a blank saved name names nothing"
    );
    let shown = [
        ("tcp://10.0.0.2:9901".to_owned(), "Cpu".to_owned()),
        ("tcp://10.0.0.4:9901".to_owned(), "Safety PLC".to_owned()),
    ];
    let open = answer(argument, &shown).expect("an answer");
    assert_eq!(
        labels(&open),
        ["Simulator", "Conveyor PLC", "Packaging PLC", "Safety PLC"]
    );
}

/// Specification 25 §5.1: four runtimes on one computer, the project's own among them, are four
/// entries. Catches the project's runtime listed twice, once as the project's and once by its
/// address in the configured runtimes.
#[test]
fn four_runtimes_on_one_computer_are_listed_once_each() {
    let endpoints = [
        "tcp://127.0.0.1:9101",
        "tcp://127.0.0.1:9102",
        "tcp://127.0.0.1:9103",
        "tcp://127.0.0.1:9104",
    ];
    let mut project = snapshot("simulate", "stopped", "");
    project["projectEndpoint"] = json!(endpoints[0]);
    project["projectReachable"] = json!(true);
    project["projectLabel"] = json!("Cpu");
    let answer = answer(
        json!({
            "snapshot": project,
            "fleetEndpoints": endpoints,
            "endpointLabels": {
                "tcp://127.0.0.1:9101": "Conveyor PLC",
                "tcp://127.0.0.1:9102": "Packaging PLC",
                "tcp://127.0.0.1:9103": "Safety PLC",
                "tcp://127.0.0.1:9104": "Palletizing PLC",
            },
        }),
        &[],
    )
    .expect("an answer");
    assert_eq!(
        labels(&answer),
        [
            "Simulator",
            "Conveyor PLC",
            "Packaging PLC",
            "Safety PLC",
            "Palletizing PLC"
        ]
    );
    assert_eq!(
        ids(&answer),
        [
            "simulator",
            "project",
            "tcp://127.0.0.1:9102",
            "tcp://127.0.0.1:9103",
            "tcp://127.0.0.1:9104"
        ]
    );
}

/// Specification 25 §5.1: the name Devices & Connections gives the project's endpoint comes before
/// the resource name, and the project's runtime and another of the same name are each followed by
/// where they run, the project's by its own endpoint. Catches a name typed in Devices &
/// Connections that the picker ignores, two entries "Cpu" that cannot be told apart, and the
/// project's runtime placed on this computer while it answers on another host.
#[test]
fn the_project_runtime_is_named_like_any_other() {
    let mut project = with_project(snapshot("simulate", "stopped", ""), true);
    project["projectEndpoint"] = json!("tcp://192.168.0.20:18080");
    project["projectLabel"] = json!("Cpu");
    let names = [("tcp://10.0.0.2:9901".to_owned(), "cpu".to_owned())];
    let argument = json!({ "snapshot": project, "fleetEndpoints": ["tcp://10.0.0.2:9901"] });
    let both = answer(argument.clone(), &names).expect("an answer");
    assert_eq!(
        labels(&both),
        [
            "Simulator",
            "Cpu (192.168.0.20:18080)",
            "cpu (10.0.0.2:9901)"
        ]
    );
    let renamed = [
        names[0].clone(),
        (
            "tcp://192.168.0.20:18080".to_owned(),
            "Filler PLC".to_owned(),
        ),
    ];
    let named = answer(argument, &renamed).expect("an answer");
    assert_eq!(labels(&named), ["Simulator", "Filler PLC", "cpu"]);
}

/// The list is the Simulator, the managed runtimes, the configured runtimes (each once, blank ones
/// left out), then the runtime the extension is online with when nothing names it and no managed
/// runtime has its endpoint. Catches a duplicated remote, a blank entry, and a second entry for a
/// managed runtime the extension connected to.
#[test]
fn the_targets_in_order() {
    let answer = select(json!({
        "action": "selection",
        "snapshot": snapshot("online", "connected", "tcp://10.0.0.9:9901"),
        "fleetEndpoints": ["tcp://10.0.0.2:9901", " tcp://10.0.0.2:9901 ", "", null, "tcp://10.0.0.3:9901"],
        "managed": [{ "name": "cell1", "controlEndpoint": "tcp://127.0.0.1:9910", "state": "running" }],
        "selectedId": "simulator",
    }));
    assert_eq!(
        ids(&answer),
        [
            "simulator",
            "cell1",
            "tcp://10.0.0.2:9901",
            "tcp://10.0.0.3:9901",
            "tcp://10.0.0.9:9901"
        ]
    );
    assert_eq!(answer["options"][1]["label"], "cell1 (this computer)");
    assert_eq!(answer["options"][2]["label"], "10.0.0.2:9901");
    assert_eq!(answer["remotes"].as_array().map(Vec::len), Some(2));
    let owned = select(json!({
        "action": "selection",
        "snapshot": snapshot("online", "connected", "tcp://127.0.0.1:9910"),
        "managed": [{ "name": "cell1", "controlEndpoint": "tcp://127.0.0.1:9910", "state": "running" }],
    }));
    assert_eq!(ids(&owned), ["simulator", "cell1"]);
}

/// A selection that names no target selects the Simulator and says so. Catches a stale selection
/// that keeps a removed runtime as the target.
#[test]
fn an_unknown_selection_falls_back_to_the_simulator() {
    let answer = select(json!({
        "action": "selection",
        "snapshot": snapshot("simulate", "stopped", ""),
        "selectedId": "tcp://gone:1",
    }));
    assert_eq!(answer["selectionValid"], false);
    assert_eq!(answer["selected"]["id"], "simulator");
    assert_eq!(answer["selected"]["status"], "stopped");
    assert_eq!(answer["selected"]["controller"]["owner"], "simulator");
}

/// The Simulator's status is its session's: `Starting…` while it starts, `Running` while it runs.
/// Catches a running online session shown as the Simulator running.
#[test]
fn the_simulator_status() {
    let mut starting = snapshot("simulate", "stopped", "");
    starting["starting"] = json!(true);
    let cases = [
        (starting, "starting", "Starting…"),
        (snapshot("simulate", "running", ""), "running", "Running"),
        (snapshot("online", "running", ""), "stopped", "Stopped"),
    ];
    for (snapshot, status, status_label) in cases {
        let selected =
            select(json!({ "action": "selection", "snapshot": snapshot }))["selected"].clone();
        assert_eq!(selected["status"], status);
        assert_eq!(selected["statusLabel"], status_label);
        assert_eq!(selected["controller"]["process"], status);
    }
}

#[test]
fn the_simulator_tracks_its_own_launch_even_when_another_session_is_active() {
    // The operator must be able to stop the launch while an unrelated attach is in focus.
    // Once the launch ends, a stale running state cannot authorize Stop of another session.
    let mut launch = snapshot("online", "connected", "");
    launch["simulatorSessionId"] = json!("launch-a");
    let running = select(json!({"snapshot": launch}));
    assert_eq!(running["selected"]["controller"]["process"], "running");
    assert_eq!(
        running["selected"]["controller"]["simulatorSessionId"],
        "launch-a"
    );
    let mut ended = snapshot("simulate", "running", "");
    ended["simulatorSessionId"] = json!("");
    let stopped = select(json!({"snapshot": ended}));
    assert_eq!(stopped["selected"]["controller"]["process"], "stopped");
    assert!(stopped["selected"]["controller"]
        .get("simulatorSessionId")
        .is_none());
}

/// A managed runtime has its reported state, which the controller bar reads as its process's; a
/// missing or unknown state is `Status unavailable`, never Stopped (specification 25 §6.5).
/// Selecting it points the settings at its endpoint only while it runs. Catches an unknown state
/// shown as stopped, which the bar would offer to Start.
#[test]
fn a_managed_runtime_status() {
    let cases = [
        (
            Some("running"),
            "running",
            "Running",
            Some("tcp://127.0.0.1:9910"),
        ),
        (Some("stopped"), "stopped", "Stopped", None),
        (Some("starting"), "starting", "Starting…", None),
        (Some("stopping"), "stopping", "Stopping…", None),
        (Some("crashed"), "unavailable", "Status unavailable", None),
        (None, "unavailable", "Status unavailable", None),
    ];
    for (state, status, status_label, run_endpoint) in cases {
        let selected = select(json!({
            "action": "selection",
            "snapshot": snapshot("simulate", "stopped", ""),
            "managed": [{ "name": "cell1", "controlEndpoint": "tcp://127.0.0.1:9910", "state": state }],
            "selectedId": "cell1",
        }))["selected"]
            .clone();
        assert_eq!(selected["status"], status, "{state:?}");
        assert_eq!(selected["statusLabel"], status_label, "{state:?}");
        assert_eq!(selected["runEndpoint"], json!(run_endpoint), "{state:?}");
        assert_eq!(
            selected["controller"],
            json!({ "owner": "managed", "endpoint": "tcp://127.0.0.1:9910", "process": status }),
            "{state:?}"
        );
    }
}

/// Any other runtime is `Connected` while its session is attached, `Connecting…` while it connects,
/// `Not reachable` while known not to answer (its probe in this refresh failed), when Connect
/// waits with the reason pointing to Devices & Connections, and `Not connected` while no probe
/// asked it (specification 25 §5.1). Catches a Connect that can only fail, and an unprobed runtime
/// called not reachable, whose Connect would wait.
#[test]
fn a_remote_runtime_status() {
    let endpoint = "tcp://10.0.0.2:9901";
    let mut connecting = snapshot("online", "stopped", endpoint);
    connecting["starting"] = json!(true);
    let mut unreachable = snapshot("online", "stopped", endpoint);
    unreachable["endpointReachable"] = json!(false);
    let mut unprobed = snapshot("online", "stopped", endpoint);
    unprobed["endpointProbed"] = json!(false);
    unprobed["endpointReachable"] = json!(false);
    let cases = [
        (
            snapshot("online", "connected", endpoint),
            "connected",
            "Connected",
        ),
        (connecting, "starting", "Connecting…"),
        (unreachable, "unreachable", "Not reachable"),
        (unprobed, "disconnected", "Not connected"),
        (
            snapshot("online", "stopped", endpoint),
            "disconnected",
            "Not connected",
        ),
        (
            snapshot("online", "connected", "tcp://other:1"),
            "disconnected",
            "Not connected",
        ),
    ];
    for (snapshot, status, status_label) in cases {
        let selected = select(json!({
            "action": "selection",
            "snapshot": snapshot,
            "fleetEndpoints": [endpoint],
            "selectedId": endpoint,
        }))["selected"]
            .clone();
        assert_eq!(selected["status"], status, "{snapshot}");
        assert_eq!(selected["statusLabel"], status_label, "{snapshot}");
        assert_eq!(selected["runEndpoint"], endpoint);
        let waits = (status == "unreachable").then(|| {
            json!({
                "state": "Not reachable",
                "reason": "Not reachable — open Devices & Connections to start or diagnose this runtime.",
            })
        });
        assert_eq!(selected["controller"]["absent"], json!(waits), "{snapshot}");
    }
}

/// A connected runtime without a name is named by its endpoint without the scheme, and a local
/// control socket `runtime`. Catches a socket path shown as a runtime's name.
#[test]
fn the_runtime_name() {
    for (endpoint, label) in [
        ("tcp://10.0.0.2:9901", "10.0.0.2:9901"),
        ("unix:///tmp/trust-runtime.sock", "runtime"),
        ("UNIX:///tmp/x.sock", "runtime"),
        ("", "runtime"),
    ] {
        assert_eq!(
            name(snapshot("online", "connected", endpoint), false),
            label,
            "{endpoint}"
        );
    }
}

/// The side panel's list and HMI Live name a runtime the extension is connected to by the name the
/// extension gave it: the debug session's target name, else the name a Connect was given to a
/// runtime that keeps debugging disabled, which the side panel shows as `Debugging disabled`; the
/// project's own runtime keeps its name. Without a name the endpoint names it; a
/// debugging-disabled failure of another endpoint names nothing and leaves the runtime `Not
/// connected`. Catches the name Connect was given lost without a session (the status bar showed
/// `127.0.0.1:<port>` where Connect said `Cpu`), the project's runtime renamed, another runtime's
/// failure applied, and an attached session told that debugging is disabled.
#[test]
fn a_runtime_has_the_name_the_extension_gave() {
    let endpoint = "tcp://127.0.0.1:18093";
    let selected = |snapshot: Value| {
        select(json!({ "action": "selection", "snapshot": snapshot, "selectedId": endpoint }))
            ["selected"]
            .clone()
    };
    let mut session = snapshot("online", "connected", endpoint);
    session["targetLabel"] = json!("Line 1");
    assert_eq!(name(session, false), "Line 1");

    let mut disabled = snapshot("online", "stopped", endpoint);
    disabled["failure"] = json!({
        "kind": "debug_disabled",
        "message": "Remote debugging is disabled for this runtime.",
        "endpoint": endpoint,
        "label": "Cpu",
    });
    assert_eq!(name(disabled.clone(), false), "Cpu");
    let target = selected(disabled.clone());
    assert_eq!(target["label"], "Cpu", "the side panel's Target agrees");
    assert_eq!(target["statusLabel"], "Debugging disabled");

    // The project's own runtime keeps its own name on every surface, whatever Connect called it.
    let mut own = with_project(disabled.clone(), true);
    own["projectEndpoint"] = json!(endpoint);
    assert_eq!(name(own, true), PROJECT_NAME);

    let mut unnamed = disabled.clone();
    unnamed["failure"]["label"] = json!("  ");
    assert_eq!(name(unnamed, false), "127.0.0.1:18093");

    let mut elsewhere = disabled.clone();
    elsewhere["failure"]["endpoint"] = json!("tcp://10.0.0.2:9901");
    assert_eq!(name(elsewhere.clone(), false), "127.0.0.1:18093");
    assert_eq!(selected(elsewhere)["statusLabel"], "Not connected");

    let mut attached = disabled;
    attached["runtimeState"] = json!("connected");
    assert_eq!(name(attached.clone(), false), "127.0.0.1:18093");
    assert_eq!(selected(attached)["statusLabel"], "Connected");
}

const PROJECT_ENDPOINT: &str = "unix:///home/user/tank/.trust-runtime/control.sock";

/// The name Live Values reports for the project's own runtime: its resource name (§5.1).
const PROJECT_NAME: &str = "Tank PLC";

/// `snapshot` with the project's own runtime at [`PROJECT_ENDPOINT`], answering or not, named
/// [`PROJECT_NAME`].
fn with_project(mut snapshot: Value, reachable: bool) -> Value {
    snapshot["projectEndpoint"] = json!(PROJECT_ENDPOINT);
    snapshot["projectReachable"] = json!(reachable);
    snapshot["projectLabel"] = json!(PROJECT_NAME);
    snapshot
}

/// A runtime that answers without a session, such as the project's own runtime right after it is
/// selected, is `Not connected` (specification 25 §6.1, §6.9). Catches a runtime that the side
/// panel shows as connected before anything connected it.
#[test]
fn a_runtime_that_answers_without_a_session_is_not_connected_on_any_surface() {
    let endpoint = "tcp://10.0.0.2:9901";
    let answer = select(json!({
        "action": "selection",
        "snapshot": snapshot("online", "stopped", endpoint),
        "selectedId": endpoint,
    }));
    assert_eq!(answer["selected"]["statusLabel"], "Not connected");

    let own = with_project(snapshot("online", "stopped", PROJECT_ENDPOINT), true);
    let answer = select(json!({
        "action": "selection",
        "snapshot": own,
        "selectedId": "project",
    }));
    assert_eq!(answer["selected"]["label"], PROJECT_NAME);
    assert_eq!(answer["selected"]["statusLabel"], "Not connected");
}

/// The project's own runtime is listed by its own name after the managed runtimes and before the
/// configured ones while it answers, as a runtime to connect to whose selection names no endpoint;
/// while it does not answer and is not selected, it is not listed (specification 25 §5.1).
/// Catches a runtime started from the command line that the picker never offers, a stale endpoint
/// file listed as a runtime, an entry that points the settings at today's endpoint, and the
/// project's runtime named by its relation to the project, as if a project had one runtime.
#[test]
fn the_project_runtime_is_listed_while_it_answers() {
    let answer = select(json!({
        "action": "selection",
        "snapshot": with_project(snapshot("simulate", "stopped", ""), true),
        "fleetEndpoints": ["tcp://10.0.0.2:9901"],
        "managed": [{ "name": "cell1", "controlEndpoint": "tcp://127.0.0.1:9910", "state": "stopped" }],
    }));
    assert_eq!(
        ids(&answer),
        ["simulator", "cell1", "project", "tcp://10.0.0.2:9901"]
    );
    let project = &answer["options"][2];
    assert_eq!(project["label"], PROJECT_NAME);
    assert_eq!(project["kind"], "remote");
    assert_eq!(project["project"], true);
    assert_eq!(project["runEndpoint"], Value::Null);
    assert_eq!(answer["options"][3]["project"], false);

    let stopped = select(json!({
        "action": "selection",
        "snapshot": with_project(snapshot("simulate", "stopped", ""), false),
    }));
    assert_eq!(ids(&stopped), ["simulator"]);
}

/// The project's own runtime has the status of any runtime at its endpoint; while it does not
/// answer it stays listed when selected, `Not running`, and Connect waits with that reason
/// (specification 25 §5.1). Catches a selected entry that disappears when its runtime stops, a
/// connected session shown as not running when one probe fails, and an answering runtime shown as
/// not reachable because the configured endpoint, its own, is switched off and so not probed.
#[test]
fn the_project_runtime_status() {
    let mut connecting = with_project(snapshot("online", "stopped", PROJECT_ENDPOINT), true);
    connecting["starting"] = json!(true);
    let mut endpoint_off = with_project(snapshot("online", "stopped", PROJECT_ENDPOINT), true);
    endpoint_off["endpointReachable"] = json!(false);
    let cases = [
        (endpoint_off, "disconnected", "Not connected"),
        (
            with_project(snapshot("simulate", "stopped", ""), true),
            "disconnected",
            "Not connected",
        ),
        (
            with_project(snapshot("online", "connected", PROJECT_ENDPOINT), true),
            "connected",
            "Connected",
        ),
        (
            with_project(snapshot("online", "connected", PROJECT_ENDPOINT), false),
            "connected",
            "Connected",
        ),
        (connecting, "starting", "Connecting…"),
        (
            with_project(snapshot("simulate", "stopped", ""), false),
            "unreachable",
            "Not running",
        ),
        (
            snapshot("simulate", "stopped", ""),
            "unreachable",
            "Not running",
        ),
    ];
    for (snapshot, status, status_label) in cases {
        // Without a name or an endpoint reported, the project's runtime is `runtime`.
        let expected_label = if snapshot.get("projectLabel").is_some() {
            PROJECT_NAME
        } else {
            "runtime"
        };
        let answer = select(json!({
            "action": "selection",
            "snapshot": snapshot,
            "selectedId": "project",
        }));
        let selected = &answer["selected"];
        assert_eq!(answer["selectionValid"], true, "{snapshot}");
        assert_eq!(selected["id"], "project", "{snapshot}");
        assert_eq!(selected["label"], expected_label, "{snapshot}");
        assert_eq!(selected["status"], status, "{snapshot}");
        assert_eq!(selected["statusLabel"], status_label, "{snapshot}");
        let waits = (status == "unreachable").then(
            || json!({ "state": "Not running", "reason": "The selected runtime is not running." }),
        );
        assert_eq!(selected["controller"]["absent"], json!(waits), "{snapshot}");
    }
}

/// Online with the project's endpoint, the project's entry is that runtime's only one, the
/// endpoint a Connect stored as the selection selects it, and the status bar names it; while it
/// does not answer, the stored endpoint still selects it, not running (specification 25 §5.1).
/// Catches the project's runtime listed twice, and a Connect to it that shows the Simulator as the
/// target.
#[test]
fn the_project_runtime_is_its_only_entry() {
    let answer = select(json!({
        "action": "selection",
        "snapshot": with_project(snapshot("online", "connected", PROJECT_ENDPOINT), true),
        "selectedId": PROJECT_ENDPOINT,
    }));
    assert_eq!(ids(&answer), ["simulator", "project"]);
    assert_eq!(answer["selectionValid"], true);
    assert_eq!(answer["selected"]["id"], "project");
    assert_eq!(answer["selected"]["status"], "connected");
    assert_eq!(answer["selected"]["label"], PROJECT_NAME);

    let mut gone = with_project(snapshot("online", "stopped", PROJECT_ENDPOINT), false);
    gone["endpointReachable"] = json!(false);
    let answer = select(json!({
        "action": "selection",
        "snapshot": gone,
        "selectedId": PROJECT_ENDPOINT,
    }));
    assert_eq!(ids(&answer), ["simulator", "project"]);
    assert_eq!(answer["selected"]["id"], "project");
    assert_eq!(answer["selected"]["statusLabel"], "Not running");
}

fn choose(snapshot: Value, id: &str, endpoint: Option<&str>) -> Value {
    super::select(
        json!({ "action": "select", "snapshot": snapshot, "id": id, "endpoint": endpoint }),
    )
    .expect("an answer")
}

/// Selecting a target names it in the runtime settings: an endpoint in online mode, the project's
/// own runtime online with no endpoint so that each connection asks for it again, and a target
/// without an endpoint out of online mode; another target than the settings' ends the session first
/// (specification 25 §5.1). Catches the project's endpoint of today written into the settings, a
/// session to the project's runtime ended by selecting its own entry, and a Simulator selection
/// that leaves online mode on.
#[test]
fn selecting_a_target() {
    let remote = "tcp://10.0.0.2:9901";
    let cases = [
        (
            snapshot("simulate", "running", ""),
            "simulator",
            None,
            false,
            "keep",
            "",
        ),
        (
            snapshot("online", "connected", remote),
            "simulator",
            None,
            true,
            "simulate",
            "",
        ),
        (
            snapshot("simulate", "running", ""),
            remote,
            Some(remote),
            true,
            "online",
            remote,
        ),
        (
            snapshot("online", "connected", remote),
            remote,
            Some(remote),
            false,
            "online",
            remote,
        ),
        (
            snapshot("online", "connected", remote),
            "tcp://10.0.0.3:9901",
            Some(" tcp://10.0.0.3:9901 "),
            true,
            "online",
            "tcp://10.0.0.3:9901",
        ),
        (
            snapshot("simulate", "running", ""),
            "cell1",
            None,
            true,
            "keep",
            "",
        ),
        (
            with_project(snapshot("simulate", "running", ""), true),
            "project",
            None,
            true,
            "online",
            "",
        ),
        (
            with_project(snapshot("online", "connected", PROJECT_ENDPOINT), true),
            "project",
            None,
            false,
            "online",
            "",
        ),
        (
            with_project(snapshot("online", "connected", remote), true),
            "project",
            Some(PROJECT_ENDPOINT),
            true,
            "online",
            "",
        ),
    ];
    for (snapshot, id, endpoint, changes, settings, named) in cases {
        let answer = choose(snapshot.clone(), id, endpoint);
        assert_eq!(answer["changesTarget"], changes, "{id} from {snapshot}");
        assert_eq!(answer["settings"], settings, "{id} from {snapshot}");
        assert_eq!(answer["endpoint"], named, "{id} from {snapshot}");
    }
    assert!(super::select(json!({ "action": "select", "snapshot": {}, "id": " " })).is_err());
}

#[test]
fn switching_targets_ends_only_the_session_of_the_target_being_left() {
    // Specification 25 §§5.1 and 6.1: an unrelated attachment may have taken focus.
    // Neither it nor a new launch may stand in for the one that owned the old target.
    let attached = "tcp://10.0.0.2:9901";
    let next = "tcp://10.0.0.3:9901";
    let choose = |previous: &str, id: &str, launch: &str, active: &str| {
        let mut current = snapshot("online", "connected", attached);
        current["simulatorSessionId"] = json!(launch);
        super::select(json!({
            "snapshot": current, "previousId": previous, "sessionId": active, "id": id, "endpoint": id
        })).expect("selection")
    };
    let leave = choose("simulator", next, "launch-a", "attach-b");
    assert_eq!(leave["changesTarget"], true);
    assert_eq!(leave["endSessionId"], "launch-a");
    assert!(choose("simulator", next, "", "attach-b")["endSessionId"].is_null());
    assert_eq!(
        choose(attached, next, "launch-a", "attach-b")["endSessionId"],
        "attach-b"
    );
    assert!(choose(attached, next, "", " ")["endSessionId"].is_null());
    assert!(choose("tcp://other:9901", next, "", "attach-b")["endSessionId"].is_null());
    let same = choose(attached, attached, "", "attach-b");
    assert_eq!(same["changesTarget"], false);
    assert!(same["endSessionId"].is_null());
}

/// Specification 25 §5.1: changing the target ends the previous controller's connection, also
/// when it has no debug session, and never disconnects an endpoint that is not the previous
/// target's. Catches a target change that leaves the old runtime connected, a same-target
/// selection that disconnects it, a Simulator selection that names an unrelated endpoint, and a
/// project or fallback selection that cannot name the previous endpoint.
#[test]
fn changing_target_releases_the_previous_controller_only() {
    let previous = "tcp://10.0.0.2:9901";
    let next = "tcp://10.0.0.3:9901";
    fn change(
        snapshot: Value,
        previous_id: Option<&str>,
        previous_endpoint: Option<&str>,
        id: &str,
        endpoint: Option<&str>,
    ) -> Value {
        super::select(json!({
            "snapshot": snapshot,
            "previousId": previous_id,
            "previousEndpoint": previous_endpoint,
            "id": id,
            "endpoint": endpoint,
        }))
        .expect("an answer")
    }

    let same = change(
        snapshot("online", "connected", previous),
        Some(previous),
        Some(previous),
        previous,
        Some(previous),
    );
    assert_eq!(same["changesTarget"], false);
    assert!(same["disconnectEndpoint"].is_null());

    let moved = change(
        snapshot("online", "connected", previous),
        Some(previous),
        Some(previous),
        next,
        Some(next),
    );
    assert_eq!(moved["changesTarget"], true);
    assert_eq!(moved["disconnectEndpoint"], previous);

    let from_simulator = change(
        snapshot("online", "connected", previous),
        Some("simulator"),
        None,
        next,
        Some(next),
    );
    assert_eq!(from_simulator["changesTarget"], true);
    assert!(from_simulator["disconnectEndpoint"].is_null());

    let project = with_project(snapshot("simulate", "stopped", ""), true);
    let from_project = change(project.clone(), Some("project"), None, next, Some(next));
    assert_eq!(from_project["disconnectEndpoint"], PROJECT_ENDPOINT);
    let from_project_id = change(project, Some(PROJECT_ENDPOINT), None, next, Some(next));
    assert_eq!(from_project_id["disconnectEndpoint"], PROJECT_ENDPOINT);

    let fallback = change(
        snapshot("online", "connected", previous),
        Some(previous),
        None,
        next,
        Some(next),
    );
    assert_eq!(fallback["disconnectEndpoint"], previous);

    let unrelated = change(
        snapshot("online", "connected", "tcp://10.0.0.9:9901"),
        Some(previous),
        None,
        next,
        Some(next),
    );
    assert!(unrelated["disconnectEndpoint"].is_null());

    let scoped = change(
        snapshot("simulate", "stopped", ""),
        Some(previous),
        Some(previous),
        next,
        Some(next),
    );
    assert_eq!(scoped["disconnectEndpoint"], previous);

    let to_simulator = change(
        snapshot("online", "connected", previous),
        Some(previous),
        Some(previous),
        "simulator",
        None,
    );
    assert_eq!(to_simulator["disconnectEndpoint"], previous);
}

/// Stop or Disconnect while the extension holds no session leaves a runtime it is connected to by
/// turning the control endpoint off, and changes nothing when no runtime is connected (§5.1).
/// Catches the endpoint turned off for a runtime that is not connected, and a connected runtime
/// left connected.
#[test]
fn stop_without_a_session() {
    let connected = super::stop(json!({
        "snapshot": snapshot("online", "connected", "tcp://10.0.0.2:9901"),
    }))
    .expect("an answer");
    assert_eq!(
        connected,
        json!({ "ok": true, "settings": "disableEndpoint", "message": "Runtime endpoint disabled." })
    );
    for state in ["stopped", "running", "unavailable", ""] {
        let answer =
            super::stop(json!({ "snapshot": snapshot("online", state, "tcp://10.0.0.2:9901") }))
                .expect("an answer");
        assert_eq!(
            answer,
            json!({ "ok": true, "settings": "keep", "message": "Runtime already stopped." }),
            "{state}"
        );
    }
}

/// The controller bar reads each target from who owns its process, its endpoint and its process's
/// state (specification 25 §6.1). Catches a managed runtime or the Simulator sent as a runtime
/// whose session alone is the extension's (which the bar would Connect instead of Start), a
/// managed runtime read at no endpoint, the project's runtime read at the settings' endpoint
/// instead of the one trust-runtime reports for it, a bar that offers Connect for a runtime known
/// not to answer (§5.1), a Simulator's failed start that the bar cannot show, and a runtime of this
/// computer that is built from the open project instead of the folder of its own (§5.2).
#[test]
fn the_selected_target_names_what_the_controller_bar_reads() {
    let managed = json!([
        { "name": "cell1", "controlEndpoint": " tcp://127.0.0.1:9910 ", "state": "running" },
        {
            "name": "cell2", "controlEndpoint": "tcp://127.0.0.1:9911", "state": "running",
            "projectPath": "/line/cell2",
        },
    ]);
    let controller = |snapshot: Value, selected: &str| {
        select(json!({
            "action": "selection",
            "snapshot": snapshot,
            "fleetEndpoints": ["tcp://10.0.0.2:9901"],
            "managed": managed.clone(),
            "selectedId": selected,
        }))["selected"]["controller"]
            .clone()
    };
    assert_eq!(
        controller(snapshot("simulate", "running", ""), "simulator"),
        json!({ "owner": "simulator", "endpoint": null, "process": "running" })
    );
    // A Simulator whose last start failed carries the lifecycle's reason while it stays stopped;
    // a runtime's disabled debugging is no failure of the Simulator's (§6.1).
    let failed = |kind: &str, state: &str| {
        let mut snapshot = snapshot("simulate", state, "");
        snapshot["failure"] =
            json!({ "kind": kind, "message": " The simulator stopped while it started. " });
        controller(snapshot, "simulator")
    };
    assert_eq!(
        failed("start_session_ended", "stopped"),
        json!({
            "owner": "simulator", "endpoint": null, "process": "stopped",
            "failure": "The simulator stopped while it started.",
        })
    );
    assert_eq!(
        failed("debug_disabled", "stopped"),
        json!({ "owner": "simulator", "endpoint": null, "process": "stopped" })
    );
    assert_eq!(
        failed("start_session_ended", "running"),
        json!({ "owner": "simulator", "endpoint": null, "process": "running" })
    );
    assert_eq!(
        controller(snapshot("simulate", "stopped", ""), "cell1"),
        json!({ "owner": "managed", "endpoint": "tcp://127.0.0.1:9910", "process": "running" })
    );
    assert_eq!(
        controller(snapshot("simulate", "stopped", ""), "cell2"),
        json!({
            "owner": "managed", "endpoint": "tcp://127.0.0.1:9911", "process": "running",
            "folder": "/line/cell2",
        })
    );
    assert_eq!(
        controller(
            snapshot("online", "stopped", "tcp://10.0.0.2:9901"),
            "tcp://10.0.0.2:9901"
        ),
        json!({ "owner": "session", "endpoint": "tcp://10.0.0.2:9901", "process": null })
    );
    let mut project = snapshot("online", "stopped", "tcp://10.0.0.2:9901");
    project["projectEndpoint"] = json!("tcp://127.0.0.1:43110");
    project["projectReachable"] = json!(true);
    // The project's own runtime says so, for the resource line of its bar (§6.1 item 1).
    assert_eq!(
        controller(project.clone(), "project"),
        json!({
            "owner": "session", "endpoint": "tcp://127.0.0.1:43110", "process": null,
            "projectRuntime": true,
        })
    );
    // A runtime known not to answer: Connect waits for it, with the words of §5.1.
    project["projectReachable"] = json!(false);
    assert_eq!(
        controller(project, "project")["absent"],
        json!({ "state": "Not running", "reason": "The selected runtime is not running." })
    );
    let mut probed = snapshot("online", "stopped", "tcp://10.0.0.2:9901");
    probed["endpointProbed"] = json!(true);
    probed["endpointReachable"] = json!(false);
    assert_eq!(
        controller(probed, "tcp://10.0.0.2:9901")["absent"],
        json!({
            "state": "Not reachable",
            "reason": "Not reachable — open Devices & Connections to start or diagnose this runtime.",
        })
    );
}

#[test]
fn the_managed_runtime_is_one_target_even_when_the_fleet_also_names_its_endpoint() {
    // §5.1. On the Pi the Target picker offered Sort twice and repeated
    // "(this computer)" after its name when Start attached to its address.
    let address = "tcp://127.0.0.1:9901";
    for selected in [address, "Sort"] {
        let mut active = snapshot("online", "connected", address);
        active["targetLabel"] = json!("Sort (this computer)");
        let result = select(json!({
            "snapshot":active,
            "managed":[{"name":"Sort","controlEndpoint":address,"state":"running"}],
            "fleetEndpoints":[address, "tcp://10.0.0.1:9901"],
            "selectedId": selected,
        }));
        assert_eq!(ids(&result), ["simulator", "Sort", "tcp://10.0.0.1:9901"]);
        assert_eq!(
            labels(&result),
            ["Simulator", "Sort (this computer)", "10.0.0.1:9901"]
        );
        assert_eq!(result["selected"]["id"], "Sort");
        assert_eq!(result["selected"]["controller"]["owner"], "managed");
    }
}
