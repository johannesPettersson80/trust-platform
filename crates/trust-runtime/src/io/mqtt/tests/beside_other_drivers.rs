//! MQTT mappings beside a project's other drivers (specification 32 §5): the storage of the mappings
//! past the program's own process image belongs to the drivers with mappings alone, so every other
//! driver works as it does without them. Each expected value is worked out by hand from the
//! specification. The tests that run a program need the toolchain of specification 44 §4.6 at
//! `TRUST_TOOLCHAIN`.

use super::at;
use super::broker::Broker;
use super::program_tags::{driver, mapped, mapping, program, Plc, QUIET_SCANS};
use crate::config::{IoConfig, IoDriverConfig};
use crate::harness::TestHarness;
use crate::io::IoSafeState;
use crate::value::Value;

/// `Echo` and `Valve`, one byte of inputs and one of outputs, and `Speed` and `Setpoint`, which
/// [`mappings`] maps, without an address.
const VARIABLES: &str = "Echo AT %IB0 : BYTE; Valve AT %QB0 : BYTE := 1;
Speed : INT := 100; Setpoint : INT := 7;";

/// The `mqtt` driver that publishes `Speed` to `line/speed` and fills `Setpoint` from
/// `line/setpoint`, at `broker`.
fn mappings(broker: &Broker) -> IoDriverConfig {
    let mappings = [
        mapping("Speed", "line/speed", "write"),
        mapping("Setpoint", "line/setpoint", "read"),
    ];
    driver("mqtt", &at(broker, &mapped("fault", &mappings)))
}

/// [`VARIABLES`] with the driver of [`mappings`] and `other` after it, the session with `broker`
/// running.
fn beside(broker: &Broker, other: IoDriverConfig) -> Plc {
    let io = IoConfig {
        drivers: vec![mappings(broker), other],
        safe_state: IoSafeState::default(),
    };
    let plc = Plc::start_io(&program("", VARIABLES, ";"), &io);
    broker.wait_for("the subscription", |record| {
        record.subscriptions == ["line/setpoint"]
    });
    plc
}

/// Scans [`QUIET_SCANS`] times, after each of which `Echo` holds `echo` and `Setpoint` holds
/// `setpoint`.
fn steady(plc: &mut Plc, echo: u8, setpoint: i16) {
    for _ in 0..QUIET_SCANS {
        assert_eq!(plc.scan(), Ok(()));
        assert_eq!(plc.get("Echo"), Value::Byte(echo));
        assert_eq!(plc.get("Setpoint"), Value::Int(setpoint));
    }
}

/// The `loopback` driver gives the program its own output byte as its input byte, 1, from the second
/// scan on, and nothing to the mapped variables: `Setpoint` keeps its 7 until its topic brings 55, and
/// then 55. The start names no bytes that both drivers fill. Catches the mapped `Speed` copied into the
/// mapped `Setpoint`, which then held 100 without any message.
#[test]
fn a_loopback_copies_no_mapped_output_into_a_mapped_input() {
    let broker = Broker::start();
    let mut plc = beside(&broker, driver("loopback", ""));
    assert_eq!(plc.harness.runtime_mut().io_input_overlaps(), []);
    assert_eq!(plc.scan(), Ok(()));
    steady(&mut plc, 1, 7);
    broker.deliver(&[("line/setpoint", b"55")]);
    plc.scan_until("the setpoint", |plc| plc.get("Setpoint") == Value::Int(55));
    steady(&mut plc, 1, 55);
}

/// The raw topics of a second `mqtt` driver carry the program's own image: `raw/out` gets its one
/// output byte, 1, and of the five bytes that `raw/in` brings the first fills its one input byte, 5.
/// `Setpoint` keeps its 7. Catches a raw topic that publishes the mapped `Speed` after the outputs, and
/// one that fills `Setpoint` with the second and third byte of its payload.
#[test]
fn a_raw_topic_carries_no_mapped_value() {
    let (broker, raw) = (Broker::start(), Broker::start());
    let topics = "topic_in = \"raw/in\"\ntopic_out = \"raw/out\"";
    let mut plc = beside(&broker, driver("mqtt", &at(&raw, topics)));
    raw.wait_for("the subscription", |record| {
        record.subscriptions == ["raw/in"]
    });
    raw.deliver(&[("raw/in", &[5, 6, 7, 8, 9])]);
    plc.scan_until("the raw input", |plc| plc.get("Echo") == Value::Byte(5));
    steady(&mut plc, 5, 7);
    let published = raw.record(|record| record.published("raw/out"));
    assert!(!published.is_empty());
    assert!(published.iter().all(|image| image == &[1]), "{published:?}");
}

/// Specification 11 §6.5: `trust-runtime validate` finds the overlaps of a project's drivers before a
/// start. A Modbus/TCP block fills the program's own input image from its start, two bytes here, and a
/// mapped variable without an address shares none of them; a mapping of the variable at `%IW0` shares
/// both. Two `mqtt` drivers that map one variable (specification 32 §5) share its place, the two bytes
/// behind the program's own image. Catches the warning that the block overwrites a variable that it
/// never reaches, and one that is not given where both do fill the same bytes, such as those of the
/// mappings, which no other driver gets.
#[test]
fn the_overlaps_of_a_project_are_those_of_the_bytes_that_its_drivers_get() {
    let source = program("", "Sensor AT %IW0 : WORD; Setpoint : INT := 7;", ";");
    let fills = |variable: &str, topic: &str| {
        let mappings = mapped("fault", &[mapping(variable, topic, "read")]);
        driver("mqtt", &format!("broker = \"127.0.0.1:1883\"\n{mappings}"))
    };
    let bytes = |variable: &str, other: IoDriverConfig| {
        let io = IoConfig {
            drivers: vec![fills(variable, "line/in"), other],
            safe_state: IoSafeState::default(),
        };
        TestHarness::from_source(&source)
            .expect("the program builds")
            .runtime_mut()
            .io_config_input_overlaps(&io)
            .expect("the configuration is taken")
            .into_iter()
            .map(|overlap| (overlap.bytes.start, overlap.bytes.end))
            .collect::<Vec<_>>()
    };
    let block = || driver("modbus-tcp", "address = \"127.0.0.1:1502\"");
    assert_eq!(bytes("Setpoint", block()), []);
    assert_eq!(bytes("Sensor", block()), [(0, 2)]);
    assert_eq!(bytes("Setpoint", fills("Setpoint", "line/two")), [(2, 4)]);
    assert_eq!(bytes("Setpoint", fills("Sensor", "line/two")), []);
}
