//! The simulation workflow: the simulation model's TOML, couplings, disturbances and physics joints
//! acting on a program's process images at the cycle boundaries.
//!
//! The tests that load a program need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use serde_json::json;
use sha2::{Digest, Sha256};
use trust_runtime::error::RuntimeError;
use trust_runtime::harness::TestHarness;
use trust_runtime::io::{IoAddress, IoDriverRegistry};
use trust_runtime::scheduler::{ResourceRunner, ResourceState, ScaledClock};
use trust_runtime::simulation::{
    PhysicsBackend, PhysicsConfig, PhysicsJointConfig, PhysicsJointKind, SignalCouplingRule,
    SimulationConfig, SimulationController, SimulationDisturbance, SimulationDisturbanceKind,
};
use trust_runtime::value::{Duration, Value};
use trust_runtime::watchdog::{WatchdogAction, WatchdogPolicy};
use trust_runtime::CompiledRuntime;

#[test]
fn compiled_scans_sample_the_driver_on_plc_time() {
    // Specifications 11 §6.5 and 44 §8.8. Timed reads must pass through
    // ProcessIo and the real driver list. No sleep or wall clock is involved.
    let mut plc = TestHarness::from_source(
        "VAR_GLOBAL reading AT %IB0 : BYTE; result AT %QB0 : BYTE; END_VAR
         PROGRAM Sampler result := reading; END_PROGRAM",
    )
    .expect("compiled copy program");
    let params = toml::from_str("mode='counter'\nscan_period_ms=25\ninput_count=8").unwrap();
    let driver = IoDriverRegistry::default_registry()
        .build("simulated", &params)
        .unwrap()
        .unwrap();
    plc.runtime_mut().add_io_driver("simulated", driver.driver);
    for (time, expected) in [(0, 0), (24, 0), (25, 1), (25, 1), (80, 3), (6_400, 0)] {
        plc.runtime_mut()
            .set_current_time(Duration::from_millis(time));
        plc.runtime_mut().execute_cycle().unwrap();
        assert_eq!(
            plc.get_direct_output("%QB0").unwrap(),
            Value::Byte(expected),
            "at {time} ms"
        );
    }
}

/// A program with two input and two output bytes, the images the simulation reads and writes; the
/// program itself does nothing.
fn simulation_runtime() -> CompiledRuntime {
    TestHarness::from_source(
        "VAR_GLOBAL word_in AT %IW0 : WORD; word_out AT %QW0 : WORD; END_VAR \
         PROGRAM Main END_PROGRAM",
    )
    .expect("admit simulation images")
    .into_runtime()
}

#[test]
fn simulation_toml_model_parses_rules_and_disturbances() {
    let root = trust_test_support::unique_temp_path("trust-runtime-simulation-config");
    std::fs::create_dir_all(&root).expect("create temp dir");
    let path = root.join("simulation.toml");
    std::fs::write(
        &path,
        r#"
[simulation]
enabled = true
seed = 99
time_scale = 6

[[couplings]]
source = "%QW0"
target = "%IX0.0"
threshold = 8.0
delay_ms = 25
on_true = "TRUE"
on_false = "FALSE"

[[disturbances]]
at_ms = 120
kind = "set"
target = "%IX0.1"
value = "TRUE"

[[disturbances]]
at_ms = 240
kind = "fault"
message = "fault-script"
"#,
    )
    .expect("write simulation.toml");

    let config = SimulationConfig::load(&path).expect("load config");
    assert!(config.enabled);
    assert_eq!(config.seed, 99);
    assert_eq!(config.time_scale, 6);
    assert_eq!(config.couplings.len(), 1);
    assert_eq!(config.disturbances.len(), 2);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn simulation_toml_rejects_non_finite_coupling_thresholds() {
    let root =
        trust_test_support::unique_temp_path("trust-runtime-simulation-non-finite-threshold");
    std::fs::create_dir_all(&root).expect("create temp dir");
    let path = root.join("simulation.toml");

    for threshold in ["nan", "+nan", "-nan", "inf", "+inf", "-inf"] {
        std::fs::write(
            &path,
            format!(
                r#"
[[couplings]]
source = "%QW0"
target = "%IX0.0"
threshold = {threshold}
on_true = "TRUE"
on_false = "FALSE"
"#
            ),
        )
        .expect("write simulation.toml");

        let err = SimulationConfig::load(&path)
            .expect_err("non-finite coupling threshold must fail configuration loading");
        assert!(
            err.to_string()
                .contains("couplings.threshold must be finite"),
            "unexpected error for threshold {threshold}: {err}"
        );
    }

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn simulation_toml_model_parses_physics_joints() {
    let root = trust_test_support::unique_temp_path("trust-runtime-simulation-physics-config");
    std::fs::create_dir_all(&root).expect("create temp dir");
    let path = root.join("simulation.toml");
    std::fs::write(
        &path,
        r#"
[simulation]
seed = 99

[physics]
enabled = true
backend = "in_tree_rapier"
step_ms = 10
encoder_counts_per_radian = 1000.0

[[physics.joints]]
id = "axis-1"
kind = "revolute"
enable_source = "%QX0.0"
feedback_target = "%IW0"
velocity_rad_per_s = 1.0
lower_rad = 0.0
upper_rad = 1.570796
"#,
    )
    .expect("write simulation.toml");

    let config = SimulationConfig::load(&path).expect("load config");
    let physics = config.physics.expect("physics config");
    assert!(config.enabled);
    assert!(physics.enabled);
    assert_eq!(physics.backend, PhysicsBackend::InTreeRapier);
    assert_eq!(physics.step, Duration::from_millis(10));
    assert_eq!(physics.joints.len(), 1);
    assert_eq!(physics.joints[0].kind, PhysicsJointKind::Revolute);
    assert_eq!(
        physics.joints[0].enable_source,
        IoAddress::parse("%QX0.0").unwrap()
    );
    assert_eq!(
        physics.joints[0].feedback_target,
        IoAddress::parse("%IW0").unwrap()
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn physics_feedback_target_conflicts_are_rejected() {
    let root = trust_test_support::unique_temp_path("trust-runtime-simulation-physics-conflict");
    std::fs::create_dir_all(&root).expect("create temp dir");
    let path = root.join("simulation.toml");
    std::fs::write(
        &path,
        r#"
[physics]
enabled = true

[[physics.joints]]
id = "axis-1"
kind = "revolute"
enable_source = "%QX0.0"
feedback_target = "%IW0"

[[couplings]]
source = "%QW2"
target = "%IW0"
"#,
    )
    .expect("write simulation.toml");

    let err = SimulationConfig::load(&path).expect_err("duplicate physics target must fail");
    let text = err.to_string();
    assert!(
        text.contains("physics feedback target %IW0 conflicts"),
        "unexpected error: {text}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// Specification 11 §6.9.4: physics queues the encoder of a post-cycle boundary, which the next
/// pre-cycle boundary writes. The post-cycle boundary at 10 ms takes one 10 ms step from the start:
/// 0.01 rad at 1 rad/s, 10 counts at 1000 counts per radian.
#[test]
fn physics_revolute_joint_queues_encoder_feedback_through_io_boundary() {
    let enable = IoAddress::parse("%QX0.0").expect("enable address");
    let feedback = IoAddress::parse("%IW0").expect("feedback address");
    let mut runtime = simulation_runtime();
    let mut simulation = SimulationController::new(SimulationConfig {
        enabled: true,
        seed: 1,
        time_scale: 1,
        couplings: Vec::new(),
        disturbances: Vec::new(),
        physics: Some(PhysicsConfig {
            enabled: true,
            backend: PhysicsBackend::InTreeRapier,
            step: Duration::from_millis(10),
            encoder_counts_per_radian: 1000.0,
            joints: vec![PhysicsJointConfig {
                id: "axis-1".into(),
                kind: PhysicsJointKind::Revolute,
                enable_source: enable.clone(),
                feedback_target: feedback.clone(),
                velocity_rad_per_s: 1.0,
                lower_rad: 0.0,
                upper_rad: std::f64::consts::FRAC_PI_2,
                encoder_counts_per_radian: 1000.0,
            }],
        }),
        plant_system: Default::default(),
    });

    runtime
        .write_io(&enable, Value::Bool(true))
        .expect("write enable");
    simulation
        .apply_post_cycle(Duration::from_millis(10), &runtime)
        .expect("physics post cycle");
    assert_eq!(
        runtime
            .read_io(&feedback)
            .expect("feedback before pre-cycle"),
        Value::Word(0),
        "physics output must be queued, not written during post-cycle"
    );

    simulation
        .apply_pre_cycle(Duration::from_millis(20), &mut runtime)
        .expect("physics pre cycle applies pending encoder");
    assert_eq!(
        runtime
            .read_io(&feedback)
            .expect("feedback after pre-cycle"),
        Value::Word(10)
    );
}

/// Specification 11 §6.9.4: two runs of one model give one trace. Scan k runs at 10·k ms, so its
/// post-cycle boundary takes the 10 ms steps of the time since the previous one: none at 0 ms, then
/// one, 0.01 rad at 1 rad/s, 10 counts, until the joint stops at its quarter turn, which gives
/// round(1000 × π/2) = 1571 counts from scan 158 on. Wrong behaviour caught (checklist G608): a step
/// at every scan whatever the time between scans, which gave 10 counts at the scan of 0 ms.
#[test]
fn physics_revolute_trace_is_deterministic_for_same_seed() {
    let trace_a = run_physics_trace();
    let trace_b = run_physics_trace();
    assert_eq!(trace_a, trace_b);
    let expected: Vec<u16> = (0..1000_u16).map(|scan| (10 * scan).min(1571)).collect();
    assert_eq!(trace_a, expected);
    let trace_hash = hash_u16_trace(&trace_a);
    write_simulation_physics_artifact(&trace_hash, trace_a[0], trace_a[999])
        .expect("write simulation physics gate artifact");
}

/// A simulation whose one joint turns at 1 rad/s in physics steps of 125 ms, 0.125 rad and so 125
/// counts a step, up to 1.5 rad, enabled by %QX0.0 and read at %IW0, with at most `max_steps` steps
/// after one cycle. Every angle below is a multiple of 0.125 rad, exact in binary floating point, and
/// stays within the quarter turn that the other physics tests reach.
fn turning_joint(max_steps: usize) -> SimulationController {
    let mut plant_system = trust_runtime::simulation::PlantSystemConfig::default();
    plant_system.max_substeps_per_cycle = max_steps;
    SimulationController::new(SimulationConfig {
        enabled: true,
        seed: 1,
        time_scale: 1,
        couplings: Vec::new(),
        disturbances: Vec::new(),
        physics: Some(PhysicsConfig {
            enabled: true,
            backend: PhysicsBackend::InTreeRapier,
            step: Duration::from_millis(125),
            encoder_counts_per_radian: 1000.0,
            joints: vec![PhysicsJointConfig {
                id: "axis-1".into(),
                kind: PhysicsJointKind::Revolute,
                enable_source: IoAddress::parse("%QX0.0").expect("enable address"),
                feedback_target: IoAddress::parse("%IW0").expect("feedback address"),
                velocity_rad_per_s: 1.0,
                lower_rad: 0.0,
                upper_rad: 1.5,
                encoder_counts_per_radian: 1000.0,
            }],
        }),
        plant_system,
    })
}

/// One scan at `at_ms`: the post-cycle boundary with the joint enabled or not, then the pre-cycle
/// boundary that writes what it queued. Gives the encoder at %IW0.
fn scan_joint(
    simulation: &mut SimulationController,
    runtime: &mut CompiledRuntime,
    at_ms: i64,
    enabled: bool,
) -> Result<Value, RuntimeError> {
    let enable = IoAddress::parse("%QX0.0").expect("enable address");
    runtime
        .write_io(&enable, Value::Bool(enabled))
        .expect("write enable");
    let now = Duration::from_millis(at_ms);
    simulation.apply_post_cycle(now, runtime)?;
    simulation.apply_pre_cycle(now, runtime)?;
    Ok(runtime
        .read_io(&IoAddress::parse("%IW0").expect("feedback address"))
        .expect("read feedback"))
}

/// Specification 11 §6.9.4: physics takes the whole 125 ms steps of the simulation time since the
/// previous boundary and keeps the rest. Scans every 300 ms take 2 steps (50 ms left), 2 (100 ms
/// left), 3 (25 ms left), 2 (75 ms left) and 3 (none left): 0.25 rad, 0.5 rad and 0.875 rad; then,
/// with the joint disabled at 1200 ms, no turn and no new encoder; and 1.25 rad at 1500 ms, since
/// the steps of 1200 ms passed while it was disabled. Wrong behaviour caught (checklist G608): one
/// step at each scan, 125, 250, 375, 375 and 500 counts, which turned the joint at 0.125 rad per
/// 300 ms instead of 1 rad/s; the rest of a scan dropped, 250, 500, 750, 750 and 1000; and the
/// steps of a disabled joint kept and turned once it is enabled again, 1500 counts at 1500 ms.
#[test]
fn physics_turns_a_joint_by_the_simulation_time_between_scans() {
    let mut runtime = simulation_runtime();
    let mut simulation = turning_joint(10_000);
    let mut encoders = Vec::new();
    let scans = [
        (300, true),
        (600, true),
        (900, true),
        (1200, false),
        (1500, true),
    ];
    for (at_ms, enabled) in scans {
        encoders.push(
            scan_joint(&mut simulation, &mut runtime, at_ms, enabled).expect("scan the joint"),
        );
    }
    assert_eq!(
        encoders,
        [
            Value::Word(250),
            Value::Word(500),
            Value::Word(875),
            Value::Word(875),
            Value::Word(1250)
        ]
    );
}

/// Specification 11 §6.9.4 and specification 46 §6.3: more physics steps after one cycle than
/// `max_plant_substeps_per_cycle` are a simulation fault. With at most 4, the scan at 500 ms takes
/// 4 steps, 0.5 rad, and the scan at 1125 ms, 625 ms later, would take 5. Wrong behaviour caught: a
/// joint that took any number of steps after a long scan, or none, without a fault.
#[test]
fn physics_steps_after_one_cycle_are_bounded_by_the_substep_limit() {
    let mut runtime = simulation_runtime();
    let mut simulation = turning_joint(4);
    assert_eq!(
        scan_joint(&mut simulation, &mut runtime, 500, true).expect("4 steps"),
        Value::Word(500)
    );
    let refused = scan_joint(&mut simulation, &mut runtime, 1125, true)
        .expect_err("5 steps exceed the limit of 4");
    assert!(
        matches!(&refused, RuntimeError::SimulationFault(message)
            if message.as_str() == "physics exceeded substep limit"),
        "{refused:?}"
    );
}

/// Specification 11 §6.9.4 and specification 46 §5.3: a restarted runtime's physics counts from
/// the time that it continues from, with its joints at angle zero. Before the restart, the scan at
/// 1200 ms takes 9 steps, 1.125 rad; recreated at 10 s, the scan at 10.3 s takes 2 steps, 0.25 rad,
/// 250 counts. Wrong behaviour caught: physics that counted from 0 s, which turned the joint for
/// 10.3 s to its limit of 1.5 rad, 1500 counts, at its first scan, or a joint that kept its angle
/// from before the restart, 1375 counts.
#[test]
fn a_restarted_simulation_turns_its_joints_from_the_time_it_continues_from() {
    let mut runtime = simulation_runtime();
    let mut simulation = turning_joint(10_000);
    assert_eq!(
        scan_joint(&mut simulation, &mut runtime, 1200, true).expect("scan before the restart"),
        Value::Word(1125)
    );
    let mut restarted = simulation.recreated_at(Duration::from_millis(10_000));
    assert_eq!(
        scan_joint(&mut restarted, &mut runtime, 10_300, true).expect("scan after the restart"),
        Value::Word(250)
    );
}

#[test]
fn deterministic_trace_with_same_simulation_config() {
    let trace_a = run_simulation_trace();
    let trace_b = run_simulation_trace();
    assert_eq!(trace_a, trace_b);
}

#[test]
fn coupling_applies_threshold_with_delay() {
    let source = IoAddress::parse("%QW0").expect("source address");
    let target = IoAddress::parse("%IX0.1").expect("target address");
    let mut runtime = simulation_runtime();
    let mut simulation = SimulationController::new(SimulationConfig {
        enabled: true,
        seed: 123,
        time_scale: 1,
        couplings: vec![SignalCouplingRule {
            source: source.clone(),
            target: target.clone(),
            threshold: Some(10.0),
            delay: Duration::from_millis(50),
            on_true: Some(Value::Bool(true)),
            on_false: Some(Value::Bool(false)),
        }],
        disturbances: Vec::new(),
        physics: None,
        plant_system: Default::default(),
    });

    runtime
        .write_io(&source, Value::Word(4))
        .expect("write below threshold");
    simulation
        .apply_post_cycle(Duration::from_millis(0), &runtime)
        .expect("post cycle below threshold");
    simulation
        .apply_pre_cycle(Duration::from_millis(49), &mut runtime)
        .expect("pre cycle before delay");
    assert!(!read_input_bit(&runtime, &target));

    simulation
        .apply_pre_cycle(Duration::from_millis(50), &mut runtime)
        .expect("pre cycle at delay");
    assert!(!read_input_bit(&runtime, &target));

    runtime
        .write_io(&source, Value::Word(20))
        .expect("write above threshold");
    simulation
        .apply_post_cycle(Duration::from_millis(100), &runtime)
        .expect("post cycle above threshold");
    simulation
        .apply_pre_cycle(Duration::from_millis(149), &mut runtime)
        .expect("pre cycle before delayed true");
    assert!(!read_input_bit(&runtime, &target));

    simulation
        .apply_pre_cycle(Duration::from_millis(150), &mut runtime)
        .expect("pre cycle at delayed true");
    assert!(read_input_bit(&runtime, &target));
}

#[test]
fn scripted_fault_disturbance_faults_runtime() {
    let mut runtime = simulation_runtime();
    let mut simulation = SimulationController::new(SimulationConfig {
        enabled: true,
        seed: 7,
        time_scale: 1,
        couplings: Vec::new(),
        disturbances: vec![SimulationDisturbance {
            at: Duration::from_millis(20),
            kind: SimulationDisturbanceKind::Fault {
                message: "inject-fault".into(),
            },
        }],
        physics: None,
        plant_system: Default::default(),
    });

    simulation
        .apply_pre_cycle(Duration::from_millis(19), &mut runtime)
        .expect("disturbance should not trigger yet");
    assert!(!runtime.faulted());

    let err = simulation
        .apply_pre_cycle(Duration::from_millis(20), &mut runtime)
        .expect_err("fault disturbance should trigger");
    assert!(matches!(err, RuntimeError::SimulationFault(_)));
    assert!(runtime.faulted());
}

#[test]
fn accelerated_clock_keeps_watchdog_semantics() {
    let mut runtime = simulation_runtime();
    runtime.set_watchdog_policy(WatchdogPolicy {
        enabled: true,
        timeout: Duration::from_millis(200),
        action: WatchdogAction::Halt,
    });
    let runner = ResourceRunner::new(runtime, ScaledClock::new(1000), Duration::from_millis(10));
    let mut handle = runner.spawn("simulation-watchdog").expect("spawn runner");
    std::thread::sleep(std::time::Duration::from_millis(30));
    handle.stop();
    handle.join().expect("join runner");

    assert_eq!(handle.state(), ResourceState::Stopped);
    assert!(handle.last_error().is_none());
}

fn run_simulation_trace() -> Vec<bool> {
    let source = IoAddress::parse("%QW0").expect("source address");
    let target = IoAddress::parse("%IX0.0").expect("target address");
    let mut runtime = simulation_runtime();
    let mut simulation = SimulationController::new(SimulationConfig {
        enabled: true,
        seed: 42,
        time_scale: 1,
        couplings: vec![SignalCouplingRule {
            source: source.clone(),
            target: target.clone(),
            threshold: Some(8.0),
            delay: Duration::from_millis(10),
            on_true: Some(Value::Bool(true)),
            on_false: Some(Value::Bool(false)),
        }],
        disturbances: vec![SimulationDisturbance {
            at: Duration::from_millis(25),
            kind: SimulationDisturbanceKind::SetInput {
                target: target.clone(),
                value: Value::Bool(true),
            },
        }],
        physics: None,
        plant_system: Default::default(),
    });

    let output_pattern = [1u16, 12u16, 4u16, 18u16, 0u16, 25u16];
    let mut trace = Vec::new();
    for (idx, output) in output_pattern.into_iter().enumerate() {
        let now = Duration::from_millis((idx as i64) * 10);
        simulation
            .apply_pre_cycle(now, &mut runtime)
            .expect("pre cycle trace");
        trace.push(read_input_bit(&runtime, &target));
        runtime
            .write_io(&source, Value::Word(output))
            .expect("set output");
        simulation
            .apply_post_cycle(now, &runtime)
            .expect("post cycle trace");
    }
    trace
}

fn run_physics_trace() -> Vec<u16> {
    let enable = IoAddress::parse("%QX0.0").expect("enable address");
    let feedback = IoAddress::parse("%IW0").expect("feedback address");
    let mut runtime = simulation_runtime();
    let mut simulation = SimulationController::new(SimulationConfig {
        enabled: true,
        seed: 42,
        time_scale: 1,
        couplings: Vec::new(),
        disturbances: Vec::new(),
        physics: Some(PhysicsConfig {
            enabled: true,
            backend: PhysicsBackend::InTreeRapier,
            step: Duration::from_millis(10),
            encoder_counts_per_radian: 1000.0,
            joints: vec![PhysicsJointConfig {
                id: "axis-1".into(),
                kind: PhysicsJointKind::Revolute,
                enable_source: enable.clone(),
                feedback_target: feedback.clone(),
                velocity_rad_per_s: 1.0,
                lower_rad: 0.0,
                upper_rad: std::f64::consts::FRAC_PI_2,
                encoder_counts_per_radian: 1000.0,
            }],
        }),
        plant_system: Default::default(),
    });
    runtime
        .write_io(&enable, Value::Bool(true))
        .expect("write enable");

    let mut trace = Vec::with_capacity(1000);
    for tick in 0..1000 {
        let now = Duration::from_millis((tick as i64) * 10);
        simulation
            .apply_post_cycle(now, &runtime)
            .expect("physics post cycle");
        simulation
            .apply_pre_cycle(now, &mut runtime)
            .expect("physics pre cycle");
        match runtime.read_io(&feedback).expect("read feedback") {
            Value::Word(value) => trace.push(value),
            other => panic!("expected word feedback, got {other:?}"),
        }
    }
    trace
}

fn hash_u16_trace(trace: &[u16]) -> String {
    let mut hasher = Sha256::new();
    for value in trace {
        hasher.update(value.to_le_bytes());
    }
    hex::encode(hasher.finalize())
}

fn write_simulation_physics_artifact(
    trace_hash: &str,
    first_encoder: u16,
    final_encoder: u16,
) -> Result<(), Box<dyn std::error::Error>> {
    let artifact = json!({
        "phase": "P2",
        "driver": "SimulationController",
        "physics": {
            "backend": "in_tree_rapier",
            "deterministic_single_threaded": true,
            "step_ms": 10,
            "joint": {
                "id": "axis-1",
                "kind": "revolute",
                "enable_source": "%QX0.0",
                "feedback_target": "%IW0",
                "velocity_rad_per_s": 1.0,
                "lower_rad": 0.0,
                "upper_rad": std::f64::consts::FRAC_PI_2,
                "encoder_counts_per_radian": 1000.0
            }
        },
        "acceptance": {
            "plc_observes_encoder_value": true,
            "queued_feedback_via_simulation_controller": true,
            "no_direct_feedback_write_in_post_cycle": true,
            "sidecar_decision": "in_tree_rapier_for_p2; sidecar_split_future_work"
        },
        "trace": {
            "ticks": 1000,
            "first_encoder": first_encoder,
            "final_encoder": final_encoder,
            "sha256_le_u16": trace_hash
        },
        "preempt_rt": {
            "p2_hosting": "in_tree_no_sidecar",
            "validation_lane": "scripts/runtime_preempt_rt_validate.sh baseline evidence; sidecar-active leg is future work because no P2 sidecar exists"
        },
        "evidence_blockers": []
    });

    let path = workspace_root()
        .join("target")
        .join("gate-artifacts")
        .join("simulation-physics.json");
    let parent = path
        .parent()
        .ok_or_else(|| format!("artifact path has no parent: {}", path.display()))?;
    std::fs::create_dir_all(parent)?;
    std::fs::write(
        path,
        format!("{}\n", serde_json::to_string_pretty(&artifact)?),
    )?;
    Ok(())
}

fn workspace_root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn read_input_bit(runtime: &CompiledRuntime, address: &IoAddress) -> bool {
    match runtime.read_io(address).expect("read input bit") {
        Value::Bool(value) => value,
        other => panic!("expected bool input, got {other:?}"),
    }
}
