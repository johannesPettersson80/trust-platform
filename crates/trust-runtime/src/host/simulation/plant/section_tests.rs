//! Which keys of `[plants.parameters]` each plant model takes, as specification 46 §7 lists them:
//! the runtime refuses a key of another model, and each key's description names exactly the
//! models that take it.

use serde_json::Value;

use super::PlantParametersSection;
use crate::simulation::simulation_toml_schema;

/// The keys of `[plants.parameters]` that each model takes, worked out by hand from the model's
/// section of specification 46 §7 (§7.3 and §7.4.1 give the delayed models `dead_time_max_s`, §7.4
/// gives `integrator` its two state bounds, and §7.6.1 adds `input_delays_s` to `state_space`
/// alone).
const TAKES: &[(&str, &[&str])] = &[
    ("static_gain", &["gain", "input_bias", "output_bias"]),
    (
        "first_order",
        &["gain", "time_constant_s", "input_bias", "output_bias"],
    ),
    (
        "first_order_dead_time",
        &[
            "gain",
            "time_constant_s",
            "input_bias",
            "output_bias",
            "dead_time_s",
            "dead_time_max_s",
            "initial_delayed_input",
        ],
    ),
    (
        "integrator",
        &[
            "gain",
            "input_bias",
            "output_bias",
            "state_minimum",
            "state_maximum",
        ],
    ),
    (
        "integrator_dead_time",
        &[
            "gain",
            "input_bias",
            "output_bias",
            "dead_time_s",
            "dead_time_max_s",
            "initial_delayed_input",
        ],
    ),
    (
        "gravity_tank",
        &["area_m2", "outflow_coefficient_m2_sqrt_m_per_s"],
    ),
    (
        "gravity_tank_cascade",
        &["area_m2", "outflow_coefficient_m2_sqrt_m_per_s"],
    ),
    ("piecewise_linear", &["input_points", "output_points"]),
    (
        "robot_joint",
        &[
            "inertia_kg_m2",
            "gravity_torque_nm",
            "viscous_friction_nm_s_per_rad",
            "coulomb_friction_nm",
            "friction_smoothing_rad_s",
        ],
    ),
    (
        "second_order",
        &[
            "gain",
            "natural_frequency_rad_s",
            "damping_ratio",
            "input_bias",
            "output_bias",
        ],
    ),
    ("state_space", &["a", "b", "c", "d", "input_delays_s"]),
    ("discrete_state_space", &["a", "b", "c", "d"]),
];

/// Each key of `[plants.parameters]` in the file's schema, with its description.
fn parameters() -> Vec<(String, String)> {
    let schema = simulation_toml_schema();
    let definitions = schema
        .get("$defs")
        .or_else(|| schema.get("definitions"))
        .expect("the schema's definitions");
    let properties = definitions["PlantParametersSection"]["properties"]
        .as_object()
        .expect("the parameters' keys");
    properties
        .iter()
        .map(|(key, schema)| {
            let description = schema.get("description").and_then(Value::as_str);
            (key.clone(), description.unwrap_or_default().to_owned())
        })
        .collect()
}

/// A `[plants.parameters]` table that gives `key` alone, with a value of the key's form.
fn only(key: &str) -> PlantParametersSection {
    let value = match key {
        "a" | "b" | "c" | "d" => "[[1.0]]",
        "input_points" | "output_points" | "input_delays_s" => "[1.0, 2.0]",
        _ => "1.0",
    };
    toml::from_str(&format!("{key} = {value}")).expect("a parameters table")
}

/// Specification 46 §3.3 and §7: a model takes the keys of its own section and refuses every other
/// key, and the table covers every key that the runtime reads. Wrong behaviour caught: a key
/// accepted by a model that ignores it, or one of a model's own keys refused.
#[test]
fn each_model_takes_the_keys_of_its_own_section_and_refuses_the_others() {
    let keys: Vec<String> = parameters().into_iter().map(|(key, _)| key).collect();
    let mut tabled: Vec<&str> = TAKES
        .iter()
        .flat_map(|(_, takes)| takes.iter().copied())
        .collect();
    tabled.sort_unstable();
    tabled.dedup();
    let mut read: Vec<&str> = keys.iter().map(String::as_str).collect();
    read.sort_unstable();
    assert_eq!(read, tabled, "the keys that the runtime reads");
    for key in &keys {
        let section = only(key);
        for (model, takes) in TAKES {
            assert_eq!(
                section.validate_for_model(model).is_ok(),
                takes.contains(&key.as_str()),
                "{model} with {key}"
            );
        }
    }
}

/// Each key's hover names the models that take it, so a user sees whether a key belongs to the
/// plant's model. Wrong behaviour caught: a description that names a model that refuses the key,
/// or leaves out one that takes it.
#[test]
fn each_parameters_description_names_the_models_that_take_it() {
    for (key, description) in parameters() {
        for (model, takes) in TAKES {
            assert_eq!(
                description.contains(&format!("`{model}`")),
                takes.contains(&key.as_str()),
                "{key} and {model}: {description}"
            );
        }
    }
}
