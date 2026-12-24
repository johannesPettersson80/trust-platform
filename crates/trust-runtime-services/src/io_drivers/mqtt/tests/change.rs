//! What a tag mapping's variable accepts and what a changed program does to a running exchange
//! (specification 32 §5 to §8).

use alloc::vec::Vec;

use trust_runtime_core::error::RuntimeError;

use super::{connect, degraded, deliver, exchange_of, faulted, publish, take, CLIENT_ID};
use crate::io_drivers::mqtt::{AcceptedValues, MqttExchange, MqttParams, PointType};
use crate::status::IoDriverHealth;

/// Two typed inputs: a `u16` count at byte 0 and an F32 temperature at byte 2, both as text.
const COUNT_AND_TEMPERATURE: &str = concat!(
    r#"{"broker":"127.0.0.1:1883","input_points":["#,
    r#"{"data_type":"u16","image_offset":0,"topic":"line/count"},"#,
    r#"{"data_type":"f32","image_offset":2,"topic":"line/temp"}]}"#
);

/// The numbers from `lower` to `upper`.
fn range(lower: i64, upper: i64) -> AcceptedValues {
    AcceptedValues::Range { lower, upper }
}

/// A connected exchange of a speed of 0 to 500 at byte 0 and a mode at byte 2, whose enumeration `Mode`
/// declares 1 and 2, under the policy `on_error`.
fn speed_and_mode(on_error: &str) -> MqttExchange {
    let json = concat!(
        r#"{"broker":"127.0.0.1:1883","on_error":"POLICY","input_points":["#,
        r#"{"data_type":"i16","image_offset":0,"topic":"line/speed"},"#,
        r#"{"data_type":"i16","image_offset":2,"topic":"line/mode"}]}"#
    );
    let mut params =
        MqttParams::from_json(&json.replace("POLICY", on_error)).expect("valid parameters");
    params.input_points[0].accepted = range(0, 500);
    params.input_points[1].accepted = AcceptedValues::Enumeration {
        name: "Mode".into(),
        numbers: Vec::from([1, 2]),
    };
    let mut exchange = MqttExchange::new(params, CLIENT_ID, 0);
    connect(&mut exchange, 0);
    exchange
}

/// A message with a number that its variable cannot hold does not convert, so `on_error` decides
/// (specification 32 §6 and §8). Under `warn` and `ignore` the reads succeed and the health names the
/// number, the rule and the topic: before the first accepted message with the image as it is, and later
/// with the values last accepted, 500 (`0x01F4`) and 2, until a message converts. Under `fault` the read
/// fails and leaves the image as it is, also after an accepted message. Catches a value out of range that
/// reaches the program, a policy that is not asked, a first message whose reason is hidden behind a missing
/// snapshot, and a failed read that hands out the values last accepted.
#[test]
fn a_number_that_the_variable_cannot_hold_is_a_message_that_does_not_convert() {
    let speed = r#"mqtt value 700 is outside the variable's range 0..500; topic "line/speed""#;
    let mode = r#"mqtt value 3 is no value of the enumeration 'Mode'; topic "line/mode""#;
    for on_error in ["warn", "ignore"] {
        let mut exchange = speed_and_mode(on_error);
        let mut image = [0x55_u8; 4];
        deliver(&mut exchange, 1, &[("line/speed", b"700")]);
        for now_ms in [2, 3] {
            assert_eq!(exchange.read_inputs(now_ms, &mut image), Ok(()));
            assert_eq!(image, [0x55; 4], "{on_error}");
            assert_eq!(exchange.health(), degraded(speed), "{on_error}");
        }
        deliver(
            &mut exchange,
            4,
            &[("line/speed", b"500"), ("line/mode", b"2")],
        );
        assert_eq!(exchange.read_inputs(5, &mut image), Ok(()));
        assert_eq!(image, [0xF4, 0x01, 2, 0], "{on_error}");
        assert_eq!(exchange.health(), IoDriverHealth::Ok, "{on_error}");
        deliver(&mut exchange, 6, &[("line/mode", b"3")]);
        for now_ms in [7, 8] {
            let mut image = [0x55_u8; 4];
            assert_eq!(exchange.read_inputs(now_ms, &mut image), Ok(()));
            assert_eq!(image, [0xF4, 0x01, 2, 0], "{on_error}");
            assert_eq!(exchange.health(), degraded(mode), "{on_error}");
        }
    }
    let mut exchange = speed_and_mode("fault");
    let mut refused_at = |now_ms: u64| {
        let mut image = [0x55_u8; 4];
        deliver(&mut exchange, now_ms, &[("line/speed", b"700")]);
        let read = exchange.read_inputs(now_ms, &mut image);
        assert_eq!(read, Err(RuntimeError::IoDriver(speed.into())));
        assert_eq!(image, [0x55; 4]);
        assert_eq!(exchange.health(), faulted(speed));

        deliver(&mut exchange, now_ms + 1, &[("line/speed", b"500")]);
        assert_eq!(exchange.read_inputs(now_ms + 1, &mut image), Ok(()));
        assert_eq!(image, [0xF4, 0x01, 0x55, 0x55]);
    };
    refused_at(1);
    refused_at(3);
}

/// The mappings of one variable have one place in the image, and the newest accepted message of their
/// topics counts there (specification 32 §5): 11 from `line/a`, 22 from `line/b`, 33 from `line/a` again, and
/// of 44 from `line/b` and 55 from `line/a` in one read the 55 that came last. A read without a message
/// repeats the value. Two bits of one byte are two places: `line/x` and `line/y` give bits 0 and 1 of byte
/// 2, and both stay set. Catches the last topic of the list that holds for ever once it had a message, an
/// alternation of the two values, and a bit lost to its neighbour's message.
#[test]
fn of_the_topics_that_fill_one_variable_the_newest_message_counts() {
    let mut params = MqttParams::from_json(concat!(
        r#"{"broker":"127.0.0.1:1883","input_points":["#,
        r#"{"data_type":"i16","image_offset":0,"topic":"line/a"},"#,
        r#"{"data_type":"i16","image_offset":4,"topic":"line/b"},"#,
        r#"{"data_type":"bool","image_offset":2,"image_bit":0,"topic":"line/x"},"#,
        r#"{"data_type":"bool","image_offset":2,"image_bit":1,"topic":"line/y"}]}"#
    ))
    .expect("valid parameters");
    params.input_points[1].image_offset = 0;
    let mut exchange = MqttExchange::new(params, CLIENT_ID, 0);
    connect(&mut exchange, 0);
    let mut turn = |now_ms: u64, messages: &[(&str, &[u8])], expected: [u8; 3]| {
        deliver(&mut exchange, now_ms, messages);
        for read in [1, 2] {
            let mut image = [0_u8; 3];
            assert_eq!(exchange.read_inputs(now_ms + read, &mut image), Ok(()));
            assert_eq!(image, expected, "after {messages:?}");
        }
    };
    turn(1, &[("line/a", b"11"), ("line/x", b"true")], [11, 0, 0b01]);
    turn(4, &[("line/b", b"22"), ("line/y", b"true")], [22, 0, 0b11]);
    turn(7, &[("line/a", b"33")], [33, 0, 0b11]);
    turn(10, &[("line/b", b"44"), ("line/a", b"55")], [55, 0, 0b11]);
}

/// The points of a changed program take over in the running session (specification 32 §5), which sends
/// nothing for them. After a count of 7 and 21.5 °C (`0x41AC_0000`) the changed program has the
/// temperature at byte 0 and the count, now 0 to 10, at byte 4: both values still count, at their new
/// places. With the count from 10 to 20 the 7 is none of its values, and with the temperature an `i32` its
/// F32 bytes are no value either: their bytes stay as they are, the change names both points, 0 and 1, and
/// the 22 that came before the change and was not read yet converts to the new type. Catches a change that
/// begins a new session, writes to the old places, gives the program a value that its type does not have,
/// drops a message, or does not tell the runtime which variables go on with a value of their own.
#[test]
fn a_changed_programs_points_take_over_in_the_running_session() {
    let mut exchange = exchange_of(COUNT_AND_TEMPERATURE);
    connect(&mut exchange, 0);
    deliver(
        &mut exchange,
        1,
        &[("line/count", b"7"), ("line/temp", b"21.5")],
    );
    let mut image = [0x55_u8; 6];
    assert_eq!(exchange.read_inputs(2, &mut image), Ok(()));

    let mut points = exchange.params().input_points.clone();
    points[0].image_offset = 4;
    points[0].accepted = range(0, 10);
    points[1].image_offset = 0;
    let none: [usize; 0] = [];
    assert_eq!(exchange.change_points(points.clone(), Vec::new()), none);
    assert!(exchange.is_connected());
    assert_eq!(exchange.outgoing(), [0u8; 0]);
    let mut image = [0x55_u8; 6];
    assert_eq!(exchange.read_inputs(4, &mut image), Ok(()));
    assert_eq!(image, [0x00, 0x00, 0xAC, 0x41, 7, 0]);

    points[0].accepted = range(10, 20);
    points[1].data_type = PointType::I32;
    assert_eq!(exchange.change_points(points.clone(), Vec::new()), [0, 1]);
    let mut image = [0x55_u8; 6];
    assert_eq!(exchange.read_inputs(6, &mut image), Ok(()));
    assert_eq!(image, [0x55; 6]);

    points[1].data_type = PointType::F32;
    assert_eq!(exchange.change_points(points.clone(), Vec::new()), none);
    deliver(&mut exchange, 8, &[("line/temp", b"22")]);
    points[1].data_type = PointType::I32;
    assert_eq!(exchange.change_points(points, Vec::new()), none);
    assert_eq!(exchange.read_inputs(10, &mut image), Ok(()));
    assert_eq!(image, [22, 0, 0, 0, 0x55, 0x55]);
}

/// Changing the range cannot make the refused 7 a new message. Only a later 7 converts under
/// the new limits. Removing the point must remove its next fault too (specification 32 §8).
#[test]
fn the_reason_of_a_refused_message_stands_while_its_point_does() {
    let mut exchange = exchange_of(COUNT_AND_TEMPERATURE);
    connect(&mut exchange, 0);
    let mut points = exchange.params().input_points.clone();
    points[0].accepted = range(0, 5);
    exchange.change_points(points.clone(), Vec::new());
    deliver(&mut exchange, 2, &[("line/count", b"7")]);
    let mut image = [0x55_u8; 6];
    let refused = Err(RuntimeError::IoDriver(
        r#"mqtt value 7 is outside the variable's range 0..5; topic "line/count""#.into(),
    ));
    assert_eq!(exchange.read_inputs(3, &mut image), refused);

    points[0].image_offset = 4;
    points[1].data_type = PointType::I32;
    points[1].image_offset = 0;
    exchange.change_points(points.clone(), Vec::new());
    assert_eq!(exchange.read_inputs(5, &mut image), refused);

    points[0].accepted = range(0, 10);
    exchange.change_points(points.clone(), Vec::new());
    assert_eq!(exchange.read_inputs(7, &mut image), refused);
    assert_eq!(image, [0x55; 6]);
    deliver(&mut exchange, 8, &[("line/count", b"7")]);
    assert_eq!(exchange.read_inputs(9, &mut image), Ok(()));
    assert_eq!(image, [0x55, 0x55, 0x55, 0x55, 7, 0]);
    assert_eq!(exchange.health(), IoDriverHealth::Ok);

    deliver(&mut exchange, 10, &[("line/temp", b"11")]);
    points[1].accepted = range(0, 10);
    exchange.change_points(points.clone(), Vec::new());
    assert_eq!(
        exchange.read_inputs(11, &mut image),
        Err(RuntimeError::IoDriver(
            r#"mqtt value 11 is outside the variable's range 0..10; topic "line/temp""#.into()
        ))
    );
    points.pop();
    exchange.change_points(points, Vec::new());
    assert_eq!(exchange.read_inputs(12, &mut image), Ok(()));
    assert_eq!(exchange.health(), IoDriverHealth::Ok);
}

/// An output image that waited for the transport has the old program's layout, so a change of the points
/// drops it, and the next image goes out by the new ones (specification 32 §5): the `u16` moves from byte
/// 0 to byte 2. Catches the bytes of another variable published to the topic.
#[test]
fn an_image_that_waits_is_not_published_by_the_changed_points() {
    let mut exchange = exchange_of(concat!(
        r#"{"broker":"127.0.0.1:1883","output_points":[{"data_type":"u16","image_offset":0,"#,
        r#""payload_format":"binary_le","topic":"line/out"}]}"#
    ));
    connect(&mut exchange, 0);
    assert_eq!(exchange.write_outputs(1, &[1, 0, 9, 9]), Ok(()));
    let waits = exchange.write_outputs(2, &[2, 0, 9, 9]);
    assert!(waits.is_err(), "the first image is still on its way");

    let mut outputs = exchange.params().output_points.clone();
    outputs[0].image_offset = 2;
    exchange.change_points(Vec::new(), outputs);
    assert_eq!(take(&mut exchange, 4), publish("line/out", &[1, 0]));
    assert_eq!(exchange.outgoing(), [0u8; 0]);
    assert_eq!(exchange.write_outputs(5, &[8, 8, 3, 0]), Ok(()));
    assert_eq!(take(&mut exchange, 5), publish("line/out", &[3, 0]));
    assert_eq!(exchange.output_health(), IoDriverHealth::Ok);
}
