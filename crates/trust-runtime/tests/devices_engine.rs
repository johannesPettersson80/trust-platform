//! The Devices & Connections engine against a real `trust-runtime` (specification 25 §5): the
//! panel shows a started project's runtime with its connections, a saved connection appears in the
//! next view, and the card of a managed runtime follows its process.

use std::fs;
use std::io::Read;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use trust_devices::actions::{fleet_lifecycle, lifecycle_reached, FleetStep};
use trust_devices::engine::DevicesEngine;
use trust_devices::request::{
    ActOp, ActRequest, GatherMode, HostFacts, HostSettings, RunMode, Token, ViewOptions,
    ViewRequest,
};
use trust_devices::view::types::{DevicesView, OperationDone, Runtime, Tone};

/// The deadline of one fleet command.
const FLEET_DEADLINE: Duration = Duration::from_secs(30);
/// How long a test polls the panel for what it waits for.
const POLL_DEADLINE: Duration = Duration::from_secs(30);
/// How often a test polls the panel, as the extension does within its `next_refresh_ms`.
const POLL_PAUSE: Duration = Duration::from_millis(50);
/// The session of the panel the tests drive.
const SESSION: &str = "dc-it";

static FOLDER_SEQUENCE: AtomicU64 = AtomicU64::new(1);

/// A folder of its own under the system's temporary folder, removed when it is dropped.
struct TempFolder(PathBuf);

impl TempFolder {
    /// A folder that does not exist yet.
    fn new(label: &str) -> Self {
        let root = trust_test_support::unique_temp_path(&format!(
            "trust-devices-engine-{label}-{}-{}",
            std::process::id(),
            FOLDER_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).expect("create the test's folder");
        Self(root)
    }

    /// The folder's path.
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Stops a managed runtime and removes its fleet root when a test ends.
struct FleetCleanup {
    root: PathBuf,
}

impl Drop for FleetCleanup {
    fn drop(&mut self) {
        let _ = run_fleet(&self.root, &["runtime", "stop", "--name", CELL]);
    }
}

/// The managed runtime of the lifecycle tests.
const CELL: &str = "cell";

/// The `trust-runtime` executable that Cargo builds for these tests.
fn trust_runtime() -> PathBuf {
    PathBuf::from(
        std::env::var_os("CARGO_BIN_EXE_trust-runtime")
            .expect("Cargo must provide trust-runtime while executing integration tests"),
    )
}

/// A loopback port that was free a moment ago. Another socket can take it before the managed
/// runtime binds it, so a start with it may find it taken ([`found_a_port_taken`]).
// port-retry-ok: both start tests start again on fresh ports when one was taken.
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("bind an ephemeral loopback port")
        .local_addr()
        .expect("read the ephemeral address")
        .port()
}

/// `trust-runtime fleet … --fleet-root <root> --json`, within [`FLEET_DEADLINE`].
fn run_fleet(root: &Path, args: &[&str]) -> Output {
    let mut child = Command::new(trust_runtime())
        .arg("fleet")
        .args(args)
        .arg("--fleet-root")
        .arg(root)
        .arg("--json")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn the fleet command");
    // The pipes are read beside the wait: a runtime that the command started must not hold them,
    // as it would on Windows if it inherited them, and the test then fails instead of waiting.
    let stdout = read_to_end_on_a_thread(child.stdout.take());
    let stderr = read_to_end_on_a_thread(child.stderr.take());
    let deadline = Instant::now() + FLEET_DEADLINE;
    let status = loop {
        if let Some(status) = child.try_wait().expect("inspect the fleet command") {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "the fleet command {args:?} did not finish"
        );
        thread::sleep(Duration::from_millis(20));
    };
    let output_ends = |pipe: mpsc::Receiver<Vec<u8>>| {
        pipe.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| {
            panic!("the output of the fleet command {args:?} stayed open after it ended: a process it started holds its pipes")
        })
    };
    Output {
        status,
        stdout: output_ends(stdout),
        stderr: output_ends(stderr),
    }
}

/// Reads `pipe` to its end on a thread of its own and sends what it read.
fn read_to_end_on_a_thread(pipe: Option<impl Read + Send + 'static>) -> mpsc::Receiver<Vec<u8>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        let _ = sender.send(bytes);
    });
    receiver
}

/// Fails with the command's output when it did not succeed.
fn assert_success(output: &Output, operation: &str) {
    assert!(
        output.status.success(),
        "{operation} failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Scaffolds the managed runtime [`CELL`] of `root` with a free control and web port, and answers
/// its control endpoint.
fn scaffold_runtime(root: &Path) -> String {
    let control = free_port();
    let mut web = free_port();
    while web == control {
        web = free_port();
    }
    let added = run_fleet(
        root,
        &[
            "runtime",
            "add",
            "--name",
            CELL,
            "--template",
            "simulate",
            "--control-port",
            &control.to_string(),
            "--web-port",
            &web.to_string(),
        ],
    );
    assert_success(&added, "fleet runtime add");
    let added: Value = serde_json::from_slice(&added.stdout).expect("parse the add answer");
    added
        .get("control_endpoint")
        .and_then(Value::as_str)
        .expect("the added runtime's control endpoint")
        .to_owned()
}

/// The most starts of the managed runtime, each in a fresh folder with two fresh ports, before a
/// port found taken fails the test.
const START_ATTEMPTS: usize = 5;

/// Whether the managed runtime [`CELL`] of `root` found one of its ports taken: its log reports a
/// bind that failed on an address in use. Specification 22: the test may then try again with
/// other ports, and after no other failure.
fn found_a_port_taken(root: &Path) -> bool {
    let logs = run_fleet(root, &["runtime", "logs", "--name", CELL, "--lines", "50"]);
    serde_json::from_slice::<Value>(&logs.stdout)
        .ok()
        .and_then(|logs| logs.get("lines").and_then(Value::as_array).cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_str)
        .any(trust_test_support::reports_a_taken_port)
}

/// Waits until the managed runtime [`CELL`] answers `running`.
fn wait_until_running(root: &Path) {
    let deadline = Instant::now() + FLEET_DEADLINE;
    loop {
        let status = run_fleet(root, &["runtime", "status", "--name", CELL]);
        assert_success(&status, "fleet runtime status");
        let status: Value = serde_json::from_slice(&status.stdout).expect("parse the status");
        if status.get("status").and_then(Value::as_str) == Some("running") {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the managed runtime did not reach running: {status}"
        );
        thread::sleep(Duration::from_millis(100));
    }
}

/// One view request of `session` with the number `seq`, as the extension sends it: the workspace
/// folders it has open, and the project the user chose among them.
fn view_request(
    session: &str,
    seq: u64,
    gather: GatherMode,
    folders: &[PathBuf],
    project: Option<&Path>,
    host: &HostFacts,
) -> ViewRequest {
    ViewRequest {
        session: session.to_owned(),
        seq,
        gather,
        project: project.map(Path::to_path_buf),
        workspace_folders: folders.to_vec(),
        view: ViewOptions::default(),
        host: host.clone(),
    }
}

/// Polls the panel as the extension does (design §1.5) until `ready`, and answers that view.
fn poll_until(
    engine: &DevicesEngine,
    session: &str,
    folders: &[PathBuf],
    project: Option<&Path>,
    host: &HostFacts,
    what: &str,
    ready: impl Fn(&DevicesView) -> bool,
) -> DevicesView {
    let deadline = Instant::now() + POLL_DEADLINE;
    let mut seq = 1;
    loop {
        let gather = if seq == 1 {
            GatherMode::Now
        } else {
            GatherMode::Auto
        };
        let reply = engine.view(view_request(session, seq, gather, folders, project, host));
        assert!(
            reply.error.is_none(),
            "the panel answered {:?}",
            reply.error
        );
        let view = reply.view.expect("every answered request holds a view");
        if ready(&view) {
            return view;
        }
        if Instant::now() >= deadline {
            let drawn = serde_json::to_string(&view).unwrap_or_default();
            let shown: String = drawn.chars().take(6000).collect();
            panic!("the panel did not show {what}; its last view: {shown}");
        }
        seq += 1;
        thread::sleep(POLL_PAUSE);
    }
}

/// Every runtime of `view`, in the order it shows them.
fn runtimes(view: &DevicesView) -> impl Iterator<Item = &Runtime> {
    view.computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
}

/// The one runtime card of a view of one project: the simulator that runs the project in simulate
/// mode, which shows as `Simulator` whatever its resource is called (specification 25 §5.6).
fn sole_runtime(view: &DevicesView) -> &Runtime {
    let mut shown = runtimes(view);
    let runtime = shown.next().expect("the project's runtime card");
    assert!(shown.next().is_none(), "one project shows one runtime card");
    runtime
}

/// The result of the operation `operation`, delivered once in a later view's `operations_done`
/// (design §1.4.1). The panel goes on showing the same `project` while the operation runs.
fn operation_result(
    engine: &DevicesEngine,
    session: &str,
    folders: &[PathBuf],
    project: Option<&Path>,
    host: &HostFacts,
    operation: &str,
) -> (OperationDone, DevicesView) {
    let deadline = Instant::now() + POLL_DEADLINE;
    let mut seq = 1;
    loop {
        let reply = engine.view(view_request(
            session,
            seq,
            GatherMode::Cached,
            folders,
            project,
            host,
        ));
        assert!(
            reply.error.is_none(),
            "the panel answered {:?}",
            reply.error
        );
        if let Some(done) = reply
            .operations_done
            .into_iter()
            .find(|done| done.operation == operation)
        {
            return (done, reply.view.expect("a view"));
        }
        assert!(
            Instant::now() < deadline,
            "the operation {operation} reported its result"
        );
        seq += 1;
        thread::sleep(POLL_PAUSE);
    }
}

#[test]
fn view_shows_a_started_project_runtime_with_its_connections() {
    // Design §4.3 B9: "a real `trust-runtime` through `CARGO_BIN_EXE_trust-runtime`, as
    // `tests/fleet_lifecycle_command.rs` starts one", and design §1.5: the first view of a session
    // is the loading shell, and the next polls get the gather. A wrong implementation waits for the
    // gather inside the answer, or never asks the runtime at all.
    let mut attempts = 0;
    let (folder, _cleanup, endpoint) = loop {
        attempts += 1;
        let folder = TempFolder::new("started-runtime");
        let cleanup = FleetCleanup {
            root: folder.path().to_path_buf(),
        };
        let endpoint = scaffold_runtime(folder.path());
        let started = run_fleet(folder.path(), &["runtime", "start", "--name", CELL]);
        if started.status.success() {
            break (folder, cleanup, endpoint);
        }
        if !found_a_port_taken(folder.path()) {
            assert_success(&started, "fleet runtime start");
        }
        assert!(
            attempts < START_ATTEMPTS,
            "{START_ATTEMPTS} starts each found a port of the runtime taken"
        );
    };
    let root = folder.path();
    wait_until_running(root);

    let project = root.join(CELL);
    let token = trust_runtime::config::fleet_manifest::read_control_auth_token(&project)
        .expect("read the runtime's auth token")
        .expect("the runtime needs a token on its TCP endpoint");
    let mut host = HostFacts {
        settings: HostSettings {
            mode: RunMode::Online,
            control_endpoint: endpoint.clone(),
            ..HostSettings::default()
        },
        ..HostFacts::default()
    };
    host.tokens.insert(endpoint, Token::new(token));
    let engine = DevicesEngine::new();

    let folders = vec![root.to_path_buf()];
    let first = engine.view(view_request(
        SESSION,
        1,
        GatherMode::Now,
        &folders,
        Some(project.as_path()),
        &host,
    ));
    assert_eq!(
        first.next_refresh_ms,
        trust_devices::engine::WAITING_REFRESH_MS,
        "the first view of a session is the loading shell"
    );

    let view = poll_until(
        &engine,
        SESSION,
        &folders,
        Some(project.as_path()),
        &host,
        "the started runtime with its connections",
        |view| runtimes(view).any(|runtime| !runtime.connections.is_empty()),
    );
    let runtime = runtimes(&view)
        .find(|runtime| !runtime.connections.is_empty())
        .expect("the runtime with its connections");
    assert!(
        runtime.answers,
        "the project's runtime answered its status: {runtime:?}"
    );
    assert_eq!(runtime.state.tone, Tone::Ok);
    assert!(
        runtime
            .connections
            .iter()
            .any(|connection| connection.protocol == "simulated"),
        "the started runtime shows its simulated I/O: {:?}",
        runtime.connections
    );
}

#[test]
fn save_then_view_shows_the_new_connection() {
    // Specification 25 §5.14: "`Save` writes to the runtime chosen in the form"; the open
    // project's own runtime is written in process into the project's files (design §4.3 B7), and
    // the next view reads the changed file (design §1.5). A wrong implementation reuses the cached
    // topology, so the panel never shows the saved connection.
    let folder = TempFolder::new("saved-connection");
    let project = folder.path().join("line");
    fs::create_dir_all(&project).expect("create the project's folder");
    fs::write(project.join("runtime.toml"), runtime_toml("line")).expect("write runtime.toml");
    let host = HostFacts::default();
    let engine = DevicesEngine::new();

    let folders = vec![folder.path().to_path_buf()];
    let before = poll_until(
        &engine,
        SESSION,
        &folders,
        Some(project.as_path()),
        &host,
        "the project's runtime card with its connections",
        // The loading shell draws a placeholder card without connections; the gathered card has
        // the Discovery and Web connections of the project (design §1.5).
        |view| runtimes(view).any(|runtime| !runtime.connections.is_empty()),
    );
    let runtime = sole_runtime(&before);
    assert!(
        !runtime
            .connections
            .iter()
            .any(|connection| connection.protocol == "modbus_tcp"),
        "the project configures no modbus_tcp connection yet: {:?}",
        runtime.connections
    );
    let id = runtime.id.as_str().to_owned();

    let form = format!("modbus_tcp@{id}");
    let mut values = Map::new();
    values.insert("address".to_owned(), json!("10.0.0.9:502"));
    values.insert("unit_id".to_owned(), json!(1));
    let saved = engine.act(&ActRequest {
        wait: false,
        session: SESSION.to_owned(),
        op: ActOp {
            action: "connection.save".to_owned(),
            payload: json!({
                "form": form,
                "protocol": "modbus_tcp",
                "runtime": id,
            }),
        },
        values,
        project: Some(project.clone()),
        host: host.clone(),
    });
    assert!(saved.ok, "the save is accepted: {saved:?}");
    let saved_notice = match saved.pending.as_ref() {
        // A save that runs past the panel's wait reports its result in a later view (design §1.5).
        Some(pending) => {
            let (done, _) = operation_result(
                &engine,
                SESSION,
                &folders,
                Some(project.as_path()),
                &host,
                &pending.operation,
            );
            done.notice
        }
        None => saved.notice.clone(),
    };
    let io = fs::read_to_string(project.join("io.toml")).expect("the io.toml was written");
    assert!(io.contains("10.0.0.9:502"), "{io}");

    let after = poll_until(
        &engine,
        SESSION,
        &folders,
        Some(project.as_path()),
        &host,
        "the saved modbus_tcp connection of the project's runtime",
        |view| {
            runtimes(view)
                .flat_map(|runtime| &runtime.connections)
                .any(|connection| connection.protocol == "modbus_tcp")
        },
    );
    let connection = sole_runtime(&after)
        .connections
        .iter()
        .find(|connection| connection.protocol == "modbus_tcp")
        .expect("the saved connection");
    assert_eq!(connection.protocol_name, "Modbus TCP");
    // The form is closed, so the message stands in the panel of what was saved (specification 25
    // §5.9). Catches a message that stands in the closed form or at another item.
    let panel = format!("inspector:{}", connection.id.as_str());
    assert_eq!(
        saved_notice.as_ref().map(|notice| notice.pane.as_str()),
        Some(panel.as_str())
    );
}

/// The card of the managed runtime [`CELL`] in `view`.
fn cell(view: &DevicesView) -> Option<&Runtime> {
    runtimes(view).find(|runtime| runtime.name == CELL)
}

/// Specification 25 §5.1 and §5.12: a runtime that this computer manages is on the canvas beside
/// the Simulator, stopped or running, and its card has `Stop` or `Start` accordingly (§5.5). The
/// lifecycle runs the installed `trust-runtime`. Catches a card that does not follow the process,
/// a start that reports a state it did not reach, and a runtime that is drawn as a project of its
/// own beside its card.
#[test]
fn a_managed_runtime_follows_its_process_on_the_canvas() {
    let executable = trust_runtime();
    let mut attempts = 0;
    let (folder, _cleanup, started) = loop {
        attempts += 1;
        let folder = TempFolder::new("managed-lifecycle");
        let cleanup = FleetCleanup {
            root: folder.path().to_path_buf(),
        };
        fs::write(folder.path().join("runtime.toml"), runtime_toml("line"))
            .expect("write the project's runtime.toml");
        let _ = scaffold_runtime(folder.path());
        let started = fleet_lifecycle(&executable, folder.path(), FleetStep::Start, CELL)
            .expect("the tool answers a start");
        if lifecycle_reached(true, status_of(&started)) || !found_a_port_taken(folder.path()) {
            break (folder, cleanup, started);
        }
        assert!(
            attempts < START_ATTEMPTS,
            "{START_ATTEMPTS} starts each found a port of the runtime taken"
        );
    };
    assert!(lifecycle_reached(true, status_of(&started)), "{started}");

    let root = folder.path();
    let folders = vec![root.to_path_buf()];
    let engine = DevicesEngine::new();
    let host = HostFacts {
        runtime_executable: Some(executable.clone()),
        ..HostFacts::default()
    };
    let shows = |word: &'static str| {
        poll_until(
            &engine,
            SESSION,
            &folders,
            Some(root),
            &host,
            word,
            move |view| cell(view).is_some_and(|cell| cell.state.word == word),
        )
    };
    let button = |view: &DevicesView| {
        let next = cell(view).and_then(|cell| cell.next.as_ref());
        next.map(|next| next.id.clone())
    };
    let running = shows("Running");
    assert_eq!(button(&running).as_deref(), Some("stop"));
    assert_eq!(
        runtimes(&running)
            .map(|runtime| runtime.name.as_str())
            .collect::<Vec<_>>(),
        ["Simulator", CELL]
    );

    let stopped =
        fleet_lifecycle(&executable, root, FleetStep::Stop, CELL).expect("the tool answers a stop");
    assert!(lifecycle_reached(false, status_of(&stopped)), "{stopped}");
    let stopped = shows("Stopped");
    assert_eq!(button(&stopped).as_deref(), Some("start"));
}

/// The state that a lifecycle answer of the tool reached.
fn status_of(answer: &Value) -> &str {
    answer
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// A `runtime.toml` of the resource `line` on a local socket, as the panel's own tests write it.
fn runtime_toml(name: &str) -> String {
    format!(
        r#"[bundle]
version = 1

[resource]
name = "{name}"
cycle_interval_ms = 100

[runtime.control]
endpoint = "unix:///tmp/trust-devices-engine-{name}.sock"
mode = "production"
debug_enabled = false

[runtime.log]
level = "info"

[runtime.retain]
mode = "none"
save_interval_ms = 1000

[runtime.watchdog]
enabled = false
timeout_ms = 5000
action = "halt"

[runtime.fault]
policy = "halt"
"#
    )
}
