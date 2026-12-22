//! The cyclic points of `enip.toml` against a simulated Logix controller on this computer
//! (specification 50 §4, §5, §7 and §9): a point binds a global of a compiled program, its value and
//! its quality cross at the boundaries of the scan, and the connection's link shows how it stands.
//! Each test takes its expected values from the specification, worked out by hand, and names the
//! rule it holds. A connection runs on a worker thread in real time, so a test runs scans until
//! what it waits for shows, within a deadline.

#[path = "../src/host/enip/fake.rs"]
mod fake;

use std::thread;
use std::time::{Duration, Instant};

use fake::Controller;
use trust_enip::logix::{code, DataType};
use trust_runtime::debug::{DebugControl, RuntimeEvent};
use trust_runtime::enip::parse_enip_toml;
use trust_runtime::harness::TestHarness;
use trust_runtime::value::Value;
use trust_runtime_services::events::EnipRecord;

const ALARM: &str = include_str!("../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../libraries/comm/src/comm.st");

/// The program: the globals the points bind, with a quality for each but `setpoint`, a link block
/// that shows the connection `line1`, and `seen`, the `speed` that the program reads.
const PROGRAM: &str = r#"
VAR_GLOBAL
    speed : DINT;
    speed_quality : Comm.PointQuality;
    setpoint : DINT := 55;
    ghost : DINT;
    ghost_quality : Comm.PointQuality;
    unsigned_speed : UDINT;
    unsigned_speed_quality : Comm.PointQuality;
END_VAR

PROGRAM Main
VAR_EXTERNAL
    speed : DINT;
END_VAR
VAR
    line : Comm.Link;
    seen : DINT;
END_VAR
    line(Name := 'enip:line1');
    seen := speed;
END_PROGRAM
"#;

/// A program holding `PROGRAM` and its runtime, with the connection that `points` list started.
struct Plc {
    harness: TestHarness,
}

impl Plc {
    /// The program after its first scan, in which its link block took its name: whatever the
    /// connection does first, the block shows it in the scan in which the points show it.
    fn new() -> Self {
        let harness =
            TestHarness::from_sources(&[ALARM, COMM, PROGRAM]).expect("the program builds");
        let mut plc = Self { harness };
        plc.scan();
        plc
    }

    /// Starts connection `line1` to the controller at `port` with `points`, each `(var, tag,
    /// access)`; the cycle and the time before a new attempt are the shortest the file allows.
    fn start(&mut self, port: u16, points: &[(&str, &str, &str)]) -> Result<(), String> {
        let mut text = format!(
            "[[connections]]\nname = \"line1\"\nhost = \"127.0.0.1\"\nport = {port}\ncycle_ms = 10\nretry_ms = 100\n"
        );
        for (var, tag, access) in points {
            text.push_str(&format!(
                "[[connections.points]]\nvar = \"{var}\"\ntag = \"{tag}\"\naccess = \"{access}\"\n"
            ));
        }
        let config = parse_enip_toml(&text).map_err(|error| error.to_string())?;
        self.harness
            .runtime_mut()
            .start_enip_connection(&config.connections[0])
            .map_err(|error| error.to_string())
    }

    fn get(&self, name: &str) -> Value {
        self.harness
            .try_get_output(name)
            .unwrap_or_else(|error| panic!("read {name}: {error}"))
    }

    fn set(&mut self, name: &str, value: Value) {
        self.harness
            .try_set_input(name, value)
            .unwrap_or_else(|error| panic!("set {name}: {error}"));
    }

    fn dint(&self, name: &str) -> i32 {
        match self.get(name) {
            Value::DInt(value) => value,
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

    fn text(&self, name: &str) -> String {
        match self.get(name) {
            Value::String(value) => value.to_string(),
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

/// Catches a point whose value never reaches its global, a quality that stays `Stale` or never
/// follows the value, and a read that is not repeated: the controller holds the `DINT` 1234, so the
/// global becomes 1234 and its quality `Good`, 1; before the first exchange the quality is `Stale`,
/// 0; the controller's program then makes it 99 and the global follows.
#[test]
fn a_read_point_gives_its_global_the_tags_value_and_a_good_quality() {
    let controller = Controller::start(0);
    controller.add("Line1_Speed", dint(), 4, dints(&[1234]), true);
    let mut plc = Plc::new();
    plc.start(controller.port(), &[("speed", "Line1_Speed", "read")])
        .expect("the connection starts");
    assert_eq!(plc.word("speed_quality"), (String::from("Stale"), 0));

    plc.scan_until("the value arrives", |plc| plc.dint("speed") == 1234);
    assert_eq!(plc.word("speed_quality"), (String::from("Good"), 1));

    controller.set_bytes("Line1_Speed", dints(&[99]));
    plc.scan_until("the new value arrives", |plc| plc.dint("speed") == 99);
}

/// Specification 11 §6.9.2: a force holds over a cyclic point, so the program reads the forced
/// value while the controller gives another: with 1234 in the controller, `speed` forced to 7 is 7
/// for the program too, though the controller's value goes on to 99; released, the program reads 99.
/// Catches a runtime that writes the point after the forces: Live Values then show 7 while the
/// program runs on the controller's value.
#[test]
fn a_force_holds_over_a_read_point() {
    let controller = Controller::start(0);
    controller.add("Line1_Speed", dint(), 4, dints(&[1234]), true);
    let mut plc = Plc::new();
    let debug = DebugControl::new();
    plc.harness.runtime_mut().set_debug_control(debug.clone());
    plc.start(controller.port(), &[("speed", "Line1_Speed", "read")])
        .expect("the connection starts");
    plc.scan_until("the value arrives", |plc| plc.dint("Main.seen") == 1234);

    debug
        .try_force_global("speed", Value::DInt(7))
        .expect("the force is accepted");
    controller.set_bytes("Line1_Speed", dints(&[99]));
    // 300 ms, in which the controller gives its new value many times.
    for _ in 0..60 {
        plc.scan();
        assert_eq!(
            (plc.dint("speed"), plc.dint("Main.seen")),
            (7, 7),
            "the forced value, for the tools and the program"
        );
        thread::sleep(Duration::from_millis(5));
    }

    debug.release_global("speed");
    plc.scan_until("the new value arrives", |plc| plc.dint("Main.seen") == 99);
}

/// Catches a write point whose value is not sent after the connection, one whose change is not
/// sent, and a write that shows no quality: the global starts 55, so the controller's tag becomes
/// 55 once the connection is up; the program then makes it 77 and the tag follows; a point that is
/// only written is `Good`, 1, while the connection is open.
#[test]
fn a_write_point_sends_the_value_after_the_connection_and_each_change() {
    let controller = Controller::start(0);
    controller.add("Setpoint", dint(), 4, dints(&[0]), true);
    let mut plc = Plc::new();
    plc.start(controller.port(), &[("setpoint", "Setpoint", "write")])
        .expect("the connection starts");
    plc.scan_until("the first value is written", |_| {
        controller.bytes("Setpoint") == Some(dints(&[55]))
    });

    plc.set("setpoint", Value::DInt(77));
    plc.scan_until("the change is written", |_| {
        controller.bytes("Setpoint") == Some(dints(&[77]))
    });
}

/// Catches a point in error that stops the others, a missing tag that is not in the link's words,
/// and a link that says everything is well (§5 item 5, §9): the tag `Ghost` does not exist, so
/// `ghost_quality` is `Error`, 2, while `speed` still arrives and is `Good`; the link is `Degraded`,
/// 3, and its detail says `1 in error: ghost`, naming the variable.
#[test]
fn a_point_in_error_does_not_stop_the_others_and_degrades_the_link() {
    let controller = Controller::start(0);
    controller.add("Line1_Speed", dint(), 4, dints(&[1234]), true);
    let mut plc = Plc::new();
    plc.start(
        controller.port(),
        &[("speed", "Line1_Speed", "read"), ("ghost", "Ghost", "read")],
    )
    .expect("the connection starts");
    plc.scan_until("the link shows the point in error", |plc| {
        plc.word("line.State").0 == "Degraded"
    });

    assert_eq!(plc.word("ghost_quality"), (String::from("Error"), 2));
    assert_eq!(plc.dint("speed"), 1234);
    assert_eq!(plc.word("speed_quality"), (String::from("Good"), 1));
    assert!(
        plc.text("line.Detail").contains("1 in error: ghost"),
        "the detail names the point: {}",
        plc.text("line.Detail")
    );
}

/// Catches a point of another type than its tag that is bound anyway, and a refusal that does not
/// say what to change (§4 item 2): the global is a `UDINT`, the tag a `DINT`, so the point is in
/// `Error`, 2, its text names both types, and the global keeps its value, 0.
#[test]
fn a_global_of_another_type_than_the_tag_is_an_error_in_words() {
    let controller = Controller::start(0);
    controller.add("Line1_Speed", dint(), 4, dints(&[1234]), true);
    let mut plc = Plc::new();
    plc.start(
        controller.port(),
        &[("unsigned_speed", "Line1_Speed", "read")],
    )
    .expect("the connection starts");
    plc.scan_until("the point is in error", |plc| {
        plc.word("unsigned_speed_quality").0 == "Error"
    });

    let text = plc.text("line.LastError");
    assert!(
        text.contains("DINT") && text.contains("UDINT") && text.contains("unsigned_speed"),
        "the text names the tag's type, the variable and its type: {text}"
    );
    assert_eq!(plc.get("unsigned_speed"), Value::UDInt(0));
}

/// Catches a start that accepts a point naming a global the program does not declare: the start
/// is refused, and the error names the point (§5 item 3).
#[test]
fn a_point_naming_no_global_refuses_the_start_and_names_the_point() {
    let controller = Controller::start(0);
    let mut plc = Plc::new();
    let refusal = plc
        .start(controller.port(), &[("nothing", "Line1_Speed", "read")])
        .expect_err("the start is refused");
    assert!(refusal.contains("nothing"), "the point is named: {refusal}");
}

/// The EtherNet/IP events that the event store holds, taken out of it.
fn enip_events(debug: &DebugControl) -> Vec<EnipRecord> {
    debug
        .drain_runtime_events()
        .into_iter()
        .filter_map(|event| match event {
            RuntimeEvent::Enip { record, .. } => Some(*record),
            _ => None,
        })
        .collect()
}

/// Catches a runtime that shuts down without telling the event store what its connection counted
/// or that its session ended (§5 item 7, §8 item 2), and a stop's `closed` that is counted with
/// the earlier one and so lost. The controller hangs up, so the link records `closed` with the
/// cause `ConnectionLost` at once; the session that opens 100 ms later is a second `connected`
/// within the minute of the first, which the link counts and does not record. The runtime then
/// shuts down with that session open, and the store holds, in this order, `connected` with
/// `repeats` 1, the counted event, and `closed` with no cause and the time the session was open,
/// recorded at once though the minute of the earlier `closed` has not ended.
#[test]
fn a_runtime_that_shuts_down_records_what_its_connection_counted_and_the_end_of_its_session() {
    let controller = Controller::start(0);
    controller.add("Line1_Speed", dint(), 4, dints(&[10]), true);
    let mut plc = Plc::new();
    let debug = DebugControl::new();
    plc.harness.runtime_mut().set_debug_control(debug.clone());
    plc.start(controller.port(), &[("speed", "Line1_Speed", "read")])
        .expect("the connection starts");
    plc.scan_until("the first value", |plc| plc.dint("speed") == 10);
    controller.hang_up_next();
    plc.scan_until("the second session", |plc| {
        controller.count("register") == 2 && plc.word("speed_quality").1 == 1
    });
    let before = enip_events(&debug);
    let kinds: Vec<&str> = before.iter().map(|record| record.event.name()).collect();
    assert_eq!(kinds, ["connected", "closed"], "{before:?}");
    assert_eq!(before[1].error.as_deref(), Some("ConnectionLost"));

    drop(plc);
    let after = enip_events(&debug);
    let kinds: Vec<&str> = after.iter().map(|record| record.event.name()).collect();
    assert_eq!(kinds, ["connected", "closed"], "{after:?}");
    assert_eq!(after[0].repeats, Some(1));
    assert!(after[0].session.is_some());
    assert_eq!(after[1].error, None);
    assert_eq!(after[1].text, None);
    assert!(after[1].open_ms.is_some());
    assert_eq!(after[1].repeats, None);
}
