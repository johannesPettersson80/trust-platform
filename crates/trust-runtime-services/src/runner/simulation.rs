//! A program on simulation time (specification 46 §6.1). A platform that runs the loop's program on
//! simulation time gives the loop its configured speed ([`Runner::enable_simulation`]); the loop then
//! paces its scans by the schedule every runtime shares ([`SimulationSchedule`]), as trust-runtime's
//! resource loop does: one exact step of simulation time per scan, a scan due every cycle interval
//! divided by the speed, the schedule restarted after a pause, a restart or a change of speed, and the
//! achieved speed measured. An enabled I/O driver that touches real I/O leaves the program on
//! simulation time and makes the target physical, which `status` reports (item 5).

use alloc::boxed::Box;
use alloc::string::String;

use trust_runtime_core::ports::{
    ControlLink, MonotonicClock, MonotonicInstant, RunnerWait, TimeSpan,
};
use trust_runtime_core::value;

use super::{span, ResourceCycle, Runner, RunnerPlatform};
use crate::simulation::{
    paced_interval, validate_time_scale, ScheduledCycle, SimulationSchedule, WAIT_FLOOR_NANOS,
};

/// The source under which the loop reports its achieved speed: it runs one resource.
const SOURCE: u64 = 0;

/// The simulation of the loop's program.
pub(super) struct Simulation {
    /// The speed the platform gave, which every start of a program takes (item 5).
    configured: u32,
    schedule: SimulationSchedule,
    /// The place on the schedule of the scan that runs now.
    cycle: Option<ScheduledCycle>,
}

impl<L, W, Y, P, C> Runner<L, W, Y, P, C>
where
    L: ControlLink,
    W: RunnerWait,
    Y: ResourceCycle,
    P: RunnerPlatform,
    C: MonotonicClock + Clone,
{
    /// Runs the loop's program on simulation time at `speed` (specification 46 §6.1), as
    /// trust-runtime runs it with simulation enabled; a platform calls it once, before the loop's
    /// first pass. The program begins on simulation time at zero, as every later start of a program
    /// does, and `config.set` changes the speed until the program stops (items 4 and 5).
    ///
    /// # Errors
    ///
    /// A speed outside 1 to 100, with the message that names the range; the loop then stays on
    /// the wall clock.
    pub fn enable_simulation(&mut self, speed: u32) -> Result<(), String> {
        let configured = validate_time_scale(i64::from(speed))?;
        self.simulation = Some(Box::new(Simulation {
            configured,
            schedule: SimulationSchedule::default(),
            cycle: None,
        }));
        self.begin_simulation();
        Ok(())
    }

    /// A program starts on simulation time at zero and at the configured speed, as a new
    /// trust-runtime process starts it (specification 46 §6.1 item 4; specification 34 STATE-08).
    pub(super) fn begin_simulation(&mut self) {
        let Some(simulation) = self.simulation.as_mut() else {
            return;
        };
        simulation.schedule = SimulationSchedule::default();
        simulation.cycle = None;
        self.shell.config.set_speed(Some(simulation.configured));
        self.shell
            .records
            .record(|metrics| metrics.set_simulation_achieved_time_scale(SOURCE, None));
    }

    /// Restarts the schedule at the next scan and the measurement of the achieved speed, as a
    /// pause, a resume and a restart in place do (item 4): simulation time does not move.
    pub(super) fn restart_simulation(&mut self) {
        let Some(simulation) = self.simulation.as_mut() else {
            return;
        };
        simulation.schedule.restart();
        simulation.cycle = None;
        self.shell
            .records
            .record(|metrics| metrics.set_simulation_achieved_time_scale(SOURCE, None));
    }

    /// The simulation time the next scan sees, on simulation time.
    pub(super) fn simulation_time(&self) -> Option<value::Duration> {
        let simulation = self.simulation.as_ref()?;
        Some(value::Duration::from_nanos(simulation.schedule.time()))
    }

    /// The process time of a scan that starts at `started`, on simulation time: one interval
    /// after the last scan's, or for a free-running program the wall time since its last scan at
    /// the speed in force (item 1). The achieved speed is recorded.
    pub(super) fn begin_simulated_scan(
        &mut self,
        started: MonotonicInstant,
    ) -> Option<value::Duration> {
        let speed = self.shell.config.speed()?;
        let interval = self.cycle.cycle_interval().as_nanos();
        let wall = since(self.program_start, started);
        let simulation = self.simulation.as_mut()?;
        let cycle = simulation.schedule.begin(wall, interval, speed);
        simulation.cycle = Some(cycle);
        self.shell.records.record(|metrics| {
            metrics.set_simulation_achieved_time_scale(SOURCE, cycle.achieved);
        });
        Some(value::Duration::from_nanos(cycle.time))
    }

    /// The boundary after a scan on simulation time: the next scan's due time, or now when it
    /// lies less than the 2 ms wait floor ahead, so that the scans due sooner run back to back
    /// (item 2).
    pub(super) fn next_simulated_boundary(&mut self) -> Option<MonotonicInstant> {
        let simulation = self.simulation.as_mut()?;
        let due = simulation.schedule.finish(simulation.cycle.take()?);
        let deadline = self
            .program_start
            .saturating_add(span(value::Duration::from_nanos(due)));
        let now = self.clock.now();
        let ahead = i64::try_from(deadline.saturating_since(now).as_nanos()).unwrap_or(i64::MAX);
        Some(if ahead < WAIT_FLOOR_NANOS {
            now
        } else {
            deadline
        })
    }

    /// The wait of a paused program on simulation time: one cycle interval divided by the speed,
    /// as trust-runtime's paused resource waits.
    pub(super) fn paused_simulation_wait(&self) -> Option<TimeSpan> {
        self.simulation.as_ref()?;
        let speed = self.shell.config.speed()?;
        let interval = self.cycle.cycle_interval().as_nanos();
        Some(span(value::Duration::from_nanos(paced_interval(
            interval, speed,
        ))))
    }
}

/// The nanoseconds from `start` to `instant`.
fn since(start: MonotonicInstant, instant: MonotonicInstant) -> i64 {
    i64::try_from(instant.saturating_since(start).as_nanos()).unwrap_or(i64::MAX)
}
