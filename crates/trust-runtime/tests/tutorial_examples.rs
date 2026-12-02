//! The tutorials and the vendor and visual examples compile into programs, and the tutorials run
//! as their lessons describe.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use std::path::{Path, PathBuf};

use trust_runtime::harness::TestHarness;
use trust_runtime::value::{Duration, Value};

include!("../../../tests/support/repository_source_oracle.rs");

const HELLO_COUNTER: &str = include_str!("../../../examples/tutorials/01_hello_counter.st");
const BLINKER: &str = include_str!("../../../examples/tutorials/02_blinker.st");
const TRAFFIC_LIGHT: &str = include_str!("../../../examples/tutorials/03_traffic_light.st");
const TANK_LEVEL: &str = include_str!("../../../examples/tutorials/04_tank_level.st");
const MOTOR_STARTER: &str = include_str!("../../../examples/tutorials/05_motor_starter.st");
const RECIPE_MANAGER: &str = include_str!("../../../examples/tutorials/06_recipe_manager.st");
const PID_LOOP: &str = include_str!("../../../examples/tutorials/07_pid_loop.st");
const CONVEYOR_SYSTEM: &str = include_str!("../../../examples/tutorials/08_conveyor_system.st");
const SIMULATION_COUPLING: &str =
    include_str!("../../../examples/tutorials/09_simulation_coupling/src/main.st");
const TUTORIALS: [(&str, &str); 9] = [
    ("01_hello_counter.st", HELLO_COUNTER),
    ("02_blinker.st", BLINKER),
    ("03_traffic_light.st", TRAFFIC_LIGHT),
    ("04_tank_level.st", TANK_LEVEL),
    ("05_motor_starter.st", MOTOR_STARTER),
    ("06_recipe_manager.st", RECIPE_MANAGER),
    ("07_pid_loop.st", PID_LOOP),
    ("08_conveyor_system.st", CONVEYOR_SYSTEM),
    ("09_simulation_coupling/src/main.st", SIMULATION_COUPLING),
];

fn load_example_sources(example: &str) -> Vec<String> {
    let repository_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let src_root = repository_root.join("examples").join(example).join("src");

    let mut files = std::fs::read_dir(&src_root)
        .unwrap_or_else(|err| {
            panic!(
                "failed to read example directory {}: {err}",
                src_root.display()
            )
        })
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("st"))
        .collect::<Vec<_>>();
    files.sort();

    let mut sources = Vec::with_capacity(files.len());
    for file in files {
        let source = repository_source_tree_read_to_string!(
            (&file, &repository_root),
            roots = ["examples"],
            extension = "st",
        )
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", file.display()));
        sources.push(source);
    }
    sources
}

fn assert_example_compiles(example: &str, label: &str) {
    let sources = load_example_sources(example);
    let source_refs = sources
        .iter()
        .map(std::string::String::as_str)
        .collect::<Vec<_>>();

    TestHarness::from_sources(&source_refs)
        .unwrap_or_else(|err| panic!("runtime compile failed for {label}: {err}"));
}

fn visual_example_roots() -> [(&'static str, &'static str); 3] {
    [
        ("ladder", ".ladder.json"),
        ("blockly", ".blockly.json"),
        ("statecharts", ".statechart.json"),
    ]
}

fn cycle_without_errors(harness: &mut TestHarness, label: &str) {
    let cycle = harness.cycle();
    assert!(
        cycle.errors.is_empty(),
        "{label} cycle failed: {:?}",
        cycle.errors
    );
}

fn read_visual_companion_pair(
    visual_source_path: &Path,
    visual_suffix: &str,
) -> Option<(String, String, PathBuf, PathBuf)> {
    let repository_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let file_name = visual_source_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_else(|| {
            panic!(
                "invalid visual source name: {}",
                visual_source_path.display()
            )
        });
    let base_name = file_name.strip_suffix(visual_suffix).unwrap_or_else(|| {
        panic!(
            "unexpected visual suffix for {}",
            visual_source_path.display()
        )
    });

    let parent = visual_source_path.parent().unwrap_or_else(|| {
        panic!(
            "visual source has no parent directory: {}",
            visual_source_path.display()
        )
    });
    let companion_path = parent.join(format!("{base_name}.st"));
    let runtime_path = parent.join(format!("{base_name}.visual.runtime.st"));

    if !companion_path.exists() || !runtime_path.exists() {
        return None;
    }

    let companion = repository_source_tree_read_to_string!(
        (&companion_path, &repository_root),
        roots = ["examples"],
        extension = "st",
    )
    .unwrap_or_else(|err| panic!("failed to read {}: {err}", companion_path.display()));
    let runtime = repository_source_tree_read_to_string!(
        (&runtime_path, &repository_root),
        roots = ["examples"],
        extension = "st",
    )
    .unwrap_or_else(|err| panic!("failed to read {}: {err}", runtime_path.display()));
    Some((companion, runtime, companion_path, runtime_path))
}

#[test]
fn tutorial_examples_parse_typecheck_and_compile() {
    for (name, source) in TUTORIALS {
        TestHarness::from_source(source)
            .unwrap_or_else(|err| panic!("runtime compile failed for {name}: {err}"));
    }
}

#[test]
fn siemens_scl_v1_example_parse_typecheck_and_compile() {
    assert_example_compiles("siemens_scl_v1", "Siemens SCL v1 example");
}

#[test]
fn mitsubishi_gxworks3_v1_example_parse_typecheck_and_compile() {
    assert_example_compiles("mitsubishi_gxworks3_v1", "Mitsubishi GX Works3 v1 example");
}

#[test]
fn ethercat_ek1100_elx008_v1_example_parse_typecheck_and_compile() {
    assert_example_compiles(
        "ethercat_ek1100_elx008_v1",
        "EtherCAT EK1100/ELx008 v1 example",
    );
}

#[test]
fn plcopen_xml_st_complete_example_parse_typecheck_and_compile() {
    assert_example_compiles("plcopen_xml_st_complete", "PLCopen XML ST-complete example");
}

#[test]
fn visual_examples_compile_generated_companion_and_runtime_entry() {
    let examples_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut compiled_pairs = 0usize;
    for (subdir, suffix) in visual_example_roots() {
        let visual_root = examples_root.join(subdir);
        let entries = std::fs::read_dir(&visual_root).unwrap_or_else(|err| {
            panic!(
                "failed to read visual example directory {}: {err}",
                visual_root.display()
            )
        });
        for entry in entries {
            let entry = entry.expect("visual example directory entry");
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let file_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            if !file_name.ends_with(suffix) {
                continue;
            }

            let Some((companion, runtime, companion_path, runtime_path)) =
                read_visual_companion_pair(&path, suffix)
            else {
                continue;
            };
            let sources = [companion.as_str(), runtime.as_str()];
            compiled_pairs += 1;
            TestHarness::from_sources(&sources).unwrap_or_else(|err| {
                panic!(
                    "runtime compile failed for visual artifacts {} + {}: {err}",
                    companion_path.display(),
                    runtime_path.display()
                )
            });
        }
    }
    assert!(
        compiled_pairs > 0,
        "expected at least one visual companion/runtime pair to compile"
    );
}

/// The Blockly snake example (examples/blockly, its companion and runtime entry as the editor
/// writes them) takes one step per activation of its 20 ms task: the first activation lights
/// `%QX0.0`, and every tenth moves the lit output one place, out to `%QX0.7` and back. Worked by
/// hand from the workspace: activation k counts its scans to k, so the tenth moves the position
/// from 0 to 1 and the lit output 0 holds for nine activations; each later position holds for
/// ten, and the steps that reach 7 and 0 turn the direction, so both ends are lit. Catches a
/// program that loops inside a scan (the earlier `WHILE TRUE` ran its first activation into the
/// runtime's work limit, an execution-limit fault), state reset at every scan, and a turn that
/// skips an end (the earlier one never lit `%QX0.7`).
#[test]
fn the_blockly_snake_walks_one_lit_output_out_and_back() {
    let blockly = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/blockly");
    let read = |name: &str| {
        std::fs::read_to_string(blockly.join(name)).unwrap_or_else(|err| panic!("{name}: {err}"))
    };
    let companion = read("snake-simple-v2.st");
    let runtime = read("snake-simple-v2.visual.runtime.st");
    let mut harness = TestHarness::from_sources(&[companion.as_str(), runtime.as_str()])
        .expect("the snake compiles");
    let mut runs: Vec<(u8, u32)> = Vec::new();
    for activation in 0..160 {
        if activation > 0 {
            harness.advance_time(Duration::from_millis(20));
        }
        cycle_without_errors(&mut harness, "snake");
        let lit: Vec<u8> = (0..8)
            .filter(|place| {
                harness
                    .get_direct_output(&format!("%QX0.{place}"))
                    .unwrap_or_else(|err| panic!("%QX0.{place}: {err}"))
                    == Value::Bool(true)
            })
            .collect();
        match lit.as_slice() {
            [] if runs.is_empty() => {}
            [place] => match runs.last_mut() {
                Some((last, count)) if *last == *place => *count += 1,
                _ => runs.push((*place, 1)),
            },
            other => panic!("one output lit after activation {activation}, not {other:?}"),
        }
    }
    let mut expected: Vec<(u8, u32)> = vec![(0, 9)];
    expected.extend((1..=7).chain((0..=6).rev()).map(|place| (place, 10)));
    assert!(
        runs.len() > expected.len(),
        "the lit output and its activations: {runs:?}"
    );
    assert_eq!(runs[..expected.len()], expected[..]);
}

/// The Blockly example `name` of examples/blockly, its companion and runtime entry as the editor
/// writes them, compiled into a harness.
fn blockly_example(name: &str) -> TestHarness {
    let blockly = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/blockly");
    let read = |file: String| {
        std::fs::read_to_string(blockly.join(&file)).unwrap_or_else(|err| panic!("{file}: {err}"))
    };
    let companion = read(format!("{name}.st"));
    let runtime = read(format!("{name}.visual.runtime.st"));
    TestHarness::from_sources(&[companion.as_str(), runtime.as_str()])
        .unwrap_or_else(|err| panic!("{name} compiles: {err}"))
}

/// The Blockly LED blink example (examples/blockly/simple-led-blink): a TON whose `PT` of 500
/// counts milliseconds (specification 17 §3.3) and whose own `Q` restarts it toggles `%QX0.0`
/// each time it elapses (IEC 61131-3 §6.6.3.5.5). Worked by hand with one activation every 20 ms:
/// the timer starts at activation 0 and elapses at activation 25 (500 ms), which lights the LED;
/// its `Q` turns `IN` off at activation 26, which resets it, and on at activation 27, which starts
/// it again at 540 ms; so the LED changes every 27 activations, at 25, 52, 79 and 106. Catches a
/// `PT` read as seconds, a timer block dropped as a comment, and a `Q` copied before the call.
#[test]
fn the_blockly_led_blink_toggles_its_led_every_time_its_timer_elapses() {
    let mut harness = blockly_example("simple-led-blink");
    let mut changes: Vec<(u32, bool)> = Vec::new();
    let mut lit = false;
    for activation in 0..120u32 {
        if activation > 0 {
            harness.advance_time(Duration::from_millis(20));
        }
        cycle_without_errors(&mut harness, "simple-led-blink");
        let now = harness.get_direct_output("%QX0.0").expect("%QX0.0") == Value::Bool(true);
        if now != lit {
            changes.push((activation, now));
            lit = now;
        }
    }
    assert_eq!(changes, [(25, true), (52, false), (79, true), (106, false)]);
}

/// The Blockly sine wave example (examples/blockly/sine-wave-level): each activation turns `angle`
/// 10 degrees further, and back to 0 at 360, `level` is 50 + 50 × sin(angle) with the angle in
/// degrees, and `rounded_level` is its nearest whole number, an `INT` (specification 17 §3.3).
/// Worked by hand, activation n has the angle 10 × (n + 1) until it reaches 360, which is 0, at
/// activation 35: sin 10° = 0.1736 gives 58.68, so 59, and so on to 100 at 90°, 50 at 180°, 0 at
/// 270° and 50 at 0°, then the same wave again. `%QX0.0` lights above 75: from 40° (82) to 140° (82), the activations
/// 3 to 13 of each 36; 30° and 150° give 75 exactly. Catches an angle read as radians (sin 10 rad
/// = -0.544 gives 23 first), a level truncated instead of rounded (58 first), and an angle that
/// never turns back to 0.
#[test]
fn the_blockly_sine_wave_follows_its_angle_in_degrees() {
    let mut harness = blockly_example("sine-wave-level");
    let mut levels = Vec::new();
    let mut lit = Vec::new();
    for activation in 0..72u32 {
        if activation > 0 {
            harness.advance_time(Duration::from_millis(20));
        }
        cycle_without_errors(&mut harness, "sine-wave-level");
        match harness.get_output("fb_sine_wave_level.rounded_level") {
            Some(Value::Int(level)) => levels.push(level),
            other => panic!("rounded_level is {other:?}"),
        }
        if harness.get_direct_output("%QX0.0").expect("%QX0.0") == Value::Bool(true) {
            lit.push(activation);
        }
    }
    let wave = [
        59, 67, 75, 82, 88, 93, 97, 99, 100, 99, 97, 93, 88, 82, 75, 67, 59, 50, 41, 33, 25, 18,
        12, 7, 3, 1, 0, 1, 3, 7, 12, 18, 25, 33, 41, 50,
    ];
    assert_eq!(levels[..36], wave);
    assert_eq!(levels[36..], wave);
    assert_eq!(lit, (3..=13).chain(39..=49).collect::<Vec<u32>>());
}

/// The Blockly traffic light example (examples/blockly/traffic-light): its procedure `show` sets
/// the three lamps, `%QX0.0` red, `%QX0.1` yellow and `%QX0.2` green, and a TON of 2000 ms that its
/// own `Q` restarts steps the phase through red, red and yellow, green, yellow and back to red
/// (specification 17 §3.3). Worked by hand with one activation every 20 ms, as for the blink: the
/// timer elapses at activation 100 (2000 ms), turns off at 101 and starts again at 102, so the
/// phase changes at activations 100, 202, 304 and 406. Catches the procedure dropped (no lamp
/// lights), its arguments passed in the wrong order (green for red), and a phase that never turns
/// back to red.
#[test]
fn the_blockly_traffic_light_sets_its_lamps_through_one_procedure() {
    let mut harness = blockly_example("traffic-light");
    let mut changes: Vec<(u32, [bool; 3])> = Vec::new();
    let mut shown = [false; 3];
    for activation in 0..420u32 {
        if activation > 0 {
            harness.advance_time(Duration::from_millis(20));
        }
        cycle_without_errors(&mut harness, "traffic-light");
        let lamps = ["%QX0.0", "%QX0.1", "%QX0.2"]
            .map(|address| harness.get_direct_output(address).expect(address) == Value::Bool(true));
        if lamps != shown {
            changes.push((activation, lamps));
            shown = lamps;
        }
    }
    assert_eq!(
        changes,
        [
            (0, [true, false, false]),
            (100, [true, true, false]),
            (202, [false, false, true]),
            (304, [false, true, false]),
            (406, [true, false, false]),
        ]
    );
}

/// One activation of the Blockly counter example 20 ms after the last, with `%IX0.0` at `count`
/// and `%IX0.1` at `reset`; whether `%QX0.0` is lit after it.
fn counter_activation(harness: &mut TestHarness, count: bool, reset: bool) -> bool {
    harness.advance_time(Duration::from_millis(20));
    harness
        .set_direct_input("%IX0.0", Value::Bool(count))
        .expect("%IX0.0");
    harness
        .set_direct_input("%IX0.1", Value::Bool(reset))
        .expect("%IX0.1");
    cycle_without_errors(harness, "count-presses");
    harness.get_direct_output("%QX0.0").expect("%QX0.0") == Value::Bool(true)
}

/// The Blockly counter example (examples/blockly/count-presses): `%QX0.0` lights at the fifth
/// rising edge of `%IX0.0`, its CTU's `PV`, however long each press lasts, and `%IX0.1` resets the
/// count and puts it out (specification 17 §3.3; IEC 61131-3 §6.6.3.5.4, Table 45). Worked by hand:
/// a first press held for three activations and three short ones count four, so the lamp stays
/// dark; the fifth press lights it and it stays lit; the reset puts it out, and five more presses
/// light it again. Catches `CU` counted per activation instead of per rising edge (the held press
/// would count three and light the lamp at the second short one), and `R` and `CU` swapped.
#[test]
fn the_blockly_counter_lights_its_lamp_at_the_fifth_press() {
    let mut harness = blockly_example("count-presses");
    cycle_without_errors(&mut harness, "count-presses");
    for _ in 0..3 {
        assert!(
            !counter_activation(&mut harness, true, false),
            "a held first press"
        );
    }
    assert!(!counter_activation(&mut harness, false, false));
    for press in 2..=4 {
        assert!(
            !counter_activation(&mut harness, true, false),
            "press {press}"
        );
        assert!(
            !counter_activation(&mut harness, false, false),
            "press {press} released"
        );
    }
    assert!(
        counter_activation(&mut harness, true, false),
        "the fifth press"
    );
    assert!(
        counter_activation(&mut harness, false, false),
        "it stays lit"
    );
    assert!(
        !counter_activation(&mut harness, false, true),
        "the reset puts it out"
    );
    assert!(!counter_activation(&mut harness, false, false));
    for press in 1..=4 {
        assert!(
            !counter_activation(&mut harness, true, false),
            "press {press} after the reset"
        );
        assert!(!counter_activation(&mut harness, false, false));
    }
    assert!(
        counter_activation(&mut harness, true, false),
        "the fifth press after the reset"
    );
}

#[test]
fn tutorial_blinker_ton_timing_behavior() {
    let mut harness = TestHarness::from_source(BLINKER).expect("compile blinker tutorial");

    cycle_without_errors(&mut harness, "blinker initial");
    harness.assert_eq("Lamp", false);

    harness.advance_time(Duration::from_millis(250));
    cycle_without_errors(&mut harness, "blinker first interval");
    harness.assert_eq("Lamp", true);

    harness.advance_time(Duration::from_millis(1));
    cycle_without_errors(&mut harness, "blinker reset");
    harness.assert_eq("Lamp", true);

    // The timer was off for one scan, so this scan samples the rising edge and starts at ET 0
    // (specification 08 §5): the lamp holds until 250 ms after it.
    harness.advance_time(Duration::from_millis(250));
    cycle_without_errors(&mut harness, "blinker timer restart");
    harness.assert_eq("Lamp", true);

    harness.advance_time(Duration::from_millis(250));
    cycle_without_errors(&mut harness, "blinker second interval");
    harness.assert_eq("Lamp", false);
}

/// One phase: the timer, started at ET 0 on the previous scan, reaches its 500 ms and the program
/// moves on; the next scan shows the new phase while the timer is off, and the scan after it
/// samples the rising edge and starts the next phase's timer at ET 0 (specification 08 §5).
fn advance_traffic_phase(harness: &mut TestHarness) {
    harness.advance_time(Duration::from_millis(500));
    cycle_without_errors(harness, "traffic phase threshold");
    harness.advance_time(Duration::from_millis(1));
    cycle_without_errors(harness, "traffic phase transition");
    harness.advance_time(Duration::from_millis(1));
    cycle_without_errors(harness, "traffic phase timer start");
}

fn traffic_state(harness: &TestHarness) -> (Option<Value>, Option<Value>, Option<Value>) {
    (
        harness.get_output("Red"),
        harness.get_output("Yellow"),
        harness.get_output("Green"),
    )
}

#[test]
fn tutorial_traffic_light_state_sequence() {
    let mut harness = TestHarness::from_source(TRAFFIC_LIGHT).expect("compile traffic tutorial");

    cycle_without_errors(&mut harness, "traffic initial");
    let s0 = traffic_state(&harness);

    advance_traffic_phase(&mut harness);
    let s1 = traffic_state(&harness);

    advance_traffic_phase(&mut harness);
    let s2 = traffic_state(&harness);

    advance_traffic_phase(&mut harness);
    let s3 = traffic_state(&harness);

    advance_traffic_phase(&mut harness);
    let s4 = traffic_state(&harness);

    assert_eq!(
        [s0, s1, s2, s3, s4],
        [
            (
                Some(Value::Bool(true)),
                Some(Value::Bool(false)),
                Some(Value::Bool(false))
            ),
            (
                Some(Value::Bool(true)),
                Some(Value::Bool(true)),
                Some(Value::Bool(false))
            ),
            (
                Some(Value::Bool(false)),
                Some(Value::Bool(false)),
                Some(Value::Bool(true))
            ),
            (
                Some(Value::Bool(false)),
                Some(Value::Bool(true)),
                Some(Value::Bool(false))
            ),
            (
                Some(Value::Bool(true)),
                Some(Value::Bool(false)),
                Some(Value::Bool(false))
            )
        ]
    );
}

#[test]
fn tutorial_motor_starter_latch_and_unlatch() {
    let mut harness = TestHarness::from_source(MOTOR_STARTER).expect("compile motor tutorial");

    cycle_without_errors(&mut harness, "motor initial");
    harness.assert_eq("MotorRun", false);

    harness.set_input("StartPb", true);
    cycle_without_errors(&mut harness, "motor start");
    harness.assert_eq("MotorRun", true);
    harness.assert_eq("SealInContact", true);

    harness.set_input("StartPb", false);
    cycle_without_errors(&mut harness, "motor seal-in");
    harness.assert_eq("MotorRun", true);
    harness.assert_eq("SealInContact", true);

    harness.set_input("StopPb", true);
    cycle_without_errors(&mut harness, "motor stop");
    harness.assert_eq("MotorRun", false);
    harness.assert_eq("SealInContact", false);

    harness.set_input("StopPb", false);
    harness.set_input("StartPb", true);
    cycle_without_errors(&mut harness, "motor restart");
    harness.assert_eq("MotorRun", true);

    harness.set_input("StartPb", false);
    harness.set_input("OverloadTrip", true);
    cycle_without_errors(&mut harness, "motor overload");
    harness.assert_eq("MotorRun", false);
    harness.assert_eq("SealInContact", false);
}
