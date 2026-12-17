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
/// scans take about a second, not half of it. The runtime reports the loopback driver. Catches an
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
