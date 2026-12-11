//! Validated, time-ordered scenario actions for plant instances.

use schemars::JsonSchema;
use serde::Deserialize;

use crate::error::RuntimeError;

#[derive(Debug, Clone)]
pub(super) struct PlantEventConfig {
    pub(super) at_nanos: i64,
    pub(super) action: PlantEventAction,
}

#[derive(Debug, Clone)]
pub(super) enum PlantEventAction {
    SetState { channel: usize, value: f64 },
    AddState { channel: usize, value: f64 },
    SetParameter { parameter: String, value: f64 },
    SetSensorBias { channel: usize, value: f64 },
    StickActuator,
    ReleaseActuator,
    ResetPlant,
}

impl PlantEventAction {
    pub(super) fn kind(&self) -> &'static str {
        match self {
            Self::SetState { .. } => "set_state",
            Self::AddState { .. } => "add_state",
            Self::SetParameter { .. } => "set_parameter",
            Self::SetSensorBias { .. } => "set_sensor_bias",
            Self::StickActuator => "stick_actuator",
            Self::ReleaseActuator => "release_actuator",
            Self::ResetPlant => "reset_plant",
        }
    }
}

/// One `[[plant_events]]` entry: a change of one plant at a set simulation time.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlantEventSection {
    /// When the event happens, in simulation milliseconds from the start: a whole number. It acts
    /// before the first plant step that ends at or after this time, so with a step of 100 ms
    /// `at_ms = 50` acts on the step from 0 to 100 ms. Events at the same time act in file order.
    pub(super) at_ms: u64,
    /// The `id` of the plant that the event changes, which must be switched on.
    pub(super) plant: String,
    /// What the event does: `set_state` sets the state `channel` to `value`, and `add_state` adds
    /// `value` to it; `set_parameter` sets the parameter `parameter` to `value`; `set_sensor_bias`
    /// sets the bias of the measurement `channel` to `value`, in the model's units: it is added
    /// to the model's output after `[plants.validity]` has checked it, and before the
    /// measurement's effects and `output_scale`; `stick_actuator` holds the actuator of a plant
    /// with one command where it is, and `release_actuator` frees it; `reset_plant` restores the
    /// plant's initial state, actuator, delays and random values and undoes its earlier
    /// `set_parameter` and `set_sensor_bias` events, but not the time.
    kind: String,
    /// The state, for `set_state` and `add_state`, or the measurement, for `set_sensor_bias`, that
    /// the event changes, counted from 0. The other kinds take none.
    channel: Option<usize>,
    /// The new value, or for `add_state` the amount added: a finite number. `set_state`,
    /// `add_state`, `set_parameter` and `set_sensor_bias` need it; the other kinds take none. A
    /// parameter's value outside the range that its model allows, such as a `time_constant_s` of
    /// 0, faults the plant when the event acts.
    value: Option<f64>,
    /// The parameter that `set_parameter` changes: the key in `[plants.parameters]` of a single
    /// number that the plant's model takes, such as `gain` or `area_m2`, or one element of a
    /// state-space matrix, such as `a[0,1]` for row 0 and column 1 of `a`, counted from 0 and
    /// without spaces. Not a whole list or matrix. Only `set_parameter` takes it.
    parameter: Option<String>,
}

impl PlantEventSection {
    pub(super) fn into_config(
        self,
        state_count: usize,
        output_count: usize,
        scalar_actuator: bool,
    ) -> Result<PlantEventConfig, RuntimeError> {
        if self.at_ms > (i64::MAX / 1_000_000) as u64 {
            return invalid("plant event at_ms exceeds runtime duration");
        }
        let state_event = |add: bool| -> Result<PlantEventAction, RuntimeError> {
            let channel = self.channel.ok_or_else(|| {
                RuntimeError::InvalidConfig("state event requires channel".into())
            })?;
            if channel >= state_count {
                return invalid("plant event state channel is out of range");
            }
            let value = self
                .value
                .ok_or_else(|| RuntimeError::InvalidConfig("state event requires value".into()))?;
            if !value.is_finite() || self.parameter.is_some() {
                return invalid("state event fields are invalid for its kind");
            }
            Ok(if add {
                PlantEventAction::AddState { channel, value }
            } else {
                PlantEventAction::SetState { channel, value }
            })
        };
        let action = match self.kind.as_str() {
            "set_state" => state_event(false)?,
            "add_state" => state_event(true)?,
            "set_parameter" => {
                if self.channel.is_some() {
                    return invalid("set_parameter must not declare channel");
                }
                PlantEventAction::SetParameter {
                    parameter: self.parameter.ok_or_else(|| {
                        RuntimeError::InvalidConfig("set_parameter requires parameter".into())
                    })?,
                    value: checked_value(self.value, "set_parameter")?,
                }
            }
            "set_sensor_bias" => {
                let channel = self.channel.ok_or_else(|| {
                    RuntimeError::InvalidConfig("set_sensor_bias requires channel".into())
                })?;
                if channel >= output_count || self.parameter.is_some() {
                    return invalid("set_sensor_bias channel is out of range");
                }
                PlantEventAction::SetSensorBias {
                    channel,
                    value: checked_value(self.value, "set_sensor_bias")?,
                }
            }
            "stick_actuator" | "release_actuator" | "reset_plant" => {
                if self.channel.is_some() || self.value.is_some() || self.parameter.is_some() {
                    return invalid(format!("{} accepts no action fields", self.kind));
                }
                match self.kind.as_str() {
                    "stick_actuator" if scalar_actuator => PlantEventAction::StickActuator,
                    "release_actuator" if scalar_actuator => PlantEventAction::ReleaseActuator,
                    "stick_actuator" | "release_actuator" => {
                        return invalid("actuator events require a scalar-input plant");
                    }
                    _ => PlantEventAction::ResetPlant,
                }
            }
            other => return invalid(format!("unsupported plant event kind '{other}'")),
        };
        Ok(PlantEventConfig {
            at_nanos: self.at_ms as i64 * 1_000_000,
            action,
        })
    }
}

fn checked_value(value: Option<f64>, kind: &str) -> Result<f64, RuntimeError> {
    let value = value
        .ok_or_else(|| RuntimeError::InvalidConfig(format!("{kind} requires value").into()))?;
    if !value.is_finite() {
        return invalid(format!("{kind} value must be finite"));
    }
    Ok(value)
}

fn invalid<T>(message: impl Into<String>) -> Result<T, RuntimeError> {
    Err(RuntimeError::InvalidConfig(message.into().into()))
}
