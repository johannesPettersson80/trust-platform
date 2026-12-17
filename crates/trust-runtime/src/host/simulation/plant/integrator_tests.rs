//! An `integrator`'s state bounds (specification 46 §7.4): optional finite `state_minimum` and
//! `state_maximum` clamp the state that each plant step completes, the minimum shall not exceed the
//! maximum, and the first state lies within them. Every expected value is worked out by hand from
//! x_next = x + h * gain * (u - input_bias) and y = output_bias + x_next.

use super::discrete_tests::{read_feedback, system, write_command};
use super::*;
use crate::simulation::SimulationConfig;

/// The bounds of the plant that [`level`] writes: the state is held between 0 and 0.625.
const BOUNDS: &str = "state_minimum = 0.0\nstate_maximum = 0.625";

/// An integrator of gain 2 with a step of 125 ms, so that a command of 1 adds 0.25 to its state in
/// each step and a command of -1 takes 0.25 away, with the output bias 1, the first state
/// `initial_state` (left out for `None`), the parameter lines `bounds`, and `extra` at the end of
/// the file.
fn level(initial_state: Option<&str>, bounds: &str, extra: &str) -> String {
    let initial_state = initial_state
        .map(|state| format!("initial_state = {state}\n"))
        .unwrap_or_default();
    format!(
        r#"
[simulation]
enabled = true
plant_step_ms = 125

[[plants]]
id = "level"
model = "integrator"
command_sources = ["%QL0"]
feedback_targets = ["%IL0"]
{initial_state}[plants.parameters]
gain = 2.0
output_bias = 1.0
{bounds}
{extra}"#
    )
}

/// From the state 0.25, a command of 1 gives 0.5, then 0.75, which the maximum holds at 0.625, and
/// 0.625 again; a command of -1 then gives 0.375 and 0.125 at once, then -0.125, which the minimum
/// holds at 0, and 0 again; a command of 1 gives 0.25 in the next step. The output is 1 more.
/// Wrong behaviour caught: a ramp that passes the maximum (1.75 at 250 ms) or the minimum (0.875
/// at 750 ms); a bound on the output alone, under which the state goes on rising to 1, so that the
/// output stays at 1.625 after the command turns and then reads 1.5 for 1.125; or a bound applied
/// to the state before the step's own change (1.75 at 250 ms).
#[test]
fn an_integrator_holds_the_state_of_each_step_within_its_bounds() {
    let (mut system, mut runtime) = system(&level(Some("[0.25]"), BOUNDS, ""));
    system.publish(&mut runtime).unwrap();
    assert_eq!(read_feedback(&runtime), 1.25, "the first measurement");
    let mut now = 0;
    for (command, outputs) in [
        (1.0, [1.5, 1.625, 1.625]),
        (-1.0, [1.375, 1.125, 1.0]),
        (-1.0, [1.0, 1.0, 1.0]),
        (1.0, [1.25, 1.5, 1.625]),
    ] {
        write_command(&mut runtime, command);
        for output in outputs {
            now += 125;
            system
                .advance(Duration::from_millis(now), &runtime)
                .unwrap();
            system.publish(&mut runtime).unwrap();
            assert_eq!(read_feedback(&runtime), output, "at {now} ms");
        }
    }
}

/// An event's state is the state that the step starts from, and the bound holds the state that the
/// step completes: a `set_state` of 5 at 0 ms, with a command of 1, completes the first step at
/// 5.25, which the maximum holds at 0.625. Wrong behaviour caught: an event's state refused, or
/// kept above the maximum (6.25).
#[test]
fn an_event_that_sets_the_state_past_a_bound_is_held_at_it_when_the_step_completes() {
    let events = r#"
[[plant_events]]
at_ms = 0
plant = "level"
kind = "set_state"
channel = 0
value = 5.0
"#;
    let (mut system, mut runtime) = system(&level(Some("[0.25]"), BOUNDS, events));
    write_command(&mut runtime, 1.0);
    system
        .advance(Duration::from_millis(125), &runtime)
        .unwrap();
    system.publish(&mut runtime).unwrap();
    assert_eq!(read_feedback(&runtime), 1.625);
}

/// Bounds that cannot hold the state are refused when the file loads, each with what is wrong: a
/// minimum above the maximum, a bound that is no finite number, and a first state outside the
/// bounds, which is 0 where `initial_state` is left out. Equal bounds hold the state at one value.
/// Wrong behaviour caught: an inverted pair that holds every state at one bound, an infinite bound
/// taken as no bound, or a first state that the plant measures although the model can never come
/// back to it.
#[test]
fn bounds_that_cannot_hold_the_state_are_refused_when_the_file_loads() {
    for (initial_state, bounds, refusal) in [
        (
            Some("[0.25]"),
            "state_minimum = 1.0\nstate_maximum = 0.0",
            "plants.parameters.state_minimum 1 must not exceed state_maximum 0",
        ),
        (
            Some("[0.25]"),
            "state_minimum = nan",
            "plants.parameters.state_minimum must be finite",
        ),
        (
            Some("[0.25]"),
            "state_maximum = inf",
            "plants.parameters.state_maximum must be finite",
        ),
        (
            Some("[0.75]"),
            BOUNDS,
            "plant 'level': initial_state [0.75] lies above parameters.state_maximum 0.625",
        ),
        (
            None,
            "state_minimum = 0.5",
            "plant 'level': initial_state [0] lies below parameters.state_minimum 0.5",
        ),
    ] {
        let text = level(initial_state, bounds, "");
        let refused = SimulationConfig::from_toml_text(&text, "integrator-bounds")
            .expect_err("bounds that cannot hold the state are refused");
        assert!(refused.to_string().contains(refusal), "{text}\n{refused}");
    }
    let equal = "state_minimum = 0.25\nstate_maximum = 0.25";
    let (mut system, mut runtime) = system(&level(Some("[0.25]"), equal, ""));
    write_command(&mut runtime, 1.0);
    system
        .advance(Duration::from_millis(125), &runtime)
        .unwrap();
    system.publish(&mut runtime).unwrap();
    assert_eq!(read_feedback(&runtime), 1.25, "equal bounds hold the state");
}

/// The bounds belong to `integrator` alone (specification 46 §7.4.1 lists the parameters of
/// `integrator_dead_time`), and they are limits of the model, not parameters that an event sets
/// (§7.4). Wrong behaviour caught: a delayed integrator that takes bounds that it does not apply,
/// or an event that moves a bound.
#[test]
fn only_an_integrator_takes_the_bounds_and_no_event_sets_them() {
    let delayed = level(
        Some("[0.25]"),
        BOUNDS,
        "dead_time_s = 0.5\ninitial_delayed_input = 0.0\n",
    )
    .replace("model = \"integrator\"", "model = \"integrator_dead_time\"");
    let refused = SimulationConfig::from_toml_text(&delayed, "delayed-integrator-bounds")
        .expect_err("a delayed integrator takes no bounds");
    assert!(
        refused.to_string().contains(
            "plants.parameters.state_minimum does not belong to model 'integrator_dead_time'"
        ),
        "{refused}"
    );
    let event = r#"
[[plant_events]]
at_ms = 0
plant = "level"
kind = "set_parameter"
parameter = "state_maximum"
value = 2.0
"#;
    let refused =
        SimulationConfig::from_toml_text(&level(Some("[0.25]"), BOUNDS, event), "bound-event")
            .expect_err("no event sets a bound");
    assert!(
        refused
            .to_string()
            .contains("plant 'level' has no parameter 'state_maximum'"),
        "{refused}"
    );
}
