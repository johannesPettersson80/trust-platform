//! The speed of a running simulation (specification 46, §6.1 items 2 and 5). The permitted speeds, their
//! messages and the achieved speed are rules every runtime shares, in `trust_runtime_services::simulation`.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

pub use trust_runtime_services::simulation::{
    simulation_warning, time_scale_not_whole_message, validate_time_scale, AchievedSpeedWindow,
    SIMULATION_TIME_SCALE_MAX, SIMULATION_TIME_SCALE_MIN,
};

/// The speed of a running simulation. The resource loop reads it before every cycle, and `config.set` changes it.
#[derive(Debug, Clone)]
pub struct SimulationSpeed {
    scale: Arc<AtomicU32>,
}

impl SimulationSpeed {
    /// Creates a speed. Zero is raised to 1; callers check the permitted range with [`validate_time_scale`].
    #[must_use]
    pub fn new(scale: u32) -> Self {
        Self {
            scale: Arc::new(AtomicU32::new(scale.max(1))),
        }
    }

    /// The speed in force now.
    #[must_use]
    pub fn get(&self) -> u32 {
        self.scale.load(Ordering::SeqCst).max(1)
    }

    /// Changes the speed. It applies from the next cycle and never moves simulation time.
    pub fn set(&self, scale: u32) {
        self.scale.store(scale.max(1), Ordering::SeqCst);
    }
}
