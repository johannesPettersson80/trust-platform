//! The JavaScript host (specification 44 NX-21): `trust-node.mjs` of `crates/trust-platform-wasm/js`,
//! run by Node.js, hosts the runtime's release module as a device on this computer, its instance in
//! a worker thread whose waits block. The tests talk to it as tools do: over its standard streams as
//! a local client, which the access rules trust as trust-runtime's local socket, and over TCP as a
//! network client. The device runs on the engine's clock, so the counts below are bounds.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use trust_runtime_client::{ByteStream, ControlClient, ControlEndpoint};

use super::{runtime_module_path, upload, Project, PROGRAM};

/// The longest wait for a reply, a log line or a state.
const WAIT: Duration = Duration::from_secs(60);

/// The identity the tests give the device (NX-17).
const ID: &str = "00000000000000a1";

/// The time the tests let the program scan between two reads: 30 cycles of its 10 ms task.
const SCANNING: Duration = Duration::from_millis(300);

fn script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../trust-platform-wasm/js/trust-node.mjs")
}

/// A storage folder of the test's own, removed when dropped.
struct Storage(PathBuf);

impl Storage {
    fn new(name: &str) -> Self {
        Self(trust_test_support::unique_temp_path(&format!(
            "trust-node-{name}-{}",
            std::process::id()
        )))
    }
}

impl Drop for Storage {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The device's standard streams as a local client's cable (specification 44 NX-21, `--stdio`).
#[derive(Debug)]
struct Cable {
    input: ChildStdin,
    output: Receiver<Vec<u8>>,
    pending: Vec<u8>,
}

impl Read for Cable {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.pending.is_empty() {
            match self.output.recv_timeout(WAIT) {
                Ok(chunk) => self.pending = chunk,
                Err(RecvTimeoutError::Timeout) => {
                    return Err(io::Error::new(io::ErrorKind::TimedOut, "no reply"));
                }
                Err(RecvTimeoutError::Disconnected) => return Ok(0),
            }
        }
        let len = buffer.len().min(self.pending.len());
        buffer[..len].copy_from_slice(&self.pending[..len]);
        self.pending.drain(..len);
        Ok(len)
    }
}

impl Write for Cable {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.input.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.input.flush()
    }
}

impl ByteStream for Cable {
    fn set_timeout(&self, _timeout: Duration) -> io::Result<()> {
        Ok(())
    }

    /// The instance keeps a chip's frame on every link (NX-19).
    fn frame_bytes(&self) -> Option<usize> {
        Some(8_192)
    }
}

/// The chunks of the device's standard output, read on a thread of their own.
fn forward(mut output: ChildStdout) -> Receiver<Vec<u8>> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buffer = [0; 8_192];
        while let Ok(len @ 1..) = output.read(&mut buffer) {
            if sender.send(buffer[..len].to_vec()).is_err() {
                break;
            }
        }
    });
    receiver
}

/// The lines of the device's log, gathered on a thread of their own.
fn gather(log: ChildStderr) -> Arc<Mutex<Vec<String>>> {
    let lines = Arc::new(Mutex::new(Vec::new()));
    let gathered = Arc::clone(&lines);
    std::thread::spawn(move || {
        for line in BufReader::new(log).lines().map_while(Result::ok) {
            gathered.lock().expect("the log").push(line);
        }
    });
    lines
}

/// A device that `node` runs, with a local client on its standard streams and its log.
struct NodeDevice {
    child: Child,
    client: ControlClient,
    log: Arc<Mutex<Vec<String>>>,
    /// Where network clients reach it: `127.0.0.1:<port>`.
    address: String,
}

impl NodeDevice {
    /// Starts a device on `storage` with a local client on its standard streams and a TCP port.
    fn start(storage: &Storage) -> Self {
        let mut child = Command::new("node")
            .arg(script())
            .arg(runtime_module_path())
            .arg("--storage")
            .arg(&storage.0)
            .args(["--stdio", "--listen", "tcp://127.0.0.1:0", "--id", ID])
            .args(["--program-bytes", "1048576", "--checkpoint-bytes", "65536"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|error| {
                panic!("start node (the JavaScript host needs Node.js 20 or later): {error}")
            });
        let cable = Cable {
            input: child.stdin.take().expect("the device's input"),
            output: forward(child.stdout.take().expect("the device's output")),
            pending: Vec::new(),
        };
        let log = gather(child.stderr.take().expect("the device's log"));
        let mut device = Self {
            child,
            client: ControlClient::from_stream(cable, None),
            log,
            address: String::new(),
        };
        let listening = device.wait_for_log("trust-node: listening on tcp://");
        device.address = listening["trust-node: listening on tcp://".len()..].to_string();
        device
    }

    /// The first log line that starts with `start`.
    fn wait_for_log(&self, start: &str) -> String {
        let deadline = Instant::now() + WAIT;
        loop {
            if let Some(line) = self
                .log
                .lock()
                .expect("the log")
                .iter()
                .find(|line| line.starts_with(start))
            {
                return line.clone();
            }
            assert!(
                Instant::now() < deadline,
                "no log line {start}; log {:?}",
                self.log.lock().expect("the log")
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn request(&mut self, kind: &str, params: Option<Value>) -> Value {
        self.client.request(kind, params).unwrap_or_else(|error| {
            panic!(
                "{kind}: {error}; log {:?}",
                self.log.lock().expect("the log")
            )
        })
    }

    /// The reply to `kind` once `done` holds for it.
    fn wait_for(&mut self, kind: &str, done: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + WAIT;
        loop {
            let reply = self.request(kind, None);
            if done(&reply) {
                return reply;
            }
            assert!(Instant::now() < deadline, "{kind} still answers {reply}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The values of `paths`, read in one `variables.read` (specification 11 §6.8.1).
    fn read(&mut self, paths: &[&str]) -> Vec<Value> {
        let reply = self.request("variables.read", Some(json!({"paths": paths})));
        reply["values"]
            .as_array()
            .unwrap_or_else(|| panic!("variables.read answers values: {reply}"))
            .iter()
            .map(|entry| entry["value"].clone())
            .collect()
    }

    /// The answer to a `variables.read` of `paths`, its values or its refusal, read again every
    /// 20 ms until `done` holds for it.
    fn read_until(
        &mut self,
        paths: &[&str],
        done: impl Fn(&Result<Vec<Value>, String>) -> bool,
    ) -> Result<Vec<Value>, String> {
        let deadline = Instant::now() + WAIT;
        loop {
            let answer = self
                .client
                .request("variables.read", Some(json!({"paths": paths})))
                .map(|reply| {
                    reply["values"]
                        .as_array()
                        .unwrap_or_else(|| panic!("variables.read answers values: {reply}"))
                        .iter()
                        .map(|entry| entry["value"].clone())
                        .collect()
                })
                .map_err(|error| error.to_string());
            if done(&answer) {
                return answer;
            }
            assert!(
                Instant::now() < deadline,
                "the read still answers {answer:?}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Installs `container`, which leaves the resource stopped, and starts it cold.
    fn install_and_start(&mut self, container: &[u8]) {
        let transfer = upload(|kind, params| self.request(kind, params), container);
        self.request("program.install", Some(json!({"transfer": transfer})));
        assert_eq!(
            self.request("status", None)["state"],
            "stopped",
            "an install leaves the resource stopped"
        );
        self.request("restart", Some(json!({"mode": "cold"})));
        self.wait_for("status", |status| status["state"] == "running");
    }

    /// A network client without a token (specification 11 §6.9.4).
    fn network_client(&self) -> ControlClient {
        ControlClient::connect(&ControlEndpoint::Tcp(self.address.clone()), None, WAIT)
            .expect("a network client connects")
    }
}

impl Drop for NodeDevice {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn count(value: &Value) -> u64 {
    value.as_u64().unwrap_or_else(|| panic!("a count: {value}"))
}

/// Specification 44 NX-21 and NX-19; specification 11 §6.9.4. A new device on empty storage boots
/// stopped as the platform `wasm` with the identity it was given, at power-on. A local client on
/// its standard streams installs and starts a program, which scans on the engine's clock; a network
/// client without the control token reads as a Viewer and may not restart. `device.reset` of the
/// stopped resource ends the instance, and the host boots a new one on the same storage, which
/// starts the installed program and says why it booted. A stop saves the retained values, and a
/// new process on the same storage runs the program with them. Catches a host that runs nothing, a
/// network client given a local client's authority, a reset the host never carries out, and
/// storage that does not outlive the process.
#[test]
fn the_javascript_host_runs_the_runtime_as_a_device() {
    let (_, container) = Project::new("node", PROGRAM, "simulated").build();
    let storage = Storage::new("device");
    let mut device = NodeDevice::start(&storage);
    let status = device.request("status", None);
    assert_eq!(status["state"], "stopped", "{status}");
    assert_eq!(status["platform"], "wasm", "{status}");
    assert_eq!(status["runtime_id"], format!("wasm-{ID}"), "{status}");
    let capabilities = device.request("capabilities", None);
    assert_eq!(
        capabilities["last_reset"]["cause"], "power_on",
        "{capabilities}"
    );
    assert_eq!(
        capabilities["last_reset"]["boot_count"], 1,
        "{capabilities}"
    );

    device.install_and_start(&container);
    let first = device.read(&["Main.lamp", "Main.scans"]);
    assert_eq!(first[0], true, "lamp is TRUE: {first:?}");
    std::thread::sleep(SCANNING);
    let later = device.read(&["Main.scans"]);
    assert!(
        count(&later[0]) > count(&first[1]),
        "the program scans on the engine's clock: {first:?} then {later:?}"
    );

    let mut network = device.network_client();
    let seen = network
        .request("status", None)
        .expect("a Viewer reads the status");
    assert_eq!(seen["state"], "running", "{seen}");
    let refused = network
        .request("restart", Some(json!({"mode": "warm"})))
        .expect_err("a Viewer may not restart");
    assert!(
        refused.to_string().contains("forbidden: requires role"),
        "{refused}"
    );

    device.request("shutdown", None);
    device.wait_for("status", |status| status["state"] == "stopped");
    let reply = device.request("device.reset", None);
    assert_eq!(reply["status"], "resetting", "{reply}");
    let capabilities = device.wait_for("capabilities", |capabilities| {
        capabilities["last_reset"]["cause"] == "requested"
    });
    assert_eq!(
        capabilities["last_reset"]["boot_count"], 2,
        "the host's second boot: {capabilities}"
    );
    device.wait_for("status", |status| status["state"] == "running");

    device.request("shutdown", None);
    device.wait_for("status", |status| status["state"] == "stopped");
    let saved = count(&device.read(&["Main.total"])[0]);
    drop(device);

    let mut device = NodeDevice::start(&storage);
    device.wait_for("status", |status| status["state"] == "running");
    let values = device.read(&["Main.total", "Main.scans"]);
    assert_eq!(
        count(&values[0]).checked_sub(count(&values[1])),
        Some(saved),
        "the retained total continues from the stop, scans from zero: {values:?}"
    );
}

/// Specification 44 NX-20, NX-21 and §13.2: in the JavaScript host a request reaches the instance
/// while the debugger holds a scan inside `trust_poll`, because the instance's worker blocks in its
/// waits and the host passes each request through shared memory. A pause holds the scan at its next
/// statement, the requests during the hold are answered (a read of the variables with the refusal
/// that names the hold, specification 11 §6.13), and a resume lets the scans go on. Catches a host
/// whose instance waits without taking requests, where the first request during the hold would
/// never be answered.
#[test]
fn a_request_reaches_the_instance_while_the_debugger_holds_its_scan() {
    let (_, container) = Project::new("hold", PROGRAM, "simulated")
        .debug_control()
        .build();
    let storage = Storage::new("hold");
    let mut device = NodeDevice::start(&storage);
    device.install_and_start(&container);

    let reply = device.request("pause", None);
    assert_eq!(reply["status"], "paused", "{reply}");
    // A read between two scans still answers; once the next scan stops, each read names the hold.
    let refusal = device
        .read_until(&["Main.scans"], Result::is_err)
        .expect_err("the hold refuses the read");
    assert!(refusal.contains("a debugger holds the scan"), "{refusal}");
    // The hold ends when the instance takes the resume; from then on a read answers again.
    device.request("resume", None);
    let resumed = device
        .read_until(&["Main.scans"], Result::is_ok)
        .expect("a read after the hold");
    std::thread::sleep(SCANNING);
    let after = device.read(&["Main.scans"]);
    assert!(
        count(&after[0]) > count(&resumed[0]),
        "the scans go on after the resume: {resumed:?} then {after:?}"
    );
}

/// Binds and releases a program's module through `trust-host.mjs`'s `bind` and `unbind` on a table
/// whose slot 0 is the instance's own and whose maximum leaves room for one program, then for two,
/// and prints what it saw as JSON. The module has one entry, `trust_entry_0`, which returns at
/// once, and no table entries of its own, so that its first slot is empty after the bind.
const SLOTS_SCRIPT: &str = r#"
import { pathToFileURL } from "node:url";
const { TrustInstance } = await import(pathToFileURL(process.argv[1]).href);
const name = [..."trust_entry_0"].map((letter) => letter.charCodeAt(0));
const module = new Uint8Array([0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x04, 0x01, 0x60, 0x00,
  0x00, 0x03, 0x02, 0x01, 0x00, 0x07, 0x11, 0x01, 0x0d, ...name, 0x00, 0x00, 0x0a, 0x04, 0x01, 0x02, 0x00, 0x0b]);
const host = (maximum) => {
  const instance = new TrustInstance({ storage: null });
  instance.exports = {
    memory: new WebAssembly.Memory({ initial: 1 }),
    __indirect_function_table: new WebAssembly.Table({ element: "anyfunc", initial: 1, maximum }),
  };
  return instance;
};
const length = (instance) => instance.exports.__indirect_function_table.length;
const seen = {};
let one = host(3);
seen.loads = [];
for (let load = 0; load < 10; load += 1) {
  const first = one.bind(module, 0, 0, 1, 1, 1);
  seen.loads.push(first);
  one.unbind(first);
}
seen.loadsLength = length(one);
one = host(5);
let running = one.bind(module, 0, 0, 1, 1, 1);
seen.changes = [running];
for (let change = 0; change < 6; change += 1) {
  const candidate = one.bind(module, 0, 0, 1, 1, 1);
  one.unbind(running);
  running = candidate;
  seen.changes.push(candidate);
}
seen.changesLength = length(one);
one = host(5);
try {
  one.bind(module, 0, 0, 1, 1, 2);
  seen.failed = "bound";
} catch (error) {
  seen.failed = error.message;
}
seen.afterFailure = [one.bind(module, 0, 0, 1, 1, 1), one.bind(module, 0, 0, 1, 1, 1), length(one)];
one = host(4);
const table = one.exports.__indirect_function_table;
const aligned = one.bind(module, 0, 0, 1, 2, 1);
one.unbind(aligned);
const again = one.bind(module, 0, 0, 1, 2, 1);
seen.aligned = [aligned, again, length(one), typeof table.get(again), table.get(again - 1) === null];
one.unbind(again);
seen.released = table.get(again) === null;
console.log(JSON.stringify(seen));
"#;

/// Specification 44 NX-19 and NX-21: `unbind` releases a module's slots, and the next `bind` takes
/// released slots before it grows the table, also those of a bind that failed. Slot 0 is the
/// instance's; a program of one own slot and one entry takes slots 1 and 2 and is called through 2.
/// Ten loads, each released before the next, bind it at 2 in a table of 3 slots; online changes,
/// which hold two programs, bind the candidate at 4, then at 2 again, in a table of 5. A bind that
/// asks for two entries of a module that exports one fails and gives slots 1 to 3 back, so that two
/// programs then take 1-2 and 3-4, the table growing by one. A module aligned to 2 takes slots 2
/// and 3, and binds there again after its release; its entry holds the function, its own slot
/// stays empty, and the release empties the entry. Catches a host that only grows its table, which
/// refuses the second load once the table is at its maximum, and one that loses the slots of a
/// failed bind.
#[test]
fn the_javascript_host_binds_a_program_again_in_the_slots_it_released() {
    let host = script().with_file_name("trust-host.mjs");
    let output = Command::new("node")
        .args(["--input-type=module", "-e", SLOTS_SCRIPT])
        .arg(&host)
        .output()
        .unwrap_or_else(|error| {
            panic!("start node (the JavaScript host needs Node.js 20 or later): {error}")
        });
    assert!(
        output.status.success(),
        "the script ended with {}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let seen: Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&output.stdout)));
    assert_eq!(
        seen["loads"],
        json!([2, 2, 2, 2, 2, 2, 2, 2, 2, 2]),
        "{seen}"
    );
    assert_eq!(seen["loadsLength"], json!(3), "{seen}");
    assert_eq!(seen["changes"], json!([2, 4, 2, 4, 2, 4, 2]), "{seen}");
    assert_eq!(seen["changesLength"], json!(5), "{seen}");
    assert_eq!(
        seen["failed"],
        json!("the module exports no trust_entry_1"),
        "{seen}"
    );
    assert_eq!(seen["afterFailure"], json!([2, 4, 5]), "{seen}");
    assert_eq!(
        seen["aligned"],
        json!([3, 3, 4, "function", true]),
        "{seen}"
    );
    assert_eq!(seen["released"], json!(true), "{seen}");
}
