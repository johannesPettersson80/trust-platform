//! examples/web_ui_complete_project, a motor station, as its README walks it: each push button
//! pressed with `ctl io-write`, TRUE and then FALSE, the overload and its reset, the process image,
//! the safe state at the end, and the README's changes to try. Every expected value is worked out
//! from `src/main.st`: Stop and the latched fault win over Start, Start and Reset act on a press,
//! the overload's latch clears only on a press of Reset once the overload is gone, and each scan of
//! 20 ms adds 0.02 / 3600 h to `RunHours` while the motor runs.

use super::*;

const EXAMPLE: &str = "web_ui_complete_project";

/// The values of `paths` as one `ctl read` prints them, each the text after ` = `: one scan's
/// values (specification 11, "Reading variables").
fn read(runtime: &Runtime, paths: &[&str]) -> Vec<String> {
    let mut args = vec!["read"];
    args.extend_from_slice(paths);
    let printed = runtime.ctl_ok(&args);
    paths
        .iter()
        .map(|path| {
            printed
                .lines()
                .find_map(|line| {
                    line.strip_prefix(&format!("{path} : "))
                        .and_then(|rest| rest.split_once(" = "))
                        .map(|(_, value)| value.to_string())
                })
                .unwrap_or_else(|| panic!("`ctl read` printed no value of {path}: {printed}"))
        })
        .collect()
}

/// Writes the input `address` and waits until a completed scan has read it, as the process image
/// of its snapshot shows.
fn write(runtime: &Runtime, address: &str, value: bool) {
    runtime.ctl_ok(&["io-write", address, if value { "true" } else { "false" }]);
    let printed = format!("Bool({value})");
    runtime.wait_for_snapshot(WAIT, &format!("{address} to read {value}"), |snapshot| {
        snapshot.text(address) == printed
    });
}

/// Presses the push button at `address` as the README does: writes it TRUE, reads `paths` in a
/// scan that has read the press, and writes it FALSE again. Returns the values read.
fn press(runtime: &Runtime, address: &str, paths: &[&str]) -> Vec<String> {
    write(runtime, address, true);
    let values = read(runtime, paths);
    write(runtime, address, false);
    values
}

/// The number of scans of a running motor whose run hours `printed` is: the `k` whose sum of `k`
/// additions of 0.02 / 3600 in `LREAL`, as `Main` adds them, prints as `printed`. Panics for a
/// value no such sum gives, as a `REAL` sum or another step would.
fn scans(printed: &str) -> u64 {
    let hours: f64 = printed
        .parse()
        .unwrap_or_else(|_| panic!("an LREAL prints as a number: {printed}"));
    let step = 0.02_f64 / 3600.0;
    let mut sum = 0.0_f64;
    for scans in 0..1_000_000 {
        if sum == hours {
            return scans;
        }
        sum += step;
    }
    panic!("RunHours {printed} is no sum of scans of 0.02 / 3600 h in LREAL")
}

#[test]
fn the_motor_station_runs_as_its_readme_walks_it() {
    // examples/web_ui_complete_project/README.md, steps 5 to 9 and 11 and its first two Try-its:
    // - step 5: stopped, no fault, 0.0 h, the cycle 0.02 s;
    // - step 6: a press of Start starts the motor, which stays on after the release, and the run
    //   hours grow by whole scans of 0.02 / 3600 h;
    // - step 7: the overload stops the motor, latches the fault and holds the run hours, and a
    //   press of Start then leaves the motor stopped;
    // - step 8: a press of Reset with the overload on leaves the fault, the overload's end leaves
    //   it too, and a press of Reset then clears it without starting the motor;
    // - step 9: Start, then Stop, the run hours going on from step 7's; the process image names
    //   each address with its variable, every value FALSE;
    // - Try-its: Stop wins over a held Start, and a released Stop with Start still held does not
    //   restart the motor; a Reset held while the overload ends does not clear the fault, a new
    //   press does;
    // - step 11: `shutdown --exit` ends with the outputs' safe state as the last event.
    // Catches the example's old faults (Start winning over Stop; a reset clearing the latch while
    // the overload is on, so that the motor could start into it), a start or a reset on the level
    // instead of the press, run hours that count while stopped or in REAL, and README addresses
    // the program does not have.
    let mut runtime = ExampleRuntime::new(EXAMPLE).start();
    runtime.wait_for_snapshot(WAIT, "the first scan", |_| true);

    assert_eq!(
        read(
            &runtime,
            &[
                "Main.MotorRun",
                "Main.FaultLatched",
                "Main.RunHours",
                "Main.CycleSeconds"
            ]
        ),
        ["false", "false", "0.0", "0.02"],
        "step 5"
    );

    assert_eq!(
        press(&runtime, "%IX0.0", &["Main.StartBtn", "Main.MotorRun"]),
        ["true", "true"],
        "step 6: the press starts the motor"
    );
    let first = read(&runtime, &["Main.RunHours"]);
    runtime.wait_until(WAIT, "step 6: the run hours to grow", || {
        scans(&read(&runtime, &["Main.RunHours"])[0]) > scans(&first[0])
    });
    assert_eq!(
        read(&runtime, &["Main.StartBtn", "Main.MotorRun"]),
        ["false", "true"],
        "step 6: the motor stays on after the release"
    );

    write(&runtime, "%IX0.3", true);
    let tripped = read(
        &runtime,
        &[
            "Main.Overload",
            "Main.MotorRun",
            "Main.FaultLatched",
            "Main.RunHours",
        ],
    );
    assert_eq!(
        tripped[..3],
        ["true", "false", "true"],
        "step 7: the overload stops the motor and latches the fault"
    );
    let held = scans(&tripped[3]);
    hold_for(Duration::from_millis(500));
    assert_eq!(
        scans(&read(&runtime, &["Main.RunHours"])[0]),
        held,
        "step 7: the run hours stop with the motor"
    );
    assert_eq!(
        press(
            &runtime,
            "%IX0.0",
            &["Main.StartBtn", "Main.MotorRun", "Main.FaultLatched"]
        ),
        ["true", "false", "true"],
        "step 7: the fault wins over Start"
    );

    assert_eq!(
        press(
            &runtime,
            "%IX0.2",
            &["Main.FaultReset", "Main.Overload", "Main.FaultLatched"]
        ),
        ["true", "true", "true"],
        "step 8: no reset while the overload is on"
    );
    write(&runtime, "%IX0.3", false);
    assert_eq!(
        read(
            &runtime,
            &["Main.Overload", "Main.FaultLatched", "Main.MotorRun"]
        ),
        ["false", "true", "false"],
        "step 8: the fault stays latched after the overload"
    );
    assert_eq!(
        press(
            &runtime,
            "%IX0.2",
            &["Main.FaultReset", "Main.FaultLatched", "Main.MotorRun"]
        ),
        ["true", "false", "false"],
        "step 8: the reset clears the fault and does not start the motor"
    );

    assert_eq!(
        press(&runtime, "%IX0.0", &["Main.MotorRun"]),
        ["true"],
        "step 9: Start"
    );
    runtime.wait_until(WAIT, "step 9: the run hours to go on", || {
        scans(&read(&runtime, &["Main.RunHours"])[0]) > held
    });
    let stopped = press(
        &runtime,
        "%IX0.1",
        &["Main.StopBtn", "Main.MotorRun", "Main.RunHours"],
    );
    assert_eq!(stopped[..2], ["true", "false"], "step 9: Stop");
    let total = scans(&stopped[2]);
    assert!(
        total > held,
        "step 9: the run hours go on from step 7's {held} scans: {stopped:?}"
    );
    hold_for(Duration::from_millis(500));
    assert_eq!(
        read(&runtime, &["Main.MotorRun"]),
        ["false"],
        "step 9: the motor stays stopped after the release of Stop"
    );
    assert_eq!(
        scans(&read(&runtime, &["Main.RunHours"])[0]),
        total,
        "step 9: the run hours stop with the motor"
    );
    let image = runtime.ctl_result(&["io-read"]);
    for (area, address, name) in [
        ("inputs", "%IX0.0", "Main.StartBtn"),
        ("inputs", "%IX0.1", "Main.StopBtn"),
        ("inputs", "%IX0.2", "Main.FaultReset"),
        ("inputs", "%IX0.3", "Main.Overload"),
        ("outputs", "%QX0.0", "Main.MotorRun"),
        ("outputs", "%QX0.1", "Main.FaultLatched"),
    ] {
        let entry = image["snapshot"][area]
            .as_array()
            .and_then(|entries| entries.iter().find(|entry| entry["address"] == address))
            .unwrap_or_else(|| panic!("step 9: io-read has no {address}: {image}"));
        assert_eq!(
            (entry["name"].as_str(), entry["value"].as_str()),
            (Some(name), Some("Bool(false)")),
            "step 9: {address} in the process image"
        );
    }

    write(&runtime, "%IX0.0", true);
    assert_eq!(
        read(&runtime, &["Main.MotorRun"]),
        ["true"],
        "Try it: the press of Start"
    );
    write(&runtime, "%IX0.1", true);
    assert_eq!(
        read(&runtime, &["Main.MotorRun"]),
        ["false"],
        "Try it: Stop wins over the held Start"
    );
    write(&runtime, "%IX0.1", false);
    hold_for(Duration::from_millis(500));
    assert_eq!(
        read(
            &runtime,
            &["Main.StartBtn", "Main.StopBtn", "Main.MotorRun"]
        ),
        ["true", "false", "false"],
        "Try it: the held Start does not restart the motor"
    );
    write(&runtime, "%IX0.0", false);

    write(&runtime, "%IX0.3", true);
    write(&runtime, "%IX0.2", true);
    write(&runtime, "%IX0.3", false);
    assert_eq!(
        read(
            &runtime,
            &["Main.Overload", "Main.FaultReset", "Main.FaultLatched"]
        ),
        ["false", "true", "true"],
        "Try it: a Reset held while the overload ends clears nothing"
    );
    write(&runtime, "%IX0.2", false);
    assert_eq!(
        press(&runtime, "%IX0.2", &["Main.FaultLatched"]),
        ["false"],
        "Try it: a new press of Reset clears the fault"
    );

    runtime.ctl_ok(&["shutdown", "--exit"]);
    let status = runtime.wait_for_exit(WAIT);
    assert!(status.success(), "step 11: the runtime ends: {status}");
    let events = runtime.logged_events();
    let last = events.last().expect("step 11: the runtime logged events");
    assert_eq!(
        (last["event"].as_str(), &last["data"]["outputs"]),
        (
            Some("runtime_safe_state_applied"),
            &serde_json::json!([
                {"address": "%QX0.0", "value": "Bool(false)"},
                {"address": "%QX0.1", "value": "Bool(false)"}
            ])
        ),
        "step 11: the last event, the outputs' safe state"
    );
}

#[test]
fn the_motor_station_runs_with_a_fail_safe_stop_as_its_readme_tries_it() {
    // examples/web_ui_complete_project/README.md, the last Try-it: with Stop read as a normally
    // closed contact, `IF NOT StopBtn OR FaultLatched THEN`, the motor does not start while %IX0.1
    // is FALSE, as a broken wire leaves it; with %IX0.1 TRUE, the closed circuit, a press of Start
    // starts it, and %IX0.1 FALSE stops it. Catches a README edit that does not compile or that
    // leaves the motor startable with the circuit open.
    let runtime = ExampleRuntime::new(EXAMPLE)
        .edit_source(
            "src/main.st",
            "IF StopBtn OR FaultLatched THEN",
            "IF NOT StopBtn OR FaultLatched THEN",
        )
        .start();
    runtime.wait_for_snapshot(WAIT, "the first scan", |_| true);

    assert_eq!(
        press(&runtime, "%IX0.0", &["Main.MotorRun"]),
        ["false"],
        "the open circuit holds the motor off"
    );
    write(&runtime, "%IX0.1", true);
    assert_eq!(
        press(&runtime, "%IX0.0", &["Main.MotorRun"]),
        ["true"],
        "with the circuit closed, Start starts the motor"
    );
    write(&runtime, "%IX0.1", false);
    assert_eq!(
        read(&runtime, &["Main.MotorRun"]),
        ["false"],
        "opening the circuit stops the motor"
    );
}
