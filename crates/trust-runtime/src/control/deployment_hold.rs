//! The runtime's deployment hold (specification 34 §11.2, "The deployment hold"), which the control
//! requests and the web interface's deployment and rollback share. The rule is
//! `trust_runtime_services::loading::deployment_hold`; this keeps the one hold of a runtime and the
//! clock it is measured on, which a restart of the program does not set back.

use std::sync::{Arc, Mutex, PoisonError};

use trust_runtime_core::ports::{MonotonicClock, MonotonicInstant};
use trust_runtime_services::loading::deployment_hold::DeploymentHold;

use crate::metrics::HostMonotonicClock;

/// The deployment hold of a runtime with the clock it is measured on. Its clones share the hold, as
/// the clones of a [`ControlState`](super::ControlState) that serve one runtime do.
#[derive(Debug, Clone, Default)]
pub struct DeploymentHoldHandle {
    hold: Arc<Mutex<DeploymentHold>>,
    clock: HostMonotonicClock,
}

impl DeploymentHoldHandle {
    /// Runs `use_hold` on the hold with a reading of its clock. The hold is plain data that every
    /// step leaves whole, so a lock that a panicking thread poisoned still holds a valid hold.
    pub fn with<R>(&self, use_hold: impl FnOnce(&mut DeploymentHold, MonotonicInstant) -> R) -> R {
        let mut hold = self.hold.lock().unwrap_or_else(PoisonError::into_inner);
        use_hold(&mut hold, self.clock.now())
    }
}
