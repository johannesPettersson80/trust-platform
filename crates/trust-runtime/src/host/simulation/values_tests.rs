//! Each value list of `simulation.toml` (`values.rs`) against the runtime's reading of the file
//! (specification 25 §12.2; specification 46 §3): the runtime takes each listed value, also in
//! capitals where the setting's description says that the case does not matter, and refuses a
//! value of none of them with that setting's refusal. The number of each setting's values is
//! written out by hand from specification 46, and the plant models are the runtime's own list.

use super::plant::SUPPORTED_MODEL_KINDS;
use super::values;
use super::SimulationConfig;
use crate::config::choices::{tie_mismatch, Choice};

/// A file with the `static_gain` plant `process` and `tables` after it.
fn file(model: &str, tables: &str) -> String {
    format!(
        r#"
[simulation]
enabled = true
seed = 7
plant_step_ms = 100

[[plants]]
id = "process"
model = "{model}"
command_sources = ["%QL0"]
feedback_targets = ["%IL0"]

[plants.parameters]
gain = 1.0

{tables}
"#
    )
}

/// The value as written.
fn exact() -> [fn(&str) -> String; 1] {
    [str::to_owned]
}

/// The value as written and in capitals, as a setting whose case does not matter takes it.
fn any_case() -> [fn(&str) -> String; 2] {
    [str::to_owned, str::to_ascii_uppercase]
}

/// Asserts that the runtime takes each value of `list` in each of `forms` where `text` puts it,
/// and refuses a word of none of them with `refusal`, the setting's own refusal; another refusal,
/// such as of a setting that a value needs, still takes the value. `count` is the number of the
/// setting's values.
fn tied(
    list: &[Choice],
    count: usize,
    forms: &[fn(&str) -> String],
    refusal: &str,
    text: impl Fn(&str) -> String,
) {
    for form in forms {
        let check = |value: &str| match SimulationConfig::from_toml_text(&text(&form(value)), "t") {
            Err(error) if error.to_string().contains(refusal) => Err(error.to_string()),
            _ => Ok(()),
        };
        assert_eq!(
            tie_mismatch(list, check, &vec![(); count]),
            None,
            "{refusal}"
        );
    }
}

/// The kinds of a disturbance, the physics engine and the kind of a joint, in any case. Wrong
/// behaviour caught: a hover that offers a kind that the runtime refuses, or that leaves one out.
#[test]
fn the_disturbance_and_physics_values_are_those_that_the_runtime_takes() {
    tied(
        &values::DISTURBANCE_KIND,
        2,
        &any_case(),
        "unsupported disturbance kind",
        |kind| {
            file(
                "static_gain",
                &format!(
                    "[[disturbances]]\nat_ms = 100\nkind = \"{kind}\"\ntarget = \"%IX0.0\"\n\
                     value = \"TRUE\""
                ),
            )
        },
    );
    tied(
        &values::PHYSICS_BACKEND,
        1,
        &any_case(),
        "unsupported physics backend",
        |backend| {
            file(
                "static_gain",
                &format!("[physics]\nbackend = \"{backend}\""),
            )
        },
    );
    tied(
        &values::JOINT_KIND,
        1,
        &any_case(),
        "unsupported physics joint kind",
        |kind| {
            file(
                "static_gain",
                &format!(
                    "[[physics.joints]]\nid = \"arm\"\nkind = \"{kind}\"\n\
                     enable_source = \"%QX0.0\"\nfeedback_target = \"%ID0\""
                ),
            )
        },
    );
}

/// The plant models, which are those of the runtime's own list, each exactly as written. Wrong
/// behaviour caught: a model that the runtime takes missing from the hover, or one that it
/// refuses offered.
#[test]
fn the_plant_models_are_those_that_the_runtime_takes() {
    let listed: Vec<&str> = values::PLANT_MODEL
        .iter()
        .map(|choice| choice.value)
        .collect();
    assert_eq!(listed, SUPPORTED_MODEL_KINDS);
    tied(
        &values::PLANT_MODEL,
        12,
        &exact(),
        "unsupported plant model",
        |model| file(model, ""),
    );
}

/// The kinds of an actuator, what a value outside a range does, and the kinds of a plant event,
/// each exactly as written. Wrong behaviour caught: a hover that offers `on_off` for `on-off`, or
/// an event that the runtime refuses.
#[test]
fn the_actuator_validity_and_event_values_are_those_that_the_runtime_takes() {
    tied(
        &values::ACTUATOR_KIND,
        2,
        &exact(),
        "plants.actuator.kind must be continuous or on-off",
        |kind| {
            file(
                "static_gain",
                &format!("[plants.actuator]\nkind = \"{kind}\""),
            )
        },
    );
    tied(
        &values::OUT_OF_RANGE,
        1,
        &exact(),
        "plants.validity.out_of_range supports only 'fault'",
        |action| {
            file(
                "static_gain",
                &format!("[plants.validity]\nout_of_range = \"{action}\""),
            )
        },
    );
    tied(
        &values::PLANT_EVENT_KIND,
        7,
        &exact(),
        "unsupported plant event kind",
        |kind| {
            file(
                "static_gain",
                &format!("[[plant_events]]\nat_ms = 100\nplant = \"process\"\nkind = \"{kind}\""),
            )
        },
    );
}

/// Where an uncertainty acts, how it changes the value, how it makes it, and a dropout's policy,
/// each exactly as written. Wrong behaviour caught: a hover that offers a generator that the
/// runtime refuses, or that leaves out one that it takes.
#[test]
fn the_uncertainty_values_are_those_that_the_runtime_takes() {
    let uncertainty = |lines: &str| {
        file(
            "static_gain",
            &format!("[[plants.uncertainties]]\nid = \"noise\"\n{lines}"),
        )
    };
    tied(
        &values::UNCERTAINTY_TARGET,
        6,
        &exact(),
        "unsupported uncertainty target",
        |target| {
            uncertainty(&format!(
                "target = \"{target}\"\nmode = \"add\"\ngenerator = \"constant\"\nvalue = 1.0"
            ))
        },
    );
    tied(
        &values::UNCERTAINTY_MODE,
        4,
        &exact(),
        "unsupported uncertainty mode",
        |mode| {
            uncertainty(&format!(
                "target = \"measurement\"\nchannel = 0\nmode = \"{mode}\"\ngenerator = \"constant\"\n\
                 value = 1.0"
            ))
        },
    );
    tied(
        &values::UNCERTAINTY_GENERATOR,
        11,
        &exact(),
        "unsupported uncertainty generator",
        |generator| {
            uncertainty(&format!(
                "target = \"measurement\"\nchannel = 0\nmode = \"add\"\ngenerator = \"{generator}\""
            ))
        },
    );
    tied(
        &values::DROPOUT_POLICY,
        3,
        &exact(),
        "invalid dropout policy or fields",
        |policy| {
            uncertainty(&format!(
                "target = \"measurement\"\nchannel = 0\nmode = \"replace\"\ngenerator = \"dropout\"\n\
                 rate_per_s = 1.0\nduration_s = 0.5\ndropout_policy = \"{policy}\""
            ))
        },
    );
}
