//! A computer's runtime that starts without a program (specification 11 §6.8, the first bullet;
//! specification 34 STATE-08, the paragraph "A chip whose application region holds no program";
//! specification 44 NX-15): `trust-runtime run` of a project folder that holds `runtime.toml` and
//! `io.toml` and no `program.tpi`, as the service of a computer that truST was installed on over SSH
//! starts before the first deployment. It serves its control link Stopped and without a fault,
//! refuses a `restart` with the reason it has no program, and starts the program that
//! `program.install` installs when the `restart` that follows asks. Every test runs the real binary
//! on a private copy of an example project that is not built.

use super::*;

/// The runtime of a copy of the example that holds no program, as `trust-runtime run` starts it,
/// with the retain settings that every project that truST writes has: retained values in
/// `retain.bin` beside `runtime.toml` (specification 11 §6.7).
fn runtime_without_a_program() -> ExampleRuntime {
    ExampleRuntime::new(EXAMPLE)
        .without_a_program()
        .edit_source(
            "runtime.toml",
            "[runtime.retain]\nmode = \"none\"",
            "[runtime.retain]\nmode = \"file\"\npath = \"retain.bin\"",
        )
}

/// The program of `STEP_TWO`, built from a project whose retained values are kept in `retain.bin`,
/// as those of [`runtime_without_a_program`] are: a download brings the project's retain mode to the
/// computer's `runtime.toml` (specification 34 §11.2, "A computer takes the project's
/// configuration"), so the program's own project must keep the file for its exit to save it.
fn step_two_program_with_a_retain_file() -> BuiltProgram {
    build_program(
        EXAMPLE,
        &[
            ("src/Main.st", STEP_ONE, STEP_TWO),
            (
                "runtime.toml",
                "[runtime.retain]\nmode = \"none\"",
                "[runtime.retain]\nmode = \"file\"\npath = \"retain.bin\"",
            ),
        ],
    )
}

/// Waits until the runtime reports the stopped state, which a runtime without a program reaches
/// once it has opened its start gate.
fn wait_until_stopped(runtime: &Runtime) {
    runtime.wait_until(WAIT, "the stopped state", || {
        runtime.status().state == "stopped"
    });
}

/// Why the project of `runtime` holds no program (specification 11 §6.8): the text that `validate`,
/// `deploy` and the registry refuse the folder with, which names the path of the missing image.
fn missing_image_reason(runtime: &Runtime) -> String {
    format!(
        "missing program.tpi at {} (run `trust-runtime build` to build the project)",
        runtime.project().join("program.tpi").display()
    )
}

/// A `restart` request `id` of `mode`, answered.
fn restart(runtime: &Runtime, id: u64, mode: &str) -> Value {
    runtime.control_request(json!({"id": id, "type": "restart", "params": {"mode": mode}}))
}

#[test]
fn a_project_without_a_program_starts_stopped() {
    // Specification 11 §6.8, the first bullet, and 34 STATE-08: `trust-runtime run` of a folder
    // with `runtime.toml` and `io.toml` and no `program.tpi` starts as a chip without an installed
    // program does. Its control endpoint answers, `status` reports `stopped` with no fault,
    // `program.active` and `program.sources` answer `null` for the program it does not hold, its
    // web interface serves, no scan runs, and with `[runtime.retain] mode = "file"` it keeps no
    // retain file, for it holds no program whose values the file could keep. Wrong behaviour: the
    // runtime refuses the folder and ends, as before (the first request finds nobody), starts
    // faulted, scans a program that is not there, or opens a retain file for a program it does not
    // run.
    let runtime = runtime_without_a_program().web().start();
    wait_until_stopped(&runtime);

    let status = runtime.control_request(json!({"id": 1, "type": "status"}));
    let status = result_of(&status);
    assert_eq!(status["state"], json!("stopped"));
    assert_eq!(status["fault"], Value::Null, "no program is no fault");
    let active = runtime.control_request(json!({"id": 2, "type": "program.active"}));
    assert_eq!(
        result_of(&active),
        &json!({"active": null, "previous": null})
    );
    assert_eq!(
        program_sources(&runtime, 3),
        Value::Null,
        "the program that does nothing is no program of the debugger"
    );
    let events = ureq::get(&format!("{}/api/events?limit=1", runtime.web_base()))
        .call()
        .expect("the web interface answers while the runtime holds no program")
        .body_mut()
        .read_to_string()
        .expect("read the web answer");
    let events: Value = serde_json::from_str(&events).expect("the web answer is JSON");
    assert_eq!(events["ok"], json!(true), "{events}");
    let health = runtime.control_request(json!({"id": 4, "type": "health"}));
    assert_eq!(
        result_of(&health)["io_drivers"],
        json!([]),
        "no I/O driver is built without a program"
    );

    hold_for(Duration::from_millis(400));
    assert!(runtime.snapshot().is_none(), "no program scans");
    assert_eq!(runtime.status().state, "stopped");
    assert!(
        !runtime.project().join("retain.bin").exists(),
        "a runtime without a program writes no retain file"
    );
}

#[test]
fn restart_without_a_program_is_refused_with_the_reason() {
    // Specification 34 STATE-08 and 11 §6.8: a runtime without a program refuses `restart` with the
    // stable code `resource_not_running` and `no installed program: <reason>`, here the reason of a
    // project without `program.tpi`, with the path of the missing image. The refusal queues
    // nothing, and the log says why the runtime waits. Wrong behaviour: the restart is queued
    // and the scan thread, which has no program to start, faults; it is refused with the plain
    // "resource is stopped", which hides why; or the refusal names another path.
    let runtime = runtime_without_a_program().start();
    wait_until_stopped(&runtime);
    let reason = missing_image_reason(&runtime);

    for (id, mode) in [(5, "cold"), (6, "warm")] {
        let refused = restart(&runtime, id, mode);
        assert_eq!(refused["ok"], json!(false), "{refused}");
        assert_eq!(
            refused["error"],
            json!(format!("no installed program: {reason}")),
            "{refused}"
        );
        assert_eq!(
            refused["error_code"],
            json!("resource_not_running"),
            "{refused}"
        );
    }

    hold_for(Duration::from_millis(300));
    let status = runtime.status();
    assert_eq!(
        (status.state.as_str(), status.fault.as_str()),
        ("stopped", "none"),
        "a refused restart changes nothing"
    );
    runtime.wait_until(WAIT, "the log line that names the reason", || {
        runtime.logged_events().iter().any(|event| {
            event["event"] == json!("no_installed_program")
                && event["data"]["reason"] == json!(reason)
        })
    });
}

#[test]
fn a_bytecode_project_starts_stopped_with_the_rebuild_reason() {
    // Specification 11 §6.8 and 44 NX-15: a folder that holds the bytecode engine's `program.stbc`
    // and no `program.tpi` starts without a program as well, and its `restart` is refused with the
    // reason that tells how to get one: the project is built again. Wrong behaviour: the refusal
    // says that the image is missing for a project that holds a program of another engine, or the
    // runtime refuses the folder at its start.
    let runtime = runtime_without_a_program()
        .add_file("program.stbc", "bytecode of the engine that is gone")
        .start();
    wait_until_stopped(&runtime);

    let refused = restart(&runtime, 7, "cold");
    assert_eq!(refused["ok"], json!(false), "{refused}");
    assert_eq!(
        refused["error"],
        json!(format!(
            "no installed program: the project holds program.stbc of the bytecode engine, which this runtime does not run: rebuild the project with `trust-runtime build --project {}`",
            runtime.project().display()
        )),
        "{refused}"
    );
    assert_eq!(
        refused["error_code"],
        json!("resource_not_running"),
        "{refused}"
    );
    assert_eq!(runtime.status().fault, "none");
}

#[test]
fn an_installed_program_starts_on_restart() {
    // Specification 11 §6.8 and 34 §11.2: `program.install` is accepted while the runtime holds no
    // program, writes the program as the project's `program.tpi` and leaves the resource Stopped;
    // `program.active` then names it, sequence 0 of a folder that is no program store; and the
    // `restart` that follows is no longer refused: it loads the program and starts it, so the
    // resource runs, `%MW0` climbs by two in each scan (`STEP_TWO`), its `program.sources` answer
    // names the program and the I/O driver of `io.toml` is built, and its exit saves `retain.bin`,
    // as the retain settings of `runtime.toml`, which the download brings from the program's project
    // (specification 34 §11.2), say (specification 11 §6.7), which the runtime
    // without a program did not (the first and the last test). Wrong behaviour: the refusal
    // outlasts the install, because the reason was fixed at the start; the install is refused for
    // want of a program to replace; the install starts the program itself; the restart starts the
    // program that does nothing, which runs without a scan; or the program that started has none
    // of the settings of the project that a start applies.
    let mut runtime = runtime_without_a_program().start();
    wait_until_stopped(&runtime);
    let step_two = step_two_program_with_a_retain_file();
    let container = encode_image(1, &step_two.program, &step_two.record)
        .expect("encode the container of the program");
    let sha256 = hex(&Sha256::digest(&step_two.program));

    let transfer = upload(&runtime, &container);
    let installed = runtime.control_request(
        json!({"id": 20, "type": "program.install", "params": {"transfer": transfer}}),
    );
    let installed = result_of(&installed);
    assert_eq!(installed["status"], json!("installed"));
    assert_eq!(installed["program_sha256"], json!(sha256));
    assert_eq!(
        runtime.status().state,
        "stopped",
        "an install does not start"
    );
    assert_eq!(
        fs::read(runtime.project().join("program.tpi")).expect("the project's program"),
        step_two.program,
        "the install wrote the project's program"
    );
    let active = runtime.control_request(json!({"id": 21, "type": "program.active"}));
    assert_eq!(
        result_of(&active),
        &json!({
            "active": {"sequence": 0, "program_sha256": sha256, "bytes": step_two.program.len()},
            "previous": null,
        })
    );

    start_the_program(&runtime);
    assert_climbs_by(&runtime, u64::MAX, 2);
    let sources = program_sources(&runtime, 22);
    assert!(
        sources["source_sha256"].is_string(),
        "the debugger holds the program that started: {sources}"
    );
    let health = runtime.control_request(json!({"id": 23, "type": "health"}));
    assert!(
        result_of(&health)["io_drivers"]
            .as_array()
            .is_some_and(|drivers| !drivers.is_empty()),
        "the program that started has the I/O driver of io.toml: {health}"
    );

    runtime.ctl_ok(&["shutdown", "--exit"]);
    let exit = runtime.wait_for_exit(Duration::from_secs(10));
    assert!(exit.success(), "the process exits with status 0: {exit}");
    assert!(
        runtime.project().join("retain.bin").is_file(),
        "the program that started saves the retained values at its exit"
    );
}

#[test]
fn the_explicit_exit_ends_a_process_without_a_program() {
    // Specification 34 STATE-08: the explicit exit, `shutdown` with `{"exit": true}`, ends the
    // process of a resource that is Stopped with status 0, and a resource that holds no program
    // has no stop to report: it writes no retain file at its end, with `[runtime.retain] mode =
    // "file"`. Wrong behaviour: the thread waits in Stopped for a restart that the exit does not
    // wake, the exit stops a program that was never started and ends with a failure status, or
    // its stop saves a retain file.
    let mut runtime = runtime_without_a_program().start();
    wait_until_stopped(&runtime);

    runtime.ctl_ok(&["shutdown", "--exit"]);

    let exit = runtime.wait_for_exit(Duration::from_secs(10));
    assert!(
        exit.success(),
        "the process exits with status 0: {exit}\n{}",
        runtime.diagnostics()
    );
    assert!(
        !runtime.project().join("retain.bin").exists(),
        "the exit of a runtime without a program writes no retain file"
    );
}
