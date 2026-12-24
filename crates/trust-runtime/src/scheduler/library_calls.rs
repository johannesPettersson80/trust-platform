//! The watchdog of the calls of library code that the scan thread makes outside a cycle, at a stop, at a
//! restart and at an online change (specification 44 NX-33): each has a deadline of its own, which the
//! hang supervisor checks as it checks a cycle's.

use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration as StdDuration, Instant};

use trust_runtime_core::fault::FaultSite;
use trust_runtime_core::native::library_code::CallWatch;

use super::supervisor::ScanSupervision;
use super::{Clock, ResourceRunner};
use crate::error::RuntimeError;
use crate::value::Duration;

/// The scan thread's calls of library code at one stop, restart or online change.
pub(super) struct LibraryCalls {
    /// None for a runner without a thread of its own, which nothing supervises.
    supervision: Option<Arc<ScanSupervision>>,
    /// The longest that a call may take; none with the watchdog disabled.
    timeout: Option<Duration>,
    /// The debugger's holds until now: none comes while these calls run.
    held: StdDuration,
    started: Cell<Option<Instant>>,
    declared_hung: Cell<bool>,
}

impl LibraryCalls {
    /// Whether the supervisor declared the scan thread hung in one of the calls, which returned after
    /// all.
    pub(super) fn declared_hung(&self) -> bool {
        self.declared_hung.get()
    }
}

impl CallWatch for LibraryCalls {
    fn call_starts(&self) {
        let now = Instant::now();
        self.started.set(Some(now));
        if let (Some(supervision), Some(timeout)) = (&self.supervision, self.timeout) {
            supervision.publish(now, timeout, self.held);
        }
    }

    fn call_returned(&self) -> bool {
        if let Some(supervision) = &self.supervision
            && supervision.withdraw()
        {
            self.declared_hung.set(true);
        }
        let timeout = self.timeout.map(|timeout| timeout.as_nanos());
        self.started
            .take()
            .zip(timeout)
            .is_some_and(|(started, timeout)| {
                started.elapsed().as_nanos() > u128::try_from(timeout).unwrap_or(0)
            })
    }
}

impl<C: Clock + Clone> ResourceRunner<C> {
    /// The watch of the calls of library code at a stop, a restart or an online change that begins now.
    pub(super) fn library_calls(&self) -> LibraryCalls {
        let watchdog = self.runtime.watchdog_policy();
        LibraryCalls {
            supervision: self.supervision.clone(),
            timeout: watchdog.enabled.then_some(watchdog.timeout),
            held: self.runtime.debug_watchdog_pause_elapsed(),
            started: Cell::new(None),
            declared_hung: Cell::new(false),
        }
    }

    /// Changes the running program online to that of the image `bytes`: the change's result, and the
    /// watchdog's fault when a call of library code that prepared it hung ([`Self::late_change`]).
    pub(super) fn change_program(
        &mut self,
        bytes: &[u8],
    ) -> (Result<(), RuntimeError>, Option<RuntimeError>) {
        let calls = self.library_calls();
        let changed = self.runtime.apply_online_change_watched(bytes, &calls);
        (changed, self.late_change(&calls))
    }

    /// The watchdog's fault of an online change, one of whose `calls` of library code returned only after
    /// the supervisor had declared the thread hung. The change was refused then, and the watchdog's action
    /// applies to the program that runs on. The fault is judged and latched here, before a command that
    /// follows could change the action (specification 11 §6.6); a program that has faulted keeps its own.
    pub(super) fn late_change(&mut self, calls: &LibraryCalls) -> Option<RuntimeError> {
        (calls.declared_hung() && !self.runtime.faulted()).then(|| {
            self.runtime
                .fault_in_cycle(RuntimeError::WatchdogTimeout, FaultSite::None)
        })
    }
}
