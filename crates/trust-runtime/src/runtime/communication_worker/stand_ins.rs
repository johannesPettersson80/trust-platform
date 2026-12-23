//! Operations that the tests of the communication worker, of its supervision and of the scan loop
//! hold and release.

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use trust_plc_abi::kernel::{LibEntry, StandIn};
use trust_runtime_core::native::library_code::{Idle, LibraryCode};

use super::{CommunicationWorker, HostCode, HostMonotonicClock, OperationWorker};
use crate::CompiledRuntime;

/// How long a test waits for what must happen, on a loaded machine too.
pub(crate) const SOON: Duration = Duration::from_secs(20);

/// Waits until `condition` holds; `what` names it when it does not.
pub(crate) fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + SOON;
    while !condition() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Where the calls of an operation wait until their test opens it.
pub(crate) struct Gate {
    /// How many calls came, and whether they may pass.
    state: Mutex<(u32, bool)>,
    changed: Condvar,
}

impl Gate {
    pub(crate) const fn closed() -> Self {
        Self {
            state: Mutex::new((0, false)),
            changed: Condvar::new(),
        }
    }

    /// One call of the operation. It gives up after three times [`SOON`], so that a failed test does
    /// not keep the process.
    pub(crate) fn pass(&self) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        state.0 += 1;
        drop(
            self.changed
                .wait_timeout_while(state, SOON * 3, |(_, open)| !*open),
        );
    }

    pub(crate) fn open(&self) {
        self.state.lock().expect("the gate").1 = true;
        self.changed.notify_all();
    }

    pub(crate) fn calls(&self) -> u32 {
        self.state.lock().expect("the gate").0
    }

    /// Waits until the operation was called.
    pub(crate) fn wait_for_a_call(&self) {
        wait_until("the operation is called", || self.calls() > 0);
    }
}

/// The operation `$name`, whose calls wait at the gate `$gate` and always leave work.
macro_rules! gated {
    ($name:ident, $gate:ident) => {
        static $gate: crate::runtime::communication_worker::stand_ins::Gate =
            crate::runtime::communication_worker::stand_ins::Gate::closed();

        struct $name;

        impl trust_plc_abi::kernel::StandIn for $name {
            fn call(cx: &mut trust_plc_abi::library::LibCx) -> u32 {
                $gate.pass();
                cx.more = 1;
                0
            }
        }
    };
}
pub(crate) use gated;

/// Has `worker` run the operation `S`, named `name`, as the exchange point of a program would.
pub(crate) fn lend<S: StandIn>(
    worker: &CommunicationWorker,
    name: &str,
) -> Box<dyn OperationWorker> {
    let mut program = serving(worker, &[name]);
    program.run(library(&[LibEntry::standing_in::<S>()]));
    program
}

/// Library code with `operations`, whose Stop does nothing.
pub(crate) fn library(operations: &[LibEntry]) -> LibraryCode {
    LibraryCode::of_operations(operations, LibEntry::standing_in::<Idle>())
}

/// `worker` for the operations of a program that a message calls `names`.
fn serving(worker: &CommunicationWorker, names: &[&str]) -> Box<dyn OperationWorker> {
    let names = names.iter().map(|&name| name.into()).collect();
    worker
        .serving(HostCode::empty().0, HostMonotonicClock::default(), names)
        .expect("the worker starts")
}

/// Gives the program of `runtime` library code that stands in for its own, with `operations`, which a
/// message calls `names`, and the Stop `stop`.
pub(crate) fn install(
    runtime: &mut CompiledRuntime,
    operations: &[LibEntry],
    names: &[&str],
    stop: LibEntry,
) {
    let worker = serving(runtime.communication_worker(), names);
    runtime.set_library_for_test(LibraryCode::of_operations(operations, stop), worker);
}
