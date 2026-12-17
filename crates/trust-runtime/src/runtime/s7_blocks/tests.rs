//! A compiled program's `Comm.S7Get` and `Comm.S7Put` against a CPU stand-in on 127.0.0.1
//! (specification 51 §6 and §7): a request that goes to the CPU and comes back, the refusals that
//! end a request before the CPU is asked, the refusals of the CPU, a block's answer that shows until
//! the program has called it, a connection that is not open, and a stop. Each test names the wrong
//! behaviour it would catch.

use std::time::{Duration, Instant};

use smol_str::SmolStr;
use trust_runtime_core::sockets::{ConnectEntry, SocketAllowList};
use trust_runtime_services::events::S7Record;

use crate::debug::{DebugControl, RuntimeEvent};
use crate::harness::TestHarness;
use crate::s7::fake::{Behaviour, FakeCpu, Iso, Seen, DATA_BLOCK};
use crate::s7::{parse_s7_toml, LinkKind, S7LinkStatus};
use crate::value::Value;

const ALARM: &str = include_str!("../../../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../../../libraries/comm/src/comm.st");
const S7: &str = include_str!("../../../../../libraries/comm/src/s7.st");

/// How long a test waits for the CPU, the worker and the scans.
const WAIT: Duration = Duration::from_secs(20);

/// A program with a get and a put, whose inputs are globals that a test sets: the get reads into
/// `window`, the put writes the first bytes of `source`, both for the connection `press1`.
const PROGRAM: &str = "
VAR_GLOBAL
    call : BOOL := TRUE;
    get_req : BOOL;
    get_connection : STRING[40] := 'press1';
    get_address : STRING[40] := 'DB10.DBB4';
    get_length : UDINT := 4;
    put_req : BOOL;
    put_address : STRING[40] := 'DB10.DBB8';
    put_length : UDINT := 2;
    window : ARRAY[0..7] OF BYTE;
    source : ARRAY[0..7] OF BYTE := [16#11, 16#22, 16#33, 16#44, 16#55, 16#66, 16#77, 16#88];
END_VAR

PROGRAM Main
VAR
    Reader : Comm.S7Get;
    Writer : Comm.S7Put;
END_VAR
    IF call THEN
        Reader(Req := get_req, Connection := get_connection, Address := get_address,
            Length := get_length, Data := window);
        Writer(Req := put_req, Connection := 'press1', Address := put_address,
            Length := put_length, Data := source);
    END_IF;
END_PROGRAM
";

/// The `s7.toml` of the connection `press1` to the stand-in on `port`, whose blocks are the only
/// users: no point, a retry every `retry_ms`.
fn config_text(port: u16, retry_ms: u64) -> String {
    format!(
        "[[connections]]\nname = \"press1\"\nhost = \"127.0.0.1\"\nport = {port}\nslot = 1\n\
         cycle_ms = 20\ntimeout_ms = 500\nretry_ms = {retry_ms}\n"
    )
}

/// The program, a stand-in CPU and the events the scans recorded.
struct Rig {
    harness: TestHarness,
    cpu: FakeCpu,
    debug: DebugControl,
    events: Vec<S7Record>,
}

impl Rig {
    /// The program with its connection started and allowed, the stand-in behaving as `behaviour`
    /// and holding the data block 10: the bytes 0 to 15, and a retry every 100 ms.
    fn start(behaviour: Behaviour) -> Self {
        Self::start_retrying(behaviour, 100)
    }

    /// As [`Rig::start`], with a retry every `retry_ms`.
    fn start_retrying(behaviour: Behaviour, retry_ms: u64) -> Self {
        let cpu = FakeCpu::start(behaviour);
        cpu.set(DATA_BLOCK, 10, &(0..16).collect::<Vec<u8>>());
        let mut harness =
            TestHarness::from_sources(&[ALARM, COMM, S7, PROGRAM]).expect("the program compiles");
        let debug = DebugControl::new();
        harness.runtime_mut().set_debug_control(debug.clone());
        let port = cpu.port();
        let entry = format!("127.0.0.1:{port}")
            .parse::<ConnectEntry>()
            .expect("an entry");
        harness
            .runtime_mut()
            .set_socket_allow_list(SocketAllowList::new(vec![entry], Vec::new()));
        let config = parse_s7_toml(&config_text(port, retry_ms)).expect("the file is valid");
        harness
            .runtime_mut()
            .start_s7_connections(&config)
            .expect("the connection starts");
        Self {
            harness,
            cpu,
            debug,
            events: Vec::new(),
        }
    }

    /// One scan, then a pause for the worker, and the events it recorded.
    fn scan(&mut self) {
        let _ = self.harness.cycle();
        std::thread::sleep(Duration::from_millis(10));
        self.events.extend(
            self.debug
                .drain_runtime_events()
                .into_iter()
                .filter_map(|event| match event {
                    RuntimeEvent::S7 { record, .. } => Some(*record),
                    _ => None,
                }),
        );
    }

    /// Scans until `done`, or fails with `what` after [`WAIT`].
    fn scan_until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + WAIT;
        while !done(self) {
            assert!(
                Instant::now() < deadline,
                "no {what} within {WAIT:?}: {:?}, events {:?}",
                self.status(),
                self.events
            );
            self.scan();
        }
    }

    /// The only connection's link.
    fn status(&self) -> S7LinkStatus {
        let mut links = self.harness.runtime().s7_status();
        assert_eq!(links.len(), 1, "one connection: {links:?}");
        links.remove(0)
    }

    /// The value at `path` of the program.
    fn value(&self, path: &str) -> Value {
        self.harness
            .get_output(path)
            .unwrap_or_else(|| panic!("the program has no {path}"))
    }

    /// Whether the BOOL at `path` is TRUE.
    fn is(&self, path: &str) -> bool {
        self.value(path) == Value::Bool(true)
    }

    /// The name of the enumeration member at `path`.
    fn member(&self, path: &str) -> String {
        match self.value(path) {
            Value::Enum(value) => value.variant_name().to_string(),
            other => panic!("{path} holds no enumeration: {other:?}"),
        }
    }

    /// The text at `path`.
    fn text(&self, path: &str) -> String {
        match self.value(path) {
            Value::String(text) => text.to_string(),
            other => panic!("{path} holds no text: {other:?}"),
        }
    }

    /// Sets the global `name`.
    fn set(&mut self, name: &str, value: Value) {
        self.harness.set_input(name, value);
    }

    /// Sets the text global `name`.
    fn set_text(&mut self, name: &str, text: &str) {
        self.set(name, Value::String(SmolStr::new(text)));
    }

    /// Gives the get a rising edge for `address` and `length` of the connection `connection`, and
    /// scans until it shows `Done` or `Error`; then lowers `Req` and scans until the answer is
    /// cleared, so that the next call can ask again.
    fn ask_get(&mut self, connection: &str, address: &str, length: u32) {
        self.set_text("get_connection", connection);
        self.set_text("get_address", address);
        self.set("get_length", Value::UDInt(length));
        self.set("get_req", Value::Bool(true));
        self.scan_until("the get's answer", |rig| {
            rig.is("Main.Reader.Done") || rig.is("Main.Reader.Error")
        });
    }

    /// Lowers the get's `Req` and scans until the answer is cleared.
    fn release_get(&mut self) {
        self.set("get_req", Value::Bool(false));
        self.scan_until("the answer to clear", |rig| {
            !rig.is("Main.Reader.Done") && !rig.is("Main.Reader.Error")
        });
    }

    /// The requests the stand-in saw of the data block 10, which the blocks' addresses name.
    fn reads_of_block_10(&self) -> Vec<Seen> {
        self.cpu
            .seen()
            .into_iter()
            .filter(|seen| match seen {
                Seen::Read(items) => items.iter().any(|item| item.1 == 10),
                Seen::Write(items) => items.iter().any(|item| item.0 .1 == 10),
                _ => false,
            })
            .collect()
    }
}

/// Specification 51 §6 items 1, 2, 4 and 5, worked by hand. DB10 holds 0, 1, 2, ... 15. A rising
/// edge of the get's `Req` for 4 bytes at `DB10.DBB4` reads bytes 4 to 7, so `window` starts 4, 5,
/// 6, 7, `Received` is 4, `Busy` is FALSE, `Done` is TRUE and `ErrorID` `None`. A rising edge of the
/// put's `Req` for 2 bytes at `DB10.DBB8` writes the first two bytes of `source`, 11 and 22 in
/// hexadecimal, to bytes 8 and 9, which then hold 0x11 and 0x22 while byte 10 keeps its 10. Catches
/// bytes that reach the wrong place, a `Received` that is not the byte count, a put that writes more
/// than `Length`, and a request that never starts.
#[test]
fn a_get_and_a_put_cross_between_the_cpu_and_the_program() {
    let mut rig = Rig::start(Behaviour::default());
    rig.ask_get("press1", "DB10.DBB4", 4);
    assert!(
        rig.is("Main.Reader.Done"),
        "{}",
        rig.text("Main.Reader.LastError")
    );
    assert!(!rig.is("Main.Reader.Busy") && !rig.is("Main.Reader.Error"));
    assert_eq!(rig.member("Main.Reader.ErrorID"), "None");
    assert_eq!(rig.value("Main.Reader.Received"), Value::UDInt(4));
    for (index, expected) in [4u8, 5, 6, 7].into_iter().enumerate() {
        assert_eq!(
            rig.value(&format!("window[{index}]")),
            Value::Byte(expected)
        );
    }
    assert_eq!(
        rig.value("window[4]"),
        Value::Byte(0),
        "no byte beyond Received"
    );

    rig.set("put_req", Value::Bool(true));
    rig.scan_until("the put's answer", |rig| rig.is("Main.Writer.Done"));
    assert!(!rig.is("Main.Writer.Busy") && !rig.is("Main.Writer.Error"));
    assert_eq!(rig.cpu.get(DATA_BLOCK, 10)[8..11], [0x11, 0x22, 10]);
}

/// Specification 51 §6 item 5: `Done` and `Error` stay TRUE until the program has called the block
/// once with them, and the runtime clears them before the scan after that call. The program stops
/// calling the get after it asked, 40 scans pass and `Done` is still TRUE; one call, and `Done` is
/// FALSE after the scan that follows. Catches an answer that shows for one scan only, which a
/// program that calls its block every tenth scan would miss, and one that never clears.
#[test]
fn an_answer_shows_until_the_program_has_called_the_block() {
    let mut rig = Rig::start(Behaviour::default());
    rig.scan_until("the connection", |rig| {
        rig.status().state == LinkKind::Connected
    });
    rig.set("get_req", Value::Bool(true));
    rig.scan();
    rig.set("call", Value::Bool(false));
    let before = rig.cpu.seen().len();
    rig.scan_until("the request to reach the CPU", |rig| {
        rig.cpu.seen().len() > before
    });
    for _ in 0..40 {
        rig.scan();
    }
    assert!(
        rig.is("Main.Reader.Done"),
        "the answer shows without a call"
    );
    assert!(!rig.is("Main.Reader.Busy"));

    rig.set("call", Value::Bool(true));
    rig.scan();
    rig.scan();
    assert!(!rig.is("Main.Reader.Done"), "one call clears the answer");
}

/// Specification 51 §6 item 3 and §7: a request that the runtime can refuse by looking at the
/// block ends at once with its cause and its words, and the CPU is not asked. The connection
/// `press9` is `UnknownConnection`, `no S7 connection 'press9' in s7.toml`; `X5` is `BadAddress`,
/// `address 'X5': it names no area: it starts with DB, M, I or Q, for example DB10.DBB0`; a
/// `Length` of 0 is `BadLength`, `Length 0 moves no byte`; 9 bytes for the 8 of `window` is
/// `BadLength`, `Length 9 exceeds Data (8 bytes)`; 2 bytes for the bit `M10.3` is `BadLength`,
/// `a bit address moves Length 1`; and 70,000 bytes is `BadLength` too, `Length 70000 exceeds
/// 65,535, the most bytes of one address range`. Catches a refusal that waits for the CPU, a cause
/// or a text that differs, and a request that reaches the CPU with a wrong range.
#[test]
fn a_request_that_cannot_be_asked_ends_at_once_with_its_cause() {
    let mut rig = Rig::start(Behaviour::default());
    rig.scan_until("the connection", |rig| {
        rig.status().state == LinkKind::Connected
    });
    let asked = |rig: &mut Rig, connection: &str, address: &str, length: u32| {
        rig.ask_get(connection, address, length);
        assert!(rig.is("Main.Reader.Error") && !rig.is("Main.Reader.Done"));
        assert!(!rig.is("Main.Reader.Busy"), "the request ended");
        let answer = (
            rig.member("Main.Reader.ErrorID"),
            rig.text("Main.Reader.LastError"),
        );
        rig.release_get();
        answer
    };
    let answer = |cause: &str, text: &str| (cause.to_string(), text.to_string());
    assert_eq!(
        asked(&mut rig, "press9", "DB10.DBB4", 4),
        answer("UnknownConnection", "no S7 connection 'press9' in s7.toml")
    );
    assert_eq!(
        asked(&mut rig, "press1", "X5", 4),
        answer(
            "BadAddress",
            "address 'X5': it names no area: it starts with DB, M, I or Q, for example DB10.DBB0"
        )
    );
    assert_eq!(
        asked(&mut rig, "press1", "DB10.DBB4", 0),
        answer("BadLength", "Length 0 moves no byte")
    );
    assert_eq!(
        asked(&mut rig, "press1", "DB10.DBB4", 9),
        answer("BadLength", "Length 9 exceeds Data (8 bytes)")
    );
    assert_eq!(
        asked(&mut rig, "press1", "M10.3", 2),
        answer("BadLength", "a bit address moves Length 1")
    );
    assert_eq!(
        asked(&mut rig, "press1", "DB10.DBB4", 70_000),
        answer(
            "BadLength",
            "Length 70000 exceeds 65,535, the most bytes of one address range"
        )
    );
    assert!(
        rig.reads_of_block_10().is_empty(),
        "none of them reached the CPU: {:?}",
        rig.cpu.seen()
    );
}

/// Specification 51 §6 item 4, §7 item 2 and §8 item 2: a data block that the CPU does not have is
/// the item error 0x0A. The block ends with `Error`, `NoSuchObject` and `DB99.DBB0: object does
/// not exist (item error 0x0A)`; the link stays `Connected`, its latest error stays empty, since a
/// block's error is the block's own; and a `request_failed` event names the block `Main.Reader` and the
/// address. Catches a refusal that fails the connection or the points, an error that the block does
/// not show and an event that is not recorded.
#[test]
fn a_refusal_of_the_cpu_is_the_blocks_error_and_the_connection_stays_up() {
    let mut rig = Rig::start(Behaviour::default());
    rig.ask_get("press1", "DB99.DBB0", 4);
    assert!(rig.is("Main.Reader.Error") && !rig.is("Main.Reader.Done"));
    assert_eq!(rig.member("Main.Reader.ErrorID"), "NoSuchObject");
    assert_eq!(
        rig.text("Main.Reader.LastError"),
        "DB99.DBB0: object does not exist (item error 0x0A)"
    );
    let status = rig.status();
    assert_eq!(status.state, LinkKind::Connected);
    assert_eq!(status.last_error, None, "a block's error is its own");
    let failed: Vec<_> = rig
        .events
        .iter()
        .filter(|event| event.event == "request_failed")
        .collect();
    let [event] = failed.as_slice() else {
        panic!("one request_failed event: {:?}", rig.events);
    };
    assert_eq!(event.link, "s7:press1");
    assert_eq!(event.block.as_deref(), Some("Main.Reader"));
    assert_eq!(event.address.as_deref(), Some("DB99.DBB0"));
    assert_eq!(event.error, Some("NoSuchObject"));
}

/// Specification 51 §6 item 4: a request for a connection that is not open fails with
/// `NotConnected` and the connection's latest error, here the CPU's refusal of the rack and slot,
/// `not connected to press1: 127.0.0.1 refused the S7 connection to rack 0, slot 1`; it does not wait
/// for the CPU. Catches a request that stays `Busy` for ever, and a failure that does not say why.
#[test]
fn a_request_while_the_cpu_refuses_the_connection_fails_with_not_connected() {
    let mut rig = Rig::start(Behaviour {
        iso: Iso::Refuse,
        ..Behaviour::default()
    });
    rig.scan_until("the link to fail", |rig| {
        rig.status().state == LinkKind::Failed
    });
    rig.ask_get("press1", "DB10.DBB4", 4);
    assert!(rig.is("Main.Reader.Error"));
    assert_eq!(rig.member("Main.Reader.ErrorID"), "NotConnected");
    assert_eq!(
        rig.text("Main.Reader.LastError"),
        "not connected to press1: 127.0.0.1 refused the S7 connection to rack 0, slot 1"
    );
}

/// Specification 51 §6 item 8: when the program stops, the runtime forgets the blocks' requests and
/// shows a block that was `Busy` idle again at the next scan: `Busy` FALSE, no `Done`, no `Error`.
/// The CPU answers nothing, so the request is still running when the stop comes; afterwards the
/// block asks again and is answered. Catches a block left `Busy` for ever, which could never ask
/// again, and a forgotten request that is shown as an answer.
#[test]
fn a_stop_forgets_the_request_and_shows_the_block_idle() {
    let mut rig = Rig::start(Behaviour {
        silent: true,
        ..Behaviour::default()
    });
    rig.set("get_req", Value::Bool(true));
    rig.scan_until("the request to reach the CPU", |rig| {
        !rig.reads_of_block_10().is_empty()
    });
    assert!(rig.is("Main.Reader.Busy"), "the request runs");

    rig.harness.runtime_mut().close_sockets();
    rig.cpu.behave(|behaviour| behaviour.silent = false);
    rig.scan();
    assert!(!rig.is("Main.Reader.Busy"), "the stop forgot the request");
    assert!(!rig.is("Main.Reader.Done") && !rig.is("Main.Reader.Error"));

    rig.set("get_req", Value::Bool(false));
    rig.scan();
    rig.ask_get("press1", "DB10.DBB4", 4);
    assert!(
        rig.is("Main.Reader.Done"),
        "{}",
        rig.text("Main.Reader.LastError")
    );
    assert_eq!(rig.value("window[0]"), Value::Byte(4));
}

/// Specification 51 §7 item 6 at the scan. The worker panics as it takes the get's request, which
/// it then holds and answers none; the runtime did not close the connection. Until a scan finds the
/// worker the block stays `Busy`, as the premise of the rule. In the first scan after, the
/// request fails: `Error` TRUE, `Busy` FALSE, `Done` FALSE, `ErrorID` `Other` and `LastError`
/// `the connection's worker stopped`; the link is `Failed` with the same latest error, and the
/// events are `request_failed` for `Main.Reader` and `closed` with the cause `Other`. The next
/// worker connects after the retry, 1 s, and the next request is answered: bytes 4 to 7 of the
/// data block, `Received` 4, over a second connection. Catches a block that stays `Busy` for
/// ever, an error that shows a scan late or with another cause, a link that still reads
/// `Connected`, and a stopped worker that is not replaced.
#[test]
fn a_block_whose_worker_stopped_fails_in_the_next_scan_and_is_not_busy() {
    let mut rig = Rig::start_retrying(Behaviour::default(), 1_000);
    rig.scan_until("the connection", |rig| {
        rig.status().state == LinkKind::Connected
    });
    rig.harness
        .runtime()
        .s7_connections()
        .panic_on_next_request();
    rig.set("get_req", Value::Bool(true));
    rig.scan();
    rig.scan();
    let deadline = Instant::now() + WAIT;
    while !rig.harness.runtime().s7_connections().workers_ended() {
        assert!(
            Instant::now() < deadline,
            "the worker panics on the request"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        rig.is("Main.Reader.Busy"),
        "no scan has found the worker yet, so the block is still busy"
    );

    rig.scan();
    assert!(rig.is("Main.Reader.Error"), "the error shows in this scan");
    assert!(!rig.is("Main.Reader.Busy") && !rig.is("Main.Reader.Done"));
    assert_eq!(rig.member("Main.Reader.ErrorID"), "Other");
    assert_eq!(
        rig.text("Main.Reader.LastError"),
        "the connection's worker stopped"
    );
    let status = rig.status();
    assert_eq!(status.state, LinkKind::Failed);
    assert_eq!(
        status.last_error.as_deref(),
        Some("the connection's worker stopped")
    );
    let events: Vec<_> = rig
        .events
        .iter()
        .filter(|event| event.event != "connected")
        .map(|event| (event.event, event.block.as_deref(), event.error))
        .collect();
    assert_eq!(
        events,
        [
            ("request_failed", Some("Main.Reader"), Some("Other")),
            ("closed", None, Some("Other")),
        ]
    );

    rig.release_get();
    rig.scan_until("the next worker's connection", |rig| {
        rig.status().state == LinkKind::Connected
    });
    assert_eq!(rig.cpu.connections(), 2);
    rig.ask_get("press1", "DB10.DBB4", 4);
    assert!(
        rig.is("Main.Reader.Done"),
        "{}",
        rig.text("Main.Reader.LastError")
    );
    assert_eq!(rig.value("Main.Reader.Received"), Value::UDInt(4));
    assert_eq!(rig.value("window[0]"), Value::Byte(4));
}
