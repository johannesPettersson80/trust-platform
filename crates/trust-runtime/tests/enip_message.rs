//! `Comm.EnipMessage` against a simulated Logix controller on this computer (specification 50 §6,
//! §7, §8 item 2 and §9). Each test takes its expected values from the specification, worked out
//! by hand, and names the rule it holds. A message runs on a thread of its own in real time, so a
//! test runs scans until what it waits for shows, within a deadline.

#[path = "../src/host/enip/fake.rs"]
mod fake;

use std::thread;
use std::time::{Duration, Instant};

use fake::Controller;
use smol_str::SmolStr;
use trust_enip::cause::Cause;
use trust_enip::logix::{code, DataType};
use trust_runtime::debug::{DebugControl, RuntimeEvent};
use trust_runtime::harness::TestHarness;
use trust_runtime::value::Value;
use trust_runtime_core::sockets::{ConnectEntry, SocketAllowList};

const ALARM: &str = include_str!("../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../libraries/comm/src/comm.st");

/// A program that calls one block as the test's variables say.
const PROGRAM: &str = r#"
USING Comm;

PROGRAM Main
VAR
    m : EnipMessage;
    call : BOOL := TRUE;
    execute : BOOL;
    write : BOOL;
    host : STRING[80] := '127.0.0.1';
    port : UINT;
    slot : USINT;
    tag : STRING[120];
    elements : UINT := 1;
    timeout : TIME := T#2s;
    small : BOOL;
    service : EnipService;
    data : ARRAY[0..15] OF BYTE := [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    room : ARRAY[0..3] OF BYTE;
END_VAR
    IF write THEN
        service := EnipService#WriteTag;
    ELSE
        service := EnipService#ReadTag;
    END_IF;
    IF call THEN
        IF small THEN
            m(Execute := execute, Host := host, Port := port, Slot := slot, Service := service,
              Tag := tag, Elements := elements, Timeout := timeout, Data := room);
        ELSE
            m(Execute := execute, Host := host, Port := port, Slot := slot, Service := service,
              Tag := tag, Elements := elements, Timeout := timeout, Data := data);
        END_IF;
    END_IF;
END_PROGRAM
"#;

/// The program, its block allowed what `[runtime.sockets]` connect lists.
struct Plc {
    harness: TestHarness,
}

impl Plc {
    fn new(connect: &[String]) -> Self {
        let mut harness =
            TestHarness::from_sources(&[ALARM, COMM, PROGRAM]).expect("the program builds");
        let connect = connect
            .iter()
            .map(|entry| entry.parse::<ConnectEntry>().expect("a connect entry"))
            .collect();
        harness
            .runtime_mut()
            .set_socket_allow_list(SocketAllowList::new(connect, Vec::new()));
        Self { harness }
    }

    fn set(&mut self, name: &str, value: Value) {
        self.harness
            .try_set_input(name, value)
            .unwrap_or_else(|error| panic!("set {name}: {error}"));
    }

    fn get(&self, name: &str) -> Value {
        self.harness
            .try_get_output(name)
            .unwrap_or_else(|error| panic!("read {name}: {error}"))
    }

    fn bool(&self, name: &str) -> bool {
        match self.get(name) {
            Value::Bool(value) => value,
            other => panic!("{name} is {other:?}"),
        }
    }

    fn number(&self, name: &str) -> u32 {
        match self.get(name) {
            Value::UDInt(value) => value,
            Value::UInt(value) => u32::from(value),
            Value::USInt(value) => u32::from(value),
            other => panic!("{name} is {other:?}"),
        }
    }

    fn text(&self, name: &str) -> String {
        match self.get(name) {
            Value::String(value) => value.to_string(),
            other => panic!("{name} is {other:?}"),
        }
    }

    /// The name and the value of the enumeration value at `name`.
    fn word(&self, name: &str) -> (String, i64) {
        match self.get(name) {
            Value::Enum(value) => (value.variant_name().to_string(), value.numeric_value()),
            other => panic!("{name} is {other:?}"),
        }
    }

    /// One scan, which must not fault.
    fn scan(&mut self) {
        let result = self.harness.cycle();
        assert!(
            result.errors.is_empty(),
            "the scan faulted: {:?}",
            result.errors
        );
    }

    /// Runs scans, 5 ms apart, until `done` holds, at most 10 s.
    fn scan_until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            self.scan();
            if done(self) {
                return;
            }
            assert!(Instant::now() < until, "{what} within 10 s");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Points the block at `tag` of the controller on `port` and raises `Execute`.
    fn ask(&mut self, port: u16, tag: &str) {
        self.set("port", Value::UInt(port));
        self.set("tag", Value::String(SmolStr::new(tag)));
        self.set("execute", Value::Bool(true));
    }

    /// Runs scans until the message is over, by its `Done` or its `Error`.
    fn finish(&mut self) {
        self.scan_until("the message ends", |plc| {
            plc.bool("m.Done") || plc.bool("m.Error")
        });
    }

    /// The first `count` bytes of the array at `path`.
    fn bytes(&self, path: &str, count: usize) -> Vec<u8> {
        self.harness.runtime().with_program_view(|program| {
            let at = program.locate(path).expect("the array");
            (0..count)
                .map(|index| {
                    let index = i64::try_from(index).expect("an index");
                    let element = program.element(&at, &[index]).expect("an element");
                    match program.read_at(&element) {
                        Ok(Value::Byte(byte)) => byte,
                        other => panic!("{path}[{index}] is {other:?}"),
                    }
                })
                .collect()
        })
    }
}

/// The connect entry for `port` of this computer.
fn entry(port: u16) -> String {
    format!("127.0.0.1:{port}")
}

fn dint() -> DataType {
    DataType::Atomic(code::DINT)
}

/// The bytes of `values` as the controller holds them: each 32 bits, the least significant first.
fn dints(values: &[i32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

/// Catches a read whose bytes do not reach `Data`, a type that is lost, a `Done` that stays up
/// past one write, and a block that starts a second message without a second rising edge: the
/// `DINT` 1234 is `16#000004D2`, the bytes `D2 04 00 00`, 4 of them; its type code is `16#00C4`,
/// 196; a reply without an error has the statuses 0; the session is open, so `State` is
/// `Connected`, 2; and the controller is asked once.
#[test]
fn a_read_puts_the_tags_bytes_into_data_and_reports_the_type() {
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[1234]), true);
    let mut plc = Plc::new(&[entry(controller.port())]);
    plc.ask(controller.port(), "Speed");
    plc.finish();

    assert!(
        !plc.bool("m.Error"),
        "no error: {}",
        plc.text("m.LastError")
    );
    assert!(!plc.bool("m.Busy"), "Busy ends with the message");
    assert_eq!(plc.bytes("data", 4), [0xD2, 0x04, 0x00, 0x00]);
    assert_eq!(
        plc.bytes("data", 6)[4..],
        [5, 6],
        "the rest of Data is left alone"
    );
    assert_eq!(plc.number("m.Received"), 4);
    assert_eq!(plc.number("m.DataType"), 0x00C4);
    assert_eq!((plc.number("m.Status"), plc.number("m.ExtStatus")), (0, 0));
    assert_eq!(plc.word("m.ErrorID"), (String::from("None"), 0));
    assert_eq!(plc.word("m.State"), (String::from("Connected"), 2));

    plc.scan();
    assert!(!plc.bool("m.Done"), "Done is TRUE for one write");
    plc.scan();
    assert_eq!(
        controller.count("read_tag Speed"),
        1,
        "one rising edge, one message"
    );
}

/// Catches a write that sends the wrong bytes or too many, one that skips the type read, and one
/// that reads the type again for each message: `Data` starts `1 2 3 4`, so the one `DINT` written
/// is `16#04030201`; the controller sees the session, the read of the type, and the write, in
/// that order; a second write in the same session reads nothing more.
#[test]
fn a_write_reads_the_type_once_and_sends_the_first_elements_bytes() {
    let controller = Controller::start(0);
    controller.add("Setpoint", dint(), 4, dints(&[0, 0]), true);
    let mut plc = Plc::new(&[entry(controller.port())]);
    plc.set("write", Value::Bool(true));
    plc.ask(controller.port(), "Setpoint");
    plc.finish();

    assert!(
        !plc.bool("m.Error"),
        "no error: {}",
        plc.text("m.LastError")
    );
    assert_eq!(plc.number("m.Received"), 0, "a write receives nothing");
    assert_eq!(
        controller.bytes("Setpoint"),
        Some(vec![1, 2, 3, 4, 0, 0, 0, 0]),
        "the first element only"
    );
    assert_eq!(
        controller.log(),
        ["register", "read_tag Setpoint", "write_tag Setpoint"]
    );

    plc.set("execute", Value::Bool(false));
    plc.scan();
    plc.set("execute", Value::Bool(true));
    plc.finish();
    assert_eq!(controller.count("write_tag Setpoint"), 2);
    assert_eq!(
        controller.count("read_tag Setpoint"),
        1,
        "the type is read once per session"
    );
    assert_eq!(
        controller.count("register"),
        1,
        "the session is kept between messages"
    );
}

/// Catches an unknown tag that reports success or no cause, and a status that is lost: the
/// controller answers with the general status 4 (path segment error), no extended status, which is
/// `TagNotFound`, 10; `LastError` names the tag; `Done` stays FALSE; `Error` is TRUE.
#[test]
fn a_tag_the_controller_lacks_fails_with_its_status() {
    let controller = Controller::start(0);
    let mut plc = Plc::new(&[entry(controller.port())]);
    plc.ask(controller.port(), "Missing");
    plc.finish();

    assert!(plc.bool("m.Error"));
    assert!(!plc.bool("m.Done"));
    assert_eq!(plc.word("m.ErrorID"), (String::from("TagNotFound"), 10));
    assert!(plc.text("m.LastError").contains("Missing"));
    assert_eq!((plc.number("m.Status"), plc.number("m.ExtStatus")), (4, 0));
    assert_eq!(plc.number("m.Received"), 0);
    assert_eq!(plc.word("m.State").0, "Failed");
}

/// Catches a block that reaches a host the list does not allow, or a refusal that does not name
/// the entry to add (§3 item 2): the list is empty, so the message fails with `NotAllowed`, 1,
/// before anything is sent, and the controller sees no session.
#[test]
fn a_host_the_list_does_not_allow_is_refused_before_anything_is_sent() {
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[1234]), true);
    let mut plc = Plc::new(&[]);
    plc.ask(controller.port(), "Speed");
    plc.finish();

    assert_eq!(plc.word("m.ErrorID"), (String::from("NotAllowed"), 1));
    assert!(plc
        .text("m.LastError")
        .contains("[runtime.sockets] connect"));
    assert!(
        controller.log().is_empty(),
        "nothing reached the controller"
    );
}

/// Catches a read that writes part of the reply into a `Data` that is too small, or reports no
/// error: the tag holds two `DINT`, 8 bytes, `Data` 4; the message fails with `NoRoom`, 14, and
/// `Data` keeps its zeros.
#[test]
fn a_reply_larger_than_data_fails_with_no_room_and_writes_nothing() {
    let controller = Controller::start(0);
    controller.add("Pair", dint(), 4, dints(&[7, 8]), true);
    let mut plc = Plc::new(&[entry(controller.port())]);
    plc.set("small", Value::Bool(true));
    plc.set("elements", Value::UInt(2));
    plc.ask(controller.port(), "Pair");
    plc.finish();

    assert_eq!(plc.word("m.ErrorID"), (String::from("NoRoom"), 14));
    assert_eq!(plc.bytes("room", 4), [0, 0, 0, 0]);
    assert_eq!(plc.number("m.Received"), 0);
}

/// Catches a message that gets no answer and hangs the block: the controller never answers a
/// request, so a `Timeout` of 300 ms ends the message with `NoReply`, 7, and the block is free for
/// the next message within 5 s.
#[test]
fn a_reply_that_never_comes_ends_at_the_timeout_with_no_reply() {
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[1234]), true);
    controller.settings(|settings| settings.silent = true);
    let mut plc = Plc::new(&[entry(controller.port())]);
    plc.set(
        "timeout",
        Value::Time(trust_runtime::value::Duration::from_millis(300)),
    );
    plc.ask(controller.port(), "Speed");
    let started = Instant::now();
    plc.finish();

    assert_eq!(plc.word("m.ErrorID"), (String::from("NoReply"), 7));
    assert!(
        started.elapsed() >= Duration::from_millis(300),
        "not before the timeout: {:?}",
        started.elapsed()
    );
    assert!(!plc.bool("m.Busy"));
}

/// Catches events that are missing or name the wrong peer (§8 item 2): the block's session opens
/// (`connected`, its link `enip_msg:Main.m`, the controller's address and the block's slot 5) and
/// the first message fails (`failed`, `RouteFailed`), since the routing module of the controller
/// reaches slot 2 only and the block asks for slot 5.
#[test]
fn a_session_and_a_failed_route_are_recorded_as_events() {
    let controller = Controller::start(2);
    controller.add("Speed", dint(), 4, dints(&[1]), true);
    let mut plc = Plc::new(&[entry(controller.port())]);
    let debug = DebugControl::new();
    plc.harness.runtime_mut().set_debug_control(debug.clone());
    plc.set("slot", Value::USInt(5));
    plc.ask(controller.port(), "Speed");
    plc.finish();

    assert_eq!(plc.word("m.ErrorID"), (String::from("RouteFailed"), 9));
    let events: Vec<_> = debug
        .drain_runtime_events()
        .into_iter()
        .filter_map(|event| match event {
            RuntimeEvent::Enip { record, .. } => Some(*record),
            _ => None,
        })
        .collect();
    let names: Vec<&str> = events.iter().map(|record| record.event.name()).collect();
    assert_eq!(names, ["connected", "failed"]);
    let peer = format!("127.0.0.1:{}", controller.port());
    assert!(events.iter().all(|record| record.link == "enip_msg:Main.m"));
    assert!(events.iter().all(|record| record.peer == peer));
    assert_eq!(events[0].slot, Some(5));
    assert_eq!(events[1].error.as_deref(), Some("RouteFailed"));
}

/// Catches a drift between the library's `EnipError` and the protocol crate's causes, which would
/// give the program another cause than the runtime meant: every name of the enumeration, in
/// order, is the name of the cause of the same value.
#[test]
fn the_librarys_enip_error_lists_the_protocol_crates_causes() {
    let block = COMM
        .split("TYPE EnipError :")
        .nth(1)
        .and_then(|rest| rest.split("END_TYPE").next())
        .expect("the EnipError enumeration");
    let names: Vec<&str> = block
        .lines()
        .filter_map(|line| line.trim().split_once(" := "))
        .map(|(name, _)| name)
        .collect();
    let causes: Vec<&str> = Cause::ALL.iter().map(|cause| cause.name()).collect();
    assert_eq!(names, causes);
    for (value, cause) in Cause::ALL.iter().enumerate() {
        assert_eq!(
            cause.value(),
            i64::try_from(value).expect("a small number"),
            "{}",
            cause.name()
        );
    }
}
