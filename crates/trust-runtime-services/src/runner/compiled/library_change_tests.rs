//! An online change of a program with library code (specification 44 NX-29 and NX-32), with the program
//! of `library_program`: on the loop of a device, what becomes of its operation, of the fault of one and
//! of the request; and what a computer's worker is asked.

use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use std::sync::Arc;

use base64::prelude::{Engine, BASE64_STANDARD};
use serde_json::{json, Value as Json};
use trust_plc_abi::kernel::WITHOUT_DEBUGGER;
use trust_plc_abi::library::reason::{DEADLINE, FIRST};
use trust_runtime_core::cycle::CycleHooks;
use trust_runtime_core::native::library_code::Unwatched;
use trust_runtime_core::native::variables::CompiledVariables;
use trust_runtime_core::native::KERNEL_FUNCTIONS;
use trust_runtime_core::retain::RestartMode;
use trust_runtime_core::value::{Duration, Value};

use super::lifecycle_tests::{exchange_faults, status, Device, DIVIDED};
use super::operation_tests::{operated, Cycle, Worker, AGAIN_AFTER_4_MS};
use super::tests::{started, Drivers};
use super::trace_tests::reply;
use super::CompiledCycle;
use crate::loading::reload::ReloadImage;
use crate::loading::select::Booted;
use crate::protocol::refused::Refused;
use crate::runner::cycle::ResourceCycle;
use crate::runner::{Candidate, DeviceLiveValues, Loaded, ProgramLoader};
use crate::tests::library_program::{
    image, image_of, program, ASKS, DIVISION_BY_ZERO, OPERATION_FAULTS,
};
use crate::tests::runner_platform::TestPlatform;
use crate::tests::runner_ports::ms;

/// A device's loader that changes the running program to an upload's, whose `Limit` is 0 again, as in a
/// program that was repaired.
struct Changes;

impl ProgramLoader<TestPlatform, Cycle<'static>> for Changes {
    fn room(&self) -> usize {
        0
    }

    fn load(
        &mut self,
        _: &mut TestPlatform,
        _: Booted,
        _: RestartMode,
        _: usize,
    ) -> Result<Loaded<Cycle<'static>>, String> {
        Err("this device has no program store".into())
    }

    fn prepare_change(
        &mut self,
        _: &mut TestPlatform,
        running: &mut Cycle<'static>,
        upload: ReloadImage,
    ) -> Result<Candidate<Cycle<'static>>, Refused> {
        let program = program(upload.bytes.leak(), &KERNEL_FUNCTIONS);
        let mut cycle = CompiledCycle::candidate(program, Drivers::default(), running);
        let report = cycle
            .take_values(running, &Unwatched)
            .map_err(|error| error.to_string())?;
        let limit = Value::USInt(0);
        let written = cycle.program_mut().write_named("Main.Client.Limit", &limit);
        assert_eq!(written, Ok(()));
        let live = DeviceLiveValues::empty();
        live.set_generation(cycle.generation());
        Ok(Candidate {
            cycle,
            live,
            events: report.events,
            faults: report.faults,
        })
    }

    fn commit_change(
        &mut self,
        platform: &mut TestPlatform,
        running: &mut Cycle<'static>,
        candidate: &mut Candidate<Cycle<'static>>,
    ) {
        running.hand_over_to(&mut candidate.cycle);
        platform.live_values = candidate.live.clone();
    }
}

/// The device of the lifecycle's tests, which takes an online change.
fn device() -> Device<'static> {
    let mut device = Device::new(image().leak(), 0);
    device.runner = device.runner.with_program_loader(Changes, None);
    device
}

/// The online change to the program of `image`.
fn change_to(image: &[u8]) -> Json {
    let bytes = BASE64_STANDARD.encode(image);
    json!({"type": "bytecode.reload", "params": {"bytes": bytes}})
}

/// The refusal of the change by the family of the program's block, for the reason `why`.
fn refused(why: &str) -> Json {
    let family = "the family 'sockets' of the library 'Comm'";
    json!([
        "invalid config '",
        family,
        " refuses the change: ",
        why,
        "'"
    ]
    .concat())
}

/// NX-29: an online change keeps the connections of a block that goes on: no Stop comes, and the block's
/// operation runs at once, with reason bit 3, and then at its own deadlines. The running program's never
/// runs again. Worked by hand: an operation that asks for a call every 4 ms runs at 0, 4 and 8 ms, the
/// change takes the boundary at 10 ms, and the next deadlines are at 14 and 18 ms. Catches a change that
/// closes the connections of the machine, a new program whose connections nobody serves, and an operation
/// of the replaced program, at 12 ms, that still serves them too.
#[test]
fn an_online_change_goes_on_with_the_operations() {
    let mut device = device();
    ASKS.set(AGAIN_AFTER_4_MS);

    let changed = device.after(&[(5, change_to(&image()))], 19);

    assert_eq!(changed, status("running", None, &[]));
    assert_eq!(reply(&device.replies, 3)["ok"], json!(true));
    let before = [(FIRST, 0), (DEADLINE, 4), (DEADLINE, 8)];
    let after = [(FIRST, 10), (DEADLINE, 14), (DEADLINE, 18)];
    assert_eq!(operated(), [before, after].concat());
    assert!(device.stops.borrow().is_empty());
}

/// NX-29 and specification 52 RC-24: a change that the library code refuses is answered with the family
/// and the reason, and the running program's operation goes on at its own deadlines. Worked by hand as
/// above: after 8 ms come 12 and 16 ms. Catches a refusal that nobody can act on, and connections that a
/// refused change interrupts.
#[test]
fn a_change_that_the_library_code_refuses_leaves_its_operations_running() {
    let mut device = device();
    ASKS.set(AGAIN_AFTER_4_MS);

    let running = device.after(&[(5, change_to(&image_of("sockets", 2)))], 18);

    assert_eq!(running, status("running", None, &[]));
    let why = "it does not convert its state from the version 1 to the version 2";
    assert_eq!(reply(&device.replies, 3)["error"], refused(why));
    let deadlines = [4, 8, 12, 16].map(|at| (DEADLINE, at));
    assert_eq!(operated(), [&[(FIRST, 0)][..], &deadlines].concat());
    assert!(device.stops.borrow().is_empty());
}

/// NX-29: what the running program's families staged for a change goes with its refusal. Here another
/// family serves the block of the changed program, so that the running one's block ends and its family
/// stops, with a fault. Worked by hand: the queue has 24 bytes, the removal of the block's link takes 16,
/// and so does the state of the link that each exchange stages. Catches a refused change that reports the
/// link of a block as gone, and one after which a queue has no room for the next scan.
#[test]
fn a_refused_change_leaves_nothing_staged() {
    let mut device = Device::new(image().leak(), DIVISION_BY_ZERO);
    device.runner = device.runner.with_program_loader(Changes, None);

    let running = device.after(&[(5, change_to(&image_of("links", 1)))], 15);

    let why = "its Stop ended with 'division by zero'";
    assert_eq!(reply(&device.replies, 3)["error"], refused(why));
    assert_eq!(running, status("running", None, &[]));
}

/// NX-32 and NX-29: the fault that an operation of the running program ended with refuses the change, and
/// is the program's at its next exchange point, in the scan at 10 ms. Catches a change that hides the
/// fault of the program that it replaces.
#[test]
fn an_operations_fault_refuses_a_change_and_is_the_programs() {
    let mut device = device();
    OPERATION_FAULTS.set(true);

    let faulted = device.after(&[(5, change_to(&image()))], 15);

    let why = "its operation ended with 'division by zero'";
    assert_eq!(reply(&device.replies, 3)["error"], refused(why));
    assert_eq!(faulted, status("faulted", DIVIDED, &["operation"]));
}

/// NX-32 with specification 11 §6.6: a program that has faulted is repaired by an online change, also
/// when an operation ended with a fault after it, which is an event. Worked by hand: the exchange at 10 ms
/// divides by zero; the operation, which runs on every 4 ms, does so at 12 ms; the change is asked for at
/// 15 ms. The entries of both faults name no part, as their program runs no more. Catches a faulted
/// machine that no change can repair, and a fault that reaches no log.
#[test]
fn a_change_repairs_a_faulted_program_whose_operation_faulted_too() {
    let mut device = device();
    ASKS.set(AGAIN_AFTER_4_MS);
    device.wait.at(ms(11), || OPERATION_FAULTS.set(true));
    device.wait.at(ms(13), || OPERATION_FAULTS.set(false));

    let requests = [(2, exchange_faults()), (15, change_to(&image()))];
    let repaired = device.after(&requests, 30);

    assert_eq!(reply(&device.replies, 4)["ok"], json!(true));
    assert_eq!(repaired, status("running", None, &["", ""]));
}

/// The observer of a cycle that nobody watches.
struct Unobserved;

impl CycleHooks for Unobserved {}

/// NX-27 and NX-29: a computer's worker rests while a change is prepared, and gets the operations again
/// when it is refused. At the swap the new program's worker gets the new program's, and the replaced
/// program's nothing more. Catches an operation that writes the state while the change copies it,
/// connections that nobody serves after a refusal, and those of a new program that wait for its first
/// scan.
#[test]
fn a_worker_rests_while_a_change_is_prepared() {
    let [bytes, other, same] = [image(), image_of("sockets", 2), image()];
    let (mut running, _, _) = started(program(&bytes, &WITHOUT_DEBUGGER), Vec::new());
    let worker = || {
        let worker = Worker::default();
        let asked = Arc::clone(&worker.asked);
        let asked = move || core::mem::take(&mut *asked.lock().expect("the notes"));
        (worker, asked)
    };
    let (of_running, asked) = worker();
    running.set_operation_worker(Box::new(of_running));
    let scanned = running.run_scan(Duration::ZERO, None, &mut Unobserved);
    assert_eq!((scanned, asked()), (Ok(()), vec!["run"]));
    let candidate = |running: &_, bytes| {
        CompiledCycle::candidate(
            program(bytes, &WITHOUT_DEBUGGER),
            Drivers::default(),
            running,
        )
    };

    let mut refused = candidate(&running, &other);
    assert!(refused.take_values(&mut running, &Unwatched).is_err());
    assert_eq!(asked(), ["quiesce", "run"]);

    let mut changed = candidate(&running, &same);
    let (of_changed, asked_after) = worker();
    changed.set_operation_worker(Box::new(of_changed));
    assert!(changed.take_values(&mut running, &Unwatched).is_ok());
    assert_eq!((asked(), asked_after()), (vec!["quiesce"], vec![]));
    running.hand_over_to(&mut changed);
    drop(running);
    assert_eq!((asked(), asked_after()), (vec![], vec!["run"]));
}
