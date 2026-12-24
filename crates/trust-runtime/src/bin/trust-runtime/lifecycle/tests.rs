//! The managed fleet's lifecycle tests: status, the control token, logs, start and its PID
//! file, and the cleanup of a started child (specification 11 §6.8.3). The stop confirmation's
//! tests are in `stop_confirmation_tests.rs`.

use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use toml_edit::DocumentMut;

use crate::cli::FleetRuntimeTemplateArg;

use super::super::add_runtime;
use super::*;

#[test]
fn fleet_runtime_status_reports_stopped_when_endpoint_unreachable() {
    let root = temp_dir("fleet-runtime-status-stopped");
    add_runtime(&root, "cell", FleetRuntimeTemplateArg::Simulate, None, None).expect("add runtime");
    let refused = trust_test_support::refused_loopback_port();
    point_control_endpoint(&root, "cell", refused.port());

    let status = status_runtime(&root, "cell").expect("status runtime");
    assert_eq!(status.name, "cell");
    assert_eq!(status.status, "stopped");
    assert!(status.control_status.is_none());
    assert!(
        status.message.contains("not reachable"),
        "status should explain stopped/unreachable state: {}",
        status.message
    );
    assert!(
        !root.join(".trust-runtime").exists(),
        "read-only status must not create lifecycle state"
    );

    fs::remove_dir_all(root).ok();
}

#[test]
fn fleet_runtime_status_rejects_malformed_runtime_auth_config() {
    let root = temp_dir("fleet-runtime-status-invalid-auth");
    add_runtime(&root, "cell", FleetRuntimeTemplateArg::Simulate, None, None).expect("add runtime");
    let valid_runtime_text =
        fs::read_to_string(root.join("cell/runtime.toml")).expect("read valid runtime config");
    fs::write(root.join("cell/runtime.toml"), "not valid TOML = [")
        .expect("corrupt runtime config");

    let error = status_runtime(&root, "cell")
        .expect_err("invalid runtime auth config must not report stopped");

    assert!(
        error.to_string().contains("failed to parse"),
        "unexpected error: {error:#}"
    );

    fs::write(
        root.join("cell/runtime.toml"),
        "[runtime.control]\nauth_token = 42\n",
    )
    .expect("write non-string runtime auth config");
    let error = status_runtime(&root, "cell")
        .expect_err("non-string runtime auth token must not report stopped");
    assert!(
        error
            .to_string()
            .contains("runtime.control.auth_token must be a string"),
        "unexpected error: {error:#}"
    );

    let mut blank_token = valid_runtime_text
        .parse::<DocumentMut>()
        .expect("parse valid runtime config");
    blank_token["runtime"]["control"]["auth_token"] = toml_edit::value("  ");
    fs::write(root.join("cell/runtime.toml"), blank_token.to_string())
        .expect("write blank runtime auth token");
    let error = status_runtime(&root, "cell")
        .expect_err("blank runtime auth token must not report stopped");
    assert!(
        format!("{error:#}").contains("auth_token"),
        "unexpected error: {error:#}"
    );

    let mut missing_token = valid_runtime_text
        .parse::<DocumentMut>()
        .expect("parse valid runtime config");
    missing_token["runtime"]["control"]
        .as_table_mut()
        .expect("runtime control table")
        .remove("auth_token");
    fs::write(root.join("cell/runtime.toml"), missing_token.to_string())
        .expect("write missing runtime auth token");
    let error =
        status_runtime(&root, "cell").expect_err("missing TCP auth token must not report stopped");
    assert!(
        format!("{error:#}").contains("auth_token"),
        "unexpected error: {error:#}"
    );

    fs::remove_file(root.join("cell/runtime.toml")).expect("remove runtime auth config");
    let error = status_runtime(&root, "cell")
        .expect_err("missing runtime auth config must not report stopped");
    assert!(
        error.to_string().contains("failed to read"),
        "unexpected error: {error:#}"
    );
    fs::remove_dir_all(root).ok();
}

#[test]
fn fleet_runtime_auth_reader_matches_runtime_token_normalization() {
    let root = temp_dir("fleet-runtime-auth-normalization");
    add_runtime(&root, "cell", FleetRuntimeTemplateArg::Simulate, None, None).expect("add runtime");
    let runtime_path = root.join("cell/runtime.toml");
    let mut runtime = fs::read_to_string(&runtime_path)
        .expect("read runtime config")
        .parse::<DocumentMut>()
        .expect("parse runtime config");
    runtime["runtime"]["control"]["auth_token"] = toml_edit::value("  padded-token  ");
    fs::write(&runtime_path, runtime.to_string()).expect("write padded auth token");

    let token = read_control_auth_token(&root.join("cell")).expect("read normalized auth token");

    assert_eq!(token.as_deref(), Some("padded-token"));
    fs::remove_dir_all(root).ok();
}

#[test]
fn fleet_runtime_status_rejects_a_connected_control_error() {
    let root = temp_dir("fleet-runtime-status-control-error");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind fake control endpoint");
    let port = listener
        .local_addr()
        .expect("control listener address")
        .port();
    add_runtime(&root, "cell", FleetRuntimeTemplateArg::Simulate, None, None).expect("add runtime");
    point_control_endpoint(&root, "cell", port);
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept status request");
        let mut request = String::new();
        BufReader::new(stream.try_clone().expect("clone fake stream"))
            .read_line(&mut request)
            .expect("read status request");
        writeln!(
            stream,
            "{}",
            serde_json::json!({"id": 1, "ok": false, "error": "unauthorized"})
        )
        .expect("write rejected response");
    });

    let error = status_runtime(&root, "cell")
        .expect_err("connected rejection must not be flattened to stopped");
    server.join().expect("join fake control server");

    assert!(
        error.to_string().contains("unauthorized"),
        "unexpected error: {error:#}"
    );
    fs::remove_dir_all(root).ok();
}

#[test]
fn fleet_runtime_logs_return_requested_tail() {
    let root = temp_dir("fleet-runtime-logs");
    add_runtime(&root, "cell", FleetRuntimeTemplateArg::Simulate, None, None).expect("add runtime");
    let paths = lifecycle_paths(&root, "cell");
    fs::create_dir_all(&paths.dir).expect("create lifecycle state directory");
    fs::write(&paths.log, "one\ntwo\nthree\n").expect("write log");

    let logs = runtime_logs(&root, "cell", 2).expect("runtime logs");
    assert_eq!(logs.lines, vec!["two".to_string(), "three".to_string()]);

    fs::remove_dir_all(root).ok();
}

#[test]
fn missing_runtime_logs_are_empty_without_creating_state() {
    let root = temp_dir("fleet-runtime-logs-missing");
    add_runtime(&root, "cell", FleetRuntimeTemplateArg::Simulate, None, None).expect("add runtime");

    let logs = runtime_logs(&root, "cell", 10).expect("read absent logs");

    assert!(logs.lines.is_empty());
    assert!(
        !root.join(".trust-runtime").exists(),
        "read-only logs must not create lifecycle state"
    );
    fs::remove_dir_all(root).ok();
}

#[test]
fn fleet_runtime_status_uses_endpoint_evidence_not_a_stale_pid() {
    let root = temp_dir("fleet-runtime-status-stale-pid");
    add_runtime(&root, "cell", FleetRuntimeTemplateArg::Simulate, None, None).expect("add runtime");
    let refused = trust_test_support::refused_loopback_port();
    point_control_endpoint(&root, "cell", refused.port());
    let paths = lifecycle_paths(&root, "cell");
    fs::create_dir_all(&paths.dir).expect("create lifecycle directory");
    fs::write(&paths.pid, "4242").expect("write stale PID");

    let status = status_runtime(&root, "cell").expect("status runtime");

    assert_eq!(status.status, "stopped");
    assert_eq!(status.pid, Some(4242));
    assert!(status.control_status.is_none());
    fs::remove_dir_all(root).ok();
}

#[test]
fn fleet_runtime_start_removes_pid_when_child_exits_before_ready() {
    let root = temp_dir("fleet-runtime-start-early-exit");
    add_runtime(&root, "cell", FleetRuntimeTemplateArg::Simulate, None, None).expect("add runtime");

    let answer = start_runtime(&root, "cell", "cold").expect("a start that failed is an answer");

    assert_eq!(answer.status, "stopped");
    // The test program is no runtime: it refuses the arguments and says so as a runtime does.
    let failure = answer.failure.expect("why it did not start");
    assert_eq!(answer.message, failure.reason);
    assert!(!failure.reason.is_empty());
    assert!(
        !lifecycle_paths(&root, "cell").pid.exists(),
        "early child exit must remove the PID file"
    );
    fs::remove_dir_all(root).ok();
}

/// Catches a start whose reason is only `exited`, while the runtime said why in its log, and a
/// reason of an earlier start.
#[test]
fn a_runtime_that_ends_at_once_says_why() {
    let root = temp_dir("fleet-runtime-why");
    fs::create_dir_all(&root).expect("a folder");
    let log = root.join("cell.log");
    let earlier = "Error: an earlier start\n";
    fs::write(
        &log,
        format!("{earlier}starting\nError: invalid config: Speed is no variable\nTip: check it\n"),
    )
    .expect("the log");
    let logged = u64::try_from(earlier.len()).expect("its length");
    assert_eq!(
        last_error(&log, logged).as_deref(),
        Some("invalid config: Speed is no variable")
    );
    let end = fs::metadata(&log).expect("the log").len();
    assert_eq!(last_error(&log, end), None);
    fs::remove_dir_all(root).ok();
}

/// Specification 11 §6.8.3: a program that does not compile is named with the place of its first
/// error, and a port of another program with a free one. Catches `failed to build <folder>`, which
/// leaves the user to find the error, and a runtime process that dies on the port.
#[test]
fn a_start_that_cannot_work_says_what_to_do() {
    let root = temp_dir("fleet-runtime-start-refused");
    add_runtime(&root, "cell", FleetRuntimeTemplateArg::Simulate, None, None).expect("add runtime");
    let source = root.join("cell/src/main.st");
    let text = fs::read_to_string(&source).expect("the program");
    let broken = text.replace("Count := Count + 1;", "Cuont := Count + 1;");
    fs::write(&source, broken).expect("a mistyped name");
    let failure = start_runtime(&root, "cell", "cold")
        .expect("a start that failed is an answer")
        .failure
        .expect("why");
    let place = failure.place.expect("the place of the error");
    assert!(place.file.ends_with("main.st"), "{}", place.file);
    assert_eq!(place.line, 12);
    assert!(failure.reason.contains("Cuont"), "{}", failure.reason);

    let other = std::net::TcpListener::bind("127.0.0.1:0").expect("another program");
    let taken = other.local_addr().expect("its address").port();
    point_control_endpoint(&root, "cell", taken);
    let failure = start_runtime(&root, "cell", "cold")
        .expect("a start that failed is an answer")
        .failure
        .expect("why");
    let ports = failure.ports.expect("the port");
    assert_eq!(ports.control.map(|port| port.taken), Some(taken));
    fs::remove_dir_all(root).ok();
}

#[test]
fn fleet_runtime_start_aborts_when_pid_persistence_fails() {
    let root = temp_dir("fleet-runtime-start-pid-failure");
    add_runtime(&root, "cell", FleetRuntimeTemplateArg::Simulate, None, None).expect("add runtime");
    let paths = lifecycle_paths(&root, "cell");
    fs::create_dir_all(&paths.pid).expect("make PID path unwritable as a file");

    let error =
        start_runtime(&root, "cell", "cold").expect_err("PID persistence failure must abort start");

    assert!(
        error.to_string().contains("failed to write"),
        "unexpected error: {error:#}"
    );
    fs::remove_dir_all(root).ok();
}

#[cfg(unix)]
#[test]
fn terminate_started_child_kills_and_reaps_a_live_process() {
    use std::os::unix::process::ExitStatusExt;

    let root = temp_dir("fleet-runtime-terminate-child");
    let pid_path = root.join("child.pid");
    fs::write(&pid_path, "advisory").expect("write advisory PID file");
    // One process without a shell, so the kill leaves no grandchild behind, and with none of the
    // test's pipes, which a process that outlived the test would hold open (W71). It sleeps far
    // longer than the test runs, so only the kill ends it in time.
    let mut child = Command::new("sleep")
        .arg("30")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn live child");
    std::thread::sleep(Duration::from_millis(50));
    assert!(
        child.try_wait().expect("inspect live child").is_none(),
        "fixture child must still be live before cleanup"
    );

    terminate_started_child(&mut child, &pid_path);

    let status = child
        .try_wait()
        .expect("inspect reaped child")
        .expect("cleanup must leave the child terminated and reaped");
    // SIGKILL is signal 9 on every Unix: the child was killed, not waited for until it ended.
    assert_eq!(
        status.signal(),
        Some(9),
        "cleanup must kill the child: {status}"
    );
    assert!(!pid_path.exists(), "cleanup must remove advisory PID state");
    fs::remove_dir_all(root).ok();
}

/// Points the fleet manifest's control endpoint of runtime `name` at `port` on the loopback
/// address: a port that the test already holds, which `add_runtime` would refuse because it
/// checks a requested port by binding it.
fn point_control_endpoint(root: &Path, name: &str, port: u16) {
    let manifest_path = root.join(FLEET_MANIFEST_FILE);
    let mut manifest = fs::read_to_string(&manifest_path)
        .expect("read fleet manifest")
        .parse::<DocumentMut>()
        .expect("parse fleet manifest");
    let runtime = manifest["runtime"]
        .as_array_of_tables_mut()
        .expect("the manifest's runtimes")
        .iter_mut()
        .find(|runtime| runtime.get("name").and_then(toml_edit::Item::as_str) == Some(name))
        .expect("the runtime in the manifest");
    runtime["control_endpoint"] = toml_edit::value(format!("tcp://127.0.0.1:{port}"));
    fs::write(&manifest_path, manifest.to_string()).expect("write fleet manifest");
}

fn temp_dir(prefix: &str) -> PathBuf {
    let root = trust_test_support::unique_temp_path(&format!(
        "{prefix}-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after epoch")
            .as_nanos()
    ));
    fs::create_dir_all(&root).expect("create temp dir");
    root
}
