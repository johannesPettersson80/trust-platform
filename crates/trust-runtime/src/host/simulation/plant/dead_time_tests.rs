//! The longest dead time that a delayed model's command history holds (specification 46 §7.3,
//! §7.4.1 and §5.1.1): `dead_time_max_s`, or the longest dead time that the file sets. A dead time
//! that a `set_parameter` event or a `parameter` uncertainty raises takes the commands of its own
//! dead time, and one above the maximum faults the plant. Every expected value is worked out by
//! hand.

use super::discrete_tests::{read_feedback, system, write_command};
use super::*;
use crate::simulation::SimulationConfig;

/// The two delayed models.
const MODELS: [&str; 2] = ["integrator_dead_time", "first_order_dead_time"];

/// The delayed input of each step of [`delayed`] when its dead time of 0.25 s, two steps, becomes
/// 0.75 s, six steps, from the step that ends at 1000 ms, whose time is 1000 ms (§6.4). Step k
/// runs from 125·k ms, after the command k + 1 was written, and takes the newest command recorded
/// at or before its start less the dead time: none before step 2 (the `initial_delayed_input`
/// 100), then the command of step k − 2, which is k − 1; from step 7 the command of step k − 6,
/// which is k − 5.
const RAISED: [f64; 12] = [
    100.0, 100.0, 1.0, 2.0, 3.0, 4.0, 5.0, 2.0, 3.0, 4.0, 5.0, 6.0,
];

/// A plant `delayed` of the model `model` with a step of 125 ms and the dead time 0.25 s, before
/// which the model takes the `initial_delayed_input` 100, with the parameter lines `parameters` and
/// then `tail` at the end of the file. `integrator_dead_time` has the gain 8, so that each step adds
/// 0.125 × 8 × u = u to its state and output (§7.4.1); `first_order_dead_time` has the gain 1 and
/// the time constant 0.5 s (§7.2, §7.3).
fn delayed(model: &str, parameters: &str, tail: &str) -> String {
    let own = match model {
        "integrator_dead_time" => "gain = 8.0",
        _ => "gain = 1.0\ntime_constant_s = 0.5",
    };
    format!(
        r#"
[simulation]
enabled = true
plant_step_ms = 125

[[plants]]
id = "delayed"
model = "{model}"
command_sources = ["%QL0"]
feedback_targets = ["%IL0"]
[plants.parameters]
{own}
dead_time_s = 0.25
initial_delayed_input = 100.0
{parameters}
{tail}"#
    )
}

/// A `set_parameter` event at 1000 ms that sets the dead time to `value`.
fn dead_time_event(value: &str) -> String {
    format!(
        r#"
[[plant_events]]
at_ms = 1000
plant = "delayed"
kind = "set_parameter"
parameter = "dead_time_s"
value = {value}
"#
    )
}

/// The measurements of the plant of `text` after each of `steps` steps of 125 ms, with the command
/// k + 1 written before step k, so that each delayed input names the step whose command it is, and
/// the fault of the step that faults, which ends them.
fn run(text: &str, steps: usize) -> (Vec<f64>, Option<RuntimeError>) {
    let (mut system, mut runtime) = system(text);
    let mut measurements = Vec::new();
    for step in 0..steps {
        write_command(&mut runtime, (step + 1) as f64);
        let now = Duration::from_millis(125 * (step as i64 + 1));
        if let Err(fault) = system.advance(now, &runtime) {
            return (measurements, Some(fault));
        }
        system.publish(&mut runtime).unwrap();
        measurements.push(read_feedback(&runtime));
    }
    (measurements, None)
}

/// Asserts that `measured` are the measurements that the delayed inputs `inputs`, one for each
/// step from the state 0, give `model` of [`delayed`]: the integrator adds each input, and the
/// first-order lag moves toward each by the exact update x = u + (x − u)·e^(−0.125/0.5) of §7.2.
fn assert_measurements(model: &str, measured: &[f64], inputs: &[f64]) {
    let a = (-0.125_f64 / 0.5).exp();
    let mut state = 0.0;
    let expected: Vec<f64> = inputs
        .iter()
        .map(|input| {
            state = match model {
                "integrator_dead_time" => state + input,
                _ => input + (state - input) * a,
            };
            state
        })
        .collect();
    assert_eq!(measured.len(), expected.len(), "{model}: {measured:?}");
    for (step, (value, wanted)) in measured.iter().zip(&expected).enumerate() {
        assert!(
            (value - wanted).abs() <= 1e-9,
            "{model} step {step}: {value} where {wanted}; measured {measured:?}"
        );
    }
}

/// A `set_parameter` event at 1000 ms raises the dead time from 0.25 s to 0.75 s in a file that
/// gives no `dead_time_max_s`, so that the history holds 0.75 s: from the step that ends at
/// 1000 ms, each model takes the command of six steps before ([`RAISED`]). Wrong behaviour caught
/// (checklist G714): a history of 0.25 s, from which the commands of 0.75 s before were gone, so
/// that the model took the `initial_delayed_input` 100 from that step on.
#[test]
fn a_dead_time_that_an_event_raises_takes_the_commands_of_its_own_dead_time() {
    for model in MODELS {
        let (measured, fault) = run(&delayed(model, "", &dead_time_event("0.75")), RAISED.len());
        assert!(fault.is_none(), "{model}: {fault:?}");
        assert_measurements(model, &measured, &RAISED);
    }
}

/// A `parameter` uncertainty that replaces the dead time with 0.75 s from 1 s takes the commands
/// of 0.75 s before within a `dead_time_max_s` of 0.75 ([`RAISED`]). Where the file gives no
/// maximum, the longest dead time that it sets is 0.25 s, so that the step that ends at 1000 ms
/// faults the plant, naming both, after the steps before it measured as in [`RAISED`]. Wrong
/// behaviour caught: the `initial_delayed_input` taken without an error (checklist G714), a dead
/// time clipped to the maximum, or a fault that names neither the dead time nor the maximum.
#[test]
fn a_dead_time_that_an_uncertainty_raises_holds_within_its_maximum_and_faults_above_it() {
    let longer = r#"
[[plants.uncertainties]]
id = "longer"
target = "parameter"
parameter = "dead_time_s"
mode = "replace"
generator = "constant"
value = 0.75
start_s = 1.0
"#;
    for model in MODELS {
        let text = delayed(model, "dead_time_max_s = 0.75", longer);
        let (measured, fault) = run(&text, RAISED.len());
        assert!(fault.is_none(), "{model}: {fault:?}");
        assert_measurements(model, &measured, &RAISED);

        let (measured, fault) = run(&delayed(model, "", longer), RAISED.len());
        let fault = fault
            .expect("a dead time above the maximum faults the plant")
            .to_string();
        assert!(
            fault.contains(&format!("plant 'delayed' model '{model}' at ")),
            "{fault}"
        );
        assert!(
            fault.contains("effective dead_time_s 0.75 exceeds dead_time_max_s 0.25"),
            "{fault}"
        );
        assert_measurements(model, &measured, &RAISED[..7]);
    }
}

/// A maximum that cannot hold the dead time is refused when the file loads, each with what is
/// wrong: one below `dead_time_s`, one that is no finite number, one below an event's value, or a
/// history of more than 100000 entries (§5.1.1). At a step of 125 ms a longest dead time of
/// 12500 s needs 100000 steps and 3 entries more, whether the file gives it or an event sets it,
/// while 12499.625 s needs 99997 and 3, which the limit takes. A model without a dead time refuses
/// the key. Wrong behaviour caught: a maximum below the dead time, which the first step exceeds;
/// an event above the maximum that loads and faults the plant when it acts; a history sized by
/// `dead_time_s` alone; or a key that a model takes and ignores.
#[test]
fn a_maximum_that_cannot_hold_the_dead_time_is_refused_when_the_file_loads() {
    let too_long =
        "plant 'delayed' transport history requires 100003 entries; limit 100000 entries";
    for model in MODELS {
        for (parameters, tail, refusal) in [
            (
                "dead_time_max_s = 0.125",
                String::new(),
                "plants.parameters.dead_time_max_s 0.125 must not be below dead_time_s 0.25",
            ),
            (
                "dead_time_max_s = nan",
                String::new(),
                "plants.parameters.dead_time_max_s must be finite",
            ),
            (
                "dead_time_max_s = inf",
                String::new(),
                "plants.parameters.dead_time_max_s must be finite",
            ),
            (
                "dead_time_max_s = 0.75",
                dead_time_event("1.0"),
                "plant 'delayed': the set_parameter event at 1000 ms sets dead_time_s to 1, which \
                 must be at most dead_time_max_s 0.75",
            ),
            ("dead_time_max_s = 12500.0", String::new(), too_long),
            ("", dead_time_event("12500.0"), too_long),
        ] {
            let text = delayed(model, parameters, &tail);
            let refused = SimulationConfig::from_toml_text(&text, "dead-time-maximum")
                .expect_err("a maximum that cannot hold the dead time is refused");
            assert!(
                refused.to_string().contains(refusal),
                "{model}\n{text}\n{refused}"
            );
        }
        let text = delayed(model, "dead_time_max_s = 12499.625", "");
        SimulationConfig::from_toml_text(&text, "dead-time-at-the-limit")
            .expect("99997 steps and 3 entries fit the limit");
    }
    let lag = r#"
[simulation]
enabled = true

[[plants]]
id = "lag"
model = "first_order"
command_sources = ["%QL0"]
feedback_targets = ["%IL0"]
[plants.parameters]
time_constant_s = 1.0
dead_time_max_s = 0.75
"#;
    let refused = SimulationConfig::from_toml_text(lag, "lag-with-a-maximum")
        .expect_err("a model without a dead time takes no maximum");
    assert!(
        refused
            .to_string()
            .contains("plants.parameters.dead_time_max_s does not belong to model 'first_order'"),
        "{refused}"
    );
}
