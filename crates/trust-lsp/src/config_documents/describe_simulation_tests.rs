//! The hover of a key in `simulation.toml` (specification 14 §6.6.12, specification 25 §12.2): its
//! full name, the kind of value it takes, whether the file must give it, and its description. Each
//! expected text is the runtime's description of the setting, written out by hand from the field
//! that it reads the setting into; each kind and requirement follows from that field's type.

use std::sync::LazyLock;

use serde_json::{json, Value};

use super::describe;

static SCHEMA: LazyLock<Value> = LazyLock::new(trust_runtime::simulation::simulation_toml_schema);

/// The hover of `path` as its reader sees it: its paragraphs, each with its line breaks read as
/// spaces, as Markdown shows them.
fn hover(path: &[&str]) -> Option<Vec<String>> {
    let path: Vec<String> = path.iter().map(|part| (*part).to_owned()).collect();
    describe(&SCHEMA, &path).map(|hover| {
        hover
            .split("\n\n")
            .map(|paragraph| paragraph.split('\n').collect::<Vec<_>>().join(" "))
            .collect()
    })
}

fn shows(lines: &[&str]) -> Option<Vec<String>> {
    Some(lines.iter().map(|line| (*line).to_owned()).collect())
}

/// Each table of the file says what it is for, and each may be left out, as the runtime reads a
/// file without any of them: `[simulation]`, the list `[[couplings]]`, and `[[physics.joints]]`
/// inside `[physics]`. Wrong behaviour caught: a table without a hover, or a table called required.
#[test]
fn each_table_says_what_it_is_for_and_that_it_may_be_left_out() {
    assert_eq!(
        hover(&["simulation"]),
        shows(&[
            "**`simulation`** · section · optional",
            "How the simulation runs: whether it is on, the seed of its random values, how much \
             faster than real time it runs, and how its plants step.",
        ])
    );
    assert_eq!(
        hover(&["couplings"]),
        shows(&[
            "**`couplings`** · list of sections · optional",
            "Virtual wiring: each entry gives an input of the program the value of one of its \
             outputs, or one of two values by a threshold, after a delay.",
        ])
    );
    assert_eq!(
        hover(&["physics", "joints"]),
        shows(&[
            "**`physics.joints`** · list of sections · optional",
            "The joints, each turned by one output of the program and reporting its angle on one \
             input. Absent: none.",
        ])
    );
}

/// `seed` takes a whole number or the text `"random"`, and its hover names both kinds;
/// `time_scale` is a whole number, the only kind that the runtime accepts there. Wrong behaviour
/// caught: a setting of two kinds left without a hover, or shown as one of its kinds alone.
#[test]
fn the_seed_takes_a_whole_number_or_text() {
    assert_eq!(
        hover(&["simulation", "seed"]),
        shows(&[
            "**`simulation.seed`** · whole number or text · optional",
            "The seed of the simulation's random values, such as a plant's noise, so that a run \
             can be replayed: a whole number from 0 to 18446744073709551615, or `\"random\"` for \
             a new seed from the operating system at each start, which the simulation's status \
             and its trace give. Absent: `0`.",
        ])
    );
    assert_eq!(
        hover(&["simulation", "time_scale"]),
        shows(&[
            "**`simulation.time_scale`** · whole number · optional",
            "How many times faster than real time the simulation runs: a whole number from 1 to \
             100. It applies only while the simulation runs; `trust-runtime run --time-scale` \
             above 1 replaces it. Absent: `1`.",
        ])
    );
}

/// A setting whose schema offers no kind besides the null of an optional setting has no hover,
/// rather than one that names no kind. Wrong behaviour caught: a hover that reads "**`x`** ·  ·
/// optional".
#[test]
fn a_choice_that_offers_no_kind_has_no_hover() {
    let schema = json!({ "properties": { "x": { "anyOf": [{ "type": "null" }] } } });
    assert_eq!(describe(&schema, &["x".to_owned()]), None);
}

/// A setting of a list's entry is named below the list and says whether the entry must give it:
/// a coupling's `source` is required and its `threshold` is a number that may be left out, a
/// disturbance's `kind` may be left out, and a joint's `feedback_target` is required. Wrong
/// behaviour caught: a setting that the runtime refuses to do without shown as optional, a number
/// shown as a whole number, or the entry's setting named as if the list were one table.
#[test]
fn a_setting_of_an_entry_is_named_below_its_list() {
    assert_eq!(
        hover(&["couplings", "source"]),
        shows(&[
            "**`couplings[].source`** · text · required",
            "The output of the program that the coupling reads: a `%Q` address, such as `%QX0.0` \
             or `%QW2`.",
        ])
    );
    assert_eq!(
        hover(&["couplings", "threshold"]),
        shows(&[
            "**`couplings[].threshold`** · number · optional",
            "A finite number that makes the coupling a switch: a source value at or above it \
             writes `on_true` to the target, a lower one `on_false`. Absent: the target gets the \
             source's value, a bit `TRUE` for any value other than zero; a value that does not fit \
             the target, such as 256 for a byte, faults the runtime.",
        ])
    );
    assert_eq!(
        hover(&["disturbances", "kind"]),
        shows(&[
            "**`disturbances[].kind`** · text · optional",
            "What the event does: `set` writes `value` to the input `target`, and `fault` faults \
             the runtime with `message`. Upper or lower case. Absent: `set`.",
        ])
    );
    assert_eq!(
        hover(&["physics", "joints", "feedback_target"]),
        shows(&[
            "**`physics.joints[].feedback_target`** · text · required",
            "The input word of the program that gets the joint's angle as encoder counts: the \
             angle in radians times `encoder_counts_per_radian`, rounded and kept within 0 to \
             65535, so that an angle below 0 gives 0. A `%IW` address, such as `%IW0`. It is \
             written on each scan in which the joint is enabled; a joint that is switched off \
             keeps its angle, and the input its last value. No coupling and no other joint may \
             write it, nor a plant while physics is on.",
        ])
    );
}

/// A plant's settings are named below the list of plants and say whether the entry must give them:
/// `model` is required text, and its hover lists the models; `[plants.parameters]` is a required
/// section, and a parameter in it names the models that take it; an entry of
/// `actuator_feedback_targets` is named below its list. The actuator's table has a hover, while
/// the settings inside it have none yet: the schema leaves the tables of an actuator, an
/// uncertainty and a validity range open. Wrong behaviour caught: a plant's setting without a
/// hover, a setting that the runtime refuses to do without shown as optional, or a hover that
/// invents an actuator's setting.
#[test]
fn a_plants_settings_are_named_below_the_list_of_plants() {
    assert_eq!(
        hover(&["plants"]),
        shows(&[
            "**`plants`** · list of sections · optional",
            "The simulated plants: models of the process, each of which reads commands of the \
             program, from its outputs, memory or variables, and writes its measurements back to \
             the program. Each entry names its model, its commands and measurements, and its \
             model's parameters.",
        ])
    );
    assert_eq!(
        hover(&["plants", "model"]),
        shows(&[
            "**`plants[].model`** · text · required",
            "The model of the process, which sets the keys that `[plants.parameters]` takes and \
             how many commands, measurements and states the plant has:",
            "- `static_gain`: an instant gain, without state; \
             - `first_order`: a first-order lag; \
             - `first_order_dead_time`: a first-order lag after a dead time; \
             - `integrator`: an integrating process, such as a level that a flow fills; \
             - `integrator_dead_time`: an integrator after a dead time; \
             - `gravity_tank`: a tank that drains through its outlet by gravity; \
             - `gravity_tank_cascade`: two such tanks, the first draining into the second; \
             - `piecewise_linear`: a curve through points, such as a valve's, without state; \
             - `robot_joint`: a rotary joint that a torque drives against gravity and friction; \
             - `second_order`: a second-order process with damping; \
             - `state_space`: a linear model of any size in continuous time, with input delays; \
             - `discrete_state_space`: a linear model of any size that steps once per `step_ms`.",
        ])
    );
    assert_eq!(
        hover(&["plants", "parameters"]),
        shows(&[
            "**`plants[].parameters`** · section · required",
            "The parameters of the plant's model: only the keys that its `model` takes, and a key \
             of another model is refused. The table is needed also when all its keys are left \
             out.",
        ])
    );
    assert_eq!(
        hover(&["plants", "parameters", "time_constant_s"]),
        shows(&[
            "**`plants[].parameters.time_constant_s`** · number · optional",
            "The time constant in seconds: how long the output takes to cover about 63 % of a step \
             of the input. Above 0; `first_order` and `first_order_dead_time` need it.",
        ])
    );
    assert_eq!(
        hover(&["plants", "actuator_feedback_targets", "address"]),
        shows(&[
            "**`plants[].actuator_feedback_targets[].address`** · text · optional",
            "The input of the program that gets the value that the actuator applies for this \
             command, after its limits and effects and before any uncertainty or delay of the \
             model's input, converted back to the command's units: a `%I` address, such as \
             `%IL8`. The command's `input_scale` may not be `0`, and no other target may overlap \
             it. Absent: none for this command.",
        ])
    );
    assert_eq!(
        hover(&["plants", "actuator"]),
        shows(&[
            "**`plants[].actuator`** · section · optional",
            "The actuator between the command and the model's input, for a plant with one \
             command: its limits and rate limits, deadband, stiction, lag, characteristic and \
             kind. Not together with `[[plants.actuators]]`. Absent: none, so the command reaches \
             the model as it is.",
        ])
    );
}

/// The keys of a plant's uncertainties are named as keys of an entry of `[[plants.uncertainties]]`:
/// `generator` lists every generator with the keys that it takes, `parameter` says which names a
/// parameter target takes, and `diffusion_per_sqrt_s` how a drift spreads. Wrong behaviour caught:
/// an uncertainty's key without a hover, a generator missing from the list, or `generator` shown
/// as optional.
#[test]
fn a_plants_uncertainties_are_named_below_the_plant() {
    assert_eq!(
        hover(&["plants", "uncertainties", "generator"]),
        shows(&[
            "**`plants[].uncertainties[].generator`** · text · required",
            "How the value is made, with t the simulation time in seconds:",
            "- `constant`: `value`; \
             - `pulse`: `value`, for `duration_s` from `start_s`; \
             - `sine`: `bias` + `amplitude` × sin(2π × `frequency_hz` × t + `phase_rad`); \
             - `uniform_white`: a sample drawn evenly from `minimum` up to `maximum`; \
             - `normal_approx_white`: a nearly normal sample of `mean` and \
             `standard_deviation`; \
             - `colored_noise`: noise of `standard_deviation`, correlated over \
             `correlation_time_s`; \
             - `random_walk`: a drift spreading by `diffusion_per_sqrt_s`, within `minimum`, \
             `maximum`; \
             - `quantise`: the value rounded to a multiple of `quantum`; \
             - `clip`: the value held within `minimum` and `maximum`; \
             - `backlash`: play of `width` in a `process_output`; \
             - `dropout`: a lost `measurement`, at `rate_per_s`, as `dropout_policy` says.",
        ])
    );
    assert_eq!(
        hover(&["plants", "uncertainties", "parameter"]),
        shows(&[
            "**`plants[].uncertainties[].parameter`** · text · optional",
            "For the `parameter` target, which needs it: the parameter that the uncertainty \
             changes, a single number that the plant's model takes, such as `gain` or \
             `time_constant_s`, or one element of a state-space matrix, such as `a[0,1]`. A value \
             outside the model's range faults the plant. The other targets take none.",
        ])
    );
    assert_eq!(
        hover(&["plants", "uncertainties", "diffusion_per_sqrt_s"]),
        shows(&[
            "**`plants[].uncertainties[].diffusion_per_sqrt_s`** · number · optional",
            "For `random_walk`, which needs it: how fast the drift spreads, at least 0. Each step \
             adds a sample whose standard deviation is `diffusion_per_sqrt_s` × √step, with the \
             step in seconds.",
        ])
    );
}

/// The keys of a plant's actuator, in `[plants.actuator]` and in each entry of
/// `[[plants.actuators]]`, and of its validity range are named below the plant, with their
/// descriptions. Wrong behaviour caught: an actuator or validity key without a hover, an entry of
/// `[[plants.actuators]]` not named as an entry of the list, or a range shown as a single number.
#[test]
fn a_plants_actuator_and_validity_range_are_named_below_the_plant() {
    assert_eq!(
        hover(&["plants", "actuator", "minimum"]),
        shows(&[
            "**`plants[].actuator.minimum`** · number · optional",
            "The lowest value that the actuator applies: a finite number, not above `maximum`, to \
             which a lower command is raised. An `on-off` actuator needs it, as its off level. \
             Absent: no lower limit.",
        ])
    );
    assert_eq!(
        hover(&["plants", "actuators", "kind"]),
        shows(&[
            "**`plants[].actuators[].kind`** · text · optional",
            "`\"continuous\"` follows the command; `\"on-off\"` switches between `minimum` and \
             `maximum`: a command at or above their midpoint asks for `maximum` and a lower one \
             for `minimum`, and the actuator changes level only after it has held `maximum` for \
             `minimum_on_s` or `minimum` for `minimum_off_s`. Absent: `\"continuous\"`.",
        ])
    );
    assert_eq!(
        hover(&["plants", "validity", "output_minimum"]),
        shows(&[
            "**`plants[].validity.output_minimum`** · list of numbers · optional",
            "The lowest output of the model, one finite number for each feedback target, checked \
             after any `process_output` uncertainty and before any sensor bias, `measurement` \
             uncertainty and `output_scale`. Needs `output_maximum`. Absent: no output range.",
        ])
    );
    assert_eq!(
        hover(&["plants", "validity", "out_of_range"]),
        shows(&[
            "**`plants[].validity.out_of_range`** · text · optional",
            "What a value outside a range does: only `\"fault\"`, which faults the plant with the \
             range, the channel and the value, and undoes the step. Absent: `\"fault\"`.",
        ])
    );
}

/// A plant event's `kind` is required, and its hover says what each kind does and which other
/// settings it takes; `parameter` names the parameters that an event may set. Wrong behaviour
/// caught: an event's kind shown as optional, or a hover that leaves out a kind.
#[test]
fn a_plant_events_kind_says_what_each_kind_does() {
    assert_eq!(
        hover(&["plant_events", "kind"]),
        shows(&[
            "**`plant_events[].kind`** · text · required",
            "What the event does: `set_state` sets the state `channel` to `value`, and `add_state` \
             adds `value` to it; `set_parameter` sets the parameter `parameter` to `value`; \
             `set_sensor_bias` sets the bias of the measurement `channel` to `value`, in the \
             model's units: it is added to the model's output after `[plants.validity]` has \
             checked it, and before the measurement's effects and `output_scale`; \
             `stick_actuator` holds the actuator of a plant with one command where it is, and \
             `release_actuator` frees it; `reset_plant` restores the plant's initial state, \
             actuator, delays and random values and undoes its earlier `set_parameter` and \
             `set_sensor_bias` events, but not the time.",
        ])
    );
    assert_eq!(
        hover(&["plant_events", "parameter"]),
        shows(&[
            "**`plant_events[].parameter`** · text · optional",
            "The parameter that `set_parameter` changes: the key in `[plants.parameters]` of a \
             single number that the plant's model takes, such as `gain` or `area_m2`, or one \
             element of a state-space matrix, such as `a[0,1]` for row 0 and column 1 of `a`, \
             counted from 0 and without spaces. Not a whole list or matrix. Only `set_parameter` \
             takes it.",
        ])
    );
}
