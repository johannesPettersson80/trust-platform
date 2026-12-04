//! Tutorial 12 (a tank transfer with setpoints, alarms and a live screen) as its README walks it:
//! each step's command through `ctl`, and each value of its output blocks, which the README works
//! out from `src/main.st`.

use super::*;

/// How long the tanks may take to settle at the full flow (step 7: within a minute of the start),
/// or to come back within their limits after the stop (step 10: about 35 s), with a margin for a
/// loaded runner.
const SETTLE: Duration = Duration::from_secs(120);

/// The level reads of steps 7 and 10.
const LEVELS: [&str; 6] = [
    "P1.FeedLevelPct",
    "P1.ProductLevelPct",
    "P1.LowFeedAlarm",
    "P1.HighProductAlarm",
    "P1.AlarmActiveCount",
    "P1.AlarmMessage",
];

/// The values of `paths` as one `ctl read` prints them, each the text after ` = `: one scan's
/// values (specification 11, "Reading variables"). `None` while the read fails, as it does before
/// the first completed scan.
fn read_scan(runtime: &Runtime, paths: &[&str]) -> Option<Vec<String>> {
    let mut args = vec!["read"];
    args.extend_from_slice(paths);
    let output = runtime.ctl(&args);
    if !output.status.success() {
        return None;
    }
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    let values = paths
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
        .collect();
    Some(values)
}

/// Reads `paths` until one scan's values satisfy `accept`, and returns them.
fn wait_for_scan(
    runtime: &Runtime,
    timeout: Duration,
    what: &str,
    paths: &[&str],
    mut accept: impl FnMut(&[String]) -> bool,
) -> Vec<String> {
    let mut accepted = None;
    runtime.wait_until(timeout, what, || {
        let Some(values) = read_scan(runtime, paths) else {
            return false;
        };
        let taken = accept(&values);
        if taken {
            accepted = Some(values);
        }
        taken
    });
    accepted.expect("the accepted scan")
}

/// A `REAL` as `ctl read` prints it: the shortest decimal that reads back as the same value.
fn real(printed: &str) -> f32 {
    printed
        .parse()
        .unwrap_or_else(|_| panic!("a REAL prints as a number: {printed}"))
}

/// Requires the level alarms of one scan's `LEVELS` to agree with their limits (step 7): the feed
/// alarm on exactly while the feed tank is at 25 % or less, the product alarm exactly while the
/// product tank is at 90 % or more.
fn assert_level_alarms(values: &[String]) {
    let (feed, product) = (real(&values[0]), real(&values[1]));
    assert_eq!(
        values[2] == "true",
        feed <= 25.0,
        "the feed alarm is on at 25 % or less: {values:?}"
    );
    assert_eq!(
        values[3] == "true",
        product >= 90.0,
        "the product alarm is on at 90 % or more: {values:?}"
    );
}

#[test]
fn tutorial_12_runs_its_transfer_as_its_readme_walks_it() {
    // examples/tutorials/12_hmi_pid_process_dashboard/README.md, steps 5 to 10 and its first
    // Try-it, with the values its output blocks show, which the README works out from
    // src/main.st per scan of 100 ms; a REAL prints the nearest single-precision value:
    // - step 5: stopped, waiting for start, the feed tank filling from 72 % and the product tank
    //   draining from 22 %;
    // - step 6: the valve opens to 100 %; the flow 100 × 1.45 = 145.0 against 128.0, +17.0; the
    //   pressure 1.4 + 100 × 0.036 = 5.0 against 4.6, the difference printing as 0.4000001;
    // - step 7: each level alarm on exactly at its limit, 25 % and 90 %; settled at 0 % and 100 %,
    //   two alarms, LT-001's message;
    // - step 8: the valve at 68 %; 68 × 1.45 = 98.600006 and 68 × 0.55 = 37.4, 136.0 against 92.0,
    //   +44.0; the pressure 1.4 + 68 × 0.036 − 0.9 = 2.948 against 3.6;
    // - step 9: the spike's 3.8 bar more, 6.748 ≥ 3.6 + 1.5, three alarms, PT-001's message;
    //   released, 2.948, two alarms, LT-001's message;
    // - step 10: the pump and the bypass stop, the level alarms stay until the tanks are within
    //   their limits, then none and "STOPPED: WAITING FOR START"; the process image holds the
    //   inputs as written and every output FALSE;
    // - Try it: releasing Stop starts the pump again at once, in bypass mode.
    // Catches a README whose numbers the program does not produce, an alarm at another limit or
    // one that latches, a message in another order, and a driver that does not keep the inputs.
    let runtime = ExampleRuntime::new("tutorials/12_hmi_pid_process_dashboard").start();

    let stopped = wait_for_scan(
        &runtime,
        STEP,
        "the first scan",
        &[
            "P1.ModeText",
            "P1.AlarmMessage",
            "P1.PumpRunning",
            "P1.FeedLevelPct",
            "P1.ProductLevelPct",
        ],
        |_| true,
    );
    assert_eq!(
        stopped[..3],
        ["\"STOPPED\"", "\"STOPPED: WAITING FOR START\"", "false"],
        "step 5"
    );
    assert!(
        real(&stopped[3]) > 72.0 && real(&stopped[4]) < 22.0,
        "step 5: stopped, the feed tank fills from 72 % and the product tank drains from 22 %: \
         {stopped:?}"
    );

    set(&runtime, "%IX0.0", true);
    let running = wait_for_scan(
        &runtime,
        STEP,
        "step 6: the valve fully open",
        &[
            "P1.ModeText",
            "P1.ValvePosition",
            "P1.TotalFlowM3h",
            "P1.FlowSetpointM3h",
            "P1.FlowDeviationM3h",
            "P1.PressureBar",
            "P1.PressureSetpointBar",
            "P1.PressureDeviationBar",
        ],
        |values| values[1] == "100.0",
    );
    assert_eq!(
        running,
        [
            "\"RUNNING: NORMAL MODE\"",
            "100.0",
            "145.0",
            "128.0",
            "17.0",
            "5.0",
            "4.6",
            "0.4000001"
        ],
        "step 6"
    );

    let settled = wait_for_scan(
        &runtime,
        SETTLE,
        "step 7: the feed tank empty and the product tank full",
        &LEVELS,
        |values| {
            assert_level_alarms(values);
            values[0] == "0.0" && values[1] == "100.0"
        },
    );
    assert_eq!(
        settled,
        [
            "0.0",
            "100.0",
            "true",
            "true",
            "2",
            "\"ALARM: LT-001 LOW FEED LEVEL\""
        ],
        "step 7"
    );

    set(&runtime, "%IX0.3", true);
    let bypass = wait_for_scan(
        &runtime,
        STEP,
        "step 8: the valve at 68 %",
        &[
            "P1.ModeText",
            "P1.BypassOpen",
            "P1.ValvePosition",
            "P1.MainFlowM3h",
            "P1.BypassFlowM3h",
            "P1.TotalFlowM3h",
            "P1.FlowSetpointM3h",
            "P1.FlowDeviationM3h",
            "P1.PressureBar",
            "P1.PressureSetpointBar",
        ],
        |values| values[2] == "68.0",
    );
    assert_eq!(
        bypass,
        [
            "\"RUNNING: BYPASS MODE\"",
            "true",
            "68.0",
            "98.600006",
            "37.4",
            "136.0",
            "92.0",
            "44.0",
            "2.948",
            "3.6"
        ],
        "step 8"
    );

    let pressure = [
        "P1.PressureBar",
        "P1.HighPressureAlarm",
        "P1.AlarmActiveCount",
        "P1.AlarmMessage",
    ];
    set(&runtime, "%IX0.2", true);
    let spike = wait_for_scan(
        &runtime,
        STEP,
        "step 9: the pressure alarm",
        &pressure,
        |values| values[1] == "true",
    );
    assert_eq!(
        spike,
        ["6.748", "true", "3", "\"ALARM: PT-001 HIGH PRESSURE\""],
        "step 9"
    );
    set(&runtime, "%IX0.2", false);
    let released = wait_for_scan(
        &runtime,
        STEP,
        "step 9: the pressure alarm off",
        &pressure,
        |values| values[1] == "false",
    );
    assert_eq!(
        released,
        ["2.948", "false", "2", "\"ALARM: LT-001 LOW FEED LEVEL\""],
        "step 9, the spike released"
    );

    set(&runtime, "%IX0.1", true);
    let stopping = wait_for_scan(
        &runtime,
        STEP,
        "step 10: the pump stopped",
        &[
            "P1.PumpRunning",
            "P1.BypassOpen",
            "P1.ModeText",
            "P1.AlarmMessage",
        ],
        |values| values[0] == "false",
    );
    assert_eq!(
        stopping,
        [
            "false",
            "false",
            "\"STOPPED\"",
            "\"ALARM: LT-001 LOW FEED LEVEL\""
        ],
        "step 10"
    );
    let cleared = wait_for_scan(
        &runtime,
        SETTLE,
        "step 10: both level alarms off",
        &LEVELS,
        |values| {
            assert_level_alarms(values);
            values[2] == "false" && values[3] == "false"
        },
    );
    assert_eq!(
        cleared[4..],
        ["0", "\"STOPPED: WAITING FOR START\""],
        "step 10, the tanks within their limits"
    );
    let image = runtime.snapshot().expect("a snapshot");
    for (address, value) in [
        ("%IX0.0", true),
        ("%IX0.1", true),
        ("%IX0.2", false),
        ("%IX0.3", true),
        ("%QX0.0", false),
        ("%QX0.1", false),
        ("%QX0.2", false),
        ("%QX0.3", false),
        ("%QX0.4", false),
    ] {
        assert_eq!(
            image.text(address),
            printed(value),
            "step 10: {address} in the process image"
        );
    }

    set(&runtime, "%IX0.1", false);
    let again = wait_for_scan(
        &runtime,
        STEP,
        "Try it: the pump running again",
        &["P1.PumpRunning", "P1.ModeText"],
        |values| values[0] == "true",
    );
    assert_eq!(
        again,
        ["true", "\"RUNNING: BYPASS MODE\""],
        "Try it: Start and Bypass are still on"
    );
}
