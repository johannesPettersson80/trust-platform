use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(1);
static COMMAND_SEQUENCE: AtomicU64 = AtomicU64::new(1);

fn temp_dir() -> PathBuf {
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let root = trust_test_support::unique_temp_path(&format!(
        "trust-fleet-lifecycle-{}-{sequence}",
        std::process::id()
    ));
    std::fs::create_dir(&root).expect("create fleet lifecycle test directory");
    root
}

// port-retry-ok: `start_unless_a_port_was_taken` tries fresh ports when one was taken.
fn free_loopback_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("bind ephemeral loopback port")
        .local_addr()
        .expect("read ephemeral address")
        .port()
}

/// Two distinct loopback ports that were free a moment ago. Another socket can take either before
/// the runtime binds it, so a start with them may find one taken ([`start_unless_a_port_was_taken`]).
fn two_free_loopback_ports() -> (u16, u16) {
    let control = free_loopback_port();
    let mut web = free_loopback_port();
    while web == control {
        web = free_loopback_port();
    }
    (control, web)
}

/// The most starts of the managed runtime, each with two fresh ports, before a port found taken
/// fails the test.
const START_ATTEMPTS: usize = 5;

/// Starts the managed runtime `cell` of `root`. Answers `None` when the runtime found one of its
/// ports taken: it then exits before its control endpoint is ready, and its log holds a bind that
/// failed with an address in use. Any other failure fails the test.
fn start_unless_a_port_was_taken(root: &Path) -> Option<Output> {
    let start = run_fleet(root, &["runtime", "start", "--name", "cell"]);
    if start.status.success() {
        return Some(start);
    }
    let logs = run_fleet(
        root,
        &["runtime", "logs", "--name", "cell", "--lines", "50"],
    );
    let lines = serde_json::from_slice::<serde_json::Value>(&logs.stdout)
        .ok()
        .and_then(|logs| {
            logs.get("lines")
                .and_then(serde_json::Value::as_array)
                .cloned()
        })
        .unwrap_or_default()
        .iter()
        .filter_map(serde_json::Value::as_str)
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let port_taken = lines
        .iter()
        .any(|line| trust_test_support::reports_a_taken_port(line));
    assert!(
        port_taken,
        "fleet runtime start failed\nstdout:\n{}\nstderr:\n{}\nruntime log:\n{}",
        String::from_utf8_lossy(&start.stdout),
        String::from_utf8_lossy(&start.stderr),
        lines.join("\n")
    );
    None
}

fn run_fleet(root: &Path, args: &[&str]) -> Output {
    let sequence = COMMAND_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let capture_dir = root.join(".test-command-output");
    std::fs::create_dir_all(&capture_dir).expect("create fleet command capture directory");
    let stdout_path = capture_dir.join(format!("{sequence}.stdout"));
    let stderr_path = capture_dir.join(format!("{sequence}.stderr"));
    let stdout = std::fs::File::create(&stdout_path).expect("create fleet command stdout capture");
    let stderr = std::fs::File::create(&stderr_path).expect("create fleet command stderr capture");
    let mut command = Command::new(
        std::env::var_os("CARGO_BIN_EXE_trust-runtime")
            .expect("Cargo must provide trust-runtime binary while executing integration tests"),
    );
    command
        .arg("fleet")
        .args(args)
        .args(["--fleet-root"])
        .arg(root)
        .arg("--json")
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr));
    let rendered = format!("{command:?}");
    let mut child = command.spawn().expect("spawn fleet command");
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(status) = child.try_wait().expect("inspect fleet command") {
            return Output {
                status,
                stdout: std::fs::read(&stdout_path).expect("read fleet command stdout capture"),
                stderr: std::fs::read(&stderr_path).expect("read fleet command stderr capture"),
            };
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let status = child.wait().expect("reap timed-out fleet command");
            let output = Output {
                status,
                stdout: std::fs::read(&stdout_path).expect("read timed-out fleet stdout capture"),
                stderr: std::fs::read(&stderr_path).expect("read timed-out fleet stderr capture"),
            };
            panic!(
                "fleet command exceeded 15 seconds: {rendered}\nstdout:\n{}\nstderr:\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
            );
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn assert_success(output: &Output, operation: &str) {
    assert!(
        output.status.success(),
        "{operation} failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

struct RuntimeCleanup {
    root: PathBuf,
}

impl Drop for RuntimeCleanup {
    fn drop(&mut self) {
        let _ = run_fleet(&self.root, &["runtime", "stop", "--name", "cell"]);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Adds the managed runtime `cell` to the fleet of `root` with the given ports, and checks the
/// answers of `fleet runtime add` and `fleet list`.
fn add_cell(root: &Path, control_port: u16, web_port: u16) {
    let add = run_fleet(
        root,
        &[
            "runtime",
            "add",
            "--name",
            "cell",
            "--template",
            "simulate",
            "--control-port",
            &control_port.to_string(),
            "--web-port",
            &web_port.to_string(),
        ],
    );
    assert_success(&add, "fleet runtime add");
    let add: serde_json::Value = serde_json::from_slice(&add.stdout).expect("parse add JSON");
    assert_eq!(
        add.get("name").and_then(serde_json::Value::as_str),
        Some("cell")
    );
    let expected_control_endpoint = format!("tcp://127.0.0.1:{control_port}");
    assert_eq!(
        add.get("control_endpoint")
            .and_then(serde_json::Value::as_str),
        Some(expected_control_endpoint.as_str())
    );

    let list = run_fleet(root, &["list"]);
    assert_success(&list, "fleet list");
    let list: serde_json::Value = serde_json::from_slice(&list.stdout).expect("parse list JSON");
    assert_eq!(
        list.get("schema_version")
            .and_then(serde_json::Value::as_u64),
        Some(1)
    );
    let runtimes = list
        .get("runtimes")
        .and_then(serde_json::Value::as_array)
        .expect("fleet list runtimes");
    assert_eq!(runtimes.len(), 1);
    assert_eq!(
        runtimes[0].get("name").and_then(serde_json::Value::as_str),
        Some("cell")
    );
}

#[test]
fn managed_runtime_lifecycle_runs_through_the_shipped_cli() {
    let mut attempts = 0;
    let (root, cleanup, start) = loop {
        attempts += 1;
        let root = temp_dir();
        let cleanup = RuntimeCleanup { root: root.clone() };
        let (control_port, web_port) = two_free_loopback_ports();
        add_cell(&root, control_port, web_port);
        if let Some(start) = start_unless_a_port_was_taken(&root) {
            break (root, cleanup, start);
        }
        assert!(
            attempts < START_ATTEMPTS,
            "{START_ATTEMPTS} starts each found a port of the runtime taken"
        );
    };
    let start: serde_json::Value = serde_json::from_slice(&start.stdout).expect("parse start JSON");
    assert!(matches!(
        start.get("status").and_then(serde_json::Value::as_str),
        Some("running" | "starting")
    ));

    let mut running = None;
    for _ in 0..30 {
        let status = run_fleet(&root, &["runtime", "status", "--name", "cell"]);
        assert_success(&status, "fleet runtime status");
        let status: serde_json::Value =
            serde_json::from_slice(&status.stdout).expect("parse status JSON");
        if status.get("status").and_then(serde_json::Value::as_str) == Some("running") {
            running = Some(status);
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    let running = running.expect("managed runtime becomes reachable");
    assert_eq!(
        running
            .get("schema_version")
            .and_then(serde_json::Value::as_u64),
        Some(1)
    );
    assert!(running
        .get("pid")
        .and_then(serde_json::Value::as_u64)
        .is_some());

    let logs = run_fleet(
        &root,
        &["runtime", "logs", "--name", "cell", "--lines", "5"],
    );
    assert_success(&logs, "fleet runtime logs");
    let logs: serde_json::Value = serde_json::from_slice(&logs.stdout).expect("parse logs JSON");
    assert_eq!(
        logs.get("schema_version")
            .and_then(serde_json::Value::as_u64),
        Some(1)
    );
    assert_eq!(
        logs.get("name").and_then(serde_json::Value::as_str),
        Some("cell")
    );
    assert!(
        logs.get("lines")
            .and_then(serde_json::Value::as_array)
            .is_some(),
        "logs response must contain a JSON line array"
    );

    let stop = run_fleet(&root, &["runtime", "stop", "--name", "cell"]);
    assert_success(&stop, "fleet runtime stop");
    let stop: serde_json::Value = serde_json::from_slice(&stop.stdout).expect("parse stop JSON");
    assert_eq!(
        stop.get("status").and_then(serde_json::Value::as_str),
        Some("stopped")
    );
    assert!(
        !root.join(".trust-runtime/cell.pid").exists(),
        "confirmed stop removes the advisory PID file"
    );

    drop(cleanup);
}

/// `fleet runtime add` writes the new runtime's `[[runtime]]` entry after the last entry of
/// `fleet.toml` and keeps every other line, entry and comment as it is written (specification 11
/// §6.8.3): the file's first line, the comment above an entry's heading, the comment after a value.
/// The new entry goes last although its name sorts first. Wrong behaviour caught: the manifest
/// written again from its values, which dropped its comments and sorted its runtimes, as `fleet
/// runtime add` did until G587 C2, or a new first entry that pushes the file's first line down.
#[test]
fn adding_a_runtime_keeps_the_manifests_lines_and_entries() {
    let root = temp_dir();
    let manifest = "## fleet.toml: the runtimes that this fleet root manages. Reference: \
                    https://example.invalid/fleet-toml/\n\
                    # The line's second cell, registered by hand.\n\
                    [[runtime]]\n\
                    name = \"cell-b\"\n\
                    path = \"cell-b\"\n\
                    control_endpoint = \"tcp://127.0.0.1:19001\" # its own port\n\
                    web_port = 19002\n";
    std::fs::write(root.join("fleet.toml"), manifest).expect("write fleet.toml");
    let (control_port, web_port) = two_free_loopback_ports();
    let add = run_fleet(
        &root,
        &[
            "runtime",
            "add",
            "--name",
            "cell-a",
            "--template",
            "simulate",
            "--control-port",
            &control_port.to_string(),
            "--web-port",
            &web_port.to_string(),
        ],
    );
    assert_success(&add, "fleet runtime add");
    let written = std::fs::read_to_string(root.join("fleet.toml")).expect("read fleet.toml");
    assert_eq!(
        written,
        format!(
            "{manifest}\n[[runtime]]\nname = \"cell-a\"\npath = \"cell-a\"\n\
             control_endpoint = \"tcp://127.0.0.1:{control_port}\"\nweb_port = {web_port}\n"
        )
    );
    let _ = std::fs::remove_dir_all(&root);
}
