//! The end of a program's run on a device (specification 44 NX-29 and NX-32), with the program of
//! `library_program` on the loop: when its library code's Stop is called, what a new run starts with,
//! and which fault of its library code the resource keeps.

use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;
use std::sync::Arc;

use serde_json::{json, Value as Json};
use trust_plc_abi::kernel::{LibEntry, StandIn};
use trust_plc_abi::library::reason::{DEADLINE, FIRST};
use trust_plc_abi::library::LibCx;
use trust_plc_abi::FaultCode;
use trust_runtime_core::io_address::IoAddress;
use trust_runtime_core::native::library_code::{Idle, LibraryCode};
use trust_runtime_core::native::KERNEL_FUNCTIONS;
use trust_runtime_core::value::Value;

use super::operation_tests::{device_of, operated, Cycle, Loop, Worker, AGAIN_AFTER_4_MS};
use super::tests::{started, Driven};
use super::trace_tests::{ask, exchange, reply};
use crate::tests::library_program::{
    image, program, ASKS, AT_STOP, DIVISION_BY_ZERO, INIT_FAULTS, OPERATION_FAULTS,
};
use crate::tests::runner_ports::{ms, TestLink, TestWait};

/// What the Stop found at each of its calls: the milliseconds on the monotonic clock, and the safe
/// output images that the drivers had got.
pub(super) type Stops = Rc<RefCell<Vec<(i64, Vec<Vec<u8>>)>>>;

/// A device whose program switches the lamp `%QX0.1` on in its first scan, at 0 ms, off in the one at
/// 10 ms, and so on. Its safe state switches the lamp off.
pub(super) struct Device<'i> {
    pub(super) runner: Loop<'i>,
    link: TestLink,
    pub(super) wait: TestWait,
    driven: Rc<RefCell<Driven>>,
    pub(super) stops: Stops,
    /// The replies to the requests of [`Self::after`], whose ids are 3, 4 and so on.
    pub(super) replies: Vec<Json>,
}

impl<'i> Device<'i> {
    /// The device before its first pass. Its Stop ends with the fault `code`, or with none for 0.
    pub(super) fn new(bytes: &'i [u8], code: u32) -> Self {
        Self::with(bytes, code, |_| ())
    }

    /// The same whose cycle `prepare` changed.
    fn with(bytes: &'i [u8], code: u32, prepare: impl FnOnce(&mut Cycle<'i>)) -> Self {
        let lamp = IoAddress::parse("%QX0.1").expect("an address");
        let safe_state = vec![(lamp, Value::Bool(false))];
        let (mut cycle, driven, _) = started(program(bytes, &KERNEL_FUNCTIONS), safe_state);
        prepare(&mut cycle);
        let stops = Stops::default();
        let (found, drivers) = (Rc::clone(&stops), Rc::clone(&driven));
        AT_STOP.set(Some(Box::new(move |at| {
            let safe = drivers.borrow().safe.clone();
            found.borrow_mut().push((at / 1_000_000, safe));
            code
        })));
        let (runner, link, wait) = device_of(cycle);
        Self {
            runner,
            link,
            wait,
            driven,
            stops,
            replies: Vec::new(),
        }
    }

    /// Sends each of `requests` at its time in milliseconds and asks at `end` how the resource is.
    pub(super) fn after(&mut self, requests: &[(u64, Json)], end: u64) -> Status {
        let mut requests: Vec<_> = (3..)
            .zip(requests)
            .map(|(id, (at, request))| {
                let mut request = request.clone();
                request["id"] = json!(id);
                (*at, request)
            })
            .collect();
        requests.push((end, json!({"id": 1, "type": "status"})));
        requests.push((end, json!({"id": 2, "type": "faults"})));
        let replies = exchange(&mut self.runner, &self.link, &self.wait, requests);
        let text = |value: &Json| value.as_str().map(ToOwned::to_owned);
        let status = &reply(&replies, 1)["result"];
        let faults = reply(&replies, 2)["result"]["faults"].as_array();
        let mut parts: Vec<_> = faults
            .expect("the fault list")
            .iter()
            .map(|fault| text(&fault["part"]).unwrap_or_default())
            .collect();
        parts.sort();
        let status = Status {
            state: text(&status["state"]).expect("a state"),
            fault: text(&status["fault"]),
            parts,
        };
        self.replies = replies;
        status
    }
}

/// How a resource is: its state, the fault that it keeps, and the part of the library code that each
/// entry of its fault list names, in the order of their names. An entry names it as long as the program
/// that faulted runs (specification 34 MEM-05), so that one of before a restart names none.
#[derive(Debug, PartialEq)]
pub(super) struct Status {
    state: String,
    fault: Option<String>,
    parts: Vec<String>,
}

pub(super) fn status(state: &str, fault: Option<&str>, parts: &[&str]) -> Status {
    Status {
        state: state.to_owned(),
        fault: fault.map(ToOwned::to_owned),
        parts: parts.iter().map(|&part| part.to_owned()).collect(),
    }
}

pub(super) const DIVIDED: Option<&str> = Some("division by zero");

fn shutdown() -> Json {
    json!({"type": "shutdown"})
}

fn restart() -> Json {
    json!({"type": "restart", "params": {"mode": "cold"}})
}

/// The write that makes each exchange from the next scan on end with a division by zero.
pub(super) fn exchange_faults() -> Json {
    let limit = json!({"target": "global:Main.Client.Limit", "value": "150"});
    json!({"type": "set", "params": limit})
}

/// NX-29 with specification 34 STATE-08: a stop makes the outputs safe first and then calls each
/// family's Stop, once, and no operation runs after it. Worked by hand: the `shutdown` at 5 ms takes
/// effect at the boundary at 10 ms, in place of the scan; the operation, which asks for a call every
/// 4 ms, has run at 0, 4 and 8 ms by then; the second `shutdown` finds a program that has stopped.
/// Catches a stop that waits for its connections to close while the outputs still drive the machine, a
/// device whose connections live on after its program, and an operation that opens one again.
#[test]
fn a_stop_makes_the_outputs_safe_before_it_ends_the_library_code() {
    let bytes = image();
    let mut device = Device::new(&bytes, 0);
    ASKS.set(AGAIN_AFTER_4_MS);

    let stopped = device.after(&[(5, shutdown()), (30, shutdown())], 50);

    assert_eq!(stopped, status("stopped", None, &[]));
    assert_eq!(device.driven.borrow().outputs, [[0b10]]);
    assert_eq!(*device.stops.borrow(), [(10, vec![vec![0]])]);
    assert_eq!(operated(), [(FIRST, 0), (DEADLINE, 4), (DEADLINE, 8)]);
}

/// NX-29 and NX-26: a restart ends the program's run, without the safe state of a stop, and the new
/// run's first exchange is the first since the start, so its operation runs again. A program that
/// starts after a stop has ended its run already. Worked by hand: the restart at 5 ms runs at the
/// boundary at 10 ms; the other device stops there and starts at 22 ms, at once. Catches a restarted
/// program whose connections are never opened again, one whose old connections live on, and a Stop of
/// library code whose memory is new.
#[test]
fn a_new_run_starts_its_library_code_afresh() {
    let bytes = image();
    let running = status("running", None, &[]);

    let mut restarted = Device::new(&bytes, 0);
    assert_eq!(restarted.after(&[(5, restart())], 15), running);
    assert_eq!(*restarted.stops.borrow(), [(10, vec![])]);
    assert_eq!(operated(), [(FIRST, 0), (FIRST, 10)]);

    let mut started = Device::new(&bytes, 0);
    let requests = [(5, shutdown()), (22, restart())];
    assert_eq!(started.after(&requests, 25), running);
    assert_eq!(*started.stops.borrow(), [(10, vec![vec![0]])]);
    assert_eq!(operated()[2..], [(FIRST, 0), (FIRST, 22)]);
}

/// NX-28 and NX-29: a restart of a faulted program empties the queue that its last exchange filled
/// before it faulted. Worked by hand: each exchange stages a record of 16 bytes in a queue of 24; the
/// one at 10 ms stages its record and then divides by zero, so nothing takes it out; after the restart
/// at 15 ms the exchanges stage theirs. Catches a queue that a restart leaves as it is, in which the
/// first exchange of the new run finds no room, which the exchange's own check then reports.
#[test]
fn a_restart_after_a_fault_starts_with_an_empty_queue() {
    let bytes = image();
    let mut device = Device::new(&bytes, 0);

    let recovered = device.after(&[(2, exchange_faults()), (15, restart())], 60);

    assert_eq!(recovered, status("running", None, &[""]));
    assert_eq!(device.stops.borrow().len(), 1);
}

/// NX-29 and NX-32: a fault that ended an operation since the last exchange point is the program's,
/// also when a stop comes before the next one: the stopped program keeps it as its root fault. When a
/// restart comes instead, it is logged, and the restart is the recovery from it. Catches a fault that
/// nobody ever hears of, and a stop that it makes fail.
#[test]
fn a_fault_that_an_operation_ended_with_is_the_programs_at_a_stop_and_a_restart() {
    let bytes = image();
    OPERATION_FAULTS.set(true);

    let stopped = Device::new(&bytes, 0).after(&[(5, shutdown())], 15);
    assert_eq!(stopped, status("stopped", DIVIDED, &["operation"]));

    let restarted = Device::new(&bytes, 0).after(&[(5, restart())], 15);
    assert_eq!(restarted, status("running", None, &[""]));
}

/// NX-32 with specification 48 RU-59: such a fault ends the flight recorder's recording, as a scan's
/// does: the fault's trace holds the program's one scan, at 0. The operations of the program that starts
/// again end without a fault, whose trace would take its place. Catches a fault without a trace.
#[test]
fn a_fault_that_a_stop_or_a_restart_decides_has_its_trace() {
    let bytes = image();
    for request in [shutdown(), restart()] {
        OPERATION_FAULTS.set(true);
        let mut device = Device::new(&bytes, 0);
        device.runner.set_flight_recorder(2);
        device.wait.at(ms(5), || OPERATION_FAULTS.set(false));
        device.after(&[(5, request.clone())], 15);

        let read = json!({"id": 9, "type": "trace.read", "params": {"trace": "fault"}});
        let trace = &ask(&mut device.runner, &device.link, &read)["result"];

        let ended = [&trace["state"], &trace["reason"], &trace["cycles"]];
        let expected = [&json!("ended"), &json!("faulted"), &json!(1)];
        assert_eq!(ended, expected, "{request}");
    }
}

/// NX-32 with specification 34 STATE-08: a fault of a Stop is a failure of the stop, which leaves the
/// resource faulted; at a restart, the recovery from it, it is an event and the program runs; and once
/// the program has faulted itself, that root fault stays and the stop succeeds. The Stop's fault is an
/// overflow, the program's a division by zero. Catches a stop that reports success though a connection
/// was left open, a restart that a Stop's fault undoes, and a root fault that a later one replaces.
#[test]
fn a_fault_of_a_stop_fails_the_stop_and_neither_a_restart_nor_a_faulted_programs_stop() {
    let bytes = image();
    let overflows = FaultCode::Overflow as u32;

    let stopped = Device::new(&bytes, overflows).after(&[(5, shutdown())], 15);
    let overflow = Some("arithmetic overflow");
    assert_eq!(stopped, status("faulted", overflow, &["lifecycle"]));

    let restarted = Device::new(&bytes, overflows).after(&[(5, restart())], 15);
    assert_eq!(restarted, status("running", None, &["lifecycle"]));

    let requests = [(2, exchange_faults()), (15, shutdown())];
    let faulted = Device::new(&bytes, overflows).after(&requests, 60);
    let both = ["exchange", "lifecycle"];
    assert_eq!(faulted, status("stopped", DIVIDED, &both));
}

/// NX-26 with specification 11 §6.8.1: a stepped scan runs a stopped program, whose run has ended, and
/// calls no library code. Worked by hand: the scan at 0 ms counts `Count` to 1; the step starts the
/// program cold and scans, so that `Count` is 0, the starting value of `Client.Received`, where an
/// exchange would make it 1. Catches a test step that opens the connections of a stopped machine.
#[test]
fn a_stepped_scan_calls_no_library_code() {
    let bytes = image();
    let mut device = Device::new(&bytes, 0);
    device.after(&[(5, shutdown())], 15);

    let params = json!({"time_ns": 0, "restart": "cold", "watch": ["Main.Count"]});
    let step = json!({"id": 9, "type": "cycle.step", "params": params});
    let stepped = &ask(&mut device.runner, &device.link, &step)["result"];

    let count = &stepped["values"]["Main.Count"];
    assert_eq!(count, &json!({"type": "USINT", "value": 0}), "{stepped}");
    assert_eq!(operated(), [(FIRST, 0)]);
    assert_eq!(device.stops.borrow().len(), 1);
}

/// An operation that divides by zero.
struct Divides;

impl StandIn for Divides {
    fn call(_: &mut LibCx) -> u32 {
        DIVISION_BY_ZERO
    }
}

/// NX-32: of two operations' faults that one exchange point decides, the first is the program's and the
/// second an event. Catches a second fault that reaches no log.
#[test]
fn the_second_operations_fault_is_logged_beside_the_programs() {
    let bytes = image();
    let operations = [LibEntry::standing_in::<Divides>(); 2];
    let library = LibraryCode::of_operations(&operations, LibEntry::standing_in::<Idle>());
    let mut device = Device::with(&bytes, 0, |cycle| cycle.set_library_for_test(library));

    let faulted = device.after(&[], 25);

    // The program's image has one family, so the second one's fault names no part.
    assert_eq!(faulted, status("faulted", DIVIDED, &["", "operation"]));
}

/// NX-27 and NX-29: a restart quiesces a computer's worker before it changes the program. When the
/// restart fails, the worker runs the operations on; once one has succeeded, it gets them at the new
/// run's first exchange point. Worked by hand: the first restart, whose initialization divides by zero,
/// runs at 10 ms and leaves the resource faulted, with that fault in its list, which no part of the
/// library code has caused (specification 11 §6.6); the second, at 15 ms, succeeds. Catches an operation
/// that runs beside the restart, connections that end with a restart that did not happen, and a failed
/// restart that nobody reads about.
#[test]
fn a_restart_quiesces_the_worker_first_and_a_failed_one_lets_it_go_on() {
    let bytes = image();
    let worker = Worker::default();
    let asked = Arc::clone(&worker.asked);
    let mut device = Device::with(&bytes, 0, |cycle| {
        cycle.set_operation_worker(Box::new(worker));
    });
    let taken = move || core::mem::take(&mut *asked.lock().expect("the notes"));

    INIT_FAULTS.set(true);
    let failed = device.after(&[(5, restart())], 15);

    assert_eq!(failed, status("faulted", DIVIDED, &[""]));
    assert_eq!(taken(), ["run", "quiesce", "run"]);
    assert!(device.stops.borrow().is_empty());

    INIT_FAULTS.set(false);
    let restarted = device.after(&[(16, restart())], 60);

    assert_eq!(restarted.state, "running");
    assert_eq!(taken()[..2], ["quiesce", "run"]);
    assert_eq!(device.stops.borrow().len(), 1);
}
