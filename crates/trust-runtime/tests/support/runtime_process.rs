//! Shared harness for the `ctl` workflow tests. It runs the real `trust-runtime` binary on a
//! private copy of an example project, so no test writes into the repository and the control
//! endpoint is a real TCP socket. The control endpoint is `tcp://127.0.0.1:0`: the runtime binds a
//! free port and publishes it in the copy's endpoint file, where `ctl` and this harness find it
//! (specification 11, section 6.8.0a), so no other process can take it first; a program store's
//! runtime keeps that file in the store folder. The web interface and the mesh listen on port 0 too,
//! and the runtime reports the web interface's bound address in its fleet topology; only OPC UA,
//! and a web port that a test occupies, keep a reserved free loopback port (`listen_reserved`), so
//! tests that run in parallel cannot collide. Included by each test file with
//! `#[path = "support/runtime_process.rs"] mod runtime_process;`.
#![allow(dead_code)]

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;
use trust_runtime::control::endpoint::resolve_control_target;
use trust_runtime::control::ControlEndpoint;

#[path = "project_copy.rs"]
pub mod project_copy;
use project_copy::{copy_tree, join_relative, replace_in_file, unique_root};

#[path = "fleet_topology.rs"]
mod fleet_topology;
pub use fleet_topology::bound_web_address;

#[path = "runtime_toml.rs"]
mod runtime_toml;
use runtime_toml::{configure_runtime_toml, listen_reserved, Kept};

/// Prefix of the token written into each copied runtime.toml; `ctl` reads it from the project.
/// Every copy gets its own token, so a client can never be served by another test's runtime.
const TOKEN_PREFIX: &str = "runtime-ctl-journey-token";
/// Upper bound for one observable change. A scan is 50 ms, so this is generous.
pub const WAIT: Duration = Duration::from_secs(10);
/// Upper bound for the counter to climb past a value. At 50 ms per scan, 44 scans take about
/// 2.2 s; the extra room is for slow runners.
pub const CLIMB: Duration = Duration::from_secs(30);
/// The control endpoint must answer `ctl status` within this time after `play` starts.
const START_TIMEOUT: Duration = Duration::from_secs(30);
/// How often a start takes fresh ports when the runtime ended on a reserved port that another
/// process took first (checklist G98).
const START_ATTEMPTS: u32 = 3;
/// How the operating system words a port that another socket holds (`AddrInUse`): Linux, macOS,
/// Windows.
const ADDRESS_IN_USE: [&str; 3] = ["(os error 98)", "(os error 48)", "(os error 10048)"];
/// Interval between polls. It is shorter than the 50 ms example cycle, so consecutive scans are
/// seen rather than skipped.
const POLL: Duration = Duration::from_millis(25);

static TOKEN_COUNTER: AtomicU64 = AtomicU64::new(1);
/// Ports this test process has handed out. A port is never given to two runtimes, so runtimes
/// started in parallel cannot race for a port that an earlier reservation released.
static HANDED_OUT_PORTS: Mutex<BTreeSet<u16>> = Mutex::new(BTreeSet::new());

/// The repository root, located from this crate's manifest directory.
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

/// A fresh `trust-runtime` command, ready for arguments.
pub fn trust_runtime_command() -> Command {
    Command::new(
        std::env::var_os("CARGO_BIN_EXE_trust-runtime")
            .expect("Cargo must provide trust-runtime binary while executing integration tests"),
    )
}

/// Status, stdout and stderr of a finished command, for assertion messages.
pub fn describe(output: &Output) -> String {
    format!(
        "status: {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// The `ctl` commands that only read. Asking one again changes nothing in the runtime.
const READ_ONLY: [&str; 5] = ["read", "io-read", "status", "health", "stats"];

/// The `ctl` commands that change the runtime, but leave it as one run does when they run twice. A
/// second `service-token` for a service replaces the token that the first created
/// (specification 11, 6.9.6), and `ctl` writes only the token of a reply, so the token of a reply
/// that ran out was never written and no longer validates (checklist W69).
const REPLACING: [&str; 1] = ["service-token"];

/// The options of `ctl` that may come before its command, each with its value.
const OPTIONS: [&str; 4] = ["--project", "--bundle", "--endpoint", "--token"];

/// How many times [`asking_again`] asks a command again after its reply ran out.
pub const RETRIES: usize = 2;

/// Runs a `ctl` command with `run`, and runs a command that only reads, or one that replaces what
/// it creates, again, at most [`RETRIES`] times, while its reply ran out. The client waits 750 ms
/// for each reply (specification 11, 6.8.1), and the scan thread answers a read between two scans,
/// so a loaded test computer can make a reply late: it is late, not lost (checklist G374, G412,
/// W69). Any other command that changes the runtime runs once, as it may have taken effect before
/// its reply ran out, and a command that failed for another reason is not asked again.
pub fn asking_again(args: &[&str], mut run: impl FnMut() -> Output) -> Output {
    let mut output = run();
    let Some(command) = ctl_command(args)
        .filter(|command| READ_ONLY.contains(command) || REPLACING.contains(command))
    else {
        return output;
    };
    for _ in 0..RETRIES {
        if !reply_ran_out(&output) {
            break;
        }
        // The command alone, as an option's value may be a token.
        eprintln!("`ctl {command}`: the reply ran out; asking again");
        output = run();
    }
    output
}

/// The command among `ctl`'s arguments `args`: the first that is neither one of its [`OPTIONS`],
/// as `--token <token>` or `--token=<token>`, nor the value of one.
fn ctl_command<'a>(args: &[&'a str]) -> Option<&'a str> {
    let mut args = args.iter().copied();
    while let Some(arg) = args.next() {
        if OPTIONS.contains(&arg) {
            args.next();
        } else if !OPTIONS.iter().any(|option| {
            arg.strip_prefix(option)
                .is_some_and(|rest| rest.starts_with('='))
        }) {
            return Some(arg);
        }
    }
    None
}

/// Whether `ctl` failed because the runtime's reply ran out: the client's
/// `no response [from <endpoint>] within <n> ms` (specification 11, 6.8.1).
fn reply_ran_out(output: &Output) -> bool {
    !output.status.success()
        && String::from_utf8_lossy(&output.stderr)
            .lines()
            .any(|line| line.starts_with("Error: no response") && line.ends_with(" ms"))
}

pub fn stderr_text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Sleeps for a fixed window. Only for asserting that something does NOT change: callers first
/// wait for a steady state, then hold for a few 50 ms scans and compare the counter.
pub fn hold_for(window: Duration) {
    std::thread::sleep(window);
}

/// Describes a project copy and the runtime settings a test needs. Settings left unset keep the
/// example's own runtime.toml values.
#[derive(Default)]
pub struct ExampleRuntime {
    example: &'static str,
    /// The project's files as a tutorial writes them, each a path under the project folder and its
    /// text, in place of a copy of `examples/<example>` (`written`).
    written: Vec<(String, String)>,
    libraries: Vec<&'static str>,
    source_edits: Vec<(&'static str, &'static str, &'static str)>,
    added_files: Vec<(&'static str, &'static str)>,
    mode: Option<&'static str>,
    debug_enabled: Option<bool>,
    start_paused: Option<bool>,
    play_args: Vec<&'static str>,
    web_enabled: bool,
    store: bool,
    occupy_web_port: bool,
    reserve_mesh_port: bool,
    keep_discovery: bool,
    without_program: bool,
}

impl ExampleRuntime {
    /// `example` is a path under `examples/`, such as `memory_marker_counter`.
    pub fn new(example: &'static str) -> Self {
        Self {
            example,
            ..Self::default()
        }
    }

    /// A project made of `files`, each a path under the project folder and its text, as a tutorial's
    /// README writes them into an empty folder, at `examples/<example>` of the copy's root. Nothing
    /// of `examples/` is copied.
    pub fn written(example: &'static str, files: Vec<(String, String)>) -> Self {
        let mut runtime = Self::new(example);
        runtime.written = files;
        runtime
    }

    /// `[runtime.control] start_paused` in the copy's runtime.toml (specification 11 §6.8).
    pub fn start_paused(mut self, paused: bool) -> Self {
        self.start_paused = Some(paused);
        self
    }

    /// An argument of `play` after the project and `--no-console`, such as `--paused`.
    pub fn play_arg(mut self, arg: &'static str) -> Self {
        self.play_args.push(arg);
        self
    }

    /// Also copies a repository directory that the project depends on, to the same relative path
    /// in the copy. `trust-lsp.toml` path dependencies resolve against the project.
    pub fn library(mut self, relative_dir: &'static str) -> Self {
        self.libraries.push(relative_dir);
        self
    }

    /// Replaces `from` with `to` in one file of the copy, before the project is built.
    pub fn edit_source(mut self, file: &'static str, from: &'static str, to: &'static str) -> Self {
        self.source_edits.push((file, from, to));
        self
    }

    /// Adds the file `file`, a path relative to the copy, with `text`, after the source edits and
    /// before the build: a `trust.toml` and its generated files, for example.
    pub fn add_file(mut self, file: &'static str, text: &'static str) -> Self {
        self.added_files.push((file, text));
        self
    }

    /// Sets `runtime.control.mode` (`"production"` or `"debug"`).
    pub fn mode(mut self, mode: &'static str) -> Self {
        self.mode = Some(mode);
        self
    }

    /// Sets `runtime.control.debug_enabled`.
    pub fn debug_enabled(mut self, enabled: bool) -> Self {
        self.debug_enabled = Some(enabled);
        self
    }

    /// Keeps the web interface on, on its reserved loopback port (`Runtime::web_base`). Without
    /// this the copy turns the web interface off, as the other journeys need no listener.
    pub fn web(mut self) -> Self {
        self.web_enabled = true;
        self
    }

    /// Holds the reserved web port while the runtime first starts, as a runtime of another test
    /// process can hold it: each test process reserves its own ports, so two processes can be given
    /// the same one (checklist G98).
    pub fn occupy_web_port_at_first_start(mut self) -> Self {
        self.occupy_web_port = true;
        self
    }

    /// Gives the mesh a reserved loopback port in place of port 0, so that another runtime can
    /// connect to it (`Runtime::mesh_port`), as a tutorial's second PLC does.
    pub fn reserve_mesh_port(mut self) -> Self {
        self.reserve_mesh_port = true;
        self
    }

    /// Keeps the project's `[runtime.discovery]` as it is written; the copy otherwise turns
    /// discovery off.
    pub fn keep_discovery(mut self) -> Self {
        self.keep_discovery = true;
        self
    }

    /// Starts the copy unbuilt with `trust-runtime run`, as a computer's service starts before its
    /// first deployment (specification 11 §6.8); `play` would build the folder first.
    pub fn without_a_program(mut self) -> Self {
        self.without_program = true;
        self
    }

    /// Runs the project as a program store's `current` bundle (specification 34 §11.2): the built
    /// project becomes `store/bundles/first`, and the runtime starts on the link `store/current`.
    /// Unix only, because the store's links are symbolic links.
    #[cfg(unix)]
    pub fn store(mut self) -> Self {
        self.store = true;
        self
    }

    /// Copies, builds and starts the runtime, then waits until it serves every listener of the
    /// copy (`Runtime::await_ready`). Each test process reserves its own ports, so a runtime of
    /// another test process can take one before this runtime binds it; the runtime then ends at
    /// that bind, and the start takes fresh ports and starts it again (checklist G98).
    pub fn start(self) -> Runtime {
        let root = unique_root();
        let project = join_relative(&root, &format!("examples/{}", self.example));
        // The runtime owns the root from here on, so a failed step still removes the copy.
        let mut runtime = Runtime {
            root: root.clone(),
            project: project.clone(),
            child: None,
            web_port: None,
            mesh_port: None,
            token: String::new(),
            without_program: self.without_program,
        };
        if self.written.is_empty() {
            let source = join_relative(&repo_root(), &format!("examples/{}", self.example));
            copy_tree(&source, &project);
        }
        for (file, text) in &self.written {
            let path = join_relative(&project, file);
            fs::create_dir_all(path.parent().expect("the file's folder"))
                .expect("create the folder");
            fs::write(&path, text).expect("write the file");
        }
        for &dir in &self.libraries {
            copy_tree(
                &join_relative(&repo_root(), dir),
                &join_relative(&root, dir),
            );
        }
        for &(file, from, to) in &self.source_edits {
            replace_in_file(&project.join(file), from, to);
        }
        for &(file, text) in &self.added_files {
            let path = project.join(file);
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("the file's folder");
            std::fs::write(&path, text).expect("the added file");
        }
        runtime.token = format!(
            "{TOKEN_PREFIX}-{}-{}",
            std::process::id(),
            TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        self.assign_ports(&mut runtime);
        if !self.without_program {
            runtime.build();
        }
        if self.store {
            runtime.move_into_store();
        }
        // A web port is reserved only for a test that occupies it.
        let held = runtime
            .web_port
            .map(|port| TcpListener::bind(("127.0.0.1", port)).expect("hold the web port"));
        let mut started = runtime.start_once(self.web_enabled, &self.play_args);
        drop(held);
        for attempt in 2..=START_ATTEMPTS {
            let Err(taken) = &started else { break };
            eprintln!(
                "start {} of {START_ATTEMPTS}: {taken}\nstarting on fresh ports",
                attempt - 1
            );
            self.assign_ports(&mut runtime);
            started = runtime.start_once(self.web_enabled, &self.play_args);
        }
        if let Err(taken) = started {
            panic!("a port was taken at each of {START_ATTEMPTS} starts, the last: {taken}");
        }
        runtime
    }

    /// Writes the listen ports, the control endpoint, the copy's token and the requested settings
    /// into the copy's runtime.toml, reserving a port only where port 0 cannot serve
    /// (`listen_reserved`). The control endpoint is `tcp://127.0.0.1:0`, in a program store too:
    /// its runtime keeps its endpoint file in the store folder, which an install, moving `current`
    /// to another bundle, leaves in place (specification 11, section 6.8.0a).
    fn assign_ports(&self, runtime: &mut Runtime) {
        let reserved = listen_reserved(self.occupy_web_port, self.reserve_mesh_port);
        let count = reserved.iter().filter(|&&reserved| reserved).count();
        let mut ports = reserve_local_ports(count).into_iter();
        let listen =
            reserved.map(|reserved| reserved.then(|| ports.next().expect("a reserved port")));
        let runtime_toml = runtime.project.join("runtime.toml");
        configure_runtime_toml(
            &runtime_toml,
            &listen,
            &runtime.token,
            self.mode,
            self.debug_enabled,
            self.start_paused,
            Kept {
                web: self.web_enabled,
                discovery: self.keep_discovery,
            },
        );
        runtime.web_port = listen[0];
        runtime.mesh_port = listen[1];
    }
}

/// A running `trust-runtime play` on a private project copy. Dropping it kills the process if it
/// is still running and removes the copy.
pub struct Runtime {
    root: PathBuf,
    project: PathBuf,
    child: Option<Child>,
    /// The reserved loopback port of the web interface when a test occupies it, and the control
    /// token of the copy. Otherwise the web interface and the control endpoint listen on the ports
    /// the runtime reports: in its fleet topology and in its endpoint file.
    web_port: Option<u16>,
    /// The reserved loopback port of the mesh (`ExampleRuntime::reserve_mesh_port`).
    mesh_port: Option<u16>,
    token: String,
    /// `trust-runtime run` starts the copy, which holds no program (`without_a_program`).
    without_program: bool,
}

/// What `prove_counter_write` established: the first snapshot the write changed, and the scan
/// whose cycle start took the written value.
pub struct CounterWrite {
    pub after: Snapshot,
    pub landing_scan: i64,
}

impl Runtime {
    pub fn project(&self) -> &Path {
        &self.project
    }

    /// Replaces `from` with `to` in the copy's `file`, which must hold it, as
    /// [`ExampleRuntime::edit_source`] does before the start, here while the runtime runs.
    pub fn edit_source(&self, file: &str, from: &str, to: &str) {
        replace_in_file(&self.project.join(file), from, to);
    }

    /// The tutorials' build step. `play` on a folder without `program.tpi` takes the
    /// project-creation path instead (run/util.rs, `should_auto_create`), which can rewrite the
    /// copied sources, so the copy is built explicitly first. A test also builds the copy again
    /// after [`Runtime::edit_source`], for a `restart` to load.
    pub fn build(&self) {
        let output = trust_runtime_command()
            .arg("build")
            .arg("--project")
            .arg(&self.project)
            .output()
            .expect("run trust-runtime build");
        assert!(
            output.status.success(),
            "trust-runtime build failed\n{}",
            describe(&output)
        );
    }

    /// Makes the built project the first bundle of a program store and the link `current` its
    /// project, as a deployment root keeps its programs.
    #[cfg(unix)]
    fn move_into_store(&mut self) {
        let store = self.root.join("store");
        let bundle = store.join("bundles").join("first");
        fs::create_dir_all(bundle.parent().expect("bundles folder")).expect("create the store");
        fs::rename(&self.project, &bundle).expect("move the project into the store");
        let current = store.join("current");
        std::os::unix::fs::symlink(&bundle, &current).expect("link current to the first bundle");
        self.project = current;
    }

    #[cfg(not(unix))]
    fn move_into_store(&mut self) {
        unreachable!("a program store needs symbolic links");
    }

    fn spawn_play(&mut self, args: &[&str]) {
        let stdout = File::create(self.root.join("runtime.stdout.log")).expect("stdout log");
        let stderr = File::create(self.root.join("runtime.stderr.log")).expect("stderr log");
        let child = trust_runtime_command()
            .arg(if self.without_program { "run" } else { "play" })
            .arg("--project")
            .arg(&self.project)
            .args((!self.without_program).then_some("--no-console"))
            .args(args)
            .env_remove("TRUST_CTL_TOKEN")
            .stdin(Stdio::null())
            .stdout(Stdio::from(stdout))
            .stderr(Stdio::from(stderr))
            .spawn()
            .expect("spawn trust-runtime play");
        self.child = Some(child);
    }

    /// Starts `play` on the same project again after its process ended, with the further arguments
    /// `args`, such as `--restart warm`, and waits until it serves, as an operator starts a runtime
    /// again after a stop or a power loss. For a runtime without its web interface.
    pub fn start_again(&mut self, args: &[&str]) {
        if let Err(taken) = self.start_once(false, args) {
            panic!("the runtime did not start again: {taken}");
        }
    }

    /// Starts `play` with the further arguments `args` and waits until it is ready (`await_ready`).
    fn start_once(&mut self, web: bool, args: &[&str]) -> Result<(), String> {
        self.spawn_play(args);
        self.await_ready(web)
    }

    /// Waits until the runtime serves every listener of the copy: its control endpoint answers
    /// `ctl status`, and with the web interface on, the runtime reports its web listener bound
    /// (`fleet.topology`), which a connection to the port cannot tell from another process that
    /// holds it. `play` binds the control endpoint first and the web interface after it, and ends
    /// when a bind fails. `Err` says that the runtime ended on a port another process holds;
    /// every other failure panics with the runtime's logs.
    fn await_ready(&mut self, web: bool) -> Result<(), String> {
        let deadline = Instant::now() + START_TIMEOUT;
        loop {
            let exited = self
                .child
                .as_mut()
                .expect("runtime child")
                .try_wait()
                .expect("poll runtime");
            if let Some(status) = exited {
                let stderr = read_log(&self.root.join("runtime.stderr.log"));
                if ADDRESS_IN_USE.iter().any(|code| stderr.contains(code)) {
                    return Err(format!(
                        "the runtime ended ({status}) on a port another process holds:\n{stderr}"
                    ));
                }
                panic!(
                    "runtime exited before it was ready: {status}\n{}",
                    self.diagnostics()
                );
            }
            if self.ctl(&["status"]).status.success() && (!web || self.web_listener_bound()) {
                return Ok(());
            }
            assert!(
                Instant::now() < deadline,
                "the runtime was not ready within {START_TIMEOUT:?}\n{}",
                self.diagnostics()
            );
            std::thread::sleep(POLL);
        }
    }

    /// Whether the runtime reports its own web listener bound: its web endpoint in `fleet.topology`
    /// is `connected` once the listener is bound at startup. False while the control endpoint does
    /// not answer.
    fn web_listener_bound(&self) -> bool {
        self.try_control_request(serde_json::json!({"id": 1, "type": "fleet.topology"}))
            .is_some_and(|response| bound_web_address(&response["result"]).is_some())
    }

    /// Runs `trust-runtime ctl --project <project> <args>`, and asks a command that only reads
    /// again when its reply ran out ([`asking_again`]).
    pub fn ctl(&self, args: &[&str]) -> Output {
        asking_again(args, || {
            trust_runtime_command()
                .arg("ctl")
                .arg("--project")
                .arg(&self.project)
                .args(args)
                .env_remove("TRUST_CTL_TOKEN")
                .output()
                .expect("run trust-runtime ctl")
        })
    }

    /// Like `ctl`, but asserts exit 0 and returns stdout.
    pub fn ctl_ok(&self, args: &[&str]) -> String {
        let output = self.ctl(args);
        assert!(
            output.status.success(),
            "`ctl {}` failed\n{}\n{}",
            args.join(" "),
            describe(&output),
            self.diagnostics()
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    /// `ctl_ok` for the commands that print the raw JSON response: returns its `result`.
    pub fn ctl_result(&self, args: &[&str]) -> Value {
        let stdout = self.ctl_ok(args);
        let response: Value = serde_json::from_str(stdout.trim()).unwrap_or_else(|err| {
            panic!(
                "`ctl {}` printed no JSON response ({err}): {stdout}",
                args.join(" ")
            )
        });
        assert_eq!(
            response["ok"],
            true,
            "`ctl {}` response: {response}",
            args.join(" ")
        );
        response["result"].clone()
    }

    /// The parsed `ctl status` summary, asserted to be in the documented form.
    pub fn status(&self) -> StatusSummary {
        parse_status_summary(&self.ctl_ok(&["status"]))
    }

    /// The latest snapshot from `ctl io-read`, or None before the first scan.
    pub fn snapshot(&self) -> Option<Snapshot> {
        let result = self.ctl_result(&["io-read"]);
        let snapshot = result
            .get("snapshot")
            .expect("io-read result has a snapshot field");
        (!snapshot.is_null()).then(|| Snapshot(snapshot.clone()))
    }

    /// The scan counter of the latest snapshot. Panics before the first scan.
    pub fn scan(&self) -> u64 {
        self.snapshot()
            .expect("an I/O snapshot after the first scan")
            .scan()
    }

    /// Polls until `condition` holds, failing with `what` and the runtime's logs on timeout.
    pub fn wait_until(&self, timeout: Duration, what: &str, mut condition: impl FnMut() -> bool) {
        let deadline = Instant::now() + timeout;
        while !condition() {
            assert!(
                Instant::now() < deadline,
                "timed out after {timeout:?} waiting for {what}\n{}",
                self.diagnostics()
            );
            std::thread::sleep(POLL);
        }
    }

    /// Polls until a snapshot satisfies `accept`, and returns that snapshot. The caller then checks
    /// one coherent scan, not values read by two separate commands.
    pub fn wait_for_snapshot(
        &self,
        timeout: Duration,
        what: &str,
        mut accept: impl FnMut(&Snapshot) -> bool,
    ) -> Snapshot {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(snapshot) = self.snapshot()
                && accept(&snapshot)
            {
                return snapshot;
            }
            assert!(
                Instant::now() < deadline,
                "timed out after {timeout:?} waiting for {what}\n{}",
                self.diagnostics()
            );
            std::thread::sleep(POLL);
        }
    }

    /// Queues `io-write %MW0 <written>` on a counter that climbs by `step` per scan, and proves by
    /// arithmetic that the write landed. No time window decides the result.
    ///
    /// While the counter climbs, the offset `%MW0 - step * scan` stays constant. The write sets the
    /// counter to `written` at its landing scan k, and it climbs from `written + step` after that.
    /// So a later snapshot `s` satisfies `%MW0(s) = written + step + step * (s - k)`. With
    /// `delta = %MW0(s) - (written + step)`, the landing scan is `k = s - delta / step`. A write
    /// that is ignored never changes the offset, so the wait for that change times out and fails.
    pub fn prove_counter_write(&self, written: i64, step: i64) -> CounterWrite {
        let before = self.wait_for_snapshot(CLIMB, "the counter past the written value", |s| {
            s.int("%MW0") > written + 2 * step
        });
        let offset = before.int("%MW0") - step * before.scan() as i64;
        let value = written.to_string();
        let queued = self.ctl_ok(&["io-write", "%MW0", value.as_str()]);
        assert!(
            queued.contains("queued"),
            "io-write must queue the write: {queued}"
        );
        let after = self.wait_for_snapshot(WAIT, "the write to change the counter's offset", |s| {
            s.int("%MW0") - step * s.scan() as i64 != offset
        });
        let delta = after.int("%MW0") - (written + step);
        assert!(
            delta >= 0 && delta % step == 0,
            "after the write %MW0 is {}, which is not {written} + {step} plus whole steps",
            after.int("%MW0")
        );
        let landing_scan = after.scan() as i64 - delta / step;
        assert!(
            (before.scan() as i64) < landing_scan && landing_scan <= after.scan() as i64,
            "the write landed on scan {landing_scan}, outside ({}, {}]",
            before.scan(),
            after.scan()
        );
        CounterWrite {
            after,
            landing_scan,
        }
    }

    /// The process ID of the runtime, for a signal.
    pub fn pid(&self) -> u32 {
        self.child.as_ref().expect("runtime child").id()
    }

    /// Whether the runtime process is still alive.
    pub fn is_running(&mut self) -> bool {
        self.child
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    }

    /// Sends one raw control request over the copy's TCP control endpoint, with the copy's token
    /// as `auth`, and returns the whole response. `request` carries `id`, `type` and any `params`.
    pub fn control_request(&self, request: Value) -> Value {
        self.exchange(request)
            .unwrap_or_else(|error| panic!("{error}\n{}", self.diagnostics()))
    }

    /// `control_request` with `auth` as the request's token in place of the copy's, as a client
    /// with another credential sends it, a service with its service token among them.
    pub fn control_request_as(&self, auth: &str, request: Value) -> Value {
        self.exchange_as(auth, request)
            .unwrap_or_else(|error| panic!("{error}\n{}", self.diagnostics()))
    }

    /// `control_request` that answers `None` where it would panic.
    fn try_control_request(&self, request: Value) -> Option<Value> {
        self.exchange(request).ok()
    }

    /// The control endpoint's bound address, resolved as `ctl` resolves it: the copy configures
    /// `tcp://127.0.0.1:0`, and the runtime publishes the port it bound in the copy's endpoint file
    /// (specification 11, section 6.8.0a). Before it does, resolution ends at the configured port
    /// 0, which is no endpoint to connect to.
    fn control_address(&self) -> Result<SocketAddr, String> {
        let target = resolve_control_target(Some(&self.project), None, Some(&self.token))
            .map_err(|err| format!("resolve the control endpoint: {err}"))?;
        match target.endpoint {
            ControlEndpoint::Tcp(address) if address.port() != 0 => Ok(address),
            _ => Err(format!(
                "the runtime has published no bound control endpoint (resolved {})",
                target.endpoint_text
            )),
        }
    }

    fn exchange(&self, request: Value) -> Result<Value, String> {
        self.exchange_as(&self.token, request)
    }

    fn exchange_as(&self, auth: &str, mut request: Value) -> Result<Value, String> {
        use std::io::{BufRead, BufReader, Write};
        request["auth"] = Value::String(auth.to_string());
        let mut stream = std::net::TcpStream::connect(self.control_address()?)
            .map_err(|err| format!("connect to the control endpoint: {err}"))?;
        stream
            .set_read_timeout(Some(WAIT))
            .map_err(|err| format!("bound the control read: {err}"))?;
        stream
            .write_all(format!("{request}\n").as_bytes())
            .map_err(|err| format!("send the control request: {err}"))?;
        let mut line = String::new();
        BufReader::new(stream)
            .read_line(&mut line)
            .map_err(|err| format!("read the control response: {err}"))?;
        serde_json::from_str(line.trim())
            .map_err(|err| format!("the control response is not JSON ({err}): {line}"))
    }

    /// The base URL of the web interface, when `ExampleRuntime::web` kept it on: the address its
    /// listener bound, as the runtime reports it in the fleet topology (specification 11, fleet
    /// topology), since the copy configures port 0.
    /// The reserved loopback port of the mesh, for another runtime's `connect`. Panics unless the
    /// copy reserved it (`ExampleRuntime::reserve_mesh_port`).
    pub fn mesh_port(&self) -> u16 {
        self.mesh_port
            .expect("a reserved mesh port: ExampleRuntime::reserve_mesh_port")
    }

    /// The copy's control token, for a command that takes `--token`.
    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn web_base(&self) -> String {
        let topology = self.control_request(serde_json::json!({"id": 1, "type": "fleet.topology"}));
        let address = bound_web_address(&topology).unwrap_or_else(|| {
            panic!(
                "the fleet topology names no bound web address: {topology}\n{}",
                self.diagnostics()
            )
        });
        format!("http://{address}")
    }

    /// Waits for the process to exit on its own, as after `shutdown --exit`.
    pub fn wait_for_exit(&mut self, timeout: Duration) -> ExitStatus {
        let deadline = Instant::now() + timeout;
        loop {
            let exited = self
                .child
                .as_mut()
                .expect("runtime child")
                .try_wait()
                .expect("poll runtime");
            if let Some(status) = exited {
                return status;
            }
            assert!(
                Instant::now() < deadline,
                "runtime did not exit within {timeout:?}\n{}",
                self.diagnostics()
            );
            std::thread::sleep(POLL);
        }
    }

    /// The PLC runs with no fault and its process is alive. This is the state that #135 and #136
    /// broke.
    pub fn assert_running_without_fault(&mut self) {
        let status = self.status();
        assert_eq!(status.state, "running", "{}", self.diagnostics());
        assert_eq!(status.fault, "none", "{}", self.diagnostics());
        assert!(
            self.is_running(),
            "the runtime process exited\n{}",
            self.diagnostics()
        );
    }

    /// The runtime's captured stdout and stderr, for failure messages.
    pub fn diagnostics(&self) -> String {
        format!(
            "runtime stdout:\n{}\nruntime stderr:\n{}",
            read_log(&self.root.join("runtime.stdout.log")),
            read_log(&self.root.join("runtime.stderr.log"))
        )
    }

    /// The events that the runtime has logged on its standard output so far, each a JSON line with
    /// its `level`, `event` and `data`.
    pub fn logged_events(&self) -> Vec<Value> {
        read_log(&self.root.join("runtime.stdout.log"))
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter(|line| line.get("event").is_some())
            .collect()
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            if matches!(child.try_wait(), Ok(None)) {
                let _ = child.kill();
            }
            let _ = child.wait();
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// One coherent `io-read` snapshot: every value in it comes from the same scan.
pub struct Snapshot(Value);

impl Snapshot {
    pub fn scan(&self) -> u64 {
        self.0["scan"].as_u64().expect("snapshot scan number")
    }

    fn entry(&self, address: &str) -> &Value {
        ["inputs", "outputs", "memory"]
            .into_iter()
            .filter_map(|area| self.0[area].as_array())
            .flatten()
            .find(|entry| entry["address"] == address)
            .unwrap_or_else(|| panic!("snapshot has no entry for {address}: {}", self.0))
    }

    /// The printed value of an entry, such as `Int(41)` or `Bool(true)`.
    pub fn text(&self, address: &str) -> String {
        let entry = self.entry(address);
        entry["value"]
            .as_str()
            .unwrap_or_else(|| panic!("{address} has no printed value: {entry}"))
            .to_string()
    }

    /// The integer of an entry, read from its printed form (`Int(41)` gives 41).
    pub fn int(&self, address: &str) -> i64 {
        let text = self.text(address);
        text.strip_suffix(')')
            .and_then(|rest| rest.split_once('('))
            .and_then(|(_, inner)| inner.parse().ok())
            .unwrap_or_else(|| panic!("{address} is not an integer: {text}"))
    }

    pub fn forced(&self, address: &str) -> bool {
        self.entry(address)["forced"]
            .as_bool()
            .expect("snapshot entry forced flag")
    }
}

/// The `ctl status` line: `state=<state> fault=<fault> rt_profile=<profile> rt_active=<bool>`.
pub struct StatusSummary {
    pub state: String,
    pub fault: String,
    pub rt_profile: String,
    pub rt_active: String,
}

/// Parses the summary in the documented form (spec 11 §6.8.1), `state=<state> fault=<fault>
/// rt_profile=<profile> rt_active=<bool>`. The fault is a runtime's message, which may hold spaces
/// (`fault=division by zero`), so the summary is split at its keys in their order. Any other shape
/// fails.
pub fn parse_status_summary(line: &str) -> StatusSummary {
    let line = line.trim_end();
    let shape = || format!("status must print the documented summary: `{line}`");
    let rest = line
        .strip_prefix("state=")
        .unwrap_or_else(|| panic!("{}", shape()));
    let (state, rest) = rest
        .split_once(" fault=")
        .unwrap_or_else(|| panic!("{}", shape()));
    let (fault, rest) = rest
        .rsplit_once(" rt_profile=")
        .unwrap_or_else(|| panic!("{}", shape()));
    let (rt_profile, rt_active) = rest
        .split_once(" rt_active=")
        .unwrap_or_else(|| panic!("{}", shape()));
    assert!(
        !state.contains(' ') && !rt_profile.contains(' '),
        "{}",
        shape()
    );
    assert!(
        matches!(rt_active, "true" | "false"),
        "rt_active must be a boolean: `{line}`"
    );
    StatusSummary {
        state: state.to_string(),
        fault: fault.to_string(),
        rt_profile: rt_profile.to_string(),
        rt_active: rt_active.to_string(),
    }
}

/// Distinct free loopback ports that no earlier reservation in this process handed out. Every
/// listener, including one whose port was already handed out, is held until the reservation is
/// complete, so the kernel cannot offer the same port twice; they are released together afterwards.
// port-retry-ok: a start takes fresh ports when the runtime found one taken (`START_ATTEMPTS`).
fn reserve_local_ports(count: usize) -> Vec<u16> {
    let mut handed_out = HANDED_OUT_PORTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut held = Vec::new();
    let mut ports = Vec::with_capacity(count);
    while ports.len() < count {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local port");
        let port = listener.local_addr().expect("local address").port();
        if handed_out.insert(port) {
            ports.push(port);
        }
        held.push(listener);
    }
    ports
}

fn read_log(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|_| String::from("<not written>"))
}

/// A program built apart from a running copy: its `program.tpi` and its deployment record.
pub struct BuiltProgram {
    pub program: Vec<u8>,
    pub record: Vec<u8>,
}

/// A private build of `example`, for a test that installs a second program. Each of `edits` is
/// `(file, from, to)` and replaces text in the copy before it is built.
pub fn build_program(example: &str, edits: &[(&str, &str, &str)]) -> BuiltProgram {
    let root = unique_root();
    let project = join_relative(&root, &format!("examples/{example}"));
    copy_tree(
        &join_relative(&repo_root(), &format!("examples/{example}")),
        &project,
    );
    for &(file, from, to) in edits {
        replace_in_file(&project.join(file), from, to);
    }
    let output = trust_runtime_command()
        .arg("build")
        .arg("--project")
        .arg(&project)
        .output()
        .expect("run trust-runtime build");
    assert!(
        output.status.success(),
        "trust-runtime build failed\n{}",
        describe(&output)
    );
    let built = BuiltProgram {
        program: fs::read(project.join("program.tpi")).expect("read the built program.tpi"),
        record: fs::read(project.join("deployment-record.bin"))
            .expect("read the built deployment record"),
    };
    let _ = fs::remove_dir_all(&root);
    built
}
