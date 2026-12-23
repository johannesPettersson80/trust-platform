//! The managed runtimes of a fleet root, the outcome of a managed Start or Stop, and the managed
//! logs (specification 25 §5.1 and §6.5).

use std::path::PathBuf;

use serde_json::{json, Value};

use trust_devices::engine::DevicesEngine;

use super::super::fake_runtime::{closed_endpoint, FakeRuntime};
use super::first_error;

/// The answer of the managed-runtime action `action` while no panel is open.
fn answer(action: &str, argument: Value) -> Result<Value, String> {
    super::answer(&DevicesEngine::new(), action, argument)
}

fn temp_root(name: &str) -> PathBuf {
    let root = trust_test_support::unique_temp_path(&format!("trust-lsp-managed-{name}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a fleet root");
    root
}

/// A `trust-runtime` for a test: a script that writes down how it was called, one line per call, and
/// then does what `body` says.
#[cfg(unix)]
struct Tool {
    root: PathBuf,
}

#[cfg(unix)]
impl Tool {
    fn new(name: &str, body: &str) -> Self {
        use std::os::unix::fs::PermissionsExt;

        let root = temp_root(name);
        let tool = Self { root };
        let script = format!(
            "#!/bin/sh\necho \"$*\" >> \"{}\"\n{body}\n",
            tool.root.join("calls").display()
        );
        std::fs::write(tool.path(), script).expect("the tool");
        std::fs::set_permissions(tool.path(), std::fs::Permissions::from_mode(0o700))
            .expect("an executable tool");
        tool
    }

    fn path(&self) -> PathBuf {
        self.root.join("trust-runtime")
    }

    /// The verbs it was called with, in their order.
    fn verbs(&self) -> Vec<String> {
        std::fs::read_to_string(self.root.join("calls"))
            .unwrap_or_default()
            .lines()
            .map(|line| {
                let words: Vec<&str> = line.split_whitespace().collect();
                assert_eq!(words[..2], ["fleet", "runtime"], "{line}");
                assert!(line.contains(" --name cell1"), "{line}");
                words[2].to_owned()
            })
            .collect()
    }

    /// What the server says to `lifecycle` of the runtime `cell1`.
    fn lifecycle(&self, lifecycle: &str) -> Value {
        answer(
            "managedLifecycle",
            json!({
                "lifecycle": lifecycle, "name": "cell1", "fleetRoot": self.root,
                "runtime": self.path(),
            }),
        )
        .expect("an answer")
    }

    fn logs(&self) -> Result<Value, String> {
        answer(
            "managedLogs",
            json!({ "name": "cell1", "fleetRoot": self.root, "runtime": self.path() }),
        )
    }
}

#[cfg(unix)]
impl Drop for Tool {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A Start succeeds only at `running` and a Stop only at `stopped`; `starting` and `stopping` are no
/// success (specification 25 §5.1). Catches a process that is up but not yet answering reported as
/// started.
#[cfg(unix)]
#[test]
fn a_lifecycle_succeeds_only_at_its_reached_state() {
    for (lifecycle, status, success) in [
        ("start", "running", true),
        ("start", "starting", false),
        ("start", "stopped", false),
        ("stop", "stopped", true),
        ("stop", "stopping", false),
        ("stop", "running", false),
    ] {
        let tool = Tool::new(
            "reached",
            &format!("echo '{{\"status\":\"{status}\",\"message\":\"m\"}}'"),
        );
        let answer = tool.lifecycle(lifecycle);
        assert_eq!(answer["success"], success, "{lifecycle} {status}: {answer}");
        assert_eq!(answer["status"], status);
        assert_eq!(answer["message"], "m");
        assert_eq!(tool.verbs(), [lifecycle]);
    }
}

/// The answer's project folder is below the fleet root unless absolute, and the runtime is named as
/// the side panel names it. Catches a relative path handed to the token import as it is.
#[cfg(unix)]
#[test]
fn the_outcome_names_the_project_and_the_runtime() {
    let tool = Tool::new(
        "project",
        r#"echo '{"status":"running","path":"runtimes/cell1","control_endpoint":"tcp://127.0.0.1:9910"}'"#,
    );
    let answer = tool.lifecycle("start");
    assert_eq!(
        answer["projectPath"],
        tool.root.join("runtimes/cell1").display().to_string()
    );
    assert_eq!(answer["controlEndpoint"], "tcp://127.0.0.1:9910");
    assert_eq!(answer["label"], "cell1 (this computer)");

    let absolute = Tool::new(
        "absolute",
        r#"echo '{"status":"running","path":"/srv/cell1"}'"#,
    );
    assert_eq!(absolute.lifecycle("start")["projectPath"], "/srv/cell1");
}

/// Specification 25 §5.1: a failed Start says what the tool said, and a tool that is not there names
/// its path. Catches "The runtime tools didn't respond.", which hides why the program did not start.
#[cfg(unix)]
#[test]
fn a_failed_lifecycle_says_why_in_the_tools_own_words() {
    let tool = Tool::new(
        "refused",
        "echo 'building the program' >&2\n\
         echo 'Error: the port 502 is in use by another program' >&2\nexit 1",
    );
    let started = tool.lifecycle("start");
    assert_eq!(started["success"], false);
    assert_eq!(
        started["message"],
        "the port 502 is in use by another program"
    );
    assert_eq!(started["told"], true, "its card says it");

    let missing = answer(
        "managedLifecycle",
        json!({
            "lifecycle": "stop", "name": "cell1", "fleetRoot": tool.root,
            "runtime": tool.root.join("not-there"),
        }),
    )
    .expect("an answer");
    assert_eq!(missing["success"], false);
    assert!(
        missing["message"]
            .as_str()
            .is_some_and(|message| message.contains("not-there did not work: ")),
        "{missing}"
    );
}

/// Specification 25 §5.12: the first error of the program that the Simulator was to run stays on its
/// card, and a program without one clears it. Catches a warning taken for the reason, and an error
/// that stays after it was mended.
#[test]
fn the_first_error_of_a_check_is_why_the_simulator_did_not_start() {
    let error = json!({
        "severity": "error", "message": "undefined identifier 'Cuont'",
        "file": "src/main.st", "line": 15, "column": 3,
    });
    let warning = json!({ "severity": "warning", "message": "Speed is never read" });
    let failure =
        first_error(&json!({ "ok": false, "issues": [warning, error, error] })).expect("a failure");
    assert_eq!(failure.reason, "undefined identifier 'Cuont'");
    let place = failure.place.expect("its place");
    assert_eq!((place.file.as_str(), place.line), ("src/main.st", 15));

    let checked = |issues: Value| {
        let check = json!({ "ok": false, "issues": issues });
        answer(
            "simulatorChecked",
            json!({ "project": "/plant", "check": check }),
        )
        .expect("an answer")["told"]
            .clone()
    };
    assert_eq!(checked(json!([warning, error])), true);
    assert_eq!(checked(json!([warning])), false);
}

/// Specification 25 §5.1 and §5.12: Restart stops the runtime and then starts it with its RETAIN
/// values; one that did not stop is not started a second time. Catches a second process beside the
/// first, a Restart that only starts, and one that sets the RETAIN variables back.
#[cfg(unix)]
#[test]
fn a_restart_starts_only_what_stopped() {
    let tool = Tool::new(
        "restart",
        "case $3 in\n\
         stop) echo '{\"status\":\"stopped\"}';;\n\
         start) echo '{\"status\":\"running\"}';;\nesac",
    );
    assert_eq!(tool.lifecycle("restart")["status"], "running");
    assert_eq!(tool.verbs(), ["stop", "start"]);
    let started = |tool: &Tool| {
        let calls = std::fs::read_to_string(tool.root.join("calls")).expect("the calls");
        calls.lines().last().expect("a start").to_owned()
    };
    assert!(
        started(&tool).contains(" --restart warm"),
        "{}",
        started(&tool)
    );
    tool.lifecycle("start");
    assert!(
        !started(&tool).contains("--restart"),
        "a Start is a new one"
    );

    let held = Tool::new(
        "held",
        "echo '{\"status\":\"stopping\",\"message\":\"it is still saving\"}'",
    );
    let answer = held.lifecycle("restart");
    assert_eq!(answer["success"], false);
    assert_eq!(answer["message"], "it is still saving");
    assert_eq!(held.verbs(), ["stop"]);
}

/// A valid `runtime.toml` whose control endpoint is `endpoint`, with the token `t`.
fn runtime_toml(endpoint: &str) -> String {
    format!(
        "[bundle]\nversion = 1\n\n[resource]\nname = \"cell\"\ncycle_interval_ms = 100\n\n\
         [runtime.control]\nendpoint = \"{endpoint}\"\nauth_token = \"t\"\n\n\
         [runtime.log]\nlevel = \"info\"\n\n\
         [runtime.retain]\nmode = \"none\"\nsave_interval_ms = 1000\n\n\
         [runtime.watchdog]\nenabled = false\ntimeout_ms = 5000\naction = \"halt\"\n\n\
         [runtime.fault]\npolicy = \"halt\"\n\n\
         [runtime.mesh]\nenabled = false\nlisten = \"0.0.0.0:5200\"\ntls = false\npublish = []\nsubscribe = {{}}\n"
    )
}

/// The list names each runtime of `fleet.toml` with the state its status reports: `running` when
/// its endpoint answers, `stopped` when nothing answers, and `unavailable` when its status cannot
/// be read (here its project has no `runtime.toml`), never `stopped`. Catches an unreadable status
/// shown as stopped, which enables a Start that cannot work.
#[test]
fn the_managed_runtimes_with_their_states() {
    let root = temp_root("list");
    let runtime = FakeRuntime::answering(json!({ "state": "running" }));
    let (_held_stopped, stopped) = closed_endpoint();
    for (name, endpoint) in [
        ("cell1", runtime.endpoint.as_str()),
        ("cell2", stopped.as_str()),
    ] {
        std::fs::create_dir_all(root.join(name)).expect("a project");
        std::fs::write(root.join(name).join("runtime.toml"), runtime_toml(endpoint))
            .expect("runtime.toml");
    }
    let (_held_unread, unread) = closed_endpoint();
    std::fs::write(
        root.join("fleet.toml"),
        format!(
            "[[runtime]]\nname = \"cell1\"\npath = \"cell1\"\ncontrol_endpoint = \"{}\"\nweb_port = 18081\n\n\
             [[runtime]]\nname = \"cell2\"\npath = \"cell2\"\ncontrol_endpoint = \"{}\"\nweb_port = 18082\n\n\
             [[runtime]]\nname = \"cell3\"\npath = \"cell3\"\ncontrol_endpoint = \"{}\"\nweb_port = 18083\n",
            runtime.endpoint, stopped, unread
        ),
    )
    .expect("fleet.toml");
    let answer = answer("managed", json!({ "fleetRoot": root })).expect("an answer");
    let runtimes = answer["runtimes"].as_array().expect("runtimes").clone();
    let state = |name: &str| {
        runtimes
            .iter()
            .find(|runtime| runtime["name"] == name)
            .map(|runtime| runtime["state"].clone())
    };
    assert_eq!(state("cell1"), Some(json!("running")), "{answer}");
    assert_eq!(state("cell2"), Some(json!("stopped")), "{answer}");
    assert_eq!(state("cell3"), Some(json!("unavailable")), "{answer}");
    assert_eq!(runtimes[0]["label"], "cell1 (this computer)");
    assert_eq!(runtimes[0]["controlEndpoint"], runtime.endpoint);
    assert_eq!(
        runtimes[0]["projectPath"],
        root.join("cell1").display().to_string()
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// A fleet root whose manifest cannot be read has no managed runtimes and says why. Catches a
/// broken manifest that fails the sidebar's whole refresh.
#[test]
fn an_unreadable_manifest_lists_none() {
    let root = temp_root("broken");
    std::fs::write(root.join("fleet.toml"), "[[runtime]\nname = ").expect("fleet.toml");
    let answer = answer("managed", json!({ "fleetRoot": root })).expect("an answer");
    assert_eq!(answer["runtimes"], json!([]));
    assert!(answer["problem"]
        .as_str()
        .is_some_and(|problem| !problem.is_empty()));
    let _ = std::fs::remove_dir_all(&root);
}

/// The logs as readable event summaries (specification 25 §6.5): a record's `data` object gives the
/// level, the event and the details in the record's order, `ts` left out; a record without `data`
/// is read whole; a line that is no record stays as it is, and empty lines at the end are left out;
/// no logs say so, and logs that cannot be read say why. Catches raw JSON records in the output, details in another order than the runtime
/// wrote them, and an empty log shown for one that could not be read.
#[cfg(unix)]
#[test]
fn the_logs_are_readable_event_summaries() {
    let tool = Tool::new(
        "logs",
        r#"cat <<'END'
{"ts":1,"data":{"level":"warn","event":"io.retry","zeta":2,"alpha":"x","nested":{"b":1,"a":[1,2]}}}
{"level":"error","event":"scan.fault","code":"IndexOutOfBounds","ts":"t"}
{"data":{"value":null,"ok":true}}
END
printf 'plain text line  \n\n'"#,
    );
    assert_eq!(
        tool.logs().expect("the logs")["text"],
        "[warn] io.retry zeta=2 alpha=x nested={\"b\":1,\"a\":[1,2]}\n\
         [error] scan.fault code=IndexOutOfBounds\n\
         [info] runtime value=null ok=true\n\
         plain text line\n"
    );
    let empty = Tool::new("no-logs", "exit 0");
    assert_eq!(
        empty.logs().expect("no logs")["text"],
        "No logs available for cell1.\n"
    );
    let failed = Tool::new("bad-logs", "echo 'Error: no runtime cell1' >&2\nexit 1");
    assert_eq!(failed.logs(), Err("no runtime cell1".to_owned()));
}

fn stop_ends(stopped_endpoint: &str, stopped_label: &str, attached: Value) -> bool {
    answer(
        "managedStopEndsSession",
        json!({
            "stoppedEndpoint": stopped_endpoint,
            "stoppedLabel": stopped_label,
            "attached": attached,
        }),
    )
    .expect("an answer")["ends"]
        .as_bool()
        .expect("a boolean")
}

/// Specification 25 §5.1: stopping a managed runtime ends the session the extension holds with
/// that runtime, which it knows by the control endpoint (spaces aside) or by the runtime's name,
/// and only an online, connected session. Catches a Stop that leaves a dead session attached, one
/// that ends a session with another runtime, a blank endpoint or name that matches a blank one,
/// and a simulator session ended by a managed Stop.
#[test]
fn a_managed_stop_ends_only_the_session_with_that_runtime() {
    let connected = |endpoint: &str, label: &str| json!({ "mode": "online", "state": "connected", "endpoint": endpoint, "label": label });
    let tcp = "tcp://127.0.0.1:5680";
    assert!(stop_ends(tcp, "", connected(" tcp://127.0.0.1:5680 ", "")));
    assert!(stop_ends(
        "",
        "line-1",
        connected("tcp://10.0.0.2:5680", "line-1")
    ));
    assert!(!stop_ends(
        tcp,
        "line-1",
        connected("tcp://10.0.0.2:5680", "line-2")
    ));
    assert!(!stop_ends("", "", connected("", "")));
    assert!(!stop_ends(
        tcp,
        "",
        json!({ "mode": "simulate", "state": "connected", "endpoint": tcp })
    ));
    assert!(!stop_ends(
        tcp,
        "",
        json!({ "mode": "online", "state": "disconnected", "endpoint": tcp })
    ));
}
