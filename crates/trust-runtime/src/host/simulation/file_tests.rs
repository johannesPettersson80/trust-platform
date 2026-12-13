//! `simulation.toml` as the runtime reads it: which entries make the simulation run when the file
//! leaves `[simulation] enabled` out, and the defaults, bounds and spellings that the settings'
//! descriptions state (specification 11 §6.9.4 and §6.9.4.1, specification 46 §2, §3.1 and §3.2).

use super::{read, PhysicsBackend, SimulationConfig, SimulationDisturbanceKind};
use crate::value::Duration;

/// The configuration of the valid `simulation.toml` text `text`.
fn config(text: &str) -> SimulationConfig {
    read(text, "simulation.toml").expect("a valid simulation.toml")
}

/// The message with which the runtime refuses the `simulation.toml` text `text`.
fn refused(text: &str) -> String {
    read(text, "simulation.toml")
        .expect_err("a refused simulation.toml")
        .to_string()
}

/// Specification 46 §2 with specification 11 §6.9.4: a plant that is not switched off makes the
/// simulation run when `[simulation] enabled` is left out, and a plant switched off with
/// `enabled = false` does not, as physics that is off does not. Wrong behaviour caught: a file
/// whose only plant is switched off that turns the simulation on, so that `trust-runtime run`
/// refuses the project's physical I/O drivers for a simulation that simulates nothing.
#[test]
fn a_plant_that_is_not_switched_off_makes_the_simulation_run() {
    let plant = |enabled: &str| {
        format!(
            r#"
[[plants]]
id = "tank"
{enabled}
model = "static_gain"
command_sources = ["%QL0"]
feedback_targets = ["%IL0"]
[plants.parameters]
gain = 1.0
"#
        )
    };
    assert!(config(&plant("")).enabled);
    assert!(config(&plant("enabled = true")).enabled);
    assert!(!config(&plant("enabled = false")).enabled);
}

/// Specification 46 §3.1: a plant steps by 10 ms and catches up by at most 10000 steps after a
/// scan unless the file says otherwise, and the file may not set either to 0. Wrong behaviour
/// caught: other defaults than the descriptions give, or a zero step that would never advance.
#[test]
fn the_plant_step_and_the_catch_up_limit_have_their_defaults_and_refuse_zero() {
    let defaults = config("").plant_system;
    assert_eq!(defaults.default_step, Duration::from_millis(10));
    assert_eq!(defaults.max_substeps_per_cycle, 10_000);
    let set =
        config("[simulation]\nplant_step_ms = 25\nmax_plant_substeps_per_cycle = 3\n").plant_system;
    assert_eq!(set.default_step, Duration::from_millis(25));
    assert_eq!(set.max_substeps_per_cycle, 3);
    let zero_step = refused("[simulation]\nplant_step_ms = 0\n");
    assert!(
        zero_step.contains("simulation.plant_step_ms"),
        "{zero_step}"
    );
    let zero_catch_up = refused("[simulation]\nmax_plant_substeps_per_cycle = 0\n");
    assert!(
        zero_catch_up.contains("simulation.max_plant_substeps_per_cycle"),
        "{zero_catch_up}"
    );
}

/// Specification 46 §3.1: each plant keeps none of its steps for the trace unless the file says
/// so, and at most 100000. Wrong behaviour caught: a trace kept by default, or a larger one that
/// takes memory without bound.
#[test]
fn a_plant_keeps_at_most_100000_steps_for_the_trace() {
    assert_eq!(config("").plant_system.trace_capacity(), 0);
    let largest = config("[simulation]\nplant_trace_capacity = 100000\n");
    assert_eq!(largest.plant_system.trace_capacity(), 100_000);
    let above = refused("[simulation]\nplant_trace_capacity = 100001\n");
    assert!(above.contains("simulation.plant_trace_capacity"), "{above}");
}

/// Specification 11 §6.9.4.1: physics that is switched off does not make the simulation run, also
/// when it has a joint, while the same physics switched on does. Wrong behaviour caught: a file
/// whose only entry is switched-off physics that turns the simulation on.
#[test]
fn physics_that_is_switched_off_does_not_make_the_simulation_run_even_with_a_joint() {
    let physics = |enabled: &str| {
        format!(
            "[physics]\n{enabled}\n[[physics.joints]]\nid = \"axis\"\nkind = \"revolute\"\n\
             enable_source = \"%QX0.0\"\nfeedback_target = \"%IW0\"\n"
        )
    };
    assert!(config(&physics("")).enabled);
    assert!(!config(&physics("enabled = false")).enabled);
}

/// Specification 11 §6.9.4.1: a disturbance's kind is read in upper or lower case, and a fault
/// without a message gets "simulated fault injection"; the physics backend is read in either case
/// too. Wrong behaviour caught: `SET` or `IN_TREE_RAPIER` refused, as the descriptions say they
/// are not.
#[test]
fn a_disturbances_kind_and_the_physics_backend_are_read_in_either_case() {
    for kind in ["set", "SET", "Set"] {
        let set = config(&format!(
            "[[disturbances]]\nat_ms = 5\nkind = \"{kind}\"\n\
             target = \"%IX0.0\"\nvalue = \"TRUE\"\n"
        ));
        assert!(
            matches!(
                set.disturbances[0].kind,
                SimulationDisturbanceKind::SetInput { .. }
            ),
            "{kind}"
        );
    }
    let fault = config("[[disturbances]]\nat_ms = 5\nkind = \"Fault\"\n");
    assert!(matches!(
        &fault.disturbances[0].kind,
        SimulationDisturbanceKind::Fault { message } if message == "simulated fault injection"
    ));
    let physics = config("[physics]\nbackend = \"IN_TREE_RAPIER\"\n").physics;
    assert_eq!(
        physics.map(|physics| physics.backend),
        Some(PhysicsBackend::InTreeRapier)
    );
}

/// Specification 46 §3.1: the seed is a whole number, or exactly the text `"random"`, and 0 when
/// the file leaves it out. Another text, a negative number and a fraction are refused in the same
/// words, which the editor shows while the file is typed (specification 25 §12.3). Wrong behaviour
/// caught: another text read as a seed, `"Random"` taken for `"random"` in one place and refused
/// in another, or a number of neither kind refused in serde's words, which name a Rust type.
#[test]
fn a_seed_is_a_whole_number_or_exactly_random() {
    assert_eq!(config("").seed, 0);
    assert_eq!(config("[simulation]\nseed = 42\n").seed, 42);
    config("[simulation]\nseed = \"random\"\n");
    for seed in ["\"Random\"", "\"RANDOM\"", "\"42\"", "-1", "1.5"] {
        let message = refused(&format!("[simulation]\nseed = {seed}\n"));
        assert!(
            message.contains(
                "simulation.seed must be an integer from 0 to 18446744073709551615 or 'random'"
            ),
            "{seed}: {message}"
        );
    }
}

/// Specification 46 §3.2.1 and §13.3 with specification 11 §6.9.4.1: a plant's feedback target
/// may not overlap an enabled physics feedback target, and physics that is switched off creates no
/// physics controller, so its joint writes nothing and blocks no plant. `%IL0` holds the bytes of
/// `%IW0`. Wrong behaviour caught: a switched-off joint that blocks a plant, or two writers of one
/// input accepted.
#[test]
fn a_plant_may_share_an_input_with_a_joint_only_while_physics_is_switched_off() {
    let file = |physics: &str| {
        format!(
            r#"
[physics]
enabled = {physics}
[[physics.joints]]
id = "axis"
kind = "revolute"
enable_source = "%QX0.0"
feedback_target = "%IW0"

[[plants]]
id = "tank"
model = "static_gain"
command_sources = ["%QL8"]
feedback_targets = ["%IL0"]
[plants.parameters]
gain = 1.0
"#
        )
    };
    assert!(config(&file("false")).enabled);
    let shared = refused(&file("true"));
    assert!(
        shared.contains("feedback target %IL0 conflicts with physics feedback target"),
        "{shared}"
    );
}

/// Specification 46 §3.2: a plant's `id` is an ASCII letter, then ASCII letters, digits, `_` or
/// `-`. `Tank_1-a` loads; `1tank` and `_tank` start with no letter, and `tänk` and `ärm` hold a
/// letter outside ASCII. Wrong behaviour caught: an id check that takes any Unicode letter, such
/// as `ä`, or a digit or `_` first.
#[test]
fn a_plant_id_is_an_ascii_letter_then_ascii_letters_digits_underscores_or_hyphens() {
    let plant = |id: &str| {
        format!(
            r#"
[[plants]]
id = "{id}"
model = "static_gain"
command_sources = ["%QL0"]
feedback_targets = ["%IL0"]
[plants.parameters]
"#
        )
    };
    assert_eq!(config(&plant("Tank_1-a")).plant_system.plants.len(), 1);
    for id in ["1tank", "_tank", "tänk", "ärm"] {
        assert!(
            refused(&plant(id)).contains("plants.id must match [A-Za-z][A-Za-z0-9_-]*"),
            "{id}"
        );
    }
}
