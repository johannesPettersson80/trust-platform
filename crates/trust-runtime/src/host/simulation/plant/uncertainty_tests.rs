//! `[[plants.uncertainties]]` (specification 46 §3.5, §5.1 and §10): a drift or colored noise on a
//! model parameter, and the load check of the parameter that an uncertainty names. Every expected
//! value is worked out by hand from those sections.

use super::super::discrete_tests::{read_feedback, system, write_command};
use crate::simulation::SimulationConfig;
use crate::value::Duration;

/// A `static_gain` plant of gain 1 with a random walk and a colored noise, each added at the
/// target that `target` names. Each draws from its own stream, which the `seed`, the plant's `id`
/// and the uncertainty's `id` fix, so two files that differ only in `target` draw the same values.
fn drifting(target: &str) -> String {
    format!(
        r#"
[simulation]
enabled = true
seed = 7
plant_step_ms = 100

[[plants]]
id = "process"
model = "static_gain"
command_sources = ["%QL0"]
feedback_targets = ["%IL0"]
[plants.parameters]
gain = 1.0

[[plants.uncertainties]]
id = "walk"
{target}
mode = "add"
generator = "random_walk"
diffusion_per_sqrt_s = 0.5

[[plants.uncertainties]]
id = "colored"
{target}
mode = "add"
generator = "colored_noise"
standard_deviation = 0.2
correlation_time_s = 0.3
"#
    )
}

/// The measurement of the plant that `text` describes after each of four steps of 100 ms, with
/// the command held at 1.
fn trace(text: &str) -> Vec<f64> {
    let (mut system, mut runtime) = system(text);
    write_command(&mut runtime, 1.0);
    (1..=4)
        .map(|step| {
            system
                .advance(Duration::from_millis(step * 100), &runtime)
                .unwrap();
            system.publish(&mut runtime).unwrap();
            read_feedback(&runtime)
        })
        .collect()
}

/// A random walk w and a colored noise c, added to `gain`, make the gain (1 + w) + c at each
/// step (§3.5, §10.3, §10.4), so with the command 1 the static gain measures (1 + w) + c: the same
/// as the same walk and noise added to the model's output, 1 × 1 + w + c. Wrong behaviour caught:
/// a drift or colored noise on a parameter that does nothing (1 at every step), or one that steps
/// with another step length than the output's.
#[test]
fn a_drift_and_a_colored_noise_on_a_parameter_act_as_they_do_on_the_output() {
    let on_the_output = trace(&drifting("target = \"process_output\"\nchannel = 0"));
    let on_the_gain = trace(&drifting("target = \"parameter\"\nparameter = \"gain\""));
    assert!(
        on_the_output.iter().all(|value| *value != 1.0),
        "the walk and the noise move the output: {on_the_output:?}"
    );
    assert_eq!(on_the_gain, on_the_output);
}

/// A plant of the model `model`, with `parameters`, and an uncertainty `mismatch` that multiplies
/// the parameter `parameter` by 1.1.
fn mismatch(model: &str, parameters: &str, parameter: &str) -> String {
    format!(
        r#"
[[plants]]
id = "process"
model = "{model}"
command_sources = ["%QL0"]
feedback_targets = ["%IL0"]
[plants.parameters]
{parameters}

[[plants.uncertainties]]
id = "mismatch"
target = "parameter"
parameter = "{parameter}"
mode = "multiply"
generator = "constant"
value = 1.1
"#
    )
}

/// The parameter that an uncertainty names is resolved when the file loads (§5.1): a misspelt
/// name, a parameter of another model and a matrix element outside the matrix are refused, naming
/// the plant, the uncertainty and the parameter, while `gain` of a static gain and `a[0,0]` of a
/// one-state model load. Wrong behaviour caught: such a name that loads and faults only once the
/// uncertainty acts.
#[test]
fn an_uncertainty_on_a_parameter_that_the_model_lacks_is_refused_when_the_file_loads() {
    let one_state = "a = [[-1.0]]\nb = [[1.0]]\nc = [[1.0]]\nd = [[0.0]]";
    for (model, parameters, parameter) in [
        ("static_gain", "gain = 1.0", "gian"),
        ("integrator", "gain = 1.0", "time_constant_s"),
        ("state_space", one_state, "a[0,1]"),
    ] {
        let refused =
            SimulationConfig::from_toml_text(&mismatch(model, parameters, parameter), "mismatch")
                .err()
                .unwrap_or_else(|| panic!("{model}: '{parameter}' loaded"));
        assert!(
            refused.to_string().contains(&format!(
                "plant 'process' uncertainty 'mismatch' has no parameter '{parameter}'"
            )),
            "{model}: {refused}"
        );
    }
    for (model, parameters, parameter) in [
        ("static_gain", "gain = 1.0", "gain"),
        ("state_space", one_state, "a[0,0]"),
    ] {
        let loaded =
            SimulationConfig::from_toml_text(&mismatch(model, parameters, parameter), "mismatch");
        assert!(loaded.is_ok(), "{model}: {loaded:?}");
    }
}
