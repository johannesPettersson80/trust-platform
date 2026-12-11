//! The values of the settings of fixed choices of `simulation.toml`, each with what it means, which
//! the hover of the file lists (specification 25 §12.2). The file's schema takes each list into its
//! setting's `oneOf`, and `values_tests.rs` ties each list to the runtime's reading of the file.

use crate::config::choices::Choice;

/// `[[disturbances]] kind`, which the runtime reads in any case.
pub(super) const DISTURBANCE_KIND: [Choice; 2] = [
    Choice::new("set", "Writes `value` to the input `target`."),
    Choice::new("fault", "Faults the runtime with `message`."),
];

/// `[physics] backend`, which the runtime reads in any case.
pub(super) const PHYSICS_BACKEND: [Choice; 1] = [Choice::new(
    "in_tree_rapier",
    "The only engine: Rapier, built into the runtime.",
)];

/// `[[physics.joints]] kind`, which the runtime reads in any case.
pub(super) const JOINT_KIND: [Choice; 1] = [Choice::new(
    "revolute",
    "The only kind: a joint that turns about one axis.",
)];

/// `[[plants]] model`, in the order of the runtime's own list of models.
pub(super) const PLANT_MODEL: [Choice; 12] = [
    Choice::new("static_gain", "An instant gain, without state."),
    Choice::new("first_order", "A first-order lag."),
    Choice::new(
        "first_order_dead_time",
        "A first-order lag after a dead time.",
    ),
    Choice::new(
        "integrator",
        "An integrating process, such as a level that a flow fills.",
    ),
    Choice::new("integrator_dead_time", "An integrator after a dead time."),
    Choice::new(
        "gravity_tank",
        "A tank that drains through its outlet by gravity.",
    ),
    Choice::new(
        "gravity_tank_cascade",
        "Two tanks that drain by gravity, the first into the second.",
    ),
    Choice::new(
        "piecewise_linear",
        "A curve through points, such as a valve's, without state.",
    ),
    Choice::new(
        "robot_joint",
        "A rotary joint that a torque drives against gravity and friction.",
    ),
    Choice::new("second_order", "A second-order process with damping."),
    Choice::new(
        "state_space",
        "A linear model of any size in continuous time, with input delays.",
    ),
    Choice::new(
        "discrete_state_space",
        "A linear model of any size that steps once per `step_ms`.",
    ),
];

/// `[plants.actuator] kind` and `[[plants.actuators]] kind`, written exactly so.
pub(super) const ACTUATOR_KIND: [Choice; 2] = [
    Choice::new("continuous", "Follows the command."),
    Choice::new(
        "on-off",
        "Switches between `minimum` and `maximum`: a command at or above their midpoint asks for \
         `maximum` and a lower one for `minimum`, and the actuator changes level only after it has \
         held `maximum` for `minimum_on_s` or `minimum` for `minimum_off_s`.",
    ),
];

/// `[plants.validity] out_of_range`, written exactly so.
pub(super) const OUT_OF_RANGE: [Choice; 1] = [Choice::new(
    "fault",
    "The only value: faults the plant with the range, the channel and the value, and undoes the \
     step.",
)];

/// `[[plants.uncertainties]] target`, written exactly so.
pub(super) const UNCERTAINTY_TARGET: [Choice; 6] = [
    Choice::new(
        "command",
        "A command, after `input_scale` and before the actuator.",
    ),
    Choice::new(
        "process_input",
        "What the actuator applies, before the model.",
    ),
    Choice::new("state", "A state of the model, after each step."),
    Choice::new(
        "process_output",
        "An output of the model, before the sensor.",
    ),
    Choice::new("measurement", "A measurement, before `output_scale`."),
    Choice::new("parameter", "A parameter of the model, for each step."),
];

/// `[[plants.uncertainties]] mode`, written exactly so: how the generated value g changes the
/// value v where the uncertainty acts.
pub(super) const UNCERTAINTY_MODE: [Choice; 4] = [
    Choice::new("add", "Adds g: v + g."),
    Choice::new("multiply", "Multiplies by g: v × g."),
    Choice::new("replace", "Replaces the value with g."),
    Choice::new(
        "hold",
        "Keeps the last value before the uncertainty became active, and generates nothing. Only \
         `process_input`, `process_output` and `measurement` take it.",
    ),
];

/// `[[plants.uncertainties]] generator`, written exactly so: how the value is made.
pub(super) const UNCERTAINTY_GENERATOR: [Choice; 11] = [
    Choice::new("constant", "Always `value`."),
    Choice::new("pulse", "`value`, for `duration_s` from `start_s`."),
    Choice::new(
        "sine",
        "`bias` + `amplitude` × sin(2π × `frequency_hz` × t + `phase_rad`).",
    ),
    Choice::new(
        "uniform_white",
        "A sample drawn evenly from `minimum` up to `maximum`.",
    ),
    Choice::new(
        "normal_approx_white",
        "A nearly normal sample of `mean` and `standard_deviation`.",
    ),
    Choice::new(
        "colored_noise",
        "Noise of `standard_deviation`, correlated over `correlation_time_s`.",
    ),
    Choice::new(
        "random_walk",
        "A drift spreading by `diffusion_per_sqrt_s`, within `minimum` and `maximum`.",
    ),
    Choice::new("quantise", "The value rounded to a multiple of `quantum`."),
    Choice::new("clip", "The value held within `minimum` and `maximum`."),
    Choice::new("backlash", "Play of `width` in a `process_output`."),
    Choice::new(
        "dropout",
        "A lost `measurement`, at `rate_per_s`, as `dropout_policy` says.",
    ),
];

/// `[[plants.uncertainties]] dropout_policy`, written exactly so: what the measurement reads
/// during a dropout.
pub(super) const DROPOUT_POLICY: [Choice; 3] = [
    Choice::new("hold_last", "Its last value before the dropout."),
    Choice::new("replace", "`replacement_value`, which this policy needs."),
    Choice::new("fault", "Nothing: the plant faults."),
];

/// `[[plant_events]] kind`, written exactly so.
pub(super) const PLANT_EVENT_KIND: [Choice; 7] = [
    Choice::new("set_state", "Sets the state `channel` to `value`."),
    Choice::new("add_state", "Adds `value` to the state `channel`."),
    Choice::new(
        "set_parameter",
        "Sets the parameter `parameter` to `value`.",
    ),
    Choice::new(
        "set_sensor_bias",
        "Sets the bias of the measurement `channel` to `value`, in the model's units: it is added \
         to the model's output after `[plants.validity]` has checked it, and before the \
         measurement's effects and `output_scale`.",
    ),
    Choice::new(
        "stick_actuator",
        "Holds the actuator of a plant with one command where it is.",
    ),
    Choice::new(
        "release_actuator",
        "Frees the actuator that `stick_actuator` held.",
    ),
    Choice::new(
        "reset_plant",
        "Restores the plant's initial state, actuator, delays and random values, and undoes its \
         earlier `set_parameter` and `set_sensor_bias` events, but not the time.",
    ),
];
