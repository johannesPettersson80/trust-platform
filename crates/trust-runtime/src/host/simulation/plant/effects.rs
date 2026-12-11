//! Physical command-path effects applied before a plant model.

use schemars::JsonSchema;
use serde::Deserialize;

use crate::error::RuntimeError;

#[derive(Debug, Clone)]
pub(super) struct ActuatorConfig {
    minimum: f64,
    maximum: f64,
    rate_up_per_s: f64,
    rate_down_per_s: f64,
    deadband: f64,
    stiction_band: f64,
    slip_jump: f64,
    characteristic_exponent: f64,
    lag_s: f64,
    initial_applied: f64,
    switching: bool,
    minimum_on_s: f64,
    minimum_off_s: f64,
}

/// `[plants.actuator]`, or one entry of `[[plants.actuators]]`: the device between a command and
/// the model's input, such as a valve, a drive or a heater (specification 46 §3.4 and §8). It
/// works in the model's units, on the command after `input_scale` and `input_offset`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ActuatorSection {
    /// The lowest value that the actuator applies: a finite number, not above `maximum`, to which
    /// a lower command is raised. An `on-off` actuator needs it, as its off level. Absent: no
    /// lower limit.
    minimum: Option<f64>,
    /// The highest value that the actuator applies: a finite number, not below `minimum`, to which
    /// a higher command is lowered. An `on-off` actuator needs it, as its on level. Absent: no
    /// upper limit.
    maximum: Option<f64>,
    /// How fast the actuator may rise, in the model's units per second: at least 0, where 0 keeps
    /// it from rising. Absent: no limit.
    rate_up_per_s: Option<f64>,
    /// How fast the actuator may fall, in the model's units per second: at least 0, where 0 keeps
    /// it from falling. Absent: no limit.
    rate_down_per_s: Option<f64>,
    /// The change of the command that the actuator ignores: while the command is no more than
    /// this away from the last command that the actuator took, it keeps that one. At least 0.
    /// Absent: `0`.
    deadband: Option<f64>,
    /// Static friction: the actuator holds its position while the command is no more than this
    /// away from it, then breaks away and moves to the command, where it sticks again. At least
    /// 0, where 0 is no friction. Absent: `0`.
    stiction_band: Option<f64>,
    /// How far the actuator jumps toward the command in the step in which it breaks away from its
    /// static friction (`stiction_band`), never past the command: at least 0 and at most
    /// `stiction_band`. Absent: `0`.
    slip_jump: Option<f64>,
    /// The installed characteristic from the actuator's position z, from 0 at `minimum` to 1 at
    /// `maximum`, to the value it applies, `minimum` + (`maximum` − `minimum`) × z^exponent:
    /// above 0, where 1 is linear, above 1 applies less at a small opening, and below 1 opens
    /// quickly. Any value but 1 needs a finite `minimum` below a finite `maximum`. Absent: `1`.
    characteristic_exponent: Option<f64>,
    /// The time constant of the actuator's lag, in seconds: its position follows the rate-limited
    /// command as a first-order lag. At least 0, where 0 is no lag. Absent: `0`.
    lag_s: Option<f64>,
    /// Where the actuator starts: a finite number within `minimum` and `maximum`, and for an
    /// `on-off` actuator one of the two. Absent: the command's `initial_input`.
    initial_applied: Option<f64>,
    /// `"continuous"` follows the command; `"on-off"` switches between `minimum` and `maximum`:
    /// a command at or above their midpoint asks for `maximum` and a lower one for `minimum`, and
    /// the actuator changes level only after it has held `maximum` for `minimum_on_s` or
    /// `minimum` for `minimum_off_s`. Absent: `"continuous"`.
    kind: Option<String>,
    /// For an `on-off` actuator, the least time in seconds that it stays at `maximum`, from its
    /// switch there or from the start, before it may switch to `minimum`, such as a compressor's
    /// least run time: at least 0. A `continuous` actuator takes only 0. Absent: `0`.
    minimum_on_s: Option<f64>,
    /// For an `on-off` actuator, the least time in seconds that it stays at `minimum`, from its
    /// switch there or from the start, before it may switch to `maximum`, such as a compressor's
    /// restart delay: at least 0. A `continuous` actuator takes only 0. Absent: `0`.
    minimum_off_s: Option<f64>,
}

impl ActuatorSection {
    pub(super) fn into_config(
        self,
        default_initial_applied: f64,
    ) -> Result<ActuatorConfig, RuntimeError> {
        let minimum = finite("plants.actuator.minimum", self.minimum.unwrap_or(f64::MIN))?;
        let maximum = finite("plants.actuator.maximum", self.maximum.unwrap_or(f64::MAX))?;
        let rate_up_per_s = nonnegative(
            "plants.actuator.rate_up_per_s",
            self.rate_up_per_s.unwrap_or(f64::MAX),
        )?;
        let rate_down_per_s = nonnegative(
            "plants.actuator.rate_down_per_s",
            self.rate_down_per_s.unwrap_or(f64::MAX),
        )?;
        let deadband = nonnegative("plants.actuator.deadband", self.deadband.unwrap_or(0.0))?;
        let stiction_band = nonnegative(
            "plants.actuator.stiction_band",
            self.stiction_band.unwrap_or(0.0),
        )?;
        let slip_jump = nonnegative("plants.actuator.slip_jump", self.slip_jump.unwrap_or(0.0))?;
        let characteristic_exponent = finite(
            "plants.actuator.characteristic_exponent",
            self.characteristic_exponent.unwrap_or(1.0),
        )?;
        let lag_s = nonnegative("plants.actuator.lag_s", self.lag_s.unwrap_or(0.0))?;
        let initial_applied = finite(
            "plants.actuator.initial_applied",
            self.initial_applied.unwrap_or(default_initial_applied),
        )?;
        if minimum > maximum {
            return invalid("plants.actuator.minimum must not exceed maximum");
        }
        // An absent bound reads as `f64::MIN` or `f64::MAX`, which are finite: a characteristic and
        // the on-off levels need both bounds given and a finite span between them.
        let bounded = self.minimum.is_some()
            && self.maximum.is_some()
            && minimum < maximum
            && (maximum - minimum).is_finite();
        if slip_jump > stiction_band {
            return invalid("plants.actuator.slip_jump must not exceed stiction_band");
        }
        if characteristic_exponent <= 0.0 {
            return invalid("plants.actuator.characteristic_exponent must be > 0");
        }
        if characteristic_exponent != 1.0 && !bounded {
            return invalid(
                "plants.actuator non-linear characteristic requires finite minimum < maximum",
            );
        }
        if !(minimum..=maximum).contains(&initial_applied) {
            return invalid("plants.actuator.initial_applied must be within saturation limits");
        }
        let switching = match self.kind.as_deref().unwrap_or("continuous") {
            "continuous" => false,
            "on-off" => true,
            _ => return invalid("plants.actuator.kind must be continuous or on-off"),
        };
        let minimum_on_s = nonnegative(
            "plants.actuator.minimum_on_s",
            self.minimum_on_s.unwrap_or(0.0),
        )?;
        let minimum_off_s = nonnegative(
            "plants.actuator.minimum_off_s",
            self.minimum_off_s.unwrap_or(0.0),
        )?;
        if switching && (!bounded || (initial_applied != minimum && initial_applied != maximum)) {
            return invalid(
                "on-off actuator requires distinct finite levels and an initial applied level",
            );
        }
        if !switching && (minimum_on_s != 0.0 || minimum_off_s != 0.0) {
            return invalid("on/off dwell belongs to a switching actuator");
        }
        Ok(ActuatorConfig {
            minimum,
            maximum,
            rate_up_per_s,
            rate_down_per_s,
            deadband,
            stiction_band,
            slip_jump,
            characteristic_exponent,
            lag_s,
            initial_applied,
            switching,
            minimum_on_s,
            minimum_off_s,
        })
    }
}

#[derive(Debug, Clone)]
pub(super) struct ActuatorState {
    config: ActuatorConfig,
    accepted_command: f64,
    position: f64,
    applied: f64,
    stuck: bool,
    saturation_active: bool,
    slew_limit_active: bool,
    deadband_active: bool,
    stiction_active: bool,
    sliding: bool,
    switch_high: bool,
    dwell_s: f64,
}

impl ActuatorState {
    pub(super) fn new(config: ActuatorConfig) -> Self {
        let initial = config.initial_applied;
        let applied = config.map_position(initial);
        let switch_high = initial == config.maximum;
        Self {
            config,
            accepted_command: initial,
            position: initial,
            applied,
            stuck: false,
            saturation_active: false,
            slew_limit_active: false,
            deadband_active: false,
            stiction_active: false,
            sliding: false,
            switch_high,
            dwell_s: 0.0,
        }
    }

    pub(super) fn initial_applied(&self) -> f64 {
        self.current_applied()
    }

    pub(super) fn current_applied(&self) -> f64 {
        self.applied
    }

    pub(super) fn advance(&mut self, command: f64, step_s: f64) -> f64 {
        if self.stuck {
            self.stiction_active = false;
            return self.applied;
        }
        let command = if self.config.switching {
            self.dwell_s = (self.dwell_s + step_s).min(f64::MAX);
            let requested_high =
                command >= self.config.minimum + (self.config.maximum - self.config.minimum) * 0.5;
            let required_dwell = if self.switch_high {
                self.config.minimum_on_s
            } else {
                self.config.minimum_off_s
            };
            if requested_high != self.switch_high && self.dwell_s >= required_dwell {
                self.switch_high = requested_high;
                self.dwell_s = 0.0;
            }
            if self.switch_high {
                self.config.maximum
            } else {
                self.config.minimum
            }
        } else {
            command
        };
        let command_delta = (command - self.accepted_command).abs();
        self.deadband_active = command_delta > 0.0 && command_delta <= self.config.deadband;
        if command_delta > self.config.deadband {
            self.accepted_command = command;
        }

        self.saturation_active = self.accepted_command < self.config.minimum
            || self.accepted_command > self.config.maximum;
        let saturated = self
            .accepted_command
            .clamp(self.config.minimum, self.config.maximum);
        let change = saturated - self.position;
        if self.config.stiction_band > 0.0 && !self.sliding {
            if change.abs() <= self.config.stiction_band {
                self.stiction_active = change != 0.0;
                self.slew_limit_active = false;
                return self.applied;
            }
            self.stiction_active = false;
            self.sliding = true;
            if self.config.slip_jump > 0.0 {
                self.position += change.signum() * self.config.slip_jump.min(change.abs());
                self.applied = self.config.map_position(self.position);
                return self.applied;
            }
        } else {
            self.stiction_active = false;
        }
        self.slew_limit_active = if change >= 0.0 {
            change > self.config.rate_up_per_s * step_s
        } else {
            -change > self.config.rate_down_per_s * step_s
        };
        let limited_change = if change >= 0.0 {
            change.min(self.config.rate_up_per_s * step_s)
        } else {
            change.max(-self.config.rate_down_per_s * step_s)
        };
        let slew_limited = self.position + limited_change;

        // Exact lag discretisation avoids a step-size-dependent stability limit.
        if self.config.lag_s == 0.0 {
            self.position = slew_limited;
        } else {
            let response = 1.0 - (-step_s / self.config.lag_s).exp();
            self.position += response * (slew_limited - self.position);
        }
        let remaining = saturated - self.position;
        let settled_tolerance = self.config.stiction_band.mul_add(1.0e-6, 1.0e-12);
        if remaining.abs() <= settled_tolerance {
            self.position = saturated;
            self.sliding = false;
        }
        self.applied = self.config.map_position(self.position);
        self.applied
    }

    pub(super) fn stick(&mut self) {
        self.stuck = true;
    }

    pub(super) fn release(&mut self) {
        self.stuck = false;
    }

    pub(super) fn status(&self) -> super::super::ActuatorStatus {
        super::super::ActuatorStatus {
            position: self.position,
            applied: self.applied,
            saturation_active: self.saturation_active,
            slew_limit_active: self.slew_limit_active,
            deadband_active: self.deadband_active,
            stiction_active: self.stiction_active,
            stuck: self.stuck,
        }
    }
}

impl ActuatorConfig {
    pub(super) fn initial_applied(&self) -> f64 {
        self.map_position(self.initial_applied)
    }

    fn map_position(&self, position: f64) -> f64 {
        if self.characteristic_exponent == 1.0 {
            return position;
        }
        let span = self.maximum - self.minimum;
        let normalized = ((position - self.minimum) / span).clamp(0.0, 1.0);
        self.minimum + span * normalized.powf(self.characteristic_exponent)
    }
}

fn finite(name: &str, value: f64) -> Result<f64, RuntimeError> {
    if !value.is_finite() {
        return invalid(format!("{name} must be finite"));
    }
    Ok(value)
}

fn nonnegative(name: &str, value: f64) -> Result<f64, RuntimeError> {
    let value = finite(name, value)?;
    if value < 0.0 {
        return invalid(format!("{name} must be >= 0"));
    }
    Ok(value)
}

fn invalid<T>(message: impl Into<String>) -> Result<T, RuntimeError> {
    Err(RuntimeError::InvalidConfig(message.into().into()))
}

/// Ordered per-input actuator ownership; the scalar spelling remains compatible.
pub(super) fn configured_actuators(
    scalar: Option<ActuatorSection>,
    channels: Option<Vec<ActuatorSection>>,
    initial: &[f64],
) -> Result<Vec<ActuatorConfig>, RuntimeError> {
    if scalar.is_some() && channels.is_some() {
        return invalid("declare plants.actuator or plants.actuators, not both");
    }
    let sections = match (scalar, channels) {
        (Some(section), None) if initial.len() == 1 => vec![section],
        (Some(_), None) => return invalid("plants.actuator requires a scalar-input model"),
        (None, Some(sections)) if sections.len() == initial.len() => sections,
        (None, Some(_)) => return invalid("plants.actuators must match the ordered input count"),
        (None, None) => (0..initial.len())
            .map(|_| ActuatorSection::default())
            .collect(),
        (Some(_), Some(_)) => unreachable!("exclusive forms checked above"),
    };
    sections
        .into_iter()
        .zip(initial)
        .map(|(section, initial)| section.into_config(*initial))
        .collect()
}

#[cfg(test)]
#[path = "actuator_tests.rs"]
mod actuator_tests;
