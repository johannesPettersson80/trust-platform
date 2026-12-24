//! A program installed on a computer brings its project's configuration (specification 34 §11.2,
//! "A computer takes the project's configuration"): the resource it runs as, its cycle, its log level
//! and its I/O drivers, with the computer's own settings kept.

use super::*;

/// The example as a project of its own: its program declares the resource `Line1`, and its
/// `runtime.toml` and `io.toml` say that resource, a 100 ms cycle, the log level `warn` and the
/// loopback driver. The computer that runs the example is the resource `MarkerRes` with a 50 ms
/// cycle, the log level `info` and the simulated driver.
fn the_projects_own_program() -> BuiltProgram {
    build_program(
        EXAMPLE,
        &[
            (
                "src/Configuration.st",
                "TASK Cycle (INTERVAL := T#50ms, PRIORITY := 1);",
                "RESOURCE Line1 ON PLC\nTASK Cycle (INTERVAL := T#50ms, PRIORITY := 1);",
            ),
            (
                "src/Configuration.st",
                "VAR_CONFIG",
                "END_RESOURCE\nVAR_CONFIG",
            ),
            ("runtime.toml", "name = \"MarkerRes\"", "name = \"Line1\""),
            (
                "runtime.toml",
                "cycle_interval_ms = 50",
                "cycle_interval_ms = 100",
            ),
            ("runtime.toml", "level = \"info\"", "level = \"warn\""),
            ("io.toml", "driver = \"simulated\"", "driver = \"loopback\""),
        ],
    )
}

/// `text` as TOML.
fn toml_of(text: &str) -> toml::Value {
    toml::from_str(text).unwrap_or_else(|error| panic!("not TOML: {error}\n{text}"))
}

/// Worked by hand. The computer runs the example as the resource `MarkerRes`, at 50 ms, with the
/// log level `info` and the simulated driver. The program that is installed was built in a project
/// whose program declares `RESOURCE Line1` and whose files say `Line1`, 100 ms, `warn` and the
/// loopback driver. After the install, while the resource is still Stopped:
///
/// - the computer's `runtime.toml` is what it was with those three values changed and nothing
///   else, so its endpoint, its token and every other table are as the computer had them;
/// - its `io.toml` names the loopback driver, with the safe state it had.
///
/// The `restart` then starts the program, which the runtime runs only under a `runtime.toml` that
/// names its RESOURCE (`check_resource`), and the scan keeps 100 ms: `config.get` says so and ten
/// scans take about a second, not half of it. `config.get` also says the log level `warn`, which
/// the restart takes with the program (§11.2). The runtime reports the loopback driver, and from the
/// restart on `Line1` as its resource, in `status` and in the picture of itself, under the runtime ID that
/// it had. Catches an install that brings the program alone: the computer then keeps its own resource
/// name, cycle and drivers, and the files that this test compares are the computer's old ones. Catches a
/// runtime that goes by the name that its process started with, so that no tool knows whose program it runs.
#[test]
fn an_installed_program_runs_with_the_projects_configuration() {
    let runtime = ExampleRuntime::new(EXAMPLE).start();
    runtime.wait_for_snapshot(WAIT, "a running scan", |_| true);
    stop_the_program(&runtime);
    let runtime_toml = runtime.project().join("runtime.toml");
    let io_toml = runtime.project().join("io.toml");
    let computers_runtime = fs::read_to_string(&runtime_toml).expect("the computer's runtime.toml");
    let computers_io = fs::read_to_string(&io_toml).expect("the computer's io.toml");
    for held in [
        "name = \"MarkerRes\"",
        "cycle_interval_ms = 50",
        "level = \"info\"",
    ] {
        assert!(computers_runtime.contains(held), "{computers_runtime}");
    }
    assert!(
        computers_io.contains("driver = \"simulated\""),
        "{computers_io}"
    );

    let project = the_projects_own_program();
    let container = encode_image(1, &project.program, &project.record)
        .expect("encode the container of the project's program");
    let transfer = upload(&runtime, &container);
    let installed = runtime.control_request(
        json!({"id": 20, "type": "program.install", "params": {"transfer": transfer}}),
    );
    assert_eq!(result_of(&installed)["status"], json!("installed"));
    assert_eq!(
        runtime.status().state,
        "stopped",
        "an install does not start"
    );
    let stopped = runtime.control_request(json!({"id": 21, "type": "status"}));
    assert_eq!(result_of(&stopped)["resource"], json!("MarkerRes"));

    let expected_runtime = computers_runtime
        .replace("name = \"MarkerRes\"", "name = \"Line1\"")
        .replace("cycle_interval_ms = 50", "cycle_interval_ms = 100")
        .replace("level = \"info\"", "level = \"warn\"");
    let after_runtime = fs::read_to_string(&runtime_toml).expect("the installed runtime.toml");
    assert_eq!(
        toml_of(&after_runtime),
        toml_of(&expected_runtime),
        "{after_runtime}"
    );
    let expected_io = computers_io.replace("driver = \"simulated\"", "driver = \"loopback\"");
    let after_io = fs::read_to_string(&io_toml).expect("the installed io.toml");
    assert_eq!(toml_of(&after_io), toml_of(&expected_io), "{after_io}");

    start_the_program(&runtime);

    let config = runtime.control_request(json!({"id": 30, "type": "config.get"}));
    assert_eq!(result_of(&config)["resource.cycle_interval_ms"], json!(100));
    assert_eq!(result_of(&config)["log.level"], json!("warn"));
    let first = runtime.wait_for_snapshot(WAIT, "a scan of the new run", |s| s.scan() >= 2);
    let started = std::time::Instant::now();
    runtime.wait_for_snapshot(CLIMB, "ten scans later", |s| s.scan() >= first.scan() + 10);
    assert!(
        started.elapsed() >= Duration::from_millis(750),
        "ten scans at 100 ms take about a second, they took {:?}",
        started.elapsed()
    );
    let status = runtime.control_request(json!({"id": 31, "type": "status"}));
    let drivers: Vec<&str> = result_of(&status)["io_drivers"]
        .as_array()
        .expect("the status lists the I/O drivers")
        .iter()
        .map(|driver| driver["name"].as_str().expect("a driver name"))
        .collect();
    assert_eq!(drivers, ["loopback"], "{status}");
    let names = ["resource", "plc_name"].map(|name| &result_of(&status)[name]);
    assert_eq!(names, [&json!("Line1"); 2], "{status}");
    assert_eq!(
        result_of(&status)["runtime_id"],
        result_of(&stopped)["runtime_id"]
    );
    let picture = runtime.control_request(json!({"id": 32, "type": "fleet.topology"}));
    let own = &result_of(&picture)["hosts"][0]["runtimes"][0];
    assert_eq!(
        (&own["runtime_id"], &own["name"]),
        (&json!("Line1"), &json!("Line1")),
        "{picture}"
    );
}

/// Worked by hand (specification 34 STATE-08 and §11.2, specification 11 §6.8.1). The computer
/// starts in production with debugging off (TARGET-11). Even after install, `config.get` still
/// says `production` and off, and `status` reports the default capacity of 1,000. The restart
/// takes the project's `debug` mode, enables `debug.state` and sets the capacity to 2.
///
/// The refused `debug.state` records `feature_disabled` and stopping the program records
/// `safe_state_applied`. Restart clears the store. In the new run either `Cycle` or `ScreenTask`
/// can miss a deadline and add `task_overrun` (logged as `runtime_overrun`) alongside the
/// `write_rejected` events. Neither task calls a Rust POU that could raise `rust_budget_exceeded`.
/// A fault would record `fault` (logged as `runtime_fault`) and `safe_state_applied` or
/// `safe_state_failed`. `control_audit` is a log line. Only a failed audit send would add
/// `audit_dropped` to the store.
///
/// 40000 exceeds the INT maximum of 32767. The event thread logs each refusal before storing
/// it, so the fourth logged refusal proves the store has processed the first three. Asking for
/// three events must return exactly two, whatever their types. This catches a restart that
/// keeps production mode or debugging disabled, and a store that still holds 1,000 and would
/// return three events even if `status` reported 2 (review of #1247).
#[test]
fn a_restart_takes_the_projects_control_mode_debug_surface_and_event_store() {
    let runtime = ExampleRuntime::new(EXAMPLE).start();
    runtime.wait_for_snapshot(WAIT, "a running scan", |_| true);
    let refused = runtime.control_request(json!({"id": 10, "type": "debug.state"}));
    assert_eq!(
        refused["error_code"],
        json!("feature_disabled"),
        "{refused}"
    );
    stop_the_program(&runtime);

    let project = build_program(
        EXAMPLE,
        &[
            ("runtime.toml", "mode = \"production\"", "mode = \"debug\""),
            (
                "runtime.toml",
                "debug_enabled = false",
                "debug_enabled = true",
            ),
            (
                "runtime.toml",
                "[runtime.web]",
                "[runtime.events]\ncapacity = 2\n\n[runtime.web]",
            ),
        ],
    );
    let container = encode_image(1, &project.program, &project.record)
        .expect("encode the container of the project's program");
    let transfer = upload(&runtime, &container);
    let installed = runtime.control_request(
        json!({"id": 20, "type": "program.install", "params": {"transfer": transfer}}),
    );
    assert_eq!(result_of(&installed)["status"], json!("installed"));
    let config = runtime.control_request(json!({"id": 21, "type": "config.get"}));
    assert_eq!(result_of(&config)["control.mode"], json!("production"));
    assert_eq!(result_of(&config)["control.debug_enabled"], json!(false));
    let status = runtime.control_request(json!({"id": 22, "type": "status"}));
    assert_eq!(result_of(&status)["event_capacity"], json!(1_000));

    start_the_program(&runtime);
    runtime.wait_for_snapshot(WAIT, "a scan of the new run", |s| s.scan() >= 2);

    let config = runtime.control_request(json!({"id": 30, "type": "config.get"}));
    assert_eq!(result_of(&config)["control.mode"], json!("debug"));
    assert_eq!(result_of(&config)["control.debug_enabled"], json!(true));
    let served = runtime.control_request(json!({"id": 31, "type": "debug.state"}));
    result_of(&served);
    let status = runtime.control_request(json!({"id": 32, "type": "status"}));
    assert_eq!(result_of(&status)["event_capacity"], json!(2));

    // Two pending writes to the same target coalesce. Wait for each refusal in the log,
    // where a later event cannot evict it, before queuing the next write.
    for count in 1..=4 {
        let queued = runtime.control_request(json!({
            "id": 40 + count,
            "type": "set",
            "params": {"target": "global:Counter", "value": "40000"},
        }));
        assert_eq!(result_of(&queued)["status"], json!("queued"));
        runtime.wait_until(WAIT, "the refused Counter write in the runtime log", || {
            let logged = runtime
                .logged_events()
                .iter()
                .filter(|line| {
                    line["event"] == "write_rejected" && line["data"]["target"] == "Counter"
                })
                .count();
            logged >= count
        });
    }
    let tail = runtime.control_request(json!({
        "id": 45, "type": "events.tail", "params": {"limit": 3},
    }));
    let events = result_of(&tail)["events"].as_array().expect("events");
    assert_eq!(events.len(), 2, "{tail}");
}

/// The S7 file of a project whose oven controller nothing answers for: port 1 of this computer, where
/// no PLC listens.
const OVEN: &str = r#"[[connections]]
name = "Oven"
host = "127.0.0.1"
port = 1
slot = 1

[[connections.points]]
var = "oven_speed"
address = "DB10.DBD4"
type = "REAL"
"#;

/// The names of the S7 connections that the program runs with, as the runtime reports them.
fn s7_connections(runtime: &Runtime, id: u64) -> Vec<String> {
    let report = runtime.control_request(json!({"id": id, "type": "fleet.topology"}));
    let mut found = Vec::new();
    let mut left = vec![result_of(&report)];
    while let Some(value) = left.pop() {
        match value {
            Value::Object(object) => {
                if object.get("protocol") == Some(&json!("s7")) {
                    let name = object.get("name").and_then(Value::as_str);
                    found.extend(name.map(str::to_owned));
                }
                left.extend(object.values());
            }
            Value::Array(list) => left.extend(list),
            _ => {}
        }
    }
    found.sort();
    found.dedup();
    found
}

/// Specification 34 §11.2, "A computer takes the project's clients", worked by hand. The computer runs
/// the example, which reaches no PLC. The installed program has the variable `oven_speed`, and its
/// project brings the S7 client `Oven` for it and its allowed addresses. After the install the reply
/// lists `s7`, the file of the client lies beside the computer's `runtime.toml`, which turns the client
/// on and takes both lists and is otherwise what it was; the next `restart` runs the program with
/// `Oven`. A second install that brings no client takes it away again, with its file and its section.
/// Catches a Download after which the program runs without its PLC, one that needs somebody to copy a
/// file to the computer, and a client that stays although the project turned it off.
#[test]
fn an_installed_program_runs_with_the_clients_of_its_project() {
    let runtime = ExampleRuntime::new(EXAMPLE).start();
    runtime.wait_for_snapshot(WAIT, "a running scan", |_| true);
    assert_eq!(s7_connections(&runtime, 9), Vec::<String>::new());
    stop_the_program(&runtime);
    let file = |name: &str| runtime.project().join(name);
    let computers = fs::read_to_string(file("runtime.toml")).expect("the computer's runtime.toml");
    let project = build_program(
        EXAMPLE,
        &[(
            "src/Configuration.st",
            "CONFIGURATION MarkerCounter",
            "CONFIGURATION MarkerCounter\nVAR_GLOBAL\n    oven_speed : REAL;\nEND_VAR",
        )],
    );
    let container = encode_image(1, &project.program, &project.record)
        .expect("encode the container of the project's program");
    let install = |id: u64, clients: Value| {
        let transfer = upload(&runtime, &container);
        let params = json!({
            "transfer": transfer,
            "clients": clients,
            "sockets": { "connect": ["10.0.1.9:2000"], "listen": [2001] },
        });
        let request = json!({"id": id, "type": "program.install", "params": params});
        result_of(&runtime.control_request(request)).clone()
    };

    let taken = install(20, json!({ "s7": OVEN }));

    assert_eq!(taken["clients"], json!(["s7"]), "{taken}");
    assert_eq!(
        fs::read_to_string(file("s7.toml")).expect("the client's file"),
        OVEN
    );
    let mut expected = toml_of(&computers);
    let settings = expected["runtime"]
        .as_table_mut()
        .expect("the runtime's settings");
    settings.insert("s7".to_owned(), toml_of("enabled = true"));
    settings.insert(
        "sockets".to_owned(),
        toml_of("connect = [\"10.0.1.9:2000\"]\nlisten = [2001]"),
    );
    let after = fs::read_to_string(file("runtime.toml")).expect("the installed runtime.toml");
    assert_eq!(toml_of(&after), expected, "{after}");
    start_the_program(&runtime);
    assert_eq!(s7_connections(&runtime, 30), ["Oven"]);

    stop_the_program(&runtime);
    let taken = install(40, json!({}));

    assert_eq!(taken["clients"], json!([]), "{taken}");
    assert!(!file("s7.toml").exists(), "the file goes with its client");
    let settings = expected["runtime"]
        .as_table_mut()
        .expect("the runtime's settings");
    settings.remove("s7");
    let after = fs::read_to_string(file("runtime.toml")).expect("the installed runtime.toml");
    assert_eq!(toml_of(&after), expected, "{after}");
    start_the_program(&runtime);
    assert_eq!(s7_connections(&runtime, 50), Vec::<String>::new());
}
