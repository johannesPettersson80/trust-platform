//! A `[[plants]]` entry of `simulation.toml` as the runtime reads it: the entry's settings and its
//! model's parameters, each described beside the field that the runtime reads it into, and which
//! parameters each model takes (specification 46 §3.2, §3.2.1, §3.3 and §7).

use schemars::JsonSchema;
use serde::Deserialize;

use super::{finite, invalid, ActuatorSection, RuntimeError, UncertaintySection, ValiditySection};
use crate::config::choices::one_of;
use crate::simulation::values;

/// One entry of a plant's `actuator_feedback_targets`: the input that gets one command's applied
/// value, or none.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ActuatorFeedbackTarget {
    /// The input of the program that gets the value that the actuator applies for this command,
    /// after its limits and effects and before any uncertainty or delay of the model's input,
    /// converted back to the command's units: a `%I` address, such as `%IL8`. The command's
    /// `input_scale` may not be `0`, and no other target may overlap it. Absent: none for this
    /// command.
    pub(super) address: Option<String>,
}

/// One `[[plants]]` entry: a simulated process that reads commands of the program after each scan
/// and writes its measurements back before the next.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlantSection {
    /// The plant's name in the project, by which `[[plant_events]]`, the plant's status and its
    /// trace name it: a letter from `a` to `z` or `A` to `Z`, then such letters, digits, `_` or
    /// `-`, such as `tank-1`. Upper and lower case differ, and no two plants may have the same.
    pub(super) id: String,
    /// The name to show for the plant, such as `"Feed tank"`: text that is not only spaces. It
    /// changes nothing in the simulation. Absent: the `id`.
    pub(super) name: Option<String>,
    /// Notes on the simulated process for the project's readers. It changes nothing in the
    /// simulation. Absent: none.
    pub(super) description: Option<String>,
    /// The model of the process, which sets the keys that `[plants.parameters]` takes and how many
    /// commands, measurements and states the plant has.
    #[schemars(extend("oneOf" = one_of(&values::PLANT_MODEL)))]
    pub(super) model: String,
    /// The program's commands that the plant reads after each scan, in the order of the model's
    /// inputs: one, or for `state_space` and `discrete_state_space` one for each column of `b`.
    /// Each is a `%Q` output or `%M` memory address, such as `%QL0`, or the path of a program
    /// variable without an address, such as `Main.Command` or `GVL_IO.lrPumpCommand`, and holds a
    /// number or a `BOOL`, which the plant reads as 0 or 1, not text. Several plants may read the
    /// same command.
    pub(super) command_sources: Vec<String>,
    /// Where the plant writes its measurements before each scan, in the order of the model's
    /// outputs: one; two for `gravity_tank_cascade` (the two levels) and `robot_joint` (the angle,
    /// then the speed); or for the state-space models one for each row of `c`. Each is a `%I`
    /// input address, such as `%IL0`; the path of a program variable without an address, which
    /// the program must only read; or `pid:` and the path of a `PID` of the Control library, such
    /// as `pid:Main.TIC101`, which then gets the measurement in place of the one that the program
    /// passes it. A `BOOL` target takes 0 as `FALSE` and 1 as `TRUE`, and any other value faults
    /// the plant. No other plant or coupling, nor a joint while physics is on, may write a target
    /// that overlaps one of these, as `%IW2` overlaps `%IL0`.
    pub(super) feedback_targets: Vec<String>,
    /// Where the plant writes the value that its actuator applies, one entry for each command, in
    /// order: `{ address = "%IL8" }` writes that command's applied value, converted back to the
    /// command's units, to that input, and `{}` writes none for it. Absent: none.
    pub(super) actuator_feedback_targets: Option<Vec<ActuatorFeedbackTarget>>,
    /// The plant's fixed step, in simulation milliseconds: at least 1. Absent: the
    /// `plant_step_ms` of `[simulation]`.
    pub(super) step_ms: Option<u64>,
    /// The model's state at the start, one finite number for each state: none for `static_gain`
    /// and `piecewise_linear`; one for `first_order` and `first_order_dead_time` (the output),
    /// `integrator` and `integrator_dead_time` (the output less `output_bias`), and `gravity_tank`
    /// (its level in metres); two for `second_order` (the output less `output_bias`, then its
    /// rate of change), `gravity_tank_cascade` (the two levels) and `robot_joint` (the angle in
    /// radians and the speed in radians per second); and one for each row of `a` for the
    /// state-space models. Absent: all `0`.
    pub(super) initial_state: Option<Vec<f64>>,
    /// The model's input before the program's first command, one finite number for each command,
    /// in the model's units: `input_scale` and `input_offset` do not apply to it. For a delayed
    /// input of `state_space` it is also the value until the delay has passed. Absent: all `0`.
    pub(super) initial_input: Option<Vec<f64>>,
    /// The factor by which each command is multiplied on its way into the model, one finite number
    /// for each command: the model's input is `input_scale` × command + `input_offset`. Absent:
    /// all `1`.
    pub(super) input_scale: Option<Vec<f64>>,
    /// The amount added to each command on its way into the model, one finite number for each
    /// command: the model's input is `input_scale` × command + `input_offset`. Absent: all `0`.
    pub(super) input_offset: Option<Vec<f64>>,
    /// The factor by which each measurement is multiplied on its way to its feedback target, one
    /// finite number for each target: the value written is `output_scale` × measurement +
    /// `output_offset`. Absent: all `1`.
    pub(super) output_scale: Option<Vec<f64>>,
    /// The amount added to each measurement on its way to its feedback target, one finite number
    /// for each target: the value written is `output_scale` × measurement + `output_offset`.
    /// Absent: all `0`.
    pub(super) output_offset: Option<Vec<f64>>,
    /// The parameters of the plant's model: only the keys that its `model` takes, and a key of
    /// another model is refused. The table is needed also when all its keys are left out.
    pub(super) parameters: PlantParametersSection,
    /// `false` switches the plant off: it reads no command, writes no feedback, advances no state
    /// and does not make the simulation run, and a `[[plant_events]]` entry for it is refused.
    /// Absent: `true`.
    pub(super) enabled: Option<bool>,
    /// The actuator between the command and the model's input, for a plant with one command: its
    /// limits and rate limits, deadband, stiction, lag, characteristic and kind. Not together with
    /// `[[plants.actuators]]`. Absent: none, so the command reaches the model as it is.
    pub(super) actuator: Option<ActuatorSection>,
    /// One actuator for each command, in order, each with the settings of `[plants.actuator]`.
    /// Not together with `[plants.actuator]`. Absent: none, so the commands reach the model as
    /// they are.
    pub(super) actuators: Option<Vec<ActuatorSection>>,
    /// Effects that make the plant imperfect, as a real process is: noise, drift, quantisation,
    /// dropouts and changing parameters, each on an input, a state, a measurement or a parameter,
    /// drawn from the simulation's `seed`. Absent: none.
    #[serde(default)]
    pub(super) uncertainties: Vec<UncertaintySection>,
    /// The ranges within which the model holds, in its own units: a model input, state or output
    /// outside them faults the plant and undoes its step. An output is checked before any sensor
    /// bias, measurement effect and `output_scale`. It is evidence for the simulation, not a
    /// safety interlock. Absent: no range.
    pub(super) validity: Option<ValiditySection>,
}

/// `[plants.parameters]`: the parameters of a plant's model. Each key belongs to the models that
/// its description names, and a key of another model is refused.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct PlantParametersSection {
    /// The process gain: the change of the output for each unit of input, or for `integrator` and
    /// `integrator_dead_time` the rise of the output per second for each unit of input. A finite
    /// number, for `static_gain`, `first_order`, `first_order_dead_time`, `integrator`,
    /// `integrator_dead_time` and `second_order`. Absent: `1`.
    pub(super) gain: Option<f64>,
    /// The time constant in seconds: how long the output takes to cover about 63 % of a step of
    /// the input. Above 0; `first_order` and `first_order_dead_time` need it.
    pub(super) time_constant_s: Option<f64>,
    /// The input's offset: subtracted from the input before the gain acts on it. A finite number,
    /// for `static_gain`, `first_order`, `first_order_dead_time`, `integrator`,
    /// `integrator_dead_time` and `second_order`. Absent: `0`.
    pub(super) input_bias: Option<f64>,
    /// The output's offset: added to what the gain makes of the input. A finite number, for
    /// `static_gain`, `first_order`, `first_order_dead_time`, `integrator`,
    /// `integrator_dead_time` and `second_order`. Absent: `0`.
    pub(super) output_bias: Option<f64>,
    /// The lowest value of the integrator's state: a finite number, not above `state_maximum`, to
    /// which a lower state is raised at the end of each plant step, such as the level 0 of an
    /// empty tank. `initial_state` may not lie below it. For `integrator`. Absent: no lower
    /// limit.
    pub(super) state_minimum: Option<f64>,
    /// The highest value of the integrator's state: a finite number, not below `state_minimum`, to
    /// which a higher state is lowered at the end of each plant step, such as the level of a full
    /// tank. `initial_state` may not lie above it. For `integrator`. Absent: no upper limit.
    pub(super) state_maximum: Option<f64>,
    /// The curve's inputs: at least two finite numbers, each larger than the one before.
    /// `piecewise_linear` needs it, with as many `output_points`.
    pub(super) input_points: Option<Vec<f64>>,
    /// The curve's output at each of `input_points`: as many finite numbers. Between two points
    /// the output follows a straight line; below the first and above the last it holds the
    /// nearest end. `piecewise_linear` needs it.
    pub(super) output_points: Option<Vec<f64>>,
    /// The natural frequency in radians per second, at which the process would oscillate without
    /// damping. Above 0; `second_order` needs it.
    pub(super) natural_frequency_rad_s: Option<f64>,
    /// The damping ratio: 0 oscillates without end, below 1 overshoots, 1 rises fastest without
    /// overshoot, and above 1 rises slower still. At least 0; `second_order` needs it.
    pub(super) damping_ratio: Option<f64>,
    /// The state matrix A, row by row: one row for each state, each with one finite number for
    /// each state, such as `[[-0.2]]`. In `state_space` the states change as dx/dt = A·x + B·u;
    /// in `discrete_state_space` each step gives the next states, A·x + B·u. `state_space` and
    /// `discrete_state_space` need it.
    pub(super) a: Option<Vec<Vec<f64>>>,
    /// The input matrix B, row by row: one row for each state, each with one finite number for
    /// each command. `state_space` and `discrete_state_space` need it.
    pub(super) b: Option<Vec<Vec<f64>>>,
    /// The output matrix C, row by row: one row for each feedback target, each with one finite
    /// number for each state; the outputs are y = C·x + D·u. `state_space` and
    /// `discrete_state_space` need it.
    pub(super) c: Option<Vec<Vec<f64>>>,
    /// The feedthrough matrix D, row by row: one row for each feedback target, each with one
    /// finite number for each command, such as `[[0.0]]`. `state_space` and
    /// `discrete_state_space` need it.
    pub(super) d: Option<Vec<Vec<f64>>>,
    /// The transport delay of each command of a `state_space` plant, in seconds: one finite number
    /// of at least 0 for each command, not rounded to whole steps. Until a command's delay has
    /// passed, its value in `initial_input` applies. The delays, each in plant steps rounded up,
    /// may come to at most 100000 less 3 for each command: at a step of 100 ms, 4999.7 s for
    /// each of two commands, or 9999.4 s for one. Only for `state_space`. Absent: no delay.
    pub(super) input_delays_s: Option<Vec<f64>>,
    /// The dead time in seconds before a command reaches the model: a finite number of at least 0,
    /// not rounded to whole steps, and at most 99997 plant steps, so 9999.7 s at a step of 100 ms.
    /// `integrator_dead_time` needs it; for `first_order_dead_time` absent means `0`.
    pub(super) dead_time_s: Option<f64>,
    /// The longest dead time in seconds that the model holds commands for, so that a
    /// `set_parameter` event or a `parameter` uncertainty may raise `dead_time_s` up to it while
    /// the plant runs: a finite number, not below `dead_time_s`. A longer effective dead time
    /// faults the plant. It counts toward the at most 99997 plant steps in place of `dead_time_s`.
    /// For `first_order_dead_time` and `integrator_dead_time`. Absent: the longest dead time that
    /// the file sets, in `dead_time_s` or in a `set_parameter` event.
    pub(super) dead_time_max_s: Option<f64>,
    /// The input that the model sees until the first command has passed the dead time: a finite
    /// number. `integrator_dead_time` needs it; for `first_order_dead_time` absent means
    /// `input_bias`.
    pub(super) initial_delayed_input: Option<f64>,
    /// The tank's cross-section in square metres, which both tanks of `gravity_tank_cascade`
    /// have. Above 0; `gravity_tank` and `gravity_tank_cascade` need it.
    pub(super) area_m2: Option<f64>,
    /// How freely a tank drains: its outflow in cubic metres per second is this times the square
    /// root of its level in metres. At least 0, and both outlets of `gravity_tank_cascade` have
    /// it; `gravity_tank` and `gravity_tank_cascade` need it.
    pub(super) outflow_coefficient_m2_sqrt_m_per_s: Option<f64>,
    /// The joint's moment of inertia in kilogram square metres. Above 0; `robot_joint` needs it.
    pub(super) inertia_kg_m2: Option<f64>,
    /// The torque of gravity on the joint in newton metres at an angle of 90°: at an angle θ it
    /// pulls with this times sin θ. At least 0, for `robot_joint`. Absent: `0`.
    pub(super) gravity_torque_nm: Option<f64>,
    /// The viscous friction in newton metres per radian per second: a torque against the motion
    /// of this times the speed. At least 0, for `robot_joint`. Absent: `0`.
    pub(super) viscous_friction_nm_s_per_rad: Option<f64>,
    /// The Coulomb friction in newton metres: a constant torque against the motion, which builds
    /// up from standstill over `friction_smoothing_rad_s`. At least 0, for `robot_joint`. Absent:
    /// `0`.
    pub(super) coulomb_friction_nm: Option<f64>,
    /// The speed in radians per second over which the Coulomb friction builds up from standstill,
    /// so that the joint's friction is defined at rest. Above 0; `robot_joint` needs it.
    pub(super) friction_smoothing_rad_s: Option<f64>,
}

impl PlantParametersSection {
    pub(super) fn validate_for_model(&self, model: &str) -> Result<(), RuntimeError> {
        let allowed: &[&str] = match model {
            "static_gain" => &["gain", "input_bias", "output_bias"],
            "integrator" => &[
                "gain",
                "input_bias",
                "output_bias",
                "state_minimum",
                "state_maximum",
            ],
            "integrator_dead_time" => &[
                "gain",
                "input_bias",
                "output_bias",
                "dead_time_s",
                "dead_time_max_s",
                "initial_delayed_input",
            ],
            "first_order" => &["gain", "time_constant_s", "input_bias", "output_bias"],
            "first_order_dead_time" => &[
                "gain",
                "time_constant_s",
                "input_bias",
                "output_bias",
                "dead_time_s",
                "dead_time_max_s",
                "initial_delayed_input",
            ],
            "piecewise_linear" => &["input_points", "output_points"],
            "second_order" => &[
                "gain",
                "natural_frequency_rad_s",
                "damping_ratio",
                "input_bias",
                "output_bias",
            ],
            "state_space" => &["a", "b", "c", "d", "input_delays_s"],
            "discrete_state_space" => &["a", "b", "c", "d"],
            "gravity_tank" | "gravity_tank_cascade" => {
                &["area_m2", "outflow_coefficient_m2_sqrt_m_per_s"]
            }
            "robot_joint" => &[
                "inertia_kg_m2",
                "gravity_torque_nm",
                "viscous_friction_nm_s_per_rad",
                "coulomb_friction_nm",
                "friction_smoothing_rad_s",
            ],
            _ => return Ok(()),
        };
        let present = [
            ("gain", self.gain.is_some()),
            ("time_constant_s", self.time_constant_s.is_some()),
            ("input_bias", self.input_bias.is_some()),
            ("output_bias", self.output_bias.is_some()),
            ("state_minimum", self.state_minimum.is_some()),
            ("state_maximum", self.state_maximum.is_some()),
            ("input_points", self.input_points.is_some()),
            ("output_points", self.output_points.is_some()),
            (
                "natural_frequency_rad_s",
                self.natural_frequency_rad_s.is_some(),
            ),
            ("damping_ratio", self.damping_ratio.is_some()),
            ("a", self.a.is_some()),
            ("b", self.b.is_some()),
            ("c", self.c.is_some()),
            ("d", self.d.is_some()),
            ("input_delays_s", self.input_delays_s.is_some()),
            ("dead_time_s", self.dead_time_s.is_some()),
            ("dead_time_max_s", self.dead_time_max_s.is_some()),
            (
                "initial_delayed_input",
                self.initial_delayed_input.is_some(),
            ),
            ("area_m2", self.area_m2.is_some()),
            (
                "outflow_coefficient_m2_sqrt_m_per_s",
                self.outflow_coefficient_m2_sqrt_m_per_s.is_some(),
            ),
            ("inertia_kg_m2", self.inertia_kg_m2.is_some()),
            ("gravity_torque_nm", self.gravity_torque_nm.is_some()),
            (
                "viscous_friction_nm_s_per_rad",
                self.viscous_friction_nm_s_per_rad.is_some(),
            ),
            ("coulomb_friction_nm", self.coulomb_friction_nm.is_some()),
            (
                "friction_smoothing_rad_s",
                self.friction_smoothing_rad_s.is_some(),
            ),
        ];
        if let Some((field, _)) = present
            .into_iter()
            .find(|(field, is_present)| *is_present && !allowed.contains(field))
        {
            return invalid(format!(
                "plants.parameters.{field} does not belong to model '{model}'"
            ));
        }
        Ok(())
    }

    /// The bounds of an `integrator`'s state (specification 46 §7.4): each finite where it is
    /// given, and the minimum not above the maximum.
    pub(super) fn integrator_bounds(&self) -> Result<(Option<f64>, Option<f64>), RuntimeError> {
        let minimum = self
            .state_minimum
            .map(|value| finite("plants.parameters.state_minimum", value))
            .transpose()?;
        let maximum = self
            .state_maximum
            .map(|value| finite("plants.parameters.state_maximum", value))
            .transpose()?;
        if let (Some(minimum), Some(maximum)) = (minimum, maximum)
            && minimum > maximum
        {
            return invalid(format!(
                "plants.parameters.state_minimum {minimum} must not exceed state_maximum {maximum}"
            ));
        }
        Ok((minimum, maximum))
    }

    /// The longest dead time of a delayed model whose dead time is `dead_time_s` (specification 46
    /// §7.3): `dead_time_max_s` where the file gives it, finite and not below `dead_time_s`, else
    /// `dead_time_s`, which the plant's `set_parameter` events raise once they are read.
    pub(super) fn dead_time_maximum(&self, dead_time_s: f64) -> Result<f64, RuntimeError> {
        let Some(maximum) = self.dead_time_max_s else {
            return Ok(dead_time_s);
        };
        let maximum = finite("plants.parameters.dead_time_max_s", maximum)?;
        if maximum < dead_time_s {
            return invalid(format!(
                "plants.parameters.dead_time_max_s {maximum} must not be below dead_time_s {dead_time_s}"
            ));
        }
        Ok(maximum)
    }
}

/// Refuses the first state of a plant `id` whose integrator holds its state within `minimum` and
/// `maximum` when it lies outside them (specification 46 §7.4).
pub(super) fn check_initial_state_within(
    id: &str,
    state: f64,
    minimum: Option<f64>,
    maximum: Option<f64>,
) -> Result<(), RuntimeError> {
    if let Some(minimum) = minimum.filter(|minimum| state < *minimum) {
        return invalid(format!(
            "plant '{id}': initial_state [{state}] lies below parameters.state_minimum {minimum}"
        ));
    }
    if let Some(maximum) = maximum.filter(|maximum| state > *maximum) {
        return invalid(format!(
            "plant '{id}': initial_state [{state}] lies above parameters.state_maximum {maximum}"
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "section_tests.rs"]
mod tests;
