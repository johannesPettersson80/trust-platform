//! `discrete_state_space` (specification 46 §7.6.2): one update with the held input on each plant
//! step, x[k+1] = A*x[k] + B*u[k], and y = C*x[k+1] + D*u[k]. Every expected value is worked out
//! by hand from those two equations.

use super::*;
use crate::simulation::SimulationConfig;
use crate::value::Value;

/// The plant system and a runtime with LREALs at `%QL0` and `%IL0` for the `simulation.toml` text
/// `text`.
pub(super) fn system(text: &str) -> (PlantSystem, CompiledRuntime) {
    let config =
        SimulationConfig::from_toml_text(text, "plant-test").expect("a valid simulation.toml");
    let runtime = super::lreal_bound_runtime(&[("command", "%QL0"), ("feedback", "%IL0")]);
    (PlantSystem::new(&config.plant_system), runtime)
}

pub(super) fn write_command(runtime: &mut CompiledRuntime, value: f64) {
    let address = IoAddress::parse("%QL0").unwrap();
    runtime
        .write_io(&address, Value::LWord(value.to_bits()))
        .unwrap();
}

pub(super) fn read_feedback(runtime: &CompiledRuntime) -> f64 {
    match runtime.read_io(&IoAddress::parse("%IL0").unwrap()).unwrap() {
        Value::LWord(bits) => f64::from_bits(bits),
        other => panic!("expected an LREAL at %IL0, got {other:?}"),
    }
}

/// A plant of one state with the step `step_ms` and the matrices A = 0.5, B = 1, C = 1, D = 0.25.
fn one_state(step_ms: u64) -> String {
    format!(
        r#"
[simulation]
enabled = true
plant_step_ms = {step_ms}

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
"#
    )
}

/// With the command held at 2: x1 = 0.5*0 + 2 = 2 and y1 = 2 + 0.25*2 = 2.5; x2 = 0.5*2 + 2 = 3
/// and y2 = 3.5; x3 = 0.5*3 + 2 = 3.5 and y3 = 4. A step of another length makes the same updates,
/// as the matrices hold for one step whatever its length. Wrong behaviour caught: A and B read as
/// derivatives, as `state_space` reads them (x would grow as e^(0.5t)), D left out, or an update
/// that depends on the step's length.
#[test]
fn each_plant_step_makes_one_update_and_the_output_adds_the_feedthrough() {
    for step_ms in [100, 250] {
        let (mut system, mut runtime) = system(&one_state(step_ms));
        write_command(&mut runtime, 2.0);
        for (steps, state, output) in [(1, 2.0, 2.5), (2, 3.0, 3.5), (3, 3.5, 4.0)] {
            system
                .advance(Duration::from_millis(steps * step_ms as i64), &runtime)
                .unwrap();
            system.publish(&mut runtime).unwrap();
            assert_eq!(
                system.plants[0].state,
                vec![state],
                "{step_ms} ms, step {steps}"
            );
            assert_eq!(
                read_feedback(&runtime),
                output,
                "{step_ms} ms, step {steps}"
            );
        }
    }
}

/// A = [[0, 1], [0, 0]] moves the second state into the first, and B = [[0], [1]] feeds the
/// command into the second: with the command held at 1, x1 = [0, 1], x2 = [1, 1], and y = x[0]
/// gives 0, then 1. Wrong behaviour caught: a row read as a column, which gives x2 = [0, 1] and
/// y2 = 0.
#[test]
fn a_row_of_a_gives_one_next_state() {
    let text = r#"
[simulation]
enabled = true
plant_step_ms = 100

[[plants]]
id = "shift"
model = "discrete_state_space"
command_sources = ["%QL0"]
feedback_targets = ["%IL0"]
initial_state = [0.0, 0.0]
[plants.parameters]
a = [[0.0, 1.0], [0.0, 0.0]]
b = [[0.0], [1.0]]
c = [[1.0, 0.0]]
d = [[0.0]]
"#;
    let (mut system, mut runtime) = system(text);
    write_command(&mut runtime, 1.0);
    for (steps, state, output) in [(1, [0.0, 1.0], 0.0), (2, [1.0, 1.0], 1.0)] {
        system
            .advance(Duration::from_millis(steps * 100), &runtime)
            .unwrap();
        system.publish(&mut runtime).unwrap();
        assert_eq!(system.plants[0].state, state.to_vec(), "step {steps}");
        assert_eq!(read_feedback(&runtime), output, "step {steps}");
    }
}

/// A discrete plant names its model `discrete_state_space` wherever the plant is named
/// (specification 46 §16): in its status, in each row of its trace and in the text of a fault. A
/// validity maximum of 1 faults the first step with the command 4, x1 = 0.5*0 + 4 = 4. Wrong
/// behaviour caught (checklist G615): the name `state_space`, of the model whose matrices the
/// discrete plant keeps, which reads A and B as derivatives.
#[test]
fn a_discrete_plant_is_named_discrete_state_space_in_its_status_trace_and_faults() {
    let traced = one_state(100).replace(
        "plant_step_ms = 100\n",
        "plant_step_ms = 100\nplant_trace_capacity = 4\n",
    );
    let (mut plants, mut runtime) = system(&traced);
    write_command(&mut runtime, 0.5);
    plants
        .advance(Duration::from_millis(100), &runtime)
        .unwrap();
    assert_eq!(plants.statuses()[0].model, "discrete_state_space");
    let rows = plants.trace_rows();
    assert_eq!(rows.len(), 1, "one row for the one step");
    assert_eq!(rows[0].model, "discrete_state_space");

    let bounded = format!(
        "{}[plants.validity]\nstate_minimum = [-1.0]\nstate_maximum = [1.0]\n",
        one_state(100)
    );
    let (mut plants, mut runtime) = system(&bounded);
    write_command(&mut runtime, 4.0);
    let fault = plants
        .advance(Duration::from_millis(100), &runtime)
        .expect_err("the state 4 leaves the validity range");
    assert!(
        fault
            .to_string()
            .contains("plant 'sampled' model 'discrete_state_space' at "),
        "{fault}"
    );
    let status = &plants.statuses()[0];
    assert_eq!(
        status.last_fault.as_deref(),
        Some(fault.to_string().as_str())
    );
}
