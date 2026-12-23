//! The documented `ctl` workflows, run against the real `trust-runtime play` process: a real
//! control endpoint, real scans and real I/O. Each test owns one runtime.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

#[path = "support/runtime_process.rs"]
mod runtime_process;

use std::time::Duration;

use runtime_process::{describe, hold_for, stderr_text, ExampleRuntime, Runtime, CLIMB, WAIT};

/// examples/web_ui_complete_project, the motor station, as its README walks it.
#[path = "runtime_ctl_journeys/web_ui_complete_project.rs"]
mod web_ui_complete_project;

/// The event store and the log tell what a program's start recorded.
#[path = "runtime_ctl_journeys/start_events.rs"]
mod start_events;

/// The journeys' `ctl` asks a read again when its reply ran out, and nothing else.
#[path = "runtime_ctl_journeys/ctl_retry.rs"]
mod ctl_retry;

/// The stable refusal in control/program_handlers.rs (STEP_REQUIRES_HOLD_MESSAGE).
const STEP_REQUIRES_HOLD: &str =
    "stepping requires the scan to be held by the debugger (a breakpoint or a debug-mode pause)";

#[test]
fn io_write_of_an_integer_to_an_int_binding_keeps_the_plc_running() {
    // #135: `io-write %MW0 41` stored INT 41 into the INT binding, and the PLC faulted and halted.
    // Spec 11, "Runtime control I/O and variable mutation contract": an untyped integer takes the
    // declared type of its destination. prove_counter_write shows that the write landed, by
    // arithmetic on the snapshots, with no time window.
    let mut runtime = ExampleRuntime::new("memory_marker_counter").start();
    let write = runtime.prove_counter_write(41, 1);
    let after = &write.after;
    // %QW0 latched the cycle-start value 41 at the landing cycle, and then one per scan.
    assert_eq!(
        after.int("%QW0") + 1,
        after.int("%MW0"),
        "%QW0 must sit one below the write-back"
    );
    assert_eq!(
        after.int("%QW0"),
        41 + (after.scan() as i64 - write.landing_scan),
        "%QW0 must latch 41 at the landing cycle"
    );
    runtime.assert_running_without_fault();

    runtime.ctl_ok(&["io-force", "%MW0", "41"]);
    runtime.wait_for_snapshot(WAIT, "%MW0 forced at 41", |s| {
        s.int("%MW0") == 41 && s.forced("%MW0")
    });
    // Five more scans while forced: each one still reads 41, and the scan counter advances.
    let mut scan = runtime.scan();
    for _ in 0..5 {
        let next =
            runtime.wait_for_snapshot(WAIT, "the next scan while forced", |s| s.scan() > scan);
        assert_eq!(
            next.int("%MW0"),
            41,
            "forced %MW0 changed at scan {}",
            next.scan()
        );
        assert!(
            next.forced("%MW0"),
            "%MW0 lost its force at scan {}",
            next.scan()
        );
        scan = next.scan();
    }

    runtime.ctl_ok(&["io-unforce", "%MW0"]);
    runtime.wait_for_snapshot(WAIT, "%MW0 counting again after io-unforce", |s| {
        !s.forced("%MW0") && s.int("%MW0") > 41
    });
    runtime.assert_running_without_fault();
}

#[test]
fn out_of_range_io_write_is_rejected_without_a_fault() {
    // Spec 11 (I/O contract) and spec 34 section 4.3.1: 40000 does not fit INT, so only that
    // request is rejected, as a write_rejected event, and the PLC keeps running. This test asserts
    // the observable effects on the process image; rejected_io_write_is_listed_by_ctl_events
    // checks the event itself through `ctl events`.
    let mut runtime = ExampleRuntime::new("memory_marker_counter").start();
    let before = runtime
        .wait_for_snapshot(WAIT, "the first scan", |_| true)
        .scan();

    let queued = runtime.ctl_ok(&["io-write", "%MW0", "40000"]);
    assert!(
        queued.contains("queued"),
        "io-write must accept the request: {queued}"
    );
    // Three scans bring the queued request to a scan boundary, where it is applied or rejected.
    let after = runtime.wait_for_snapshot(WAIT, "three scans after the write", |s| {
        s.scan() >= before + 3
    });
    let later = runtime.wait_for_snapshot(WAIT, "two more scans", |s| s.scan() >= after.scan() + 2);

    assert_ne!(
        after.int("%MW0"),
        40_000,
        "a rejected write must not reach %MW0"
    );
    assert_ne!(
        later.int("%MW0"),
        40_000,
        "a rejected write must not reach %MW0"
    );
    // The counter keeps counting one per scan, so the rejected request changed nothing.
    let scans = (later.scan() - after.scan()) as i64;
    assert_eq!(
        later.int("%MW0") - after.int("%MW0"),
        scans,
        "%MW0 must keep counting one per scan"
    );
    runtime.assert_running_without_fault();
}

#[test]
fn production_pause_refuses_steps_and_resume_restarts_the_scan() {
    // #136: after a production `pause` the scheduler holds the scan, not the debugger, so there
    // is no hold to step from. Each step is refused before anything is armed (program_handlers.rs).
    let mut runtime = ExampleRuntime::new("memory_marker_counter")
        .debug_enabled(true)
        .start();
    runtime.wait_for_snapshot(WAIT, "a running scan", |s| s.scan() >= 2);

    runtime.ctl_ok(&["pause"]);
    runtime.wait_until(WAIT, "the production pause to report paused", || {
        runtime.status().state == "paused"
    });
    let paused_at = runtime.scan();
    // Several 50 ms scans: a running scheduler would move the counter within this window.
    hold_for(Duration::from_millis(300));
    assert_eq!(
        runtime.scan(),
        paused_at,
        "the scan counter must stop while paused"
    );

    for step in ["step-over", "step-in", "step-out"] {
        let output = runtime.ctl(&[step]);
        assert!(
            !output.status.success(),
            "`ctl {step}` must be refused after a production pause"
        );
        assert!(
            stderr_text(&output).contains(STEP_REQUIRES_HOLD),
            "`ctl {step}` must be refused with the stable message: {}",
            stderr_text(&output)
        );
    }
    assert_eq!(
        runtime.scan(),
        paused_at,
        "refused steps must not move the scan"
    );

    runtime.ctl_ok(&["resume"]);
    runtime.wait_for_snapshot(WAIT, "the scan to advance after resume", |s| {
        s.scan() > paused_at
    });
    runtime.assert_running_without_fault();
}

#[test]
fn debug_mode_pause_accepts_a_step_and_resume_continues() {
    // Debug mode: `pause` holds the scan at the debugger, which then accepts a step (spec 11,
    // section 6.9). debug_enabled is set explicitly because the example's runtime.toml sets it to
    // false, and an explicit value overrides the mode.
    let mut runtime = ExampleRuntime::new("memory_marker_counter")
        .mode("debug")
        .debug_enabled(true)
        .start();
    runtime.wait_for_snapshot(WAIT, "a running scan", |s| s.scan() >= 2);

    runtime.ctl_ok(&["pause"]);
    runtime.wait_until(WAIT, "the debugger hold to report paused", || {
        runtime.status().state == "paused"
    });
    runtime.ctl_ok(&["step-over"]);

    let held_at = runtime.scan();
    runtime.ctl_ok(&["resume"]);
    runtime.wait_for_snapshot(WAIT, "the scan to advance after resume", |s| {
        s.scan() > held_at
    });
    runtime.wait_until(WAIT, "status to report running after resume", || {
        runtime.status().state == "running"
    });
    runtime.assert_running_without_fault();
}

#[test]
fn status_health_tasks_and_config_render_the_documented_summaries() {
    // Spec 11 section 6.8.1: the status, health and task renderings, and config-get (the CLI
    // spelling of the config.get request) reporting the vm backend from its default source.
    let runtime = ExampleRuntime::new("memory_marker_counter").start();
    runtime.wait_until(WAIT, "status to report running", || {
        runtime.status().state == "running"
    });

    let status = runtime.status();
    assert_eq!(status.fault, "none");
    assert_eq!(status.rt_profile, "disabled");
    assert_eq!(status.rt_active, "false");
    assert_eq!(runtime.ctl_ok(&["health"]).trim(), "ok=true");

    runtime.wait_until(WAIT, "task statistics for the Cycle task", || {
        runtime
            .ctl_ok(&["stats"])
            .lines()
            .any(|line| line.starts_with("task=Cycle "))
    });
    let stats = runtime.ctl_ok(&["stats"]);
    let task = stats
        .lines()
        .find(|line| line.starts_with("task=Cycle "))
        .expect("a stats line for the Cycle task");
    let fields: Vec<&str> = task
        .split(' ')
        .map(|field| field.split('=').next().unwrap_or(""))
        .collect();
    assert_eq!(
        fields,
        ["task", "min_ms", "avg_ms", "max_ms", "last_ms", "overruns"],
        "{task}"
    );

    let config = runtime.ctl_result(&["config-get"]);
    assert_eq!(config["runtime.execution_backend"], "native", "{config}");
    assert_eq!(
        config["runtime.execution_backend_source"], "default",
        "{config}"
    );
}

#[test]
fn config_get_and_the_banner_name_the_url_that_the_web_interface_serves() {
    // Spec 11, `config.get` and fleet topology: a runtime whose web interface listens on port 0
    // reports as `web.url` the URL of the port the system chose, the one the fleet topology names,
    // while `web.listen` keeps the configured port 0; the `Open:` line of the start-up banner names
    // the same URL. Wrong behaviour: no `web.url`, or one with port 0, or a banner with another URL.
    let runtime = ExampleRuntime::new("memory_marker_counter").web().start();
    let served = runtime.web_base();
    let config = runtime.ctl_result(&["config-get"]);
    assert_eq!(config["web.url"], served.as_str(), "{config}");
    let listen = config["web.listen"].as_str().expect("web.listen");
    assert!(listen.ends_with(":0"), "the configured port is 0: {config}");

    runtime.wait_until(WAIT, "the banner's Open line", || {
        runtime
            .diagnostics()
            .lines()
            .any(|line| line.starts_with("Open: "))
    });
    let printed = runtime.diagnostics();
    let open = printed
        .lines()
        .find_map(|line| line.strip_prefix("Open: "))
        .expect("the banner's Open line");
    assert_eq!(open, served, "{printed}");
}

#[test]
fn cold_restart_keeps_the_runtime_serving() {
    // The operator guide's command, `restart cold`. A cold restart resets the scan counter to zero
    // (installed_lifecycle.rs, finish_restart), so the restart shows as a drop below the old count,
    // and the counter must then climb again from the reset. The first wait takes the counter well
    // past zero so that the reset is easy to see.
    let mut runtime = ExampleRuntime::new("memory_marker_counter").start();
    let before = runtime
        .wait_for_snapshot(CLIMB, "scan 40 or later", |s| s.scan() >= 40)
        .scan();

    runtime.ctl_ok(&["restart", "cold"]);
    let reset = runtime.wait_for_snapshot(WAIT, "the scan counter to reset", |s| s.scan() < before);
    runtime.wait_for_snapshot(WAIT, "the scan counter to advance after the restart", |s| {
        s.scan() > reset.scan()
    });
    runtime.assert_running_without_fault();
}

#[test]
fn shutdown_with_exit_stops_the_runtime_process() {
    // Decision Q11 on computers (18 October 2026), specification 34 STATE-08: a plain `shutdown`
    // leaves the process running in Stopped, and `shutdown --exit` is what ends it, as `shutdown`
    // alone did.
    let mut runtime = ExampleRuntime::new("memory_marker_counter").start();
    runtime.wait_for_snapshot(WAIT, "a running scan", |_| true);

    runtime.ctl_ok(&["shutdown", "--exit"]);
    let exit = runtime.wait_for_exit(Duration::from_secs(10));
    assert!(
        exit.success(),
        "the runtime must exit successfully after shutdown --exit: {exit}\n{}",
        runtime.diagnostics()
    );
}

#[test]
fn boolean_io_write_is_visible_in_io_read() {
    // The mitsubishi example binds %QX0.0 to an output that its program assigns on every scan
    // (RiseSeen := Bridge.Rising), so a write there is overwritten at once. Its %IX0.0 (Pulse) is
    // only read by the program, and the simulated driver leaves the input image alone
    // (io/driver.rs, SimulatedIoDriver::read_inputs), so a written TRUE stays visible. The brief
    // allows this input choice when the program drives the output.
    let mut runtime = ExampleRuntime::new("mitsubishi_gxworks3_v1").start();
    runtime.wait_for_snapshot(WAIT, "a running scan", |_| true);

    let queued = runtime.ctl_ok(&["io-write", "%IX0.0", "TRUE"]);
    assert!(
        queued.contains("queued"),
        "io-write must queue the write: {queued}"
    );
    runtime.wait_for_snapshot(WAIT, "%IX0.0 to read TRUE", |s| {
        s.text("%IX0.0") == "Bool(true)"
    });
    runtime.assert_running_without_fault();
}

#[test]
fn mitsubishi_example_counts_each_edge_once() {
    // examples/mitsubishi_gxworks3_v1/README.md: `Main` counts the pulses of `DIFU` and `DIFD`,
    // which run as `R_TRIG` and `F_TRIG` (specification 08). `DIFD` pulses once in the first scan
    // after the cold start, its `CLK` being FALSE (section "Cold Restart Behavior"), so `Falls`
    // starts at 1. Then each rising edge of %IX0.0 adds one to `Rises` and each falling edge one
    // to `Falls`, however long the input stays. It fails if a trigger pulses on every scan while
    // the input is held, misses the cold-start pulse, or takes a rise for a fall.
    let mut runtime = ExampleRuntime::new("mitsubishi_gxworks3_v1").start();
    runtime.wait_for_snapshot(WAIT, "the first scan", |_| true);
    let counts = || {
        let text = runtime.ctl_ok(&["read", "P1.Rises", "P1.Falls"]);
        let count = |name: &str| {
            text.lines()
                .find_map(|line| line.trim().strip_prefix(&format!("{name} : DINT = ")))
                .and_then(|value| value.parse::<i64>().ok())
                .unwrap_or_else(|| panic!("{name} in the read:\n{text}"))
        };
        (count("P1.Rises"), count("P1.Falls"))
    };

    assert_eq!(
        counts(),
        (0, 1),
        "only DIFD's cold-start pulse before any edge"
    );

    runtime.ctl_ok(&["io-write", "%IX0.0", "TRUE"]);
    runtime.wait_until(WAIT, "Rises to count the rising edge", || counts().0 == 1);
    hold_for(Duration::from_millis(500));
    assert_eq!(
        counts(),
        (1, 1),
        "ten scans with the input held add nothing"
    );

    runtime.ctl_ok(&["io-write", "%IX0.0", "FALSE"]);
    runtime.wait_until(WAIT, "Falls to count the falling edge", || counts().1 == 2);
    hold_for(Duration::from_millis(500));
    assert_eq!(counts(), (1, 2), "ten scans with the input off add nothing");
    runtime.assert_running_without_fault();
}

#[test]
fn siemens_example_counts_each_rising_edge_once() {
    // examples/siemens_scl_v1/README.md, steps 4 to 6: `FB_EdgeCounter`, written with SCL's `#`
    // references to its own variables (specification 05 §5.2.2), adds one to `Count` when `Enable`
    // rises; `Main` feeds it %IX0.0 as `Pulse`, copies the count to `Total` and sets
    // `CountNonZero` (%QX0.0) while the count is above 0. The count is 0 before any rise, 1 after
    // the first, stays 1 while the input is held on and after it falls, and is 2 after the second
    // rise. It fails if the block counts the input's level instead of its rising edge, counts a
    // fall, or a `#` reference reads another variable than the block's own.
    let mut runtime = ExampleRuntime::new("siemens_scl_v1").start();
    runtime.wait_for_snapshot(WAIT, "the first scan", |_| true);
    let read = || {
        let text = runtime.ctl_ok(&["read", "P1.Total", "P1.CountNonZero"]);
        let value = |prefix: &str| {
            text.lines()
                .find_map(|line| line.trim().strip_prefix(prefix))
                .unwrap_or_else(|| panic!("{prefix} in the read:\n{text}"))
                .to_owned()
        };
        (
            value("P1.Total : DINT = ")
                .parse::<i64>()
                .expect("the count is a number"),
            value("P1.CountNonZero : BOOL = ") == "true",
        )
    };
    let input_reads = |value: &str| {
        let printed = format!("Bool({value})");
        runtime.wait_until(WAIT, &format!("%IX0.0 to read {value}"), || {
            runtime
                .snapshot()
                .is_some_and(|snapshot| snapshot.text("%IX0.0") == printed)
        });
    };

    assert_eq!(read(), (0, false), "nothing counted before the first rise");

    runtime.ctl_ok(&["io-write", "%IX0.0", "TRUE"]);
    runtime.wait_until(WAIT, "the first rise to count", || read().0 == 1);
    hold_for(Duration::from_millis(500));
    assert_eq!(
        read(),
        (1, true),
        "ten scans with the input held add nothing"
    );

    runtime.ctl_ok(&["io-write", "%IX0.0", "FALSE"]);
    input_reads("false");
    hold_for(Duration::from_millis(500));
    assert_eq!(read(), (1, true), "a fall counts nothing");

    runtime.ctl_ok(&["io-write", "%IX0.0", "TRUE"]);
    runtime.wait_until(WAIT, "the second rise to count", || read().0 == 2);
    assert_eq!(read(), (2, true));
    runtime.assert_running_without_fault();
}

#[test]
fn rejected_io_write_is_listed_by_ctl_events() {
    // Spec 11 section 6.8.1: `ctl events` prints the raw events.tail response, so the
    // write_rejected event of an out-of-range write is visible from the command line. The runtime
    // keeps its newest 1,000 events and each 50 ms scan adds several, so the poll asks for the
    // largest page.
    let mut runtime = ExampleRuntime::new("memory_marker_counter").start();
    runtime.wait_for_snapshot(WAIT, "the first scan", |_| true);

    let queued = runtime.ctl_ok(&["io-write", "%MW0", "40000"]);
    assert!(
        queued.contains("queued"),
        "io-write must accept the request: {queued}"
    );
    runtime.wait_until(WAIT, "ctl events to list write_rejected", || {
        runtime
            .ctl_ok(&["events", "--limit", "1000"])
            .contains("write_rejected")
    });

    // Without --limit the request carries no parameters, so the runtime's default page comes back.
    let events = runtime.ctl_result(&["events"]);
    assert!(
        events["events"].is_array(),
        "ctl events must return an events array: {events}"
    );
    runtime.assert_running_without_fault();
}

#[test]
fn ctl_faults_accepts_a_limit_and_lists_no_fault_on_a_healthy_runtime() {
    // Spec 11 section 6.8.1: `faults --limit 1` sends the limit with the request. A runtime
    // that has not faulted lists no fault.
    let mut runtime = ExampleRuntime::new("memory_marker_counter").start();
    runtime.wait_for_snapshot(WAIT, "a running scan", |_| true);

    let faults = runtime.ctl_result(&["faults", "--limit", "1"]);
    let listed = faults["faults"]
        .as_array()
        .expect("ctl faults must return a faults array");
    assert!(
        listed.is_empty(),
        "a healthy runtime lists no faults: {faults}"
    );
    runtime.assert_running_without_fault();
}

/// The memory-marker counter, extended so that writing 1000 to its counter input faults the PLC.
/// The retained flag makes the fault happen once, so a warm restart does not trip it again. The
/// counter climbs by one per scan, so it cannot reach 1000 by itself within a test.
fn counter_faults_on_a_written_value() -> ExampleRuntime {
    ExampleRuntime::new("memory_marker_counter")
        .edit_source(
            "src/Main.st",
            "END_VAR\n\nCounterLatched := Counter;\n",
            "END_VAR\nVAR RETAIN\n    Tripped : BOOL;\nEND_VAR\n\nCounterLatched := Counter;\n",
        )
        .edit_source(
            "src/Main.st",
            "Counter := Counter + 1;\nEND_PROGRAM",
            "Counter := Counter + 1;\nIF NOT Tripped AND CounterLatched = 1000 THEN\n    Tripped := TRUE;\n    CounterLatched := 100 / (CounterLatched - 1000);\nEND_IF;\nEND_PROGRAM",
        )
}

#[test]
fn halting_fault_keeps_the_process_serving_until_a_warm_restart_recovers_it() {
    // Spec 11 section 6.6, "Faulted resource lifecycle (hosted runtime)": the process keeps running
    // and `status` reports the fault. `restart warm` runs the warm initialization and resumes.
    let mut runtime = counter_faults_on_a_written_value().start();
    runtime.wait_for_snapshot(WAIT, "a running scan", |s| s.scan() >= 3);

    runtime.ctl_ok(&["io-write", "%MW0", "1000"]);
    runtime.wait_until(WAIT, "the division fault to be reported", || {
        runtime.ctl_ok(&["status"]).contains("state=faulted")
    });
    let line = runtime.ctl_ok(&["status"]);
    assert!(
        line.contains("state=faulted") && line.contains("fault=division by zero"),
        "status must report the root fault: {line}"
    );
    assert!(
        runtime.is_running(),
        "a halting fault must not end the process\n{}",
        runtime.diagnostics()
    );

    runtime.ctl_ok(&["restart", "warm"]);
    runtime.wait_until(WAIT, "the warm restart to resume the scan", || {
        runtime.ctl_ok(&["status"]).contains("state=running")
    });
    runtime.wait_for_snapshot(WAIT, "a scan after the warm restart", |s| s.scan() >= 1);
    runtime.assert_running_without_fault();
}

#[test]
fn a_shutdown_stops_a_faulted_runtime_with_its_fault_and_a_restart_recovers_it() {
    // Spec 34 STATE-08 and 11 section 6.6 (the owner, 23 October 2026): a plain `shutdown` stops a
    // faulted resource as it stops a running one; the process keeps serving, `status` reports
    // `stopped` with the root fault until the next start, and `restart warm` starts the program
    // anew without it (the retained flag keeps the fault from tripping again). Catches the old rule, under which a faulted resource stayed faulted and so
    // took no install.
    let mut runtime = counter_faults_on_a_written_value().start();
    runtime.wait_for_snapshot(WAIT, "a running scan", |s| s.scan() >= 3);
    runtime.ctl_ok(&["io-write", "%MW0", "1000"]);
    runtime.wait_until(WAIT, "the division fault to be reported", || {
        runtime.ctl_ok(&["status"]).contains("state=faulted")
    });

    runtime.ctl_ok(&["shutdown"]);
    runtime.wait_until(WAIT, "the stop of the faulted resource", || {
        runtime.ctl_ok(&["status"]).contains("state=stopped")
    });
    let line = runtime.ctl_ok(&["status"]);
    assert!(
        line.contains("state=stopped") && line.contains("fault=division by zero"),
        "status must report the stop and keep the root fault: {line}"
    );
    assert!(
        runtime.is_running(),
        "a plain shutdown must not end the process\n{}",
        runtime.diagnostics()
    );

    runtime.ctl_ok(&["restart", "warm"]);
    runtime.wait_until(WAIT, "the warm restart to start the program", || {
        runtime.ctl_ok(&["status"]).contains("state=running")
    });
    runtime.wait_for_snapshot(WAIT, "a scan after the restart", |s| s.scan() >= 1);
    runtime.assert_running_without_fault();
}

#[test]
fn stopped_faulted_runtime_exits_with_status_one() {
    // Spec 11 section 6.6: the process exits with status 0 when the resource ends Stopped and with
    // status 1 when it ends Faulted or Stopped with the fault of the program it stopped, so a
    // service manager can tell a clean stop from a failure. The plain `shutdown` stops the faulted
    // resource and keeps its fault (spec 34 STATE-08), and the explicit exit then ends the process.
    let mut runtime = counter_faults_on_a_written_value().start();
    runtime.wait_for_snapshot(WAIT, "a running scan", |s| s.scan() >= 3);

    runtime.ctl_ok(&["io-write", "%MW0", "1000"]);
    runtime.wait_until(WAIT, "the division fault to be reported", || {
        runtime.ctl_ok(&["status"]).contains("state=faulted")
    });
    runtime.ctl_ok(&["shutdown"]);
    runtime.wait_until(WAIT, "the stop of the faulted resource", || {
        runtime.ctl_ok(&["status"]).contains("state=stopped")
    });

    runtime.ctl_ok(&["shutdown", "--exit"]);
    let exit = runtime.wait_for_exit(Duration::from_secs(10));
    assert_eq!(
        exit.code(),
        Some(1),
        "a runtime that stopped a faulted program must exit with status 1\n{}",
        runtime.diagnostics()
    );
}

/// Specification 11 §6.8 (the CODESYS toolkit's B14): `play --paused`, and `[runtime.control]
/// start_paused = true`, start the program paused: `status` reports paused and no scan runs, so
/// `io-read` has no snapshot, for longer than six of the counter's 50 ms periods; `resume` then
/// starts the scans and the counter counts. Catches the flag or the setting ignored (a snapshot
/// at once) and a pause that `resume` cannot end, as in the control mode `debug`, where `resume` asked
/// only the debugger (checklist G943).
#[test]
fn play_paused_and_start_paused_hold_before_the_first_scan() {
    for (flag, setting, mode) in [
        (true, false, "production"),
        (false, true, "production"),
        (true, false, "debug"),
        (false, true, "debug"),
    ] {
        let case = format!("flag {flag}, setting {setting}, mode {mode}");
        // `resume`, which ends the pause, is a debug operation (specification 11 §6.8).
        let mut example = ExampleRuntime::new("memory_marker_counter")
            .mode(mode)
            .debug_enabled(true);
        if flag {
            example = example.play_arg("--paused");
        }
        if setting {
            example = example.start_paused(true);
        }
        let mut runtime = example.start();
        runtime.wait_until(WAIT, "status to report paused", || {
            runtime.status().state == "paused"
        });
        hold_for(Duration::from_millis(300));
        assert_eq!(runtime.status().state, "paused", "{case}");
        assert!(
            runtime.snapshot().is_none(),
            "no scan ran before resume ({case})"
        );

        runtime.ctl_ok(&["resume"]);
        runtime.wait_for_snapshot(WAIT, "the scans to start after resume", |s| s.scan() >= 2);
        runtime.wait_until(WAIT, "status to report running", || {
            runtime.status().state == "running"
        });
        runtime.assert_running_without_fault();
    }
}

/// Specification 11 §6.13.2 (the CODESYS toolkit's B1 and B19): `ctl` compiles debug expressions
/// with the project's types. `ctl evaluate P1.Counter` reads the counter between scans; a
/// breakpoint on `Counter := Counter + 1;` with the condition `Counter = <that + 20>` then holds
/// the scan only when the counter reaches that value, and `ctl evaluate` reads the value in the
/// held scan. Worked by hand: the 50 ms task adds 1 per scan, so the hold comes about a second
/// later, before the increment, with the counter at the condition's value. Catches a condition
/// sent as text (refused), a condition ignored (a hold at the next hit, below the value), and an
/// `evaluate` that sends no compiled expression.
#[test]
fn ctl_holds_at_a_conditional_breakpoint_and_evaluates_a_debug_expression() {
    let mut runtime = ExampleRuntime::new("memory_marker_counter")
        .mode("debug")
        .debug_enabled(true)
        .start();
    runtime.wait_for_snapshot(WAIT, "a running scan", |s| s.scan() >= 2);
    let counter = |runtime: &runtime_process::Runtime| -> i64 {
        let result = runtime.ctl_result(&["evaluate", "P1.Counter"]);
        assert_eq!(result["type"], "INT", "{result}");
        result["result"]
            .as_str()
            .and_then(|text| text.parse().ok())
            .unwrap_or_else(|| panic!("an INT value: {result}"))
    };
    let target = counter(&runtime) + 20;
    let source = "src/Main.st";
    let line = std::fs::read_to_string(runtime.project().join(source))
        .expect("the example's program")
        .lines()
        .position(|text| text.trim() == "Counter := Counter + 1;")
        .expect("the counter's increment")
        + 1;
    runtime.ctl_ok(&[
        "breakpoints-set",
        source,
        &line.to_string(),
        "--condition",
        &format!("Counter = {target}"),
    ]);
    runtime.wait_until(WAIT, "the conditional breakpoint to hold the scan", || {
        runtime.status().state == "paused"
    });
    assert_eq!(counter(&runtime), target);

    runtime.ctl_ok(&["breakpoints-clear", source]);
    runtime.ctl_ok(&["resume"]);
    runtime.wait_until(WAIT, "status to report running after resume", || {
        runtime.status().state == "running"
    });
    runtime.assert_running_without_fault();
}

/// `retain_counter`'s two counters as `ctl read` gives them: `TotalParts`, declared `RETAIN`, and
/// `ShiftParts`, declared in a plain `VAR` section. The read answers `no completed scan` from a start
/// or a restart until the next scan is done, and is then asked again.
fn parts(runtime: &Runtime) -> (u64, u64) {
    let mut text = String::new();
    runtime.wait_until(WAIT, "a completed scan", || {
        let output = runtime.ctl(&["read", "Main.TotalParts", "Main.ShiftParts"]);
        text = String::from_utf8_lossy(&output.stdout).into_owned();
        let waits = stderr_text(&output).contains("no completed scan");
        assert!(waits || output.status.success(), "{}", describe(&output));
        !waits
    });
    let value = |name: &str| -> u64 {
        text.lines()
            .find_map(|line| line.strip_prefix(&format!("{name} : UDINT = ")))
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or_else(|| panic!("{name} in the reply: {text}"))
    };
    (value("Main.TotalParts"), value("Main.ShiftParts"))
}

/// Reads the counters until `holds` reads true, at most `CLIMB` (the task counts one part a second),
/// and gives the last reading.
fn parts_when(runtime: &Runtime, what: &str, holds: impl Fn((u64, u64)) -> bool) -> (u64, u64) {
    let mut last = (0, 0);
    runtime.wait_until(CLIMB, what, || {
        last = parts(runtime);
        holds(last)
    });
    last
}

/// Stops the runtime as `ctl shutdown --exit` does and waits until its process has ended.
fn stop(runtime: &mut Runtime) {
    runtime.ctl_ok(&["shutdown", "--exit"]);
    let status = runtime.wait_for_exit(WAIT);
    assert!(
        status.success(),
        "the runtime ends with success after shutdown --exit: {status}"
    );
}

#[test]
fn the_retain_guide_keeps_the_total_over_a_warm_restart_and_a_stop() {
    // Specification 10 (retain over a warm restart) and 11 (warm and cold startup), as the guide
    // "Retain Across Restarts" (examples/retain_counter) runs them. Each run of the task counts one
    // part in both counters. A warm restart keeps TotalParts and starts ShiftParts over, so their
    // difference is at least the total before it; a cold restart starts both over, so they are
    // equal; a stop saves the total to retain.bin and a warm start goes on from it; and a cold
    // start reads no file, so that its own save replaces the file's total. Catches a warm restart
    // that drops a retained variable or keeps a plain one, a cold restart that keeps a retained
    // one, a stop that does not save, a warm start that does not read the file, and a cold start
    // that reads it.
    let mut runtime = ExampleRuntime::new("retain_counter").start();
    let (total, shift) = parts_when(&runtime, "three runs", |(_, shift)| shift >= 3);
    assert_eq!(
        total, shift,
        "both counters count from the first, cold start"
    );

    runtime.ctl_ok(&["restart", "warm"]);
    let (warm_total, warm_shift) =
        parts_when(&runtime, "a run after the warm restart", |(_, s)| {
            s >= 1 && s < shift
        });
    assert!(
        warm_total - warm_shift >= total,
        "the warm restart keeps TotalParts ({total} before; {warm_total} with {warm_shift} runs after)"
    );

    runtime.ctl_ok(&["restart", "cold"]);
    let (cold_total, cold_shift) =
        parts_when(&runtime, "a run after the cold restart", |(t, s)| {
            s >= 1 && t < warm_total
        });
    assert_eq!(
        cold_total, cold_shift,
        "the cold restart starts TotalParts over too"
    );

    let (saved, _) = parts_when(&runtime, "eight parts in all", |(total, _)| total >= 8);
    stop(&mut runtime);
    runtime.start_again(&["--restart", "warm"]);
    let (total, shift) = parts_when(&runtime, "a run after the warm start", |(_, shift)| {
        shift >= 1
    });
    assert!(
        total - shift >= saved,
        "the warm start goes on from the saved total ({saved} at the stop; {total} with {shift} runs after)"
    );

    stop(&mut runtime);
    runtime.start_again(&["--restart", "cold"]);
    let (cold, _) = parts_when(&runtime, "two runs after the cold start", |(_, shift)| {
        shift >= 2
    });
    assert!(
        cold < saved,
        "the cold start reads no file: {cold} parts, {saved} saved"
    );
    let (cold, _) = parts(&runtime);
    stop(&mut runtime);
    runtime.start_again(&["--restart", "warm"]);
    let (total, shift) = parts_when(&runtime, "a run after the last warm start", |(_, shift)| {
        shift >= 1
    });
    assert!(
        (cold..=cold + 1).contains(&(total - shift)),
        "the cold run's save replaced the file's {saved}: {cold} at its stop; {total} with {shift} runs after"
    );
}

#[test]
fn a_warm_restart_keeps_the_total_the_program_holds_not_the_last_save() {
    // Specification 11 §6.7 (IEC 61131-3 §6.5.6.1, "the values the variables had when the
    // resource or configuration was stopped"): a warm restart of a running program gives
    // TotalParts the value it holds, and retain.bin is the source of a warm start after a stop or
    // a power loss only. With saves a minute apart, the file holds the total that the stop saved
    // while the program counts on from it, so a restart that read the file would go back to that
    // total. The warm restart keeps the total and starts ShiftParts over, so their difference is
    // at least the total read before it. Catches a warm restart in place that restores retain.bin,
    // as trust-runtime's did, which lost every part counted since the last save.
    let mut runtime = ExampleRuntime::new("retain_counter")
        .edit_source(
            "runtime.toml",
            "save_interval_ms = 1000",
            "save_interval_ms = 60000",
        )
        .start();
    parts_when(&runtime, "two runs", |(total, _)| total >= 2);
    stop(&mut runtime);
    runtime.start_again(&["--restart", "warm"]);
    let (total, shift) = parts_when(&runtime, "three runs after the warm start", |(_, shift)| {
        shift >= 3
    });

    runtime.ctl_ok(&["restart", "warm"]);
    let (after, after_shift) = parts_when(
        &runtime,
        "a run after the warm restart",
        |(_, shift_after)| shift_after >= 1 && shift_after < shift,
    );
    assert!(
        after - after_shift >= total,
        "the warm restart keeps the {total} parts the program held, not the total the stop saved: \
         {after} with {after_shift} runs after"
    );
}

#[test]
fn filling_line_example_keeps_the_level_in_its_band_while_started() {
    // examples/filling_line/README.md: while the line runs, `LevelController` fills below its dead
    // band of 65 % to 75 % around the target 70 %, drains above it and does neither inside it;
    // Start seals the line in until Stop, which wins. `Main` drives the outputs through `IValve`
    // and `IPump`: filling opens %QX0.0 with the pump at 800, draining opens %QX0.1 with the pump
    // at 600, and %IW2 is the level in tenths of a percent. It fails if the controller holds its
    // mode once Start is released, so that the line fills whatever the level, if Stop does not end
    // the seal-in, or if an output does not follow the device it stands for. Start and the level
    // are written back to back and read back, which catches located variables that share bytes, as
    // the example's did once: its level word lay on the bytes of its command bits, so writing the
    // level cleared StartCmd and the line never filled.
    let mut runtime = ExampleRuntime::new("filling_line").start();
    runtime.wait_for_snapshot(WAIT, "the first scan", |_| true);
    let outputs = || {
        let text = runtime.ctl_ok(&[
            "read",
            "P1.FillValveOut",
            "P1.DrainValveOut",
            "P1.PumpSpeedOut",
        ]);
        let value = |prefix: &str| {
            text.lines()
                .find_map(|line| line.trim().strip_prefix(prefix))
                .unwrap_or_else(|| panic!("{prefix} in the read:\n{text}"))
                .to_owned()
        };
        (
            value("P1.FillValveOut : BOOL = ") == "true",
            value("P1.DrainValveOut : BOOL = ") == "true",
            value("P1.PumpSpeedOut : INT = ")
                .parse::<i64>()
                .expect("the pump's speed is a number"),
        )
    };

    assert_eq!(outputs(), (false, false, 0), "nothing moves before Start");

    runtime.ctl_ok(&["io-write", "%IX0.0", "TRUE"]);
    runtime.ctl_ok(&["io-write", "%IW2", "500"]);
    runtime.wait_until(WAIT, "the started line to fill at 50 %", || {
        outputs() == (true, false, 800)
    });
    let inputs = runtime.ctl_ok(&["read", "P1.StartCmd", "P1.LevelRaw"]);
    assert!(
        inputs.contains("P1.StartCmd : BOOL = true") && inputs.contains("P1.LevelRaw : INT = 500"),
        "the level's word shares no byte with the command bits:\n{inputs}"
    );

    runtime.ctl_ok(&["io-write", "%IX0.0", "FALSE"]);
    hold_for(Duration::from_millis(500));
    assert_eq!(
        outputs(),
        (true, false, 800),
        "Start released: the seal-in keeps the line filling"
    );

    runtime.ctl_ok(&["io-write", "%IW2", "700"]);
    runtime.wait_until(WAIT, "the line to rest inside the band at 70 %", || {
        outputs() == (false, false, 0)
    });
    runtime.ctl_ok(&["io-write", "%IW2", "900"]);
    runtime.wait_until(WAIT, "the line to drain at 90 %", || {
        outputs() == (false, true, 600)
    });
    runtime.ctl_ok(&["io-write", "%IW2", "500"]);
    runtime.wait_until(WAIT, "the sealed-in line to fill again at 50 %", || {
        outputs() == (true, false, 800)
    });

    runtime.ctl_ok(&["io-write", "%IX0.1", "TRUE"]);
    runtime.wait_until(WAIT, "Stop to stop the line", || {
        outputs() == (false, false, 0)
    });
    runtime.ctl_ok(&["io-write", "%IX0.1", "FALSE"]);
    hold_for(Duration::from_millis(500));
    assert_eq!(
        outputs(),
        (false, false, 0),
        "Stop released: the line waits for the next Start, though the level is low"
    );
    runtime.assert_running_without_fault();
}

#[test]
fn plant_demo_example_starts_its_pump_through_its_ramp_and_stops_it() {
    // examples/plant_demo/README.md, steps 4 to 7: `PumpController` is a `CASE` state machine. With
    // Start (%IX0.0) off it is `Idle` at speed 0; with Start on it goes to `Starting`, where its `TON`
    // holds it for `RampTime`, 1 s, ten scans of the 100 ms task, then to `Running` at the set point
    // %IW2, here 1500; Start off takes it back to `Idle` at speed 0. It fails if the pump leaves `Idle`
    // without Start, skips the ramp (`Running` within a few scans of `Starting`), runs at another speed
    // than its set point, or keeps running once Start is off.
    let mut runtime = ExampleRuntime::new("plant_demo").start();
    runtime.wait_for_snapshot(WAIT, "the first scan", |_| true);
    // The scan of the read, and the pump's state, running flag and speed as `ctl read` prints them.
    let pump = || {
        let text = runtime.ctl_ok(&[
            "read",
            "P1.Status.State",
            "P1.Status.Running",
            "P1.Status.ActualSpeed",
        ]);
        let scan = text
            .split_whitespace()
            .find_map(|part| part.strip_prefix("scan="))
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or_else(|| panic!("a scan in the read:\n{text}"));
        let value = |prefix: &str| {
            text.lines()
                .find_map(|line| line.trim().strip_prefix(prefix))
                .unwrap_or_else(|| panic!("{prefix} in the read:\n{text}"))
                .to_owned()
        };
        (
            scan,
            (
                value("P1.Status.State : PumpState = "),
                value("P1.Status.Running : BOOL = ") == "true",
                value("P1.Status.ActualSpeed : REAL = "),
            ),
        )
    };
    let idle = ("\"Idle\"".to_owned(), false, "0.0".to_owned());
    assert_eq!(pump().1, idle, "the pump rests before Start");

    runtime.ctl_ok(&["io-write", "%IW2", "1500"]);
    runtime.ctl_ok(&["io-write", "%IX0.0", "TRUE"]);
    let mut starting = 0;
    runtime.wait_until(WAIT, "the ramp to begin", || {
        let (scan, (state, _, _)) = pump();
        starting = scan;
        state == "\"Starting\""
    });
    let mut running = 0;
    runtime.wait_until(WAIT, "the pump to run", || {
        let (scan, (state, _, _)) = pump();
        running = scan;
        state == "\"Running\""
    });
    assert!(
        running >= starting + 5,
        "the TON holds the pump in Starting for its 1 s, ten scans: Starting at scan {starting}, \
         Running at scan {running}"
    );
    let at_set_point = ("\"Running\"".to_owned(), true, "1500.0".to_owned());
    runtime.wait_until(WAIT, "the pump at its set point", || {
        pump().1 == at_set_point
    });

    runtime.ctl_ok(&["io-write", "%IX0.0", "FALSE"]);
    runtime.wait_until(WAIT, "the pump back at rest", || pump().1 == idle);
    runtime.assert_running_without_fault();
}
