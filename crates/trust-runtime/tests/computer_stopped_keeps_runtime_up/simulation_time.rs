//! Simulation time through a restart (specification 46 §6.1; specification 34 STATE-08): a
//! restart in place goes on with the simulation time, and a start from Stopped starts it again at
//! zero, as in a new process.

use super::*;

/// Tutorial 09, a simulation with a 100 ms cycle at speed 1 (its `runtime.toml` and
/// `simulation.toml`), whose copy counts its program's cycles in `P1.Cycles`: the task of `P1`
/// runs every 100 ms, so in each cycle.
const SIMULATED_EXAMPLE: &str = "tutorials/09_simulation_coupling";
const SIMULATED_SOURCE: &str = "src/main.st";
const ALARM_DECLARED: &str = "    HighLevelAlarm : BOOL;\n";
const CYCLES_DECLARED: &str = "    HighLevelAlarm : BOOL;\n    Cycles : DINT;\n";
const ALARM_SET: &str = "HighLevelAlarm := WORD_TO_UINT(TankLevelRaw) >= 500;\n";
const CYCLES_COUNTED: &str =
    "HighLevelAlarm := WORD_TO_UINT(TankLevelRaw) >= 500;\nCycles := Cycles + 1;\n";
/// The simulated example's cycle interval, by which its simulation time advances in each cycle
/// (specification 46 §6.1 item 1).
const SIMULATED_CYCLE_NS: i64 = 100_000_000;

#[test]
fn simulation_time_goes_on_through_a_restart_in_place_and_starts_again_after_a_stop() {
    // Specification 46 §6.1 item 4 and specification 34 STATE-08. A cold restart of the running
    // program restarts it in place, and its simulation time goes on from its last value. A cold
    // restart that finds the resource Stopped starts the program as a new process would: its
    // simulation time starts again at zero, so, as in every run from zero, a scan's time is at
    // most one cycle interval for each cycle that the program has run (specification 46 §6.1
    // item 1). A cold restart gives `Cycles` its initial value, 0 (IEC 61131-3 Ed.3 §6.5.6,
    // Figure 9), so a read with a lower count belongs to the restarted program. Wrong behaviour:
    // the restart in place starts the time again at zero, or the restart from Stopped goes on
    // from the time at the stop.
    let runtime = ExampleRuntime::new(SIMULATED_EXAMPLE)
        .edit_source(SIMULATED_SOURCE, ALARM_DECLARED, CYCLES_DECLARED)
        .edit_source(SIMULATED_SOURCE, ALARM_SET, CYCLES_COUNTED)
        .start();
    let before = wait_for_cycles(&runtime, 1, "20 cycles of the first run", |read| {
        read.cycles >= 20
    });
    runtime.ctl_ok(&["restart", "cold"]);
    let in_place = wait_for_cycles(&runtime, 2, "the program restarted in place", |read| {
        read.cycles < before.cycles
    });
    assert!(
        in_place.time_ns > before.time_ns,
        "a restart in place goes on with the simulation time: {} ns after {} cycles of the \
         restarted program, {} ns before the restart",
        in_place.time_ns,
        in_place.cycles,
        before.time_ns
    );
    assert_eq!(
        in_place.time_ns % SIMULATED_CYCLE_NS,
        0,
        "the simulation time advances by whole cycle intervals across the restart"
    );

    wait_for_cycles(&runtime, 3, "20 cycles after the restart", |read| {
        read.cycles >= 20
    });
    stop_the_program(&runtime);
    let stopped = wait_for_cycles(&runtime, 4, "the stopped program's last scan", |_| true);
    start_the_program(&runtime);
    let started = wait_for_cycles(&runtime, 5, "the program started again", |read| {
        read.cycles < stopped.cycles
    });
    assert!(
        started.time_ns <= started.cycles * SIMULATED_CYCLE_NS,
        "a restart from Stopped starts the simulation time again at zero: {} ns after {} cycles \
         of the started program, {} ns at the stop",
        started.time_ns,
        started.cycles,
        stopped.time_ns
    );
}

/// The cycles that the simulated example's program had run at the scan a `variables.read` read,
/// and that scan's logical time (specification 11, "Reading variables").
struct CycleRead {
    cycles: i64,
    time_ns: i64,
}

/// Reads `P1.Cycles` until a read satisfies `accept`, and returns that read. A read before the
/// first completed scan of a program that has just started fails with `no completed scan`, and is
/// read again. Requests take the number `id`.
fn wait_for_cycles(
    runtime: &Runtime,
    id: u64,
    what: &str,
    mut accept: impl FnMut(&CycleRead) -> bool,
) -> CycleRead {
    let mut accepted = None;
    runtime.wait_until(CLIMB, what, || {
        let response = runtime.control_request(json!({
            "id": id,
            "type": "variables.read",
            "params": {"paths": ["P1.Cycles"]}
        }));
        if response["ok"] != json!(true) {
            return false;
        }
        let result = &response["result"];
        let read = CycleRead {
            cycles: result["values"][0]["value"]
                .as_i64()
                .unwrap_or_else(|| panic!("a DINT reads as a JSON integer: {response}")),
            time_ns: result["time_ns"]
                .as_i64()
                .unwrap_or_else(|| panic!("a read names its scan's logical time: {response}")),
        };
        let taken = accept(&read);
        if taken {
            accepted = Some(read);
        }
        taken
    });
    accepted.expect("the accepted read")
}
