//! A plant's events and its first measurement (specification 46 §3.6, §6, §7 and §12): when an
//! event acts, which parameter an event may set, where a sensor bias enters the measurement, and
//! what `initial_state` holds. Every expected value is worked out by hand from those sections.

use super::discrete_tests::{read_feedback, system, write_command};
use super::*;
use crate::simulation::SimulationConfig;

/// With a step of 100 ms, an event at 50 ms acts on the step from 0 to 100 ms, and one at 150 ms
/// on the step from 100 to 200 ms. An integrator of gain 0 changes only by its events: 1 + 2 = 3
/// after the first step, then 3 + 4 = 7. Wrong behaviour caught: an event that waits for a step
/// that starts at or after its time (1, then 3), or one that never acts because no step ends at
/// exactly its time (1, then 1).
#[test]
fn an_event_acts_before_the_first_plant_step_that_ends_at_or_after_its_time() {
    let text = r#"
[simulation]
enabled = true
plant_step_ms = 100

[[plants]]
id = "level"
model = "integrator"
command_sources = ["%QL0"]
feedback_targets = ["%IL0"]
initial_state = [1.0]
[plants.parameters]
gain = 0.0

[[plant_events]]
at_ms = 50
plant = "level"
kind = "add_state"
channel = 0
value = 2.0

[[plant_events]]
at_ms = 150
plant = "level"
kind = "add_state"
channel = 0
value = 4.0
"#;
    let (mut system, mut runtime) = system(text);
    for (millis, output) in [(100, 3.0), (200, 7.0)] {
        system
            .advance(Duration::from_millis(millis), &runtime)
            .unwrap();
        system.publish(&mut runtime).unwrap();
        assert_eq!(read_feedback(&runtime), output, "at {millis} ms");
    }
}

/// A plant of one state with A = 0.5, B = 1, C = 1 and D = 0.25, and the `[[plant_events]]`
/// entry that sets the parameter `parameter` to 3 before the first step.
fn matrix_event(parameter: &str) -> String {
    format!(
        r#"
[simulation]
enabled = true
plant_step_ms = 100

[[plants]]
id = "sampled"
model = "discrete_state_space"
command_sources = ["%QL0"]
feedback_targets = ["%IL0"]
initial_state = [0.0]
[plants.parameters]
a = [[0.5]]
b = [[1.0]]
c = [[1.0]]
d = [[0.25]]

[[plant_events]]
at_ms = 100
plant = "sampled"
kind = "set_parameter"
parameter = "{parameter}"
value = 3.0
"#
    )
}

/// `b[0,0]` names row 0 and column 0 of B (§12). Set to 3 before the first step, with the command
/// held at 2: x1 = 0.5*0 + 3*2 = 6 and y1 = 6 + 0.25*2 = 6.5, where B = 1 gives 2.5. `b[0, 0]`,
/// with a space, and the whole matrix `b` name no element and are refused. Wrong behaviour
/// caught: an element that is not set (2.5), or one set in D in its place (2 + 3*2 = 8).
#[test]
fn a_parameter_event_sets_one_matrix_element_named_by_its_row_and_column() {
    let (mut system, mut runtime) = system(&matrix_event("b[0,0]"));
    write_command(&mut runtime, 2.0);
    system
        .advance(Duration::from_millis(100), &runtime)
        .unwrap();
    system.publish(&mut runtime).unwrap();
    assert_eq!(read_feedback(&runtime), 6.5);
    for parameter in ["b[0, 0]", "b"] {
        let refused = SimulationConfig::from_toml_text(&matrix_event(parameter), "matrix-event")
            .expect_err("a parameter that names no element is refused");
        assert!(
            refused
                .to_string()
                .contains(&format!("plant 'sampled' has no parameter '{parameter}'")),
            "{parameter}: {refused}"
        );
    }
}

/// A `set_parameter` value outside the range that specification 46 §7 gives its parameter refuses
/// the file (§3.6), with the plant, the event's time, the parameter, the value and the range: a
/// `time_constant_s` of 0 (above 0, §7.2), a `damping_ratio` of -0.5 (at least 0, §7.5) and a
/// `dead_time_s` of -1 (at least 0, §7.3). The limit of a range "at least 0" lies inside it, so a
/// damping ratio and a dead time of 0 load. Wrong behaviour caught (checklist G616): a file that
/// loads and faults the plant only when the event acts, 200 ms into the run.
#[test]
fn a_parameter_event_outside_its_models_range_is_refused_when_the_file_loads() {
    let event = |model: &str, parameters: &str, parameter: &str, value: &str| {
        format!(
            r#"
[simulation]
enabled = true
plant_step_ms = 100

[[plants]]
id = "process"
model = "{model}"
command_sources = ["%QL0"]
feedback_targets = ["%IL0"]
[plants.parameters]
{parameters}

[[plant_events]]
at_ms = 200
plant = "process"
kind = "set_parameter"
parameter = "{parameter}"
value = {value}
"#
        )
    };
    let second_order = "natural_frequency_rad_s = 1.0\ndamping_ratio = 0.5";
    let dead_time = "time_constant_s = 1.0\ndead_time_s = 0.5";
    for (model, parameters, parameter, value, range) in [
        (
            "first_order",
            "time_constant_s = 1.0",
            "time_constant_s",
            "0.0",
            "to 0, which must be above 0",
        ),
        (
            "second_order",
            second_order,
            "damping_ratio",
            "-0.5",
            "to -0.5, which must be at least 0",
        ),
        (
            "first_order_dead_time",
            dead_time,
            "dead_time_s",
            "-1.0",
            "to -1, which must be at least 0",
        ),
    ] {
        let refused = SimulationConfig::from_toml_text(
            &event(model, parameters, parameter, value),
            "parameter-event",
        )
        .expect_err("a value outside its range is refused");
        let refusal =
            format!("plant 'process': the set_parameter event at 200 ms sets {parameter} {range}");
        assert!(refused.to_string().contains(&refusal), "{refused}");
    }
    for (model, parameters, parameter) in [
        ("second_order", second_order, "damping_ratio"),
        ("first_order_dead_time", dead_time, "dead_time_s"),
    ] {
        SimulationConfig::from_toml_text(
            &event(model, parameters, parameter, "0.0"),
            "parameter-event",
        )
        .expect("0 lies in a range of at least 0");
    }
}

/// An uncertainty that takes a parameter out of its model's range faults the plant when it acts
/// (§12): `time_constant_s` 1 less 1 is 0, from 150 ms on. The file loads, the step from 0 to 100
/// ms runs, and the step from 100 to 200 ms, which ends after the uncertainty starts, faults the
/// plant. Wrong behaviour caught: a time constant of 0 that the model uses, or a fault a step
/// early.
#[test]
fn a_parameter_uncertainty_outside_its_models_range_faults_the_plant_when_it_acts() {
    let text = r#"
[simulation]
enabled = true
plant_step_ms = 100

[[plants]]
id = "lag"
model = "first_order"
command_sources = ["%QL0"]
feedback_targets = ["%IL0"]
[plants.parameters]
time_constant_s = 1.0

[[plants.uncertainties]]
id = "faster"
target = "parameter"
parameter = "time_constant_s"
mode = "add"
generator = "constant"
value = -1.0
start_s = 0.15
"#;
    let (mut system, runtime) = system(text);
    system
        .advance(Duration::from_millis(100), &runtime)
        .unwrap();
    let fault = system
        .advance(Duration::from_millis(200), &runtime)
        .expect_err("a time constant of 0 faults the plant");
    assert!(
        fault
            .to_string()
            .contains("effective plant parameter left its valid domain"),
        "{fault}"
    );
}

/// A sensor bias is in the model's units (§6.4, §3.7): with a gain of 1 and the command 0.75, the
/// model's output is 0.75, inside `output_maximum = [1.0]`; the bias 0.5 makes the measurement
/// 1.25, and `output_scale = [10.0]` writes 12.5. Wrong behaviour caught: the bias added after the
/// scale (8.0), or the output's range checked after the bias (1.25) or after the scale (12.5),
/// which would fault the plant.
#[test]
fn a_sensor_bias_is_added_in_the_models_units_after_the_output_range_is_checked() {
    let text = r#"
[simulation]
enabled = true
plant_step_ms = 100

[[plants]]
id = "sensor"
model = "static_gain"
command_sources = ["%QL0"]
feedback_targets = ["%IL0"]
output_scale = [10.0]
[plants.parameters]
gain = 1.0
[plants.validity]
output_minimum = [0.0]
output_maximum = [1.0]

[[plant_events]]
at_ms = 100
plant = "sensor"
kind = "set_sensor_bias"
channel = 0
value = 0.5
"#;
    let (mut system, mut runtime) = system(text);
    write_command(&mut runtime, 0.75);
    system
        .advance(Duration::from_millis(100), &runtime)
        .unwrap();
    system.publish(&mut runtime).unwrap();
    assert_eq!(read_feedback(&runtime), 12.5);
}

/// The first measurement comes from `initial_state` (§7.2 to §7.5): `first_order` and
/// `first_order_dead_time` give their state, y = x, and `integrator`, `integrator_dead_time` and
/// `second_order` give y = output_bias + x (x1 for `second_order`). With the first state 1 and
/// `output_bias = 2.0`, the first two write 1 and the other three 3. Wrong behaviour caught: a
/// first state taken as the output of the integrating and second-order models (1), or the bias
/// added for the first-order ones (3).
#[test]
fn the_first_state_is_the_output_less_output_bias_for_the_integrating_and_second_order_models() {
    for (model, initial_state, parameters, output) in [
        ("first_order", "[1.0]", "time_constant_s = 1.0", 1.0),
        (
            "first_order_dead_time",
            "[1.0]",
            "time_constant_s = 1.0",
            1.0,
        ),
        ("integrator", "[1.0]", "", 3.0),
        (
            "integrator_dead_time",
            "[1.0]",
            "dead_time_s = 0.5\ninitial_delayed_input = 0.0",
            3.0,
        ),
        (
            "second_order",
            "[1.0, 0.0]",
            "natural_frequency_rad_s = 1.0\ndamping_ratio = 0.5",
            3.0,
        ),
    ] {
        let text = format!(
            r#"
[simulation]
enabled = true

[[plants]]
id = "process"
model = "{model}"
command_sources = ["%QL0"]
feedback_targets = ["%IL0"]
initial_state = {initial_state}
[plants.parameters]
output_bias = 2.0
{parameters}
"#
        );
        let (mut system, mut runtime) = system(&text);
        system.publish(&mut runtime).unwrap();
        assert_eq!(read_feedback(&runtime), output, "{model}");
    }
}
