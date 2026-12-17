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
/// the restart takes with the program (§11.2). The runtime reports the loopback driver. Catches an
/// install that brings the program alone: the computer then keeps its own resource name, cycle
/// and drivers, and the files that this test compares are the computer's old ones.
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
}

/// The logical times of the refused writes that the event store holds, oldest first.
fn refused_writes(runtime: &Runtime, id: u64) -> Vec<i64> {
    let events = runtime.control_request(json!({"id": id, "type": "events.tail"}));
    let mut times: Vec<i64> = result_of(&events)["events"]
        .as_array()
        .expect("events")
        .iter()
        .filter(|event| event["type"] == json!("write_rejected"))
        .filter_map(|event| event["time_ns"].as_i64())
        .collect();
    times.sort_unstable();
    times
}

/// Queues a write that the scan refuses, 40000 into the INT `Counter`, waits until its event is in
/// the store, and returns the event's logical time, which none of `seen` has.
fn refuse_a_write(runtime: &Runtime, id: u64, seen: &[i64]) -> i64 {
    let queued = runtime.control_request(json!({
        "id": id,
        "type": "set",
        "params": {"target": "global:Counter", "value": "40000"},
    }));
    result_of(&queued);
    let mut new = None;
    runtime.wait_until(WAIT, "the refused write in the event store", || {
        new = refused_writes(runtime, id + 1)
            .into_iter()
            .find(|time| !seen.contains(time));
        new.is_some()
    });
    new.expect("the refused write's event")
}

/// Worked by hand. The computer runs the example in production with the debug surface off, as
/// truST installs a computer (TARGET-11), and its event store keeps the default 1,000 events. The
/// program that is installed was built in a project whose `runtime.toml` says `mode = "debug"`,
/// `debug_enabled = true` and an event store of 2 events. Before the `restart`, a `debug.state`
/// request is refused as `feature_disabled`, and after the install `config.get` still says
/// `production` and off, since the settings take effect at the restart. After it, `config.get`
/// says `debug` and on and `debug.state` is served. Three writes that the scan refuses (40000
/// does not fit the INT `Counter`) each leave an event, and the store keeps the newest two: those
/// of the second and the third write. Catches a restart that keeps the control mode, the debug
/// surface and the event store's size that the process started with, so that a program
/// downloaded for debugging could not be debugged until the service started again (review of
/// #1247).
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

    start_the_program(&runtime);
    runtime.wait_for_snapshot(WAIT, "a scan of the new run", |s| s.scan() >= 2);

    let config = runtime.control_request(json!({"id": 30, "type": "config.get"}));
    assert_eq!(result_of(&config)["control.mode"], json!("debug"));
    assert_eq!(result_of(&config)["control.debug_enabled"], json!(true));
    let served = runtime.control_request(json!({"id": 31, "type": "debug.state"}));
    result_of(&served);
    let first = refuse_a_write(&runtime, 40, &[]);
    let second = refuse_a_write(&runtime, 42, &[first]);
    let third = refuse_a_write(&runtime, 44, &[first, second]);
    assert_eq!(refused_writes(&runtime, 46), [second, third]);
}
