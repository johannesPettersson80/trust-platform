//! The rules of a simulation that every runtime applies (specification 46 §6.1; specification 35, A2.4
//! and B9.2): the schedule of a simulated resource, the permitted speeds and their messages, the achieved
//! speed over the recent cycles, the drivers that touch no real I/O, and the speed facts a status answer
//! reports.

use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;

mod schedule;

pub use schedule::{paced_interval, ScheduledCycle, SimulationSchedule, WAIT_FLOOR_NANOS};

#[cfg(test)]
#[path = "simulation_tests.rs"]
mod tests;

/// Lowest permitted simulation speed (specification 46, §6.1 item 2).
pub const SIMULATION_TIME_SCALE_MIN: u32 = 1;
/// Highest permitted simulation speed (specification 46, §6.1 item 2).
pub const SIMULATION_TIME_SCALE_MAX: u32 = 100;

/// Wall time over which the achieved speed is measured (specification 46, §6.1 item 3).
const ACHIEVED_SPEED_WINDOW_NANOS: i64 = 5_000_000_000;
/// Wall time that must be measured before an achieved speed is reported (specification 46, §6.1 item 3).
const ACHIEVED_SPEED_MIN_SPAN_NANOS: i64 = 1_000_000_000;

/// Checks a simulation speed against the permitted range.
///
/// # Errors
///
/// A value outside 1 through 100 returns a message that names the value and the range.
pub fn validate_time_scale(value: i64) -> Result<u32, String> {
    match u32::try_from(value) {
        Ok(scale) if (SIMULATION_TIME_SCALE_MIN..=SIMULATION_TIME_SCALE_MAX).contains(&scale) => {
            Ok(scale)
        }
        _ => Err(format!(
            "must be >= {SIMULATION_TIME_SCALE_MIN} and <= {SIMULATION_TIME_SCALE_MAX}, got {value}"
        )),
    }
}

/// The message for a speed that is not a whole number, such as `2.5`. The message names the range.
#[must_use]
pub fn time_scale_not_whole_message(got: impl core::fmt::Display) -> String {
    format!(
        "must be a whole number >= {SIMULATION_TIME_SCALE_MIN} and <= {SIMULATION_TIME_SCALE_MAX}, got {got}"
    )
}

/// The warning shown while simulation mode runs at `time_scale`.
#[must_use]
pub fn simulation_warning(time_scale: u32) -> String {
    format!(
        "Simulation mode active (time scale x{}). Not for live hardware.",
        time_scale.max(1)
    )
}

/// True when a configured I/O driver touches no real I/O: the simulated drivers and `none`, which
/// attaches nothing. Every other enabled driver is physical (specification 46, §6.1 item 5;
/// specification 35, A2.4). Every runtime and the VS Code simulator decide simulation with this one
/// rule.
#[must_use]
pub fn is_nonphysical_driver(name: &str) -> bool {
    leaves_the_image_alone(name) || name.trim().eq_ignore_ascii_case("loopback")
}

/// True for the names of a driver that leaves the process image alone, so that a runtime needs
/// nothing to carry it out: `simulated`, by any of its names, whose inputs keep the values that are
/// written to them (specification 11 §6.5), and `none`, which attaches nothing. `loopback` is not
/// among them: it copies the outputs to the inputs.
#[must_use]
pub fn leaves_the_image_alone(name: &str) -> bool {
    ["simulated", "sim", "noop", "none"]
        .iter()
        .any(|alone| name.trim().eq_ignore_ascii_case(alone))
}

/// Simulation time advanced per unit of wall time over the recent cycles (specification 46, §6.1 item 3).
///
/// Each executed cycle records its wall-clock start and its simulation time. The window keeps the last five
/// seconds of wall time, or everything since the last [`clear`](Self::clear) when that is shorter.
#[derive(Debug, Default)]
pub struct AchievedSpeedWindow {
    samples: VecDeque<(i64, i64)>,
}

impl AchievedSpeedWindow {
    /// Forgets the samples, so the next measurement starts with the next cycle.
    pub fn clear(&mut self) {
        self.samples.clear();
    }

    /// Records one cycle start and returns the achieved speed, or `None` until one second of wall time is measured.
    #[allow(clippy::cast_precision_loss)] // Spans within the five-second window lie far below 2^53 ns.
    pub fn record(&mut self, wall_nanos: i64, simulation_nanos: i64) -> Option<f64> {
        self.samples.push_back((wall_nanos, simulation_nanos));
        let oldest_kept = wall_nanos.saturating_sub(ACHIEVED_SPEED_WINDOW_NANOS);
        while self.samples.len() > 1
            && self
                .samples
                .front()
                .is_some_and(|(wall, _)| *wall < oldest_kept)
        {
            self.samples.pop_front();
        }
        let (first_wall, first_simulation) = *self.samples.front()?;
        let wall_span = wall_nanos.saturating_sub(first_wall);
        if wall_span < ACHIEVED_SPEED_MIN_SPAN_NANOS {
            return None;
        }
        let simulation_span = simulation_nanos.saturating_sub(first_simulation);
        Some(simulation_span as f64 / wall_span as f64)
    }
}

/// The multiplication sign of the speed words (U+00D7).
const TIMES: char = '\u{D7}';

/// The achieved speed is behind when it is below this share of the configured speed (B9.2).
const BEHIND_SHARE: f64 = 0.95;

/// The facts of a status answer about the simulated target and its speed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeedFacts {
    /// Simulation is enabled and every attached I/O is simulated (A2.4). Anything else is physical.
    pub simulated: bool,
    /// The configured speed, when it is above 1x (B9.2); `None` at 1x and without simulation.
    pub configured: Option<u32>,
    /// The achieved speed, rounded down to one decimal, when it is behind the configured speed (B9.2); `None` otherwise.
    pub achieved_behind: Option<String>,
}

impl SpeedFacts {
    /// Whether the achieved speed is behind the configured one (B9.2).
    #[must_use]
    pub fn speed_behind(&self) -> bool {
        self.achieved_behind.is_some()
    }

    /// The speed words after the simulation's name (B9.2): "" at 1x, "×N" above 1x, and "×A of ×N" when the achieved speed A is behind.
    #[must_use]
    pub fn speed_text(&self) -> String {
        match (self.configured, &self.achieved_behind) {
            (None, _) => String::new(),
            (Some(configured), None) => format!("{TIMES}{configured}"),
            (Some(configured), Some(achieved)) => {
                format!("{TIMES}{achieved} of {TIMES}{configured}")
            }
        }
    }
}

/// The facts of a status answer, from the runtime's own state: whether simulation is enabled, whether every attached I/O is
/// simulated, the configured speed and the achieved speed (`None` until it is measured). Without simulation, and for a configured
/// speed of 0, the speed is 1 (specification 46, §6.1, item 5).
#[must_use]
pub fn speed_facts(
    enabled: bool,
    only_io: bool,
    configured: u32,
    achieved: Option<f64>,
) -> SpeedFacts {
    let configured = if enabled && configured > 0 {
        configured
    } else {
        1
    };
    let achieved = achieved.filter(|speed| enabled && speed.is_finite() && *speed > 0.0);
    let behind = configured > 1
        && achieved.is_some_and(|speed| speed < f64::from(configured) * BEHIND_SHARE);
    SpeedFacts {
        simulated: enabled && only_io,
        configured: (configured > 1).then_some(configured),
        achieved_behind: achieved.filter(|_| behind).map(format_speed),
    }
}

/// One decimal place, rounded down, so a shown achieved speed is never at or above the threshold it is behind (B9.2). A whole
/// speed has no decimal place. The speed is positive, so the conversion's truncation toward zero rounds it down.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // A speed behind a configured one of at most 100 is a small positive number.
fn format_speed(speed: f64) -> String {
    let tenths = (speed * 10.0 + 1e-9) as u64;
    if tenths.is_multiple_of(10) {
        format!("{}", tenths / 10)
    } else {
        format!("{}.{}", tenths / 10, tenths % 10)
    }
}
