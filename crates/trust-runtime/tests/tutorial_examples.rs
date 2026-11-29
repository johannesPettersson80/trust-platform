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
