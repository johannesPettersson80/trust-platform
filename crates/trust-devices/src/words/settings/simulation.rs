//! The settings of the simulation. A plant's models are called as the plant window calls them.

use super::{group, more, row, Group, Row};

const FILE: &str = "simulation.toml";

pub(super) const GROUPS: &[Group] = &[
    group(
        FILE,
        "simulation",
        &[
            row(
                "enabled",
                "On",
                "Runs the plants, the couplings and the disturbances of this project.",
            ),
            row(
                "time_scale",
                "Speed",
                "How many times faster than real time, from 1 to 100.",
            ),
            more(
                "seed",
                "Random numbers",
                "The same number gives the same noise in every run; random gives a new one.",
            ),
            more(
                "plant_step_ms",
                "Step of the plants",
                "A shorter step is more exact and takes more computing time.",
            ),
            more(
                "max_plant_substeps_per_cycle",
                "Most steps in a cycle",
                "A plant that needs more to keep up stops with a fault.",
            ),
            more(
                "plant_trace_capacity",
                "Steps to keep",
                "How many of its last steps a plant keeps for its trace.",
            ),
        ],
    ),
    group(FILE, "", PLANTS),
    group(FILE, "plant_events", EVENTS),
    group(
        FILE,
        "couplings",
        &[
            row(
                "",
                "Couplings",
                "Each one lets an output of the program switch an input, as a wire does.",
            ),
            row(
                "*.source",
                "Output",
                "The output that it reads, such as %QX0.0.",
            ),
            row(
                "*.target",
                "Input",
                "The input that it sets, such as %IX0.0.",
            ),
            row(
                "*.delay_ms",
                "Delay",
                "How long the change takes to arrive.",
            ),
            more(
                "*.threshold",
                "Switches at",
                "From this value on the input is on. Without it, the input copies the output.",
            ),
            more(
                "*.on_true",
                "Value when on",
                "What the input gets from the switching value on.",
            ),
            more(
                "*.on_false",
                "Value when off",
                "What the input gets below the switching value.",
            ),
        ],
    ),
    group(
        FILE,
        "disturbances",
        &[
            row(
                "",
                "Disturbances",
                "Each one changes an input or raises a fault at a set time.",
            ),
            row(
                "*.kind",
                "What happens",
                "Whether it sets a value or raises a fault.",
            )
            .choices(&[
                ("set", "An input gets a value", ""),
                ("fault", "The program gets a fault", ""),
            ]),
            row(
                "*.at_ms",
                "After",
                "The time from the start of the simulation.",
            ),
            row(
                "*.target",
                "Input",
                "The input that changes, such as %IX8.0.",
            )
            .when("kind", &["set"]),
            row(
                "*.value",
                "Value",
                "What the input gets, such as TRUE or 250.",
            )
            .when("kind", &["set"]),
            row("*.message", "Message", "What the fault says.").when("kind", &["fault"]),
        ],
    ),
    group(
        FILE,
        "physics",
        &[
            row("enabled", "On", "Moves the joints of this project."),
            row(
                "joints",
                "Joints",
                "Each one turns while an output is on, and an input gets its angle.",
            ),
            row("joints.*.id", "Name", "What the joint is called."),
            row("joints.*.kind", "Kind", "How the joint moves.").choices(&[(
                "revolute",
                "Turns about an axis",
                "",
            )]),
            row(
                "joints.*.enable_source",
                "Output that turns it",
                "Such as %QX0.0. The joint turns while it is on.",
            ),
            row(
                "joints.*.feedback_target",
                "Input with its angle",
                "Such as %IW2. It gets the pulses of the encoder.",
            ),
            row("joints.*.velocity_rad_per_s", "Speed", "How fast it turns."),
            row(
                "joints.*.lower_rad",
                "Smallest angle",
                "It turns back no further.",
            ),
            row(
                "joints.*.upper_rad",
                "Largest angle",
                "It turns no further.",
            ),
            more(
                "joints.*.encoder_counts_per_radian",
                "Pulses of the encoder",
                "How many it gives for each radian. A full turn has 6.28.",
            ),
            more(
                "encoder_counts_per_radian",
                "Pulses of the encoders",
                "For every joint that does not say it itself. A full turn has 6.28 radians.",
            ),
            more(
                "step_ms",
                "Step",
                "A shorter step is more exact and takes more computing time.",
            ),
            more("backend", "Physics engine", "There is one so far.").choices(&[(
                "in_tree_rapier",
                "Rapier",
                "",
            )]),
        ],
    ),
];

/// The models whose output follows their input through one factor.
const WITH_GAIN: &[&str] = &[
    "static_gain",
    "first_order",
    "first_order_dead_time",
    "integrator",
    "integrator_dead_time",
    "second_order",
];
const FIRST_ORDER: &[&str] = &["first_order", "first_order_dead_time"];
const DEAD_TIME: &[&str] = &["first_order_dead_time", "integrator_dead_time"];
const INTEGRATOR: &[&str] = &["integrator", "integrator_dead_time"];
const TANK: &[&str] = &["gravity_tank", "gravity_tank_cascade"];
const JOINT: &[&str] = &["robot_joint"];
const CURVE: &[&str] = &["piecewise_linear"];
const MATRICES: &[&str] = &["state_space", "discrete_state_space"];

const PLANTS: &[Row] = &[
    row(
        "plants",
        "Plants",
        "Each one is a model of a process that answers the program's outputs.",
    ),
    row(
        "plants.*.enabled",
        "On",
        "Runs this plant in the simulation.",
    ),
    row(
        "plants.*.name",
        "Name",
        "What the plant is called on the canvas.",
    ),
    row(
        "plants.*.id",
        "Short name",
        "Its events and its trace use it. Letters, digits, - and _.",
    ),
    row("plants.*.model", "Model", "How the process behaves.").choices(&[
        (
            "static_gain",
            "Static gain",
            "The output changes at once, in proportion to the input.",
        ),
        (
            "first_order",
            "First order",
            "The output moves gradually toward each new input.",
        ),
        (
            "first_order_dead_time",
            "First order with dead time",
            "The output starts to change after a delay, then settles gradually.",
        ),
        (
            "integrator",
            "Integrator",
            "The output goes on rising while there is an input, like the level of a tank.",
        ),
        (
            "integrator_dead_time",
            "Integrator with dead time",
            "Like the integrator, after a delay.",
        ),
        (
            "second_order",
            "Second order",
            "The output can swing before it settles.",
        ),
        (
            "gravity_tank",
            "Gravity-drained tank",
            "Inflow raises the level; it drains faster the higher the level is.",
        ),
        (
            "gravity_tank_cascade",
            "Cascaded gravity tanks",
            "The first tank drains into the second.",
        ),
        (
            "piecewise_linear",
            "Piecewise linear",
            "A curve through points gives the output for each input.",
        ),
        (
            "robot_joint",
            "Gravity-loaded robot joint",
            "Torque turns it against gravity and friction.",
        ),
        (
            "state_space",
            "State space",
            "Your own equations for the state between the steps.",
        ),
        (
            "discrete_state_space",
            "State space, step by step",
            "Your own equations from one step to the next.",
        ),
    ]),
    row(
        "plants.*.command_sources",
        "Driven by",
        "The output or variable of the program that drives it, such as %QW0.",
    ),
    row(
        "plants.*.feedback_targets",
        "Gives its values to",
        "The input or variable of the program that gets them, such as %IW0.",
    ),
    row(
        "plants.*.parameters",
        "Behaviour",
        "The numbers of the model.",
    ),
    row(
        "plants.*.parameters.gain",
        "Gain",
        "How much the output changes for each unit of the input.",
    )
    .when("^model", WITH_GAIN),
    row(
        "plants.*.parameters.time_constant_s",
        "Time constant",
        "How long the output takes for 63 % of the way to its new value.",
    )
    .when("^model", FIRST_ORDER),
    row(
        "plants.*.parameters.dead_time_s",
        "Dead time",
        "How long nothing happens after a change of the input.",
    )
    .when("^model", DEAD_TIME),
    row(
        "plants.*.parameters.dead_time_max_s",
        "Longest dead time",
        "An event can raise the dead time up to this while the plant runs.",
    )
    .when("^model", DEAD_TIME),
    row(
        "plants.*.parameters.initial_delayed_input",
        "Input during the first dead time",
        "What the model sees until the first command arrives.",
    )
    .when("^model", DEAD_TIME),
    row(
        "plants.*.parameters.natural_frequency_rad_s",
        "Natural frequency",
        "How fast it swings, in radians per second.",
    )
    .when("^model", &["second_order"]),
    row(
        "plants.*.parameters.damping_ratio",
        "Damping",
        "Below 1 it swings before it settles; at 1 it settles fastest without a swing.",
    )
    .when("^model", &["second_order"]),
    row(
        "plants.*.parameters.input_bias",
        "Input at rest",
        "This much input has no effect: only what is above or below it counts.",
    )
    .when("^model", WITH_GAIN),
    row(
        "plants.*.parameters.output_bias",
        "Output at rest",
        "The output while the input is at rest.",
    )
    .when("^model", WITH_GAIN),
    row(
        "plants.*.parameters.state_minimum",
        "Lowest level",
        "It falls no lower, like an empty tank.",
    )
    .when("^model", INTEGRATOR),
    row(
        "plants.*.parameters.state_maximum",
        "Highest level",
        "It rises no higher, like a full tank.",
    )
    .when("^model", INTEGRATOR),
    row(
        "plants.*.parameters.area_m2",
        "Area of the tank",
        "The floor of the tank, in square metres.",
    )
    .when("^model", TANK),
    row(
        "plants.*.parameters.outflow_coefficient_m2_sqrt_m_per_s",
        "Outflow",
        "How freely the tank drains. 0 is a closed outlet.",
    )
    .when("^model", TANK),
    row(
        "plants.*.parameters.input_points",
        "Inputs of the curve",
        "Rising numbers, as many as there are outputs of the curve.",
    )
    .when("^model", CURVE),
    row(
        "plants.*.parameters.output_points",
        "Outputs of the curve",
        "The output at each input. Between two points the curve is a straight line.",
    )
    .when("^model", CURVE),
    row(
        "plants.*.parameters.inertia_kg_m2",
        "Inertia",
        "How hard it is to turn, in kilogram square metres.",
    )
    .when("^model", JOINT),
    row(
        "plants.*.parameters.gravity_torque_nm",
        "Torque of gravity",
        "At an angle of 90°, in newton metres.",
    )
    .when("^model", JOINT),
    row(
        "plants.*.parameters.viscous_friction_nm_s_per_rad",
        "Friction with speed",
        "It grows with the speed, in newton metres for each radian per second.",
    )
    .when("^model", JOINT),
    row(
        "plants.*.parameters.coulomb_friction_nm",
        "Constant friction",
        "The same at every speed, in newton metres.",
    )
    .when("^model", JOINT),
    row(
        "plants.*.parameters.friction_smoothing_rad_s",
        "Friction builds up over",
        "The speed at which the constant friction is there in full, in radians per second.",
    )
    .when("^model", JOINT),
    row(
        "plants.*.parameters.a",
        "Matrix A",
        "How each state changes with every state: a row for each state.",
    )
    .when("^model", MATRICES),
    row(
        "plants.*.parameters.a.*",
        "Row",
        "One number for each state.",
    ),
    row(
        "plants.*.parameters.b",
        "Matrix B",
        "How each state changes with every command: a row for each state.",
    )
    .when("^model", MATRICES),
    row(
        "plants.*.parameters.b.*",
        "Row",
        "One number for each command.",
    ),
    row(
        "plants.*.parameters.c",
        "Matrix C",
        "How each output follows from the states: a row for each output.",
    )
    .when("^model", MATRICES),
    row(
        "plants.*.parameters.c.*",
        "Row",
        "One number for each state.",
    ),
    row(
        "plants.*.parameters.d",
        "Matrix D",
        "How each output follows from the commands at once: a row for each output.",
    )
    .when("^model", MATRICES),
    row(
        "plants.*.parameters.d.*",
        "Row",
        "One number for each command.",
    ),
    row(
        "plants.*.parameters.input_delays_s",
        "Delay of the commands",
        "How long each command takes to arrive, in seconds.",
    )
    .when("^model", &["state_space"]),
    row(
        "plants.*.initial_state",
        "Starts at",
        "The level, the temperature or the other states when the simulation starts.",
    ),
    row(
        "plants.*.initial_input",
        "First input",
        "What the model sees until the program gives its first command.",
    ),
    row(
        "plants.*.actuator",
        "Actuator",
        "The valve, drive or heater between the command and the process.",
    ),
    row(
        "plants.*.actuator.kind",
        "Moves",
        "How it follows the command.",
    )
    .choices(&[
        (
            "continuous",
            "To any position",
            "Like a control valve or a drive.",
        ),
        (
            "on-off",
            "On or off",
            "Like a contactor: it knows the lowest and the highest value only.",
        ),
    ]),
    row(
        "plants.*.actuator.minimum",
        "Lowest value",
        "It goes no lower, whatever the command says.",
    ),
    row(
        "plants.*.actuator.maximum",
        "Highest value",
        "It goes no higher, whatever the command says.",
    ),
    row(
        "plants.*.actuator.initial_applied",
        "Starts at",
        "Its value when the simulation starts.",
    ),
    row(
        "plants.*.actuator.lag_s",
        "Slowness",
        "How long it takes for most of the way to a new command. 0 is at once.",
    ),
    row(
        "plants.*.actuator.rate_up_per_s",
        "Fastest rise",
        "How much it can rise in one second.",
    ),
    row(
        "plants.*.actuator.rate_down_per_s",
        "Fastest fall",
        "How much it can fall in one second.",
    ),
    row(
        "plants.*.actuator.minimum_on_s",
        "Stays on for",
        "It does not switch off sooner, like a compressor.",
    )
    .when("kind", &["on-off"]),
    row(
        "plants.*.actuator.minimum_off_s",
        "Stays off for",
        "It does not switch on again sooner, like a compressor.",
    )
    .when("kind", &["on-off"]),
    row(
        "plants.*.actuator.deadband",
        "Ignores changes up to",
        "A smaller change of the command does not move it.",
    ),
    row(
        "plants.*.actuator.stiction_band",
        "Sticks up to",
        "It stays where it is until the command is further away, like a sticking valve.",
    ),
    row(
        "plants.*.actuator.slip_jump",
        "Jumps when it slips",
        "How far it moves at once when it comes free.",
    ),
    row(
        "plants.*.actuator.characteristic_exponent",
        "Shape of the curve",
        "1 is a straight line. Above 1 it opens slowly first, like many valves.",
    ),
    more(
        "plants.*.input_scale",
        "Factor of the command",
        "The command is multiplied by it before the model gets it.",
    ),
    more(
        "plants.*.input_offset",
        "Added to the command",
        "After the factor, before the model gets it.",
    ),
    more(
        "plants.*.output_scale",
        "Factor of the values",
        "A value of the plant is multiplied by it before the program gets it.",
    ),
    more(
        "plants.*.output_offset",
        "Added to the values",
        "After the factor, before the program gets it.",
    ),
    more(
        "plants.*.actuators",
        "Several actuators",
        "One for each command, for a plant with more than one.",
    ),
    row(
        "plants.*.actuators.*.kind",
        "Moves",
        "How it follows the command.",
    )
    .choices(&[
        (
            "continuous",
            "To any position",
            "Like a control valve or a drive.",
        ),
        (
            "on-off",
            "On or off",
            "Like a contactor: it knows the lowest and the highest value only.",
        ),
    ]),
    row(
        "plants.*.actuators.*.minimum",
        "Lowest value",
        "It goes no lower, whatever the command says.",
    ),
    row(
        "plants.*.actuators.*.maximum",
        "Highest value",
        "It goes no higher, whatever the command says.",
    ),
    row(
        "plants.*.actuators.*.initial_applied",
        "Starts at",
        "Its value when the simulation starts.",
    ),
    row(
        "plants.*.actuators.*.lag_s",
        "Slowness",
        "How long it takes for most of the way to a new command. 0 is at once.",
    ),
    row(
        "plants.*.actuators.*.rate_up_per_s",
        "Fastest rise",
        "How much it can rise in one second.",
    ),
    row(
        "plants.*.actuators.*.rate_down_per_s",
        "Fastest fall",
        "How much it can fall in one second.",
    ),
    row(
        "plants.*.actuators.*.minimum_on_s",
        "Stays on for",
        "It does not switch off sooner, like a compressor.",
    )
    .when("kind", &["on-off"]),
    row(
        "plants.*.actuators.*.minimum_off_s",
        "Stays off for",
        "It does not switch on again sooner, like a compressor.",
    )
    .when("kind", &["on-off"]),
    row(
        "plants.*.actuators.*.deadband",
        "Ignores changes up to",
        "A smaller change of the command does not move it.",
    ),
    row(
        "plants.*.actuators.*.stiction_band",
        "Sticks up to",
        "It stays where it is until the command is further away, like a sticking valve.",
    ),
    row(
        "plants.*.actuators.*.slip_jump",
        "Jumps when it slips",
        "How far it moves at once when it comes free.",
    ),
    row(
        "plants.*.actuators.*.characteristic_exponent",
        "Shape of the curve",
        "1 is a straight line. Above 1 it opens slowly first, like many valves.",
    ),
    more(
        "plants.*.actuator_feedback_targets",
        "Position of the actuators",
        "The inputs of the program that get where each actuator stands.",
    ),
    row(
        "plants.*.actuator_feedback_targets.*.address",
        "Input",
        "Such as %IL8. Empty for an actuator that does not tell it.",
    ),
    more(
        "plants.*.uncertainties",
        "Imperfections",
        "Noise, drift, dropouts and changing numbers, as a real process has them.",
    ),
    row(
        "plants.*.uncertainties.*.id",
        "Name",
        "Letters, digits, - and _.",
    ),
    row(
        "plants.*.uncertainties.*.generator",
        "Kind",
        "How the disturbance looks.",
    )
    .choices(&[
        ("constant", "Always the same", ""),
        ("pulse", "One pulse", ""),
        ("sine", "A sine wave", ""),
        (
            "uniform_white",
            "Even noise",
            "Every value between two limits is as likely.",
        ),
        (
            "normal_approx_white",
            "Noise",
            "Small deviations are more likely than large ones.",
        ),
        ("colored_noise", "Slow noise", "It changes gradually."),
        ("random_walk", "Drift", "It wanders away over time."),
        (
            "quantise",
            "Steps",
            "The value is rounded, as a converter does.",
        ),
        ("clip", "Limits", "The value stays between two limits."),
        (
            "backlash",
            "Play",
            "The value lags after each change of direction, as gears do.",
        ),
        ("dropout", "Dropouts", "The measurement fails now and then."),
    ]),
    row(
        "plants.*.uncertainties.*.target",
        "Acts on",
        "Where the disturbance comes in.",
    )
    .choices(&[
        ("command", "The command", "Before the actuator."),
        (
            "process_input",
            "The input of the process",
            "After the actuator.",
        ),
        ("state", "A state", ""),
        (
            "process_output",
            "The output of the process",
            "Before the sensor.",
        ),
        ("measurement", "The measurement", ""),
        ("parameter", "A number of the model", ""),
    ]),
    row(
        "plants.*.uncertainties.*.mode",
        "What it does",
        "How it changes the value.",
    )
    .choices(&[
        ("add", "Is added", ""),
        ("multiply", "Is a factor", ""),
        ("replace", "Takes its place", ""),
        ("hold", "Freezes the value", ""),
    ]),
    row(
        "plants.*.uncertainties.*.channel",
        "Which one",
        "The number of the command, state or measurement, counted from 0.",
    )
    .when(
        "target",
        &[
            "command",
            "process_input",
            "state",
            "process_output",
            "measurement",
        ],
    ),
    row(
        "plants.*.uncertainties.*.parameter",
        "Which number",
        "Such as gain or time_constant_s.",
    )
    .when("target", &["parameter"]),
    row(
        "plants.*.uncertainties.*.value",
        "Value",
        "What the disturbance gives.",
    )
    .when("generator", &["constant", "pulse"]),
    row(
        "plants.*.uncertainties.*.amplitude",
        "Height of the wave",
        "From the middle to the top.",
    )
    .when("generator", SINE),
    row(
        "plants.*.uncertainties.*.bias",
        "Middle of the wave",
        "The value that the wave swings about.",
    )
    .when("generator", SINE),
    row(
        "plants.*.uncertainties.*.frequency_hz",
        "Frequency",
        "How many waves there are in a second.",
    )
    .when("generator", SINE),
    row(
        "plants.*.uncertainties.*.phase_rad",
        "Phase",
        "Where in the wave the simulation starts.",
    )
    .when("generator", SINE),
    row(
        "plants.*.uncertainties.*.minimum",
        "Lowest value",
        "It goes no lower.",
    )
    .when("generator", &["uniform_white", "random_walk", "clip"]),
    row(
        "plants.*.uncertainties.*.maximum",
        "Highest value",
        "It goes no higher.",
    )
    .when("generator", &["uniform_white", "random_walk", "clip"]),
    row(
        "plants.*.uncertainties.*.mean",
        "Middle of the noise",
        "The noise lies about this value.",
    )
    .when("generator", &["normal_approx_white"]),
    row(
        "plants.*.uncertainties.*.standard_deviation",
        "Strength of the noise",
        "Its standard deviation: about two thirds of the values are closer.",
    )
    .when("generator", &["normal_approx_white", "colored_noise"]),
    row(
        "plants.*.uncertainties.*.correlation_time_s",
        "Changes over",
        "The longer this time, the slower the noise changes.",
    )
    .when("generator", &["colored_noise"]),
    row(
        "plants.*.uncertainties.*.diffusion_per_sqrt_s",
        "Strength of the drift",
        "How far it wanders in the first second.",
    )
    .when("generator", &["random_walk"]),
    row(
        "plants.*.uncertainties.*.quantum",
        "Size of a step",
        "The value is rounded to a multiple of it.",
    )
    .when("generator", &["quantise"]),
    row(
        "plants.*.uncertainties.*.width",
        "Play",
        "How far it must go back before the value follows.",
    )
    .when("generator", &["backlash"]),
    row(
        "plants.*.uncertainties.*.rate_per_s",
        "How often",
        "How many dropouts there are in a second on average, such as 0.01.",
    )
    .when("generator", DROPOUT),
    row(
        "plants.*.uncertainties.*.dropout_policy",
        "Meanwhile",
        "What the measurement reads during a dropout.",
    )
    .choices(&[
        ("hold_last", "Keeps its last value", ""),
        ("replace", "Reads another value", ""),
        ("fault", "Stops the plant with a fault", ""),
    ])
    .when("generator", DROPOUT),
    row(
        "plants.*.uncertainties.*.replacement_value",
        "Other value",
        "What the measurement reads instead.",
    )
    .when("dropout_policy", &["replace"]),
    row(
        "plants.*.uncertainties.*.duration_s",
        "Lasts",
        "How long the pulse or each dropout lasts.",
    )
    .when("generator", &["pulse", "dropout"]),
    row(
        "plants.*.uncertainties.*.duration_min_s",
        "Lasts at least",
        "For dropouts of different lengths, in place of one length.",
    )
    .when("generator", DROPOUT),
    row(
        "plants.*.uncertainties.*.duration_max_s",
        "Lasts at most",
        "For dropouts of different lengths, in place of one length.",
    )
    .when("generator", DROPOUT),
    more(
        "plants.*.uncertainties.*.start_s",
        "Begins after",
        "The time from the start of the simulation.",
    ),
    more(
        "plants.*.uncertainties.*.end_s",
        "Ends after",
        "The time from the start of the simulation. Without it, it goes on.",
    ),
    more(
        "plants.*.validity",
        "Limits of the model",
        "Outside of them the model is wrong, so the plant stops with a fault.",
    ),
    row(
        "plants.*.validity.input_minimum",
        "Lowest input",
        "One number for each command.",
    ),
    row(
        "plants.*.validity.input_maximum",
        "Highest input",
        "One number for each command.",
    ),
    row(
        "plants.*.validity.state_minimum",
        "Lowest state",
        "One number for each state.",
    ),
    row(
        "plants.*.validity.state_maximum",
        "Highest state",
        "One number for each state.",
    ),
    row(
        "plants.*.validity.output_minimum",
        "Lowest output",
        "One number for each value that the plant gives.",
    ),
    row(
        "plants.*.validity.output_maximum",
        "Highest output",
        "One number for each value that the plant gives.",
    ),
    row(
        "plants.*.validity.out_of_range",
        "Outside of them",
        "What the plant does then.",
    )
    .choices(&[("fault", "Stops with a fault", "")]),
    more(
        "plants.*.step_ms",
        "Step",
        "For this plant alone. A shorter step is more exact.",
    ),
    more(
        "plants.*.description",
        "Notes",
        "For the people who read the project.",
    ),
];

const SINE: &[&str] = &["sine"];
const DROPOUT: &[&str] = &["dropout"];

const EVENTS: &[Row] = &[
    row(
        "",
        "Events of the plants",
        "Each one changes a plant at a set time, such as a sticking valve.",
    ),
    row("*.plant", "Plant", "The short name of the plant."),
    row(
        "*.at_ms",
        "After",
        "The time from the start of the simulation.",
    ),
    row(
        "*.kind",
        "What happens",
        "What the event does to the plant.",
    )
    .choices(&[
        ("set_state", "A state gets a value", ""),
        ("add_state", "A state gets something added", ""),
        ("set_parameter", "A number of the model changes", ""),
        (
            "set_sensor_bias",
            "The sensor reads wrong",
            "By the value, from then on.",
        ),
        ("stick_actuator", "The actuator sticks", ""),
        ("release_actuator", "The actuator comes free", ""),
        ("reset_plant", "The plant starts over", ""),
    ]),
    row(
        "*.channel",
        "Which one",
        "The number of the state or measurement, counted from 0.",
    )
    .when("kind", &["set_state", "add_state", "set_sensor_bias"]),
    row(
        "*.parameter",
        "Which number",
        "Such as gain or time_constant_s.",
    )
    .when("kind", &["set_parameter"]),
    row("*.value", "Value", "The new value, or how much is added.").when(
        "kind",
        &["set_state", "add_state", "set_parameter", "set_sensor_bias"],
    ),
];
