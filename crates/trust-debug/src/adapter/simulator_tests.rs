//! The compiled simulator end to end on this computer (specification 44 NX-16): a launch builds the
//! project with the toolchain `TRUST_TOOLCHAIN` names (§4.6), runs it on trust-runtime's scheduler
//! with a control server at the launch's endpoint, and debugs it through the control protocol. The
//! launches on TCP run on every platform, Windows among them, where a VS Code launch's simulator
//! serves its control API on a loopback port (specification 25 §6.8).

#[cfg(unix)]
use super::remote::{RemoteEndpoint, RemoteSession};
use super::*;
use serde_json::json;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::{Duration as WallDuration, Instant};
use trust_runtime::control::ControlEndpoint;

/// The project's types.
const TYPES: &str = "TYPE Mode : (Idle, Run);\nEND_TYPE\n";

/// The program, `count` counting the scans; line 7 is the `IF` that sets `mode` from the fourth.
const MAIN: &str = "PROGRAM Main\nVAR\n    count : INT;\n    mode : Mode;\nEND_VAR\ncount := count + 1;\nIF count > 3 THEN\n    mode := Mode#Run;\nEND_IF\nEND_PROGRAM\n";

/// The number of the next test socket in this process.
static SOCKETS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// The number of the next test project in this process: the clock alone does not tell two
/// projects apart, as macOS counts it in microseconds and the tests run side by side.
static PROJECTS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// A project folder with `MAIN` and `TYPES` in `src`, a symbolic link to it on Unix, through which
/// the client names the program as for a project opened through a link, and a socket path for its
/// control server, all removed when dropped.
struct Project {
    root: PathBuf,
    link: PathBuf,
    socket: PathBuf,
}

impl Project {
    fn new() -> Self {
        Self::with_main(MAIN)
    }

    /// The project with `main` in place of [`MAIN`].
    fn with_main(main: &str) -> Self {
        let stamp = format!(
            "{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos()),
            PROJECTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        let root = trust_test_support::unique_temp_path(&format!("trust-simulator-{stamp}"));
        std::fs::create_dir_all(root.join("src")).expect("project folder");
        std::fs::write(root.join("src/types.st"), TYPES).expect("types");
        std::fs::write(root.join("src/main.st"), main).expect("program");
        // A Unix socket path holds at most 107 bytes, so the socket's name stays short whatever
        // the temporary folder's path.
        let socket = trust_test_support::unique_temp_path(&format!(
            "ts-{}-{}.sock",
            std::process::id(),
            SOCKETS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        #[cfg(unix)]
        let link = {
            let link =
                trust_test_support::unique_temp_path(&format!("trust-simulator-{stamp}-link"));
            std::os::unix::fs::symlink(&root, &link).expect("link to the project");
            link
        };
        #[cfg(not(unix))]
        let link = root.clone();
        Self { root, link, socket }
    }

    /// The program as the client names it, through the link: the runtime's sources are the
    /// project's resolved paths, so a breakpoint that matched its path as text would not be found.
    fn main(&self) -> PathBuf {
        self.link.join("src/main.st")
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
        if self.link != self.root {
            let _ = std::fs::remove_file(&self.link);
        }
        let _ = std::fs::remove_file(&self.socket);
    }
}

fn request(seq: u32, command: &str, arguments: Value) -> Request<Value> {
    Request {
        seq,
        message_type: crate::protocol::MessageType::Request,
        command: command.to_string(),
        arguments: Some(arguments),
    }
}

/// The one response of `outcome`, which succeeded.
fn succeeded(outcome: &DispatchOutcome) -> &Value {
    let response = outcome.responses.last().expect("a response");
    assert!(response["success"].as_bool().unwrap_or(false), "{response}");
    response
}

/// Specification 44 NX-16 and specification 11 §6.13.2, worked by hand: the breakpoint on line 7
/// with the condition `count = 5`, set while the launch waits for the configuration, reaches the
/// compiled program and holds its fifth scan; there, in the held frame, `count * INT#2` is 10 and
/// `mode = Mode#Run` is TRUE (the fourth scan set it); `continue` releases the scan, `stReload`
/// changes the program online with the program built again, and `disconnect` ends the session.
/// Catches a launch that runs the bytecode engine though the toolchain builds the program,
/// breakpoints set before the launch that never reach the runtime, a condition dropped (the first
/// scan would stop with `count` 1), an evaluation that misses the held frame or the project's
/// enumeration, and a reload refused for a compiled launch.
#[cfg(unix)]
#[test]
fn a_launch_runs_the_program_compiled_and_debugs_it_through_the_control_protocol() {
    trust_runtime::native::Toolchain::find()
        .expect("TRUST_TOOLCHAIN names the toolchain of specification 44 §4.6");
    let project = Project::new();
    let mut adapter = DebugAdapter::new(crate::DebugSession::new());
    adapter.dispatch_request(request(1, "initialize", json!({})));
    let launch = adapter.dispatch_request(request(
        2,
        "launch",
        json!({
            "program": project.main().to_string_lossy(),
            "runtimeRoot": project.root.to_string_lossy(),
            "controlEndpoint": format!("unix://{}", project.socket.display()),
        }),
    ));
    assert!(launch.responses.is_empty(), "the launch waits");
    let pending = adapter.dispatch_request(request(
        3,
        "setBreakpoints",
        json!({
            "source": {"path": project.main().to_string_lossy()},
            "breakpoints": [{"line": 7, "condition": "count = INT#5"}],
        }),
    ));
    assert_eq!(
        succeeded(&pending)["body"]["breakpoints"][0]["message"],
        "pending until the launch completes"
    );

    let configured = adapter.dispatch_request(request(4, "configurationDone", json!({})));
    assert!(
        configured
            .responses
            .iter()
            .all(|response| response["success"].as_bool().unwrap_or(false)),
        "{:?}",
        configured.responses
    );
    assert!(adapter.simulator.is_some(), "the program runs compiled");
    let changed: Vec<&Value> = configured
        .events
        .iter()
        .filter(|event| event["event"] == "breakpoint")
        .collect();
    assert_eq!(changed.len(), 1, "{:?}", configured.events);
    assert_eq!(
        changed[0]["body"]["breakpoint"]["verified"], true,
        "{}",
        changed[0]
    );
    assert_eq!(changed[0]["body"]["breakpoint"]["line"], 7);

    let mut client = RemoteSession::connect(RemoteEndpoint::Unix(project.socket.clone()), None)
        .expect("connect");
    let deadline = Instant::now() + WallDuration::from_secs(30);
    while !client.debug_state().expect("debug.state").paused {
        assert!(Instant::now() < deadline, "no hold within 30 s");
        std::thread::sleep(WallDuration::from_millis(20));
    }

    let stack = adapter.dispatch_request(request(5, "stackTrace", json!({"threadId": 1})));
    // Specification 13, "Stack Trace and Navigation": the frame names the project's file, which the
    // editor opens, not the label `src/main.st` that the compiled program carries.
    let top = &succeeded(&stack)["body"]["stackFrames"][0];
    assert_eq!(
        top["source"]["path"],
        project
            .root
            .join("src")
            .join("main.st")
            .to_string_lossy()
            .as_ref(),
        "{top}"
    );
    assert_eq!(top["line"], 7, "{top}");
    let frame = top["id"].clone();
    for (expression, result) in [("count * INT#2", "10"), ("mode = Mode#Run", "TRUE")] {
        let answer = adapter.dispatch_request(request(
            6,
            "evaluate",
            json!({"expression": expression, "frameId": frame}),
        ));
        assert_eq!(succeeded(&answer)["body"]["result"], result, "{expression}");
    }

    succeeded(&adapter.dispatch_request(request(7, "continue", json!({"threadId": 1}))));
    std::fs::write(
        project.main(),
        MAIN.replace("count := count + 1;", "count := count + 2;"),
    )
    .expect("the changed program");
    succeeded(&adapter.dispatch_request(request(8, "stReload", json!({}))));
    succeeded(&adapter.dispatch_request(request(9, "disconnect", json!({}))));
    assert!(adapter.simulator.is_none());
}

/// A launch that names a TCP endpoint and no token, as every VS Code launch on Windows did while
/// the language server named no endpoint there (specification 25 §6.8), holds at its breakpoint:
/// the control server requires a token on every TCP endpoint, so the adapter takes a new one and
/// uses it for its own requests. Catches a simulator that refuses the adapter's `debug.state` with
/// `missing auth token`, so that the program never holds and the stack stays empty.
#[test]
fn a_launch_on_tcp_without_a_token_holds_at_its_breakpoint() {
    trust_runtime::native::Toolchain::find()
        .expect("TRUST_TOOLCHAIN names the toolchain of specification 44 §4.6");
    let project = Project::new();
    let mut adapter = DebugAdapter::new(crate::DebugSession::new());
    adapter.dispatch_request(request(1, "initialize", json!({})));
    let launch = adapter.dispatch_request(request(
        2,
        "launch",
        json!({
            "program": project.main().to_string_lossy(),
            "runtimeRoot": project.root.to_string_lossy(),
            "controlEndpoint": "tcp://127.0.0.1:0",
        }),
    ));
    assert!(launch.responses.is_empty(), "the launch waits");
    succeeded(&adapter.dispatch_request(request(
        3,
        "setBreakpoints",
        json!({
            "source": {"path": project.main().to_string_lossy()},
            "breakpoints": [{"line": 7, "condition": "count = INT#5"}],
        }),
    )));
    let configured = adapter.dispatch_request(request(4, "configurationDone", json!({})));
    assert!(
        configured
            .responses
            .iter()
            .all(|response| response["success"].as_bool().unwrap_or(false)),
        "{:?}",
        configured.responses
    );

    let deadline = Instant::now() + WallDuration::from_secs(30);
    loop {
        let session = adapter
            .remote_session
            .as_mut()
            .expect("the adapter's session with the simulator");
        let state = session
            .debug_state()
            .expect("the simulator answers the adapter's debug.state");
        if state.paused {
            break;
        }
        assert!(Instant::now() < deadline, "no hold within 30 s");
        std::thread::sleep(WallDuration::from_millis(20));
    }
    let stack = adapter.dispatch_request(request(5, "stackTrace", json!({"threadId": 1})));
    assert_eq!(succeeded(&stack)["body"]["stackFrames"][0]["line"], 7);
    succeeded(&adapter.dispatch_request(request(6, "disconnect", json!({}))));
}

/// Specification 11 §6.8.1d: a build of the project waits for the one of any other client. The source does not
/// compile, so a build that does not wait ends at once. Catches a simulator that builds in the work folder of the
/// project's crates while the command line builds there.
#[test]
fn the_simulators_build_waits_for_another_build_of_the_project() {
    let project = Project::new();
    let other = trust_runtime::native::lock_project_build(&project.root).expect("another build");
    let root = project.root.clone();
    let build = std::thread::spawn(move || {
        let sources = [("src/main.st".to_owned(), "PROGRAM Main".to_owned())];
        super::simulator::build_image(&root, &sources, trust_hir::Dialect::Iec)
    });
    std::thread::sleep(WallDuration::from_millis(500));
    assert!(!build.is_finished(), "the build did not wait");
    drop(other);
    let built = build.join().expect("the build ends");
    assert!(built.is_err(), "the source does not compile");
}

/// The adapter after the launch of `project` with its control server at `endpoint`, authenticated
/// with `auth`, and `configurationDone`.
fn launched(project: &Project, endpoint: &str, auth: &str) -> DebugAdapter {
    let mut adapter = DebugAdapter::new(crate::DebugSession::new());
    adapter.dispatch_request(request(1, "initialize", json!({})));
    let launch = adapter.dispatch_request(request(
        2,
        "launch",
        json!({
            "program": project.main().to_string_lossy(),
            "runtimeRoot": project.root.to_string_lossy(),
            "controlEndpoint": endpoint,
            "controlAuthToken": auth,
        }),
    ));
    assert!(launch.responses.is_empty(), "the launch waits");
    let configured = adapter.dispatch_request(request(3, "configurationDone", json!({})));
    assert!(
        configured
            .responses
            .iter()
            .all(|response| response["success"].as_bool().unwrap_or(false)),
        "{:?}",
        configured.responses
    );
    adapter
}

/// The control server's answer at `addr` to `request`, which carries `auth`.
fn send_control_request(addr: SocketAddr, auth: &str, mut request: Value) -> Value {
    let deadline = Instant::now() + WallDuration::from_secs(2);
    loop {
        match TcpStream::connect(addr) {
            Ok(mut stream) => {
                stream
                    .set_read_timeout(Some(WallDuration::from_secs(2)))
                    .expect("read timeout");
                request
                    .as_object_mut()
                    .expect("a control request is an object")
                    .insert("auth".to_string(), json!(auth));
                stream
                    .write_all(format!("{request}\n").as_bytes())
                    .expect("send the request");
                let mut line = String::new();
                BufReader::new(stream)
                    .read_line(&mut line)
                    .expect("read the answer");
                return serde_json::from_str(&line).expect("the answer is JSON");
            }
            Err(error) => {
                assert!(
                    Instant::now() < deadline,
                    "the control endpoint {addr} accepts no connection: {error}"
                );
                std::thread::sleep(WallDuration::from_millis(20));
            }
        }
    }
}

/// The result of a control answer that succeeded.
fn control_result<'a>(response: &'a Value, label: &str) -> &'a Value {
    assert_eq!(response["ok"], json!(true), "{label} failed: {response}");
    &response["result"]
}

/// Specification 44 NX-16: a launch whose control endpoint is already in use fails, and no program
/// runs in the adapter. Catches a launch that answers success with a runtime that no client can
/// reach.
#[test]
fn a_launch_on_a_busy_control_endpoint_fails() {
    trust_runtime::native::Toolchain::find()
        .expect("TRUST_TOOLCHAIN names the toolchain of specification 44 §4.6");
    let project = Project::new();
    let occupied = TcpListener::bind("127.0.0.1:0").expect("bind");
    let mut adapter = DebugAdapter::new(crate::DebugSession::new());
    adapter.dispatch_request(request(1, "initialize", json!({})));
    let launch = adapter.dispatch_request(request(
        2,
        "launch",
        json!({
            "program": project.main().to_string_lossy(),
            "runtimeRoot": project.root.to_string_lossy(),
            "controlEndpoint": format!("tcp://{}", occupied.local_addr().expect("address")),
            "controlAuthToken": "debug-control-token",
        }),
    ));
    assert!(launch.responses.is_empty(), "the launch waits");
    let configured = adapter.dispatch_request(request(3, "configurationDone", json!({})));
    assert!(
        configured.responses.iter().any(|response| {
            response["command"] == "launch" && !response["success"].as_bool().unwrap_or(true)
        }),
        "{:?}",
        configured.responses
    );
    assert!(adapter.simulator.is_none(), "no program runs");
    assert!(adapter.remote_session.is_none());
}

/// Specification 25 §5.10: the reason why the Simulator did not start stands with the Simulator. A
/// start that names itself therefore asks VS Code for no dialog, which would hold the start until
/// somebody closes it; any other launch leaves the dialog to VS Code. Catches the reason said twice,
/// and a card that says "Starting" for a minute behind a dialog.
#[test]
fn a_named_start_that_fails_asks_for_no_dialog() {
    let refused = |arguments: Value| {
        let mut adapter = DebugAdapter::new(crate::DebugSession::new());
        adapter.dispatch_request(request(1, "initialize", json!({})));
        let mut answers = adapter
            .dispatch_request(request(2, "launch", arguments))
            .responses;
        answers.extend(
            adapter
                .dispatch_request(request(3, "configurationDone", json!({})))
                .responses,
        );
        answers
            .into_iter()
            .find(|response| response["command"] == "launch")
            .expect("the launch's answer")
    };

    let named = refused(json!({ "simulatorLaunchId": "start-7" }));
    let reason = named["message"].as_str().expect("a reason");
    assert_eq!(named["success"], false);
    assert_eq!(named["body"]["error"]["format"], reason);
    assert_eq!(named["body"]["error"]["showUser"], false);

    let other = refused(json!({}));
    assert_eq!(
        (&other["success"], &other["message"]),
        (&json!(false), &json!(reason))
    );
    assert_eq!(other["body"], Value::Null);
}

/// Specification 44 NX-16 with the control protocol's `comm.apply`: the simulator's control server
/// edits the `io.toml` of the launch's project folder. The first Modbus driver creates the file, a
/// second one is added beside the first, and each answer says that a restart is required. Catches a
/// control server that writes another folder, and one that replaces the drivers already there.
#[test]
fn the_simulator_applies_communication_settings_to_the_launch_project() {
    trust_runtime::native::Toolchain::find()
        .expect("TRUST_TOOLCHAIN names the toolchain of specification 44 §4.6");
    let project = Project::new();
    let auth = "debug-control-token";
    // The operating system chooses the port when the control server binds it, so that no other test
    // can take a port reserved before (G53); the test asks the server for it.
    let mut adapter = launched(&project, "tcp://127.0.0.1:0", auth);
    let addr = adapter
        .simulator
        .as_ref()
        .expect("the launch runs the simulator")
        .control_server()
        .tcp_addr();

    let schema = send_control_request(
        addr,
        auth,
        json!({"id": 1, "type": "comm.schema", "params": {"protocol": "modbus_tcp"}}),
    );
    control_result(&schema, "comm.schema");
    let topology = send_control_request(addr, auth, json!({"id": 2, "type": "fleet.topology"}));
    control_result(&topology, "fleet.topology");

    let modbus = |id: u32, address: &str, unit_id: u32, input_start: u32, output_start: u32| {
        json!({
            "id": id,
            "type": "comm.apply",
            "params": {
                "protocol": "modbus_tcp",
                "action": "add",
                "params": {
                    "address": address,
                    "unit_id": unit_id,
                    "input_start": input_start,
                    "output_start": output_start,
                    "timeout_ms": 750,
                    "on_error": "warn"
                }
            }
        })
    };
    let create = send_control_request(addr, auth, modbus(3, "127.0.0.1:1502", 2, 5, 7));
    let created = control_result(&create, "comm.apply create");
    assert_eq!(created["lifecycle_effect"], "restart_required", "{create}");
    assert_eq!(created["applied"], true, "{create}");
    let io_toml = project.root.join("io.toml");
    let created_text = std::fs::read_to_string(&io_toml).expect("comm.apply creates io.toml");
    assert!(created_text.contains("127.0.0.1:1502"), "{created_text}");

    let update = send_control_request(addr, auth, modbus(4, "127.0.0.1:1503", 3, 9, 11));
    let updated = control_result(&update, "comm.apply update");
    assert_eq!(updated["lifecycle_effect"], "restart_required", "{update}");
    let updated_text = std::fs::read_to_string(&io_toml).expect("comm.apply updates io.toml");
    assert!(updated_text.contains("127.0.0.1:1502"), "{updated_text}");
    assert!(updated_text.contains("127.0.0.1:1503"), "{updated_text}");
    assert!(
        updated_text.matches("modbus-tcp").count() >= 2,
        "{updated_text}"
    );
    succeeded(&adapter.dispatch_request(request(9, "disconnect", json!({}))));
}

/// The simulator is a computer's runtime (specification 44 NX-16; specification 13): it connects
/// what the project connects, and Devices & Connections shows how each connection goes. A listener
/// stands in for each device; ADS alone has a port of its own, which this test does not take.
/// Catches a simulator that runs the `io.toml` drivers alone: its user adds a server, starts, and
/// waits for ever for its values.
#[test]
fn the_simulator_connects_what_the_project_connects() {
    trust_runtime::native::Toolchain::find()
        .expect("TRUST_TOOLCHAIN names the toolchain of specification 44 §4.6");
    let peers = ["EtherNet/IP", "OPC UA", "S7", "socket"].map(|name| {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a peer");
        listener
            .set_nonblocking(true)
            .expect("a peer that is asked");
        (name, listener)
    });
    let port = |name: &str| {
        let (_, listener) = peers
            .iter()
            .find(|(peer, _)| *peer == name)
            .expect("a peer");
        listener.local_addr().expect("its address").port()
    };
    let project = Project::with_main(&format!(
        "VAR_GLOBAL\n    Level : REAL;\n    Speed : REAL;\n    Heat : REAL;\n    Force : REAL;\nEND_VAR\n\
         PROGRAM Main\nVAR\n    Scale : Comm.TcpClient;\n    Reply : ARRAY[0..7] OF BYTE;\n    \
         Request : ARRAY[0..7] OF BYTE;\nEND_VAR\nScale(Enable := TRUE, Host := '127.0.0.1', \
         Port := {}, RxBuffer := Reply, TxBuffer := Request);\nEND_PROGRAM\n",
        port("socket")
    ));
    let write = |file: &str, text: String| {
        std::fs::write(project.root.join(file), text).expect("a file of the project");
    };
    write(
        "src/comm.st",
        include_str!("../../../../libraries/comm/src/comm.st").to_owned(),
    );
    write(
        "src/alarm.st",
        include_str!("../../../../libraries/alarm/src/alarm.st").to_owned(),
    );
    write(
        "runtime.toml",
        format!(
            "[bundle]\nversion = 1\n[resource]\nname = \"Line\"\ncycle_interval_ms = 10\n\
             [runtime.control]\nmode = \"debug\"\nendpoint = \"unix:///tmp/unused.sock\"\n\
             [runtime.log]\nlevel = \"info\"\n[runtime.retain]\nmode = \"none\"\n\
             save_interval_ms = 1000\n[runtime.watchdog]\nenabled = false\ntimeout_ms = 5000\n\
             action = \"halt\"\n[runtime.fault]\npolicy = \"halt\"\n[runtime.ads]\nenabled = true\n\
             [runtime.enip]\nenabled = true\n[runtime.opcua_client]\nenabled = true\n\
             [runtime.s7]\nenabled = true\n[runtime.sockets]\n\
             connect = [\"127.0.0.1:{}\", \"127.0.0.1:{}\"]\n",
            port("socket"),
            port("S7")
        ),
    );
    write(
        "ads.toml",
        "[[connections]]\nname = \"press\"\ntarget_net_id = \"127.0.0.1.1.1\"\n\
         host = \"127.0.0.1\"\ntransport = \"plain\"\ninsecure_transport = true\n\
         [[connections.points]]\nsymbol = \"Main.Level\"\nvar = \"Level\"\ntype = \"REAL\"\n"
            .to_owned(),
    );
    write(
        "enip.toml",
        format!(
            "[[connections]]\nname = \"motor\"\nhost = \"127.0.0.1\"\nport = {}\n\
             [[connections.points]]\nvar = \"Speed\"\ntag = \"Speed\"\n",
            port("EtherNet/IP")
        ),
    );
    write(
        "opcua_client.toml",
        format!(
            "[[connections]]\nname = \"boiler\"\nendpoint_url = \"opc.tcp://127.0.0.1:{}\"\n\
             security_policy = \"none\"\nsecurity_mode = \"none\"\nauth = \"anonymous\"\n\
             [[connections.points]]\nvar = \"Heat\"\nnode_id = \"ns=2;s=Heat\"\ntype = \"real\"\n",
            port("OPC UA")
        ),
    );
    write(
        "s7.toml",
        format!(
            "[[connections]]\nname = \"kiln\"\nhost = \"127.0.0.1\"\nport = {}\nslot = 1\n\
             [[connections.points]]\nvar = \"Force\"\naddress = \"DB1.DBD4\"\ntype = \"REAL\"\n",
            port("S7")
        ),
    );

    let mut adapter = launched(&project, "tcp://127.0.0.1:0", "line-token");
    let mut waiting: Vec<_> = peers.iter().collect();
    let deadline = Instant::now() + WallDuration::from_secs(20);
    while !waiting.is_empty() && Instant::now() < deadline {
        waiting.retain(|(_, listener)| listener.accept().is_err());
        std::thread::sleep(WallDuration::from_millis(20));
    }
    let missed: Vec<&str> = waiting.iter().map(|(name, _)| *name).collect();
    assert_eq!(missed, Vec::<&str>::new(), "nobody connected to these");

    let simulator = adapter.simulator.as_ref().expect("the program runs");
    let ControlEndpoint::Tcp(address) = simulator.control_server().endpoint() else {
        panic!("a TCP endpoint");
    };
    let answer = send_control_request(
        *address,
        "line-token",
        json!({"id": 9, "type": "fleet.topology"}),
    );
    let reported = control_result(&answer, "fleet.topology");
    for protocol in ["ads", "enip", "opcua_client", "s7"] {
        let endpoint = reported["hosts"][0]["runtimes"][0]["endpoints"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|endpoint| endpoint["protocol"] == protocol)
            .unwrap_or_else(|| panic!("no {protocol} in {reported}"));
        assert!(
            endpoint["live"].is_object(),
            "it says how its {protocol} client goes: {endpoint}"
        );
    }
    adapter.dispatch_request(request(4, "disconnect", json!({})));
}
