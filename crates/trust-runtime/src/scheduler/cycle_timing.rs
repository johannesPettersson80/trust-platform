//! Cycle timing of a resource loop (specification 46, §6.1): the wall-clock cycle grid and, in simulation,
//! the schedule every runtime shares (`trust_runtime_services::simulation::SimulationSchedule`).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use trust_runtime_services::simulation::{ScheduledCycle, SimulationSchedule};

use crate::metrics::RuntimeMetrics;
use crate::value::Duration;

use super::simulation_clock::SimulationSpeed;

/// Identifies each simulated resource in the achieved-speed report of its metrics.
static NEXT_SOURCE_ID: AtomicU64 = AtomicU64::new(1);

/// Where one cycle sits in time: the process time it sees and, in simulation, its place on the schedule.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CycleSlot {
    pub(crate) process_time: Duration,
    scheduled: Option<ScheduledCycle>,
}

/// Simulation time of one resource: its schedule at the shared speed, and the achieved speed reported to
/// control.status (specification 46, §6.1).
#[derive(Debug)]
struct SimulationClock {
    source: u64,
    speed: SimulationSpeed,
    schedule: SimulationSchedule,
    metrics: Option<Arc<Mutex<RuntimeMetrics>>>,
}

impl SimulationClock {
    fn new(speed: SimulationSpeed, metrics: Option<Arc<Mutex<RuntimeMetrics>>>) -> Self {
        Self {
            source: NEXT_SOURCE_ID.fetch_add(1, Ordering::Relaxed),
            speed,
            schedule: SimulationSchedule::default(),
            metrics,
        }
    }

    fn scale(&self) -> u32 {
        self.speed.get()
    }

    fn publish(&self, achieved: Option<f64>) {
        let Some(metrics) = self.metrics.as_ref() else {
            return;
        };
        if let Ok(mut guard) = metrics.lock() {
            guard.set_simulation_achieved_time_scale(self.source, achieved);
        }
    }
}

impl Drop for SimulationClock {
    fn drop(&mut self) {
        self.publish(None);
    }
}

/// Timing of a resource loop. On the wall clock, process time is the program's time. In simulation, each
/// executed cycle advances simulation time by one interval, and the cycles follow the shared schedule
/// (specification 46, §6.1).
#[derive(Debug, Default)]
pub(crate) struct CycleTiming {
    simulation: Option<SimulationClock>,
}

impl CycleTiming {
    /// Timing of a resource whose process time follows the wall clock.
    pub(crate) fn wall_clock() -> Self {
        Self::default()
    }

    /// Timing of a resource on simulation time at the shared `speed`. With `metrics`, the achieved speed is
    /// reported to control.status.
    pub(crate) fn simulated(
        speed: SimulationSpeed,
        metrics: Option<Arc<Mutex<RuntimeMetrics>>>,
    ) -> Self {
        Self {
            simulation: Some(SimulationClock::new(speed, metrics)),
        }
    }

    /// The speed the loop paces with: the simulation speed, or 1 on the wall clock.
    pub(crate) fn scale(&self) -> u32 {
        self.simulation.as_ref().map_or(1, SimulationClock::scale)
    }

    /// The shared simulation speed, when the resource runs on simulation time.
    pub(crate) fn simulation_speed(&self) -> Option<SimulationSpeed> {
        self.simulation
            .as_ref()
            .map(|simulation| simulation.speed.clone())
    }

    /// The process time a restarted runtime continues from (specification 46, §6.1 item 4).
    pub(crate) fn restart_time(&self, wall: Duration) -> Duration {
        match self.simulation.as_ref() {
            Some(simulation) => Duration::from_nanos(simulation.schedule.time()),
            None => wall,
        }
    }

    /// Restarts the schedule at the next cycle and measures the achieved speed afresh, as after a pause or a
    /// restart (specification 46, §6.1 items 3 and 4). Has no effect on the wall clock.
    pub(crate) fn restart_schedule(&mut self) {
        if let Some(simulation) = self.simulation.as_mut() {
            simulation.schedule.restart();
            simulation.publish(None);
        }
    }

    /// Starts a cycle at `wall`, the program's time on the scheduler clock, with the cycle interval `interval`.
    pub(crate) fn begin_cycle(&mut self, wall: Duration, interval: Duration) -> CycleSlot {
        let Some(simulation) = self.simulation.as_mut() else {
            return CycleSlot {
                process_time: wall,
                scheduled: None,
            };
        };
        let speed = simulation.scale();
        let cycle = simulation
            .schedule
            .begin(wall.as_nanos(), interval.as_nanos(), speed);
        simulation.publish(cycle.achieved);
        CycleSlot {
            process_time: Duration::from_nanos(cycle.time),
            scheduled: Some(cycle),
        }
    }

    /// Records the slot of the cycle that ran and returns the program time at which the next cycle is due, in
    /// simulation; none on the wall clock.
    pub(crate) fn finish_cycle(&mut self, slot: CycleSlot) -> Option<Duration> {
        let simulation = self.simulation.as_mut()?;
        let due = simulation.schedule.finish(slot.scheduled?);
        Some(Duration::from_nanos(due))
    }
}
