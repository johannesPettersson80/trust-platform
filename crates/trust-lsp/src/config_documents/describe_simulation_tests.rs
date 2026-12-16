//! The hover of a key in `simulation.toml` (specification 14 §6.6.12, specification 25 §12.2), in
//! the layout that it gives: its full name, the kind of value it takes, whether the file must give
//! it, and its description without its default; the values of a setting of fixed choices, each with
//! what it means; the settings of a section, one line each; and the default on a line of its own.
//! Each expected text is the runtime's description of the setting, written out by hand from the
//! field that it reads the setting into, and each value's meaning from the list of the setting's
//! values beside its check; each kind and requirement follows from that field's type.

use std::sync::LazyLock;

use serde_json::{json, Value};

use super::{as_read, describe};

static SCHEMA: LazyLock<Value> = LazyLock::new(trust_runtime::simulation::simulation_toml_schema);

/// The hover of `path` as its reader sees it ([`as_read`]).
fn hover(path: &[&str]) -> Option<Vec<String>> {
    let path: Vec<String> = path.iter().map(|part| (*part).to_owned()).collect();
    describe(&SCHEMA, &path).map(|hover| as_read(&hover))
}

fn shows(lines: &[&str]) -> Option<Vec<String>> {
    Some(lines.iter().map(|line| (*line).to_owned()).collect())
}

/// Each table of the file says what it is for, and each may be left out, as the runtime reads a
/// file without any of them: `[simulation]`, the list `[[couplings]]`, and `[[physics.joints]]`
/// inside `[physics]`; each lists its settings, or the settings of each of its entries. Wrong
/// behaviour caught: a table without a hover, a table called required, or a list of sections
/// without the settings that an entry takes.
#[test]
fn each_table_says_what_it_is_for_and_that_it_may_be_left_out() {
    assert_eq!(
        hover(&["simulation"]),
        shows(&[
            "**`simulation`** · section · optional",
            "How the simulation runs: whether it is on, the seed of its random values, how much \
             faster than real time it runs, and how its plants step.",
            "**Settings**",
            "- **`enabled`** · `true` or `false`: Whether the simulation runs: its couplings, \
             disturbances, physics and plants. Default: it runs when the file has a coupling, a \
             disturbance, a plant that is not switched off, or physics that is on with at least \
             one joint.",
            "- **`max_plant_substeps_per_cycle`** · whole number: The most steps that a plant may \
             compute after one scan to catch up with the time that has passed. Default: `10000`.",
            "- **`plant_step_ms`** · whole number: The fixed step by which a plant advances, in \
             simulation milliseconds, for every plant that does not set its own `step_ms`. \
             Default: `10`.",
            "- **`plant_trace_capacity`** · whole number: How many of its latest completed steps \
             each plant keeps for the trace, 0 to 100000; `0` keeps none. Default: `0`.",
            "- **`seed`** · whole number or text: The seed of the simulation's random values, such \
             as a plant's noise, so that a run can be replayed: a whole number from 0 to \
             18446744073709551615, or `\"random\"` for a new seed from the operating system at \
             each start, which the runtime logs as `simulation_seed` before the first cycle and \
             the simulation's status and its trace give. Default: `0`.",
            "- **`time_scale`** · whole number: How many times faster than real time the \
             simulation runs: a whole number from 1 to 100. Default: `1`.",
        ])
    );
    assert_eq!(
        hover(&["couplings"]),
        shows(&[
            "**`couplings`** · list of sections · optional",
            "Virtual wiring: each entry gives an input of the program the value of one of its \
             outputs, or one of two values by a threshold, after a delay.",
            "**Settings of each entry**",
            "- **`delay_ms`** · whole number: How long after the source changes the target gets \
             its value, in simulation milliseconds. Default: `0`.",
            "- **`on_false`** · text: The value written to the target when the source is below \
             `threshold`, as text that fits the target, such as `FALSE` or `0`. Default: `FALSE` \
             for a bit, `0` for a number.",
            "- **`on_true`** · text: The value written to the target when the source is at or \
             above `threshold`, as text that fits the target, such as `TRUE` or `100`. Default: \
             `TRUE` for a bit, `1` for a number.",
            "- **`source`** · text · required: The output of the program that the coupling reads: \
             a `%Q` address, such as `%QX0.0` or `%QW2`.",
            "- **`target`** · text · required: The input of the program that the coupling writes: \
             a `%I` address, such as `%IX0.0` or `%IW2`.",
            "- **`threshold`** · number: A finite number that makes the coupling a switch: a \
             source value at or above it writes `on_true` to the target, a lower one `on_false`. \
             Default: the target gets the source's value, a bit `TRUE` for any value other than \
             zero; a value that does not fit the target, such as 256 for a byte, faults the \
             runtime.",
        ])
    );
    assert_eq!(
        hover(&["physics", "joints"]),
        shows(&[
            "**`physics.joints`** · list of sections · optional",
            "The joints, each turned by one output of the program and reporting its angle on one \
             input.",
            "**Settings of each entry**",
            "- **`enable_source`** · text · required: The output bit of the program that turns the \
             joint while it is `TRUE`: a `%QX` address, such as `%QX0.0`.",
            "- **`encoder_counts_per_radian`** · number: How many encoder counts one radian of \
             this joint's angle gives: a finite number above 0. Default: \
             `encoder_counts_per_radian` of `[physics]`.",
            "- **`feedback_target`** · text · required: The input word of the program that gets \
             the joint's angle as encoder counts: the angle in radians times \
             `encoder_counts_per_radian`, rounded and kept within 0 to 65535, so that an angle \
             below 0 gives 0.",
            "- **`id`** · text · required: The joint's name, unique among the joints.",
            "- **`kind`** · text · required: `\"revolute\"`.",
            "- **`lower_rad`** · number: The smallest angle that the joint reaches, in radians: a \
             finite number, not above `upper_rad`. Default: `0.0`.",
            "- **`upper_rad`** · number: The largest angle that the joint reaches, in radians: a \
             finite number. Default: a quarter turn, about `1.5708`.",
            "- **`velocity_rad_per_s`** · number: How fast the joint turns while it is enabled, in \
             radians per second of simulation time: in each physics step of a scan in which \
             `enable_source` is `TRUE`, the joint turns by this speed times `step_ms` of \
             `[physics]`. Default: `0.0`.",
            "**Default:** none.",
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
             can be replayed: a whole number from 0 to 18446744073709551615, or `\"random\"` for a \
             new seed from the operating system at each start, which the runtime logs as \
             `simulation_seed` before the first cycle and the simulation's status and its trace \
             give.",
            "**Default:** `0`",
        ])
    );
    assert_eq!(
        hover(&["simulation", "time_scale"]),
        shows(&[
            "**`simulation.time_scale`** · whole number · optional",
            "How many times faster than real time the simulation runs: a whole number from 1 to \
             100. It applies only while the simulation runs; `trust-runtime run --time-scale` \
             above 1 replaces it.",
            "**Default:** `1`",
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
             writes `on_true` to the target, a lower one `on_false`.",
            "**Default:** the target gets the source's value, a bit `TRUE` for any value other \
             than zero; a value that does not fit the target, such as 256 for a byte, faults the \
             runtime.",
        ])
    );
    assert_eq!(
        hover(&["disturbances", "kind"]),
        shows(&[
            "**`disturbances[].kind`** · text · optional",
            "What the event does. The case does not matter.",
            "**Values**",
            "- **`\"set\"`**: Writes `value` to the input `target`.",
            "- **`\"fault\"`**: Faults the runtime with `message`.",
            "**Default:** `\"set\"`",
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
            "**Settings of each entry**",
            "- **`actuator`** · section: The actuator between the command and the model's input, \
             for a plant with one command: its limits and rate limits, deadband, stiction, lag, \
             characteristic and kind. Default: none, so the command reaches the model as it is.",
            "- **`actuator_feedback_targets`** · list of sections: Where the plant writes the \
             value that its actuator applies, one entry for each command, in order: `{ address = \
             \"%IL8\" }` writes that command's applied value, converted back to the command's \
             units, to that input, and `{}` writes none for it. Default: none.",
            "- **`actuators`** · list of sections: One actuator for each command, in order, each \
             with the settings of `[plants.actuator]`. Default: none, so the commands reach the \
             model as they are.",
            "- **`command_sources`** · list of texts · required: The program's commands that the \
             plant reads after each scan, in the order of the model's inputs: one, or for \
             `state_space` and `discrete_state_space` one for each column of `b`.",
            "- **`description`** · text: Notes on the simulated process for the project's readers. \
             Default: none.",
            "- **`enabled`** · `true` or `false`: `false` switches the plant off: it reads no \
             command, writes no feedback, advances no state and does not make the simulation run, \
             and a `[[plant_events]]` entry for it is refused. Default: `true`.",
            "- **`feedback_targets`** · list of texts · required: Where the plant writes its \
             measurements before each scan, in the order of the model's outputs: one; two for \
             `gravity_tank_cascade` (the two levels) and `robot_joint` (the angle, then the \
             speed); or for the state-space models one for each row of `c`.",
            "- **`id`** · text · required: The plant's name in the project, by which \
             `[[plant_events]]`, the plant's status and its trace name it: a letter from `a` to \
             `z` or `A` to `Z`, then such letters, digits, `_` or `-`, such as `tank-1`.",
            "- **`initial_input`** · list of numbers: The model's input before the program's first \
             command, one finite number for each command, in the model's units: `input_scale` and \
             `input_offset` do not apply to it. Default: all `0`.",
            "- **`initial_state`** · list of numbers: The model's state at the start, one finite \
             number for each state: none for `static_gain` and `piecewise_linear`; one for \
             `first_order` and `first_order_dead_time` (the output), `integrator` and \
             `integrator_dead_time` (the output less `output_bias`), and `gravity_tank` (its level \
             in metres); two for `second_order` (the output less `output_bias`, then its rate of \
             change), `gravity_tank_cascade` (the two levels) and `robot_joint` (the angle in \
             radians and the speed in radians per second); and one for each row of `a` for the \
             state-space models. Default: all `0`.",
            "- **`input_offset`** · list of numbers: The amount added to each command on its way \
             into the model, one finite number for each command: the model's input is \
             `input_scale` × command + `input_offset`. Default: all `0`.",
            "- **`input_scale`** · list of numbers: The factor by which each command is multiplied \
             on its way into the model, one finite number for each command: the model's input is \
             `input_scale` × command + `input_offset`. Default: all `1`.",
            "- **`model`** · text · required: `\"static_gain\"`, `\"first_order\"`, \
             `\"first_order_dead_time\"`, `\"integrator\"`, `\"integrator_dead_time\"`, \
             `\"gravity_tank\"`, `\"gravity_tank_cascade\"`, `\"piecewise_linear\"`, \
             `\"robot_joint\"`, `\"second_order\"`, `\"state_space\"` or \
             `\"discrete_state_space\"`.",
            "- **`name`** · text: The name to show for the plant, such as `\"Feed tank\"`: text \
             that is not only spaces. Default: the `id`.",
            "- **`output_offset`** · list of numbers: The amount added to each measurement on its \
             way to its feedback target, one finite number for each target: the value written is \
             `output_scale` × measurement + `output_offset`. Default: all `0`.",
            "- **`output_scale`** · list of numbers: The factor by which each measurement is \
             multiplied on its way to its feedback target, one finite number for each target: the \
             value written is `output_scale` × measurement + `output_offset`. Default: all `1`.",
            "- **`parameters`** · section · required: The parameters of the plant's model: only \
             the keys that its `model` takes, and a key of another model is refused.",
            "- **`step_ms`** · whole number: The plant's fixed step, in simulation milliseconds: \
             at least 1. Default: the `plant_step_ms` of `[simulation]`.",
            "- **`uncertainties`** · list of sections: Effects that make the plant imperfect, as a \
             real process is: noise, drift, quantisation, dropouts and changing parameters, each \
             on an input, a state, a measurement or a parameter, drawn from the simulation's \
             `seed`. Default: none.",
            "- **`validity`** · section: The ranges within which the model holds, in its own \
             units: a model input, state or output outside them faults the plant and undoes its \
             step. Default: no range.",
        ])
    );
    assert_eq!(
        hover(&["plants", "model"]),
        shows(&[
            "**`plants[].model`** · text · required",
            "The model of the process, which sets the keys that `[plants.parameters]` takes and \
             how many commands, measurements and states the plant has.",
            "**Values**",
            "- **`\"static_gain\"`**: An instant gain, without state.",
            "- **`\"first_order\"`**: A first-order lag.",
            "- **`\"first_order_dead_time\"`**: A first-order lag after a dead time.",
            "- **`\"integrator\"`**: An integrating process, such as a level that a flow fills.",
            "- **`\"integrator_dead_time\"`**: An integrator after a dead time.",
            "- **`\"gravity_tank\"`**: A tank that drains through its outlet by gravity.",
            "- **`\"gravity_tank_cascade\"`**: Two tanks that drain by gravity, the first into the \
             second.",
            "- **`\"piecewise_linear\"`**: A curve through points, such as a valve's, without \
             state.",
            "- **`\"robot_joint\"`**: A rotary joint that a torque drives against gravity and \
             friction.",
            "- **`\"second_order\"`**: A second-order process with damping.",
            "- **`\"state_space\"`**: A linear model of any size in continuous time, with input \
             delays.",
            "- **`\"discrete_state_space\"`**: A linear model of any size that steps once per \
             `step_ms`.",
        ])
    );
    assert_eq!(
        hover(&["plants", "parameters"]),
        shows(&[
            "**`plants[].parameters`** · section · required",
            "The parameters of the plant's model: only the keys that its `model` takes, and a key \
             of another model is refused. The table is needed also when all its keys are left out.",
            "**Settings**",
            "- **`a`** · list of lists of numbers: The state matrix A, row by row: one row for \
             each state, each with one finite number for each state, such as `[[-0.2]]`.",
            "- **`area_m2`** · number: The tank's cross-section in square metres, which both tanks \
             of `gravity_tank_cascade` have.",
            "- **`b`** · list of lists of numbers: The input matrix B, row by row: one row for \
             each state, each with one finite number for each command.",
            "- **`c`** · list of lists of numbers: The output matrix C, row by row: one row for \
             each feedback target, each with one finite number for each state; the outputs are y = \
             C·x + D·u.",
            "- **`coulomb_friction_nm`** · number: The Coulomb friction in newton metres: a \
             constant torque against the motion, which builds up from standstill over \
             `friction_smoothing_rad_s`. Default: `0`.",
            "- **`d`** · list of lists of numbers: The feedthrough matrix D, row by row: one row \
             for each feedback target, each with one finite number for each command, such as \
             `[[0.0]]`.",
            "- **`damping_ratio`** · number: The damping ratio: 0 oscillates without end, below 1 \
             overshoots, 1 rises fastest without overshoot, and above 1 rises slower still.",
            "- **`dead_time_max_s`** · number: The longest dead time in seconds that the model \
             holds commands for, so that a `set_parameter` event or a `parameter` uncertainty may \
             raise `dead_time_s` up to it while the plant runs: a finite number, not below \
             `dead_time_s`. Default: the longest dead time that the file sets, in `dead_time_s` or \
             in a `set_parameter` event.",
            "- **`dead_time_s`** · number: The dead time in seconds before a command reaches the \
             model: a finite number of at least 0, not rounded to whole steps, and at most 99997 \
             plant steps, so 9999.7 s at a step of 100 ms.",
            "- **`friction_smoothing_rad_s`** · number: The speed in radians per second over which \
             the Coulomb friction builds up from standstill, so that the joint's friction is \
             defined at rest.",
            "- **`gain`** · number: The process gain: the change of the output for each unit of \
             input, or for `integrator` and `integrator_dead_time` the rise of the output per \
             second for each unit of input. Default: `1`.",
            "- **`gravity_torque_nm`** · number: The torque of gravity on the joint in newton \
             metres at an angle of 90°: at an angle θ it pulls with this times sin θ. Default: \
             `0`.",
            "- **`inertia_kg_m2`** · number: The joint's moment of inertia in kilogram square \
             metres.",
            "- **`initial_delayed_input`** · number: The input that the model sees until the first \
             command has passed the dead time: a finite number.",
            "- **`input_bias`** · number: The input's offset: subtracted from the input before the \
             gain acts on it. Default: `0`.",
            "- **`input_delays_s`** · list of numbers: The transport delay of each command of a \
             `state_space` plant, in seconds: one finite number of at least 0 for each command, \
             not rounded to whole steps. Default: no delay.",
            "- **`input_points`** · list of numbers: The curve's inputs: at least two finite \
             numbers, each larger than the one before.",
            "- **`natural_frequency_rad_s`** · number: The natural frequency in radians per \
             second, at which the process would oscillate without damping.",
            "- **`outflow_coefficient_m2_sqrt_m_per_s`** · number: How freely a tank drains: its \
             outflow in cubic metres per second is this times the square root of its level in \
             metres.",
            "- **`output_bias`** · number: The output's offset: added to what the gain makes of \
             the input. Default: `0`.",
            "- **`output_points`** · list of numbers: The curve's output at each of \
             `input_points`: as many finite numbers.",
            "- **`state_maximum`** · number: The highest value of the integrator's state: a \
             finite number, not below `state_minimum`, to which a higher state is lowered at the \
             end of each plant step, such as the level of a full tank. Default: no upper limit.",
            "- **`state_minimum`** · number: The lowest value of the integrator's state: a finite \
             number, not above `state_maximum`, to which a lower state is raised at the end of \
             each plant step, such as the level 0 of an empty tank. Default: no lower limit.",
            "- **`time_constant_s`** · number: The time constant in seconds: how long the output \
             takes to cover about 63 % of a step of the input.",
            "- **`viscous_friction_nm_s_per_rad`** · number: The viscous friction in newton metres \
             per radian per second: a torque against the motion of this times the speed. Default: \
             `0`.",
        ])
    );
    assert_eq!(
        hover(&["plants", "parameters", "dead_time_max_s"]),
        shows(&[
            "**`plants[].parameters.dead_time_max_s`** · number · optional",
            "The longest dead time in seconds that the model holds commands for, so that a \
             `set_parameter` event or a `parameter` uncertainty may raise `dead_time_s` up to it \
             while the plant runs: a finite number, not below `dead_time_s`. A longer effective \
             dead time faults the plant. It counts toward the at most 99997 plant steps in place \
             of `dead_time_s`. For `first_order_dead_time` and `integrator_dead_time`.",
            "**Default:** the longest dead time that the file sets, in `dead_time_s` or in a \
             `set_parameter` event.",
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
             model's input, converted back to the command's units: a `%I` address, such as `%IL8`. \
             The command's `input_scale` may not be `0`, and no other target may overlap it.",
            "**Default:** none for this command.",
        ])
    );
    assert_eq!(
        hover(&["plants", "actuator"]),
        shows(&[
            "**`plants[].actuator`** · section · optional",
            "The actuator between the command and the model's input, for a plant with one command: \
             its limits and rate limits, deadband, stiction, lag, characteristic and kind. Not \
             together with `[[plants.actuators]]`.",
            "**Settings**",
            "- **`characteristic_exponent`** · number: The installed characteristic from the \
             actuator's position z, from 0 at `minimum` to 1 at `maximum`, to the value it \
             applies, `minimum` + (`maximum` − `minimum`) × z^exponent: above 0, where 1 is \
             linear, above 1 applies less at a small opening, and below 1 opens quickly. Default: \
             `1`.",
            "- **`deadband`** · number: The change of the command that the actuator ignores: while \
             the command is no more than this away from the last command that the actuator took, \
             it keeps that one. Default: `0`.",
            "- **`initial_applied`** · number: Where the actuator starts: a finite number within \
             `minimum` and `maximum`, and for an `on-off` actuator one of the two. Default: the \
             command's `initial_input`.",
            "- **`kind`** · text: `\"continuous\"` or `\"on-off\"`. Default: `\"continuous\"`.",
            "- **`lag_s`** · number: The time constant of the actuator's lag, in seconds: its \
             position follows the rate-limited command as a first-order lag. Default: `0`.",
            "- **`maximum`** · number: The highest value that the actuator applies: a finite \
             number, not below `minimum`, to which a higher command is lowered. Default: no upper \
             limit.",
            "- **`minimum`** · number: The lowest value that the actuator applies: a finite \
             number, not above `maximum`, to which a lower command is raised. Default: no lower \
             limit.",
            "- **`minimum_off_s`** · number: For an `on-off` actuator, the least time in seconds \
             that it stays at `minimum`, from its switch there or from the start, before it may \
             switch to `maximum`, such as a compressor's restart delay: at least 0. Default: `0`.",
            "- **`minimum_on_s`** · number: For an `on-off` actuator, the least time in seconds \
             that it stays at `maximum`, from its switch there or from the start, before it may \
             switch to `minimum`, such as a compressor's least run time: at least 0. Default: `0`.",
            "- **`rate_down_per_s`** · number: How fast the actuator may fall, in the model's \
             units per second: at least 0, where 0 keeps it from falling. Default: no limit.",
            "- **`rate_up_per_s`** · number: How fast the actuator may rise, in the model's units \
             per second: at least 0, where 0 keeps it from rising. Default: no limit.",
            "- **`slip_jump`** · number: How far the actuator jumps toward the command in the step \
             in which it breaks away from its static friction (`stiction_band`), never past the \
             command: at least 0 and at most `stiction_band`. Default: `0`.",
            "- **`stiction_band`** · number: Static friction: the actuator holds its position \
             while the command is no more than this away from it, then breaks away and moves to \
             the command, where it sticks again. Default: `0`.",
            "**Default:** none, so the command reaches the model as it is.",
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
            "How the value is made, with t the simulation time in seconds.",
            "**Values**",
            "- **`\"constant\"`**: Always `value`.",
            "- **`\"pulse\"`**: `value`, for `duration_s` from `start_s`.",
            "- **`\"sine\"`**: `bias` + `amplitude` × sin(2π × `frequency_hz` × t + `phase_rad`).",
            "- **`\"uniform_white\"`**: A sample drawn evenly from `minimum` up to `maximum`.",
            "- **`\"normal_approx_white\"`**: A nearly normal sample of `mean` and \
             `standard_deviation`.",
            "- **`\"colored_noise\"`**: Noise of `standard_deviation`, correlated over \
             `correlation_time_s`.",
            "- **`\"random_walk\"`**: A drift spreading by `diffusion_per_sqrt_s`, within \
             `minimum` and `maximum`.",
            "- **`\"quantise\"`**: The value rounded to a multiple of `quantum`.",
            "- **`\"clip\"`**: The value held within `minimum` and `maximum`.",
            "- **`\"backlash\"`**: Play of `width` in a `process_output`.",
            "- **`\"dropout\"`**: A lost `measurement`, at `rate_per_s`, as `dropout_policy` says.",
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
             which a lower command is raised. An `on-off` actuator needs it, as its off level.",
            "**Default:** no lower limit.",
        ])
    );
    assert_eq!(
        hover(&["plants", "actuators", "kind"]),
        shows(&[
            "**`plants[].actuators[].kind`** · text · optional",
            "How the actuator follows the command.",
            "**Values**",
            "- **`\"continuous\"`**: Follows the command.",
            "- **`\"on-off\"`**: Switches between `minimum` and `maximum`: a command at or above \
             their midpoint asks for `maximum` and a lower one for `minimum`, and the actuator \
             changes level only after it has held `maximum` for `minimum_on_s` or `minimum` for \
             `minimum_off_s`.",
            "**Default:** `\"continuous\"`",
        ])
    );
    assert_eq!(
        hover(&["plants", "validity", "output_minimum"]),
        shows(&[
            "**`plants[].validity.output_minimum`** · list of numbers · optional",
            "The lowest output of the model, one finite number for each feedback target, checked \
             after any `process_output` uncertainty and before any sensor bias, `measurement` \
             uncertainty and `output_scale`. Needs `output_maximum`.",
            "**Default:** no output range.",
        ])
    );
    assert_eq!(
        hover(&["plants", "validity", "out_of_range"]),
        shows(&[
            "**`plants[].validity.out_of_range`** · text · optional",
            "What a value outside a range does.",
            "**Values**",
            "- **`\"fault\"`**: The only value: faults the plant with the range, the channel and \
             the value, and undoes the step.",
            "**Default:** `\"fault\"`",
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
            "What the event does.",
            "**Values**",
            "- **`\"set_state\"`**: Sets the state `channel` to `value`.",
            "- **`\"add_state\"`**: Adds `value` to the state `channel`.",
            "- **`\"set_parameter\"`**: Sets the parameter `parameter` to `value`.",
            "- **`\"set_sensor_bias\"`**: Sets the bias of the measurement `channel` to `value`, \
             in the model's units: it is added to the model's output after `[plants.validity]` has \
             checked it, and before the measurement's effects and `output_scale`.",
            "- **`\"stick_actuator\"`**: Holds the actuator of a plant with one command where it \
             is.",
            "- **`\"release_actuator\"`**: Frees the actuator that `stick_actuator` held.",
            "- **`\"reset_plant\"`**: Restores the plant's initial state, actuator, delays and \
             random values, and undoes its earlier `set_parameter` and `set_sensor_bias` events, \
             but not the time.",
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
