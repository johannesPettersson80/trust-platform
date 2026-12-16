//! A program on simulation time on the shared loop (specification 46 §6.1), as trust-runtime's
//! resource loop runs one: exact steps of one cycle interval, scans paced at the interval divided
//! by the speed with the 2 ms wait floor, time held through a pause and continued by a restart, a
//! change of speed from the next scan, and the speed and the target's kind in `status` and
//! `config.get`. With the board probe on the compiled cycle, whose interval is 10 ms. Every
//! expected value is worked out by hand from the specification.

use alloc::vec;
use alloc::vec::Vec;

use serde_json::{json, Value};
use smol_str::SmolStr;
use trust_runtime_core::deployment::{ControlMode, HangAction, LogLevel};
use trust_runtime_core::retain::RestartMode;
use trust_runtime_core::scheduler::ResourceState;
use trust_runtime_core::value::Duration;
use trust_runtime_core::watchdog::{FaultPolicy, RetainMode, WatchdogPolicy};

use super::RetainSource;
use crate::settings::RuntimeSettings;
use crate::status::{IoDriverHealth, IoDriverStatus};
use crate::tests::runner_ports::{ms, CycleCall, Fixture, TestPlatform, TestRunner};

/// The probe's record, so that the loop answers `config.get` and `config.set`: production mode with
/// the debug surface on, where `pause` pauses the resource instead of asking a debugger to hold the
/// scan (specification 11 §6.9).
fn platform() -> TestPlatform {
    TestPlatform {
        runtime: Some(RuntimeSettings {
            log_level: LogLevel::Info,
            cycle_interval: Duration::from_millis(10),
            watchdog: WatchdogPolicy::default(),
            hang_action: HangAction::Fault,
            fault_policy: FaultPolicy::Halt,
            retain_mode: RetainMode::None,
            retain_save_interval: Some(Duration::from_millis(1_000)),
            control_mode: ControlMode::Production,
            debug_enabled: true,
            start_paused: false,
        }),
        ..TestPlatform::default()
    }
}

/// The loop at power-on, at 0 ms, on simulation time at `speed`.
fn simulating(fixture: &Fixture, speed: u32) -> TestRunner<'_> {
    let mut runner = fixture.runner_with(platform());
    runner
        .enable_simulation(speed)
        .expect("a speed from 1 to 100 is taken");
    runner
}

fn request(id: u64, kind: &str) -> Value {
    json!({"id": id, "type": kind})
}

fn set_speed(id: u64, speed: &Value) -> Value {
    json!({"id": id, "type": "config.set", "params": {"simulation.time_scale": speed}})
}

/// The deadlines of the waits since the last call, in milliseconds.
fn wait_deadlines(fixture: &Fixture) -> Vec<u128> {
    fixture
        .wait
        .take_deadlines()
        .iter()
        .map(core::time::Duration::as_millis)
        .collect()
}

/// Runs one pass at each of `times` milliseconds and returns the deadline of each pass's wait, in
/// milliseconds.
fn deadlines(fixture: &Fixture, runner: &mut TestRunner<'_>, times: &[u64]) -> Vec<u128> {
    times
        .iter()
        .flat_map(|&at| {
            fixture.pass_at(runner, at);
            wait_deadlines(fixture)
        })
        .collect()
}

#[test]
fn simulation_time_steps_one_interval_per_scan_and_the_scans_follow_the_paced_schedule() {
    // Items 1 and 2 at speed 2: a scan is due every 10 ms / 2 = 5 ms of wall time and sees 10 ms
    // more simulation time than the last. The pass at 17 ms wakes 2 ms after the scan due at 15 ms,
    // within the tolerance of one paced interval (5 ms), so the schedule keeps its due times and the
    // next scan is due at 20 ms, not at 17 + 5 = 22 ms. The pass at 40 ms comes 20 ms after the due
    // time, past the tolerance, so the schedule starts again from 40 ms, with no extra scans to
    // catch up. Catches simulation time read from the wall clock (scans at 0, 5, 10, 17 and 40 ms)
    // and scans paced at the cycle interval instead of the speed (deadlines 10 ms apart).
    let fixture = Fixture::board_probe();
    let mut runner = simulating(&fixture, 2);
    assert_eq!(
        deadlines(&fixture, &mut runner, &[0, 5, 10, 17, 40]),
        [5, 10, 15, 20, 45]
    );
    assert_eq!(fixture.take_scan_times(), [0, 10, 20, 30, 40]);
}

#[test]
fn a_scan_due_within_the_wait_floor_runs_without_a_wait() {
    // Item 2 at speed 10: a scan is due every 1 ms, which is less than the 2 ms wait floor, so the
    // loop does not wait for it and the scans run back to back, each on the schedule. After the scan
    // at 0 ms the next is due at 1 ms, under the floor: the wait ends at once (0 ms). The pass at
    // 0 ms then scans on the schedule's due time, 1 ms, so the next is due at 2 ms, which is at the
    // floor and is waited for. Catches a loop that waits for every due time (deadlines 1, 2, 3, 4).
    let fixture = Fixture::board_probe();
    let mut runner = simulating(&fixture, 10);
    assert_eq!(
        deadlines(&fixture, &mut runner, &[0, 0, 2, 2]),
        [0, 2, 2, 4]
    );
    assert_eq!(fixture.take_scan_times(), [0, 10, 20, 30]);
}

#[test]
fn a_speed_change_applies_from_the_next_scan_and_never_moves_simulation_time() {
    // Item 5: at speed 1 the scans at 0 and 10 ms see 0 and 10 ms. `config.set` at 15 ms makes the
    // speed 5; the scan already due at 20 ms keeps its time, then sees 20 ms of simulation time, and
    // the schedule starts again from it with scans every 10 ms / 5 = 2 ms. Catches a change that
    // moves simulation time (20 ms × 5 = 100 ms at the next scan) and one that moves the pending
    // boundary (a wait until 17 ms in the pass of the request).
    let fixture = Fixture::board_probe();
    let mut runner = simulating(&fixture, 1);
    assert_eq!(deadlines(&fixture, &mut runner, &[0, 10]), [10, 20]);
    let reply = fixture.call_at(&mut runner, 15, &set_speed(1, &json!(5)));
    assert_eq!(
        reply["result"],
        json!({"updated": ["simulation.time_scale"], "restart_required": []}),
        "the speed needs no restart, as on trust-runtime"
    );
    assert_eq!(
        wait_deadlines(&fixture),
        [20],
        "the scan already due keeps its time"
    );
    assert_eq!(deadlines(&fixture, &mut runner, &[20, 22]), [22, 24]);
    assert_eq!(fixture.take_scan_times(), [0, 10, 20, 30]);
    let settings = fixture.call(&mut runner, &request(2, "config.get"));
    assert_eq!(settings["result"]["simulation.time_scale"], json!(5));
    assert_eq!(
        settings["result"]["simulation.warning"],
        json!("Simulation mode active (time scale x5). Not for live hardware.")
    );

    // A speed outside 1 to 100, or not a whole number, is refused with trust-runtime's words and
    // changes nothing.
    let zero = fixture.call(&mut runner, &set_speed(3, &json!(0)));
    assert_eq!(
        zero["error"],
        json!("invalid config value for 'simulation.time_scale': must be >= 1 and <= 100, got 0")
    );
    let fraction = fixture.call(&mut runner, &set_speed(4, &json!(2.5)));
    assert_eq!(
        fraction["error"],
        json!(
            "invalid config value for 'simulation.time_scale': must be a whole number >= 1 and \
             <= 100, got 2.5"
        )
    );
    let settings = fixture.call(&mut runner, &request(5, "config.get"));
    assert_eq!(settings["result"]["simulation.time_scale"], json!(5));
}

#[test]
fn a_pause_holds_simulation_time_and_a_restart_continues_it_at_the_speed_in_force() {
    // Item 4 at speed 1: the scans at 0 and 10 ms see 0 and 10 ms. The pause taken at the boundary
    // at 20 ms holds simulation time; the paused loop wakes every paced interval, 10 ms. The speed
    // set to 2 while paused is taken, as trust-runtime takes it, and the paused waits become 5 ms.
    // The resume asked at 34 ms is taken at the paused boundary at 35 ms, which restarts the
    // schedule there: the scan sees 20 ms, the time before the pause, and the next, at 40 ms, sees
    // 30 ms. The warm restart asked at 44 ms is taken at the boundary at 45 ms: it restarts the
    // program in place and continues simulation time, so the task timing begins at 40 ms and the
    // scan sees 40 ms, at the speed in force. Catches a pause that lets simulation time run on (a
    // scan at 35 ms or more after the resume), and a restart that starts simulation time again at
    // zero or goes back to the configured speed (the wait after it until 55 ms).
    let fixture = Fixture::board_probe();
    let mut runner = simulating(&fixture, 1);
    assert_eq!(deadlines(&fixture, &mut runner, &[0, 10]), [10, 20]);
    let paused = fixture.call_at(&mut runner, 12, &request(1, "pause"));
    assert_eq!(paused["result"], json!({"status": "paused"}));
    let _ = fixture.wait.take_calls();
    assert_eq!(deadlines(&fixture, &mut runner, &[20]), [30]);
    assert_eq!(runner.resource_state(), ResourceState::Paused);
    let reply = fixture.call_at(&mut runner, 25, &set_speed(2, &json!(2)));
    assert_eq!(
        reply["result"]["updated"],
        json!(["simulation.time_scale"]),
        "a paused program takes a new speed"
    );
    let _ = fixture.wait.take_calls();
    assert_eq!(deadlines(&fixture, &mut runner, &[30]), [35]);
    assert_eq!(
        fixture.take_scan_times(),
        [0, 10],
        "a paused program scans nothing"
    );

    let resumed = fixture.call_at(&mut runner, 34, &request(3, "resume"));
    assert_eq!(resumed["result"], json!({"status": "running"}));
    let _ = fixture.wait.take_calls();
    assert_eq!(deadlines(&fixture, &mut runner, &[35, 40]), [40, 45]);
    assert_eq!(
        fixture.take_scan_times(),
        [20, 30],
        "simulation time held through the pause"
    );

    let _ = fixture.call_at(
        &mut runner,
        44,
        &json!({"id": 4, "type": "restart", "params": {"mode": "warm"}}),
    );
    let _ = fixture.wait.take_calls();
    fixture.pass_at(&mut runner, 45);
    assert_eq!(
        fixture.take_calls(),
        [
            CycleCall::Restart {
                mode: RestartMode::Warm,
                source: RetainSource::Memory,
            },
            CycleCall::TaskTiming(ms(40)),
            CycleCall::Scan {
                now: ms(40),
                deadline: None,
            },
        ],
        "the restart continues simulation time"
    );
    assert_eq!(
        wait_deadlines(&fixture),
        [50],
        "the restart keeps the speed in force, 2"
    );
}

#[test]
fn a_start_after_shutdown_begins_simulation_time_at_zero_at_the_configured_speed() {
    // Item 4 and specification 34 STATE-08: a restart that finds the program stopped starts it as a
    // new runtime process does, at simulation time zero and at the configured speed, 2, not the
    // speed 5 that `config.set` gave the program that stopped. Catches a start that continues
    // simulation time (a scan at 20 ms) or keeps the changed speed (a wait until 22 ms).
    let fixture = Fixture::board_probe();
    let mut runner = simulating(&fixture, 2);
    fixture.pass_at(&mut runner, 0);
    let _ = fixture.call_at(&mut runner, 1, &set_speed(1, &json!(5)));
    fixture.pass_at(&mut runner, 5);
    let _ = fixture.call_at(&mut runner, 6, &request(2, "shutdown"));
    fixture.pass_at(&mut runner, 7);
    assert_eq!(runner.resource_state(), ResourceState::Stopped);
    assert_eq!(fixture.take_scan_times(), [0, 10]);
    let _ = fixture.wait.take_calls();

    let _ = fixture.call_at(
        &mut runner,
        20,
        &json!({"id": 3, "type": "restart", "params": {"mode": "cold"}}),
    );
    assert_eq!(runner.resource_state(), ResourceState::Running);
    assert_eq!(fixture.take_scan_times(), [0]);
    assert_eq!(
        wait_deadlines(&fixture),
        [25],
        "the configured speed, 2: the next scan is due 5 ms after the start"
    );
    let settings = fixture.call(&mut runner, &request(4, "config.get"));
    assert_eq!(settings["result"]["simulation.time_scale"], json!(2));
}

#[test]
fn status_reports_the_speed_the_achieved_speed_and_the_target_kind() {
    // Items 3 and 6 at speed 4 with no I/O driver: a simulated target, its speed `×4`, and no
    // achieved speed before one second of wall time is measured. The loop then wakes every 10 ms
    // although a scan is due every 2.5 ms: each scan comes past the tolerance and restarts the
    // schedule, so 10 ms of simulation time pass per 10 ms of wall time, and after one second the
    // achieved speed is 1, behind the configured 4 (below 95 % of it): `×1 of ×4`. Catches a status
    // that leaves out the speed facts and a loop that does not measure the achieved speed.
    let fixture = Fixture::board_probe();
    let mut runner = simulating(&fixture, 4);
    fixture.pass_at(&mut runner, 0);
    let status = fixture.call(&mut runner, &request(1, "status"));
    let result = &status["result"];
    assert_eq!(result["simulation_enabled"], json!(true));
    assert_eq!(result["simulation_time_scale"], json!(4));
    assert_eq!(result["simulation_mode"], json!("simulation"));
    assert_eq!(
        result["simulation_warning"],
        json!("Simulation mode active (time scale x4). Not for live hardware.")
    );
    assert_eq!(result["simulated"], json!(true));
    assert_eq!(result["simulation_only_io"], json!(true));
    assert_eq!(result["simulation_achieved_time_scale"], Value::Null);
    assert_eq!(result["simulation_speed_text"], json!("\u{D7}4"));
    assert_eq!(result["simulation_speed_behind"], json!(false));

    for at in (10..=1_000).step_by(10) {
        fixture.pass_at(&mut runner, at);
    }
    let status = fixture.call(&mut runner, &request(2, "status"));
    let result = &status["result"];
    assert_eq!(result["simulation_achieved_time_scale"], json!(1.0));
    assert_eq!(result["simulation_speed_text"], json!("\u{D7}1 of \u{D7}4"));
    assert_eq!(result["simulation_speed_behind"], json!(true));

    // Item 5: a driver that touches real I/O makes the target physical; the program stays on
    // simulation time.
    fixture.io.state.borrow_mut().health = vec![IoDriverStatus {
        name: SmolStr::new_static("modbus-tcp"),
        health: IoDriverHealth::Ok,
    }];
    let status = fixture.call(&mut runner, &request(3, "status"));
    assert_eq!(status["result"]["simulated"], json!(false));
    assert_eq!(status["result"]["simulation_only_io"], json!(false));
    assert_eq!(status["result"]["simulation_enabled"], json!(true));
    let _ = fixture.take_calls();
    fixture.pass_at(&mut runner, 1_010);
    assert_eq!(fixture.take_scan_times(), [1_010]);
}

#[test]
fn a_free_running_program_advances_with_the_wall_clock_times_the_speed() {
    // Item 1: a program with a cycle interval of 0 has no step to take; from zero at its first scan
    // its time advances with the wall clock at speed 2: 10 ms of wall time are 20 ms. Catches a
    // free-running program on the wall clock (a scan at 10 ms) or one whose time stands still.
    let fixture = Fixture::board_probe();
    fixture.script.borrow_mut().cycle_interval = Duration::ZERO;
    let mut runner = simulating(&fixture, 2);
    for at in [0, 10, 15] {
        fixture.pass_at(&mut runner, at);
    }
    assert_eq!(fixture.take_scan_times(), [0, 20, 30]);
}

#[test]
fn a_device_without_simulation_has_no_simulation_keys_and_reports_a_real_time_target() {
    // Specification 11 (the runtime configuration contract): a device that runs no simulation has
    // none of its keys and refuses `simulation.time_scale` as unknown. Its `status` reports the
    // speed facts every runtime reports (specification 46 §6.1 item 6): no simulation, speed 1, no
    // achieved speed and no speed words. Catches a loop that offers the speed without a simulation.
    let fixture = Fixture::board_probe();
    let mut runner = fixture.runner_with(platform());
    fixture.pass_at(&mut runner, 0);
    let settings = fixture.call(&mut runner, &request(1, "config.get"));
    assert!(
        settings["result"].get("simulation.time_scale").is_none(),
        "{settings}"
    );
    let reply = fixture.call(&mut runner, &set_speed(2, &json!(2)));
    assert_eq!(
        reply["error"],
        json!("unknown config key 'simulation.time_scale'")
    );
    let status = fixture.call(&mut runner, &request(3, "status"));
    let result = &status["result"];
    assert_eq!(result["simulation_enabled"], json!(false));
    assert_eq!(result["simulated"], json!(false));
    assert_eq!(result["simulation_achieved_time_scale"], Value::Null);
    assert_eq!(result["simulation_speed_text"], json!(""));
    assert_eq!(result["simulation_speed_behind"], json!(false));
}

#[test]
fn a_speed_outside_the_range_is_refused_and_leaves_the_program_on_the_wall_clock() {
    // Item 2: the speed is a whole number from 1 to 100. A refused speed enables nothing: the program
    // runs on the wall clock, whose scans at 0 and 10 ms see 0 and 10 ms, and has no simulation keys.
    // Catches a refusal that leaves the simulation half attached.
    for speed in [0, 101] {
        let fixture = Fixture::board_probe();
        let mut runner = fixture.runner_with(platform());
        assert_eq!(
            runner.enable_simulation(speed),
            Err(alloc::format!("must be >= 1 and <= 100, got {speed}"))
        );
        assert_eq!(deadlines(&fixture, &mut runner, &[0, 10]), [10, 20]);
        assert_eq!(fixture.take_scan_times(), [0, 10]);
        let settings = fixture.call(&mut runner, &request(1, "config.get"));
        assert!(
            settings["result"].get("simulation.enabled").is_none(),
            "{settings}"
        );
    }
}
