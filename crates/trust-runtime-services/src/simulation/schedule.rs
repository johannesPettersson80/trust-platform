//! The schedule of a simulated resource (specification 46 §6.1): the process time each cycle sees, the wall time
//! the next cycle is due at the speed in force, and the achieved speed. Every runtime paces a simulation with it, so
//! that a computer's resource loop and a device's runner keep one schedule. Times are in nanoseconds: wall time since
//! the program started, and simulation time.

use super::AchievedSpeedWindow;

/// The shortest wait of a simulation's schedule, 2 ms (specification 46 §6.1 item 2): an operating system's wait
/// wakes late by up to about a millisecond, so a shorter wait would cost the pace more time than it waits for.
pub const WAIT_FLOOR_NANOS: i64 = 2_000_000;

/// The wall time between two due cycles at `speed` (specification 46 §6.1 item 2): the cycle interval divided by the
/// speed, at least 1 ns, or 0 for a free-running resource.
#[must_use]
pub fn paced_interval(interval_nanos: i64, speed: u32) -> i64 {
    if interval_nanos <= 0 {
        return 0;
    }
    if speed <= 1 {
        return interval_nanos;
    }
    (interval_nanos / i64::from(speed)).max(1)
}

/// The start of a cycle on the schedule: its due time while the cycle starts within `tolerance` of it, so that a
/// wait that wakes late costs no speed; otherwise `wall`, which restarts the schedule from the cycle's own start
/// and never runs extra cycles to recover lost wall time (specification 46 §6.1 item 2).
fn scheduled_start(due: Option<i64>, wall: i64, tolerance: i64) -> i64 {
    match due {
        Some(due) if wall <= due.saturating_add(tolerance) => due,
        _ => wall,
    }
}

/// The schedule of one simulated resource (specification 46 §6.1).
#[derive(Debug, Default)]
pub struct SimulationSchedule {
    /// The wall time the next cycle is due; none restarts the schedule at the next cycle.
    due: Option<i64>,
    /// The speed the schedule runs at; another speed restarts it.
    speed: Option<u32>,
    /// The simulation time the next cycle sees; for a free-running resource, its time at its last cycle.
    time: i64,
    /// A free-running resource's last cycle: its wall time and the speed in force. None after a pause or a restart,
    /// whose wall time adds no simulation time.
    free_run: Option<(i64, u32)>,
    window: AchievedSpeedWindow,
}

/// Where one cycle sits in time, from [`SimulationSchedule::begin`].
#[derive(Debug, Clone, Copy)]
pub struct ScheduledCycle {
    /// The simulation time the cycle sees, its process time.
    pub time: i64,
    /// The achieved speed (specification 46 §6.1 item 3), or none before one second of wall time is measured.
    pub achieved: Option<f64>,
    /// The cycle's start on the schedule.
    start: i64,
    /// The wall time from this cycle's start to the next cycle's due time.
    pace: i64,
}

impl SimulationSchedule {
    /// Begins a cycle that starts `wall` into the program's wall time, for a resource of cycle interval `interval`
    /// at `speed`.
    ///
    /// Simulation time advances by exactly one cycle interval per cycle, and a free-running resource's (interval
    /// 0) by the wall time since its last cycle times the speed in force then (item 1). A change of speed applies
    /// from this cycle: the schedule and the measurement restart here, and simulation time does not move (items 4
    /// and 5).
    pub fn begin(&mut self, wall: i64, interval: i64, speed: u32) -> ScheduledCycle {
        if self
            .speed
            .replace(speed)
            .is_some_and(|scheduled| scheduled != speed)
        {
            self.due = None;
            self.window.clear();
        }
        let pace = paced_interval(interval, speed);
        let start = scheduled_start(self.due, wall, pace.max(WAIT_FLOOR_NANOS));
        let time = if interval > 0 {
            let time = self.time;
            self.time = time.saturating_add(interval);
            time
        } else {
            if let Some((last, scale)) = self.free_run {
                let elapsed = wall.saturating_sub(last).max(0);
                self.time = self
                    .time
                    .saturating_add(elapsed.saturating_mul(i64::from(scale)));
            }
            self.free_run = Some((wall, speed));
            self.time
        };
        let achieved = self.window.record(wall, time);
        ScheduledCycle {
            time,
            achieved,
            start,
            pace,
        }
    }

    /// Records that `cycle` ran, and returns the wall time the next cycle is due.
    pub fn finish(&mut self, cycle: ScheduledCycle) -> i64 {
        let due = cycle.start.saturating_add(cycle.pace);
        self.due = Some(due);
        due
    }

    /// Restarts the schedule and the measurement at the next cycle, as a pause, a resume and a restart do
    /// (specification 46 §6.1 item 4): the wall time until that cycle adds no simulation time.
    pub fn restart(&mut self) {
        self.due = None;
        self.free_run = None;
        self.window.clear();
    }

    /// The simulation time the next cycle sees, from which a restarted program continues (specification 46 §6.1
    /// item 4).
    #[must_use]
    pub fn time(&self) -> i64 {
        self.time
    }
}
