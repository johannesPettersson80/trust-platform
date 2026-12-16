//! The parts and requests of a connection's points, as specification 51 §10 item 6 limits them.

use trust_s7::{Area, Cause};

use super::super::config::parse_s7_toml;
use super::*;

/// The points of a connection that `lines` name, each as `(var, address, type, access)`.
fn points(lines: &[(&str, &str, &str, &str)]) -> Vec<S7Point> {
    let mut text = String::from("[[connections]]\nname = \"c\"\nhost = \"h\"\nslot = 1\n");
    for (var, address, ty, access) in lines {
        text.push_str(&format!(
            "[[connections.points]]\nvar = \"{var}\"\naddress = \"{address}\"\ntype = \"{ty}\"\naccess = \"{access}\"\n"
        ));
    }
    parse_s7_toml(&text).unwrap().connections.remove(0).points
}

/// A `STRING[254]` holds 256 bytes, more than one item carries in a PDU of 240: a read goes in
/// parts of 222 bytes and 34, from byte 0 and byte 222; a write in parts of 212 and 44. Catches a
/// part of the wrong size, which the CPU would refuse with error 0x8500, and a second part that
/// starts at byte 0 again.
#[test]
fn a_long_string_goes_in_parts_of_the_pdu() {
    let reads = Plan::new(&points(&[("text", "DB1.DBB0", "STRING[254]", "read")]), 240);
    let part = |offset, byte, length| Part {
        point: 0,
        offset,
        item: Item::bytes(Area::DataBlock(1), byte, length),
    };
    assert_eq!(reads.reads, [part(0, 0, 222), part(222, 222, 34)]);
    assert!(reads.writes.is_empty());
    let writes = Plan::new(
        &points(&[("text", "DB1.DBB0", "STRING[254]", "write")]),
        240,
    );
    assert_eq!(writes.writes, [part(0, 0, 212), part(212, 212, 44)]);
    assert!(writes.reads.is_empty());
}

/// A bit is one item of one bit, a `LREAL` one item of eight bytes, and the points keep their
/// order and their place in the connection's points whatever their access.
#[test]
fn each_point_is_an_item_of_its_own_width() {
    let plan = Plan::new(
        &points(&[
            ("flag", "M10.3", "BOOL", "read"),
            ("setpoint", "DB10.DBD8", "REAL", "write"),
            ("big", "DB2.DBB16", "LREAL", "read"),
        ]),
        480,
    );
    assert_eq!(plan.reads.len(), 2);
    assert_eq!(plan.reads[0].point, 0);
    assert_eq!(plan.reads[0].item, Item::bit(Area::Flags, 10, 3));
    assert_eq!(plan.reads[1].point, 2);
    assert_eq!(plan.reads[1].item, Item::bytes(Area::DataBlock(2), 16, 8));
    assert_eq!(plan.writes.len(), 1);
    assert_eq!(plan.writes[0].point, 1);
    assert_eq!(plan.writes[0].item, Item::bytes(Area::DataBlock(10), 8, 4));
}

/// Twenty-five REALs read in as few requests as the PDU allows: 20 and 5 in a PDU of 960, where a
/// request carries at most 20 items; 19 and 6 in a PDU of 240, where the request's own 12 + 19 ×
/// 12 = 240 bytes fill it. Catches a request that exceeds the PDU, which the CPU refuses.
#[test]
fn reads_fill_each_request_up_to_the_pdu_size() {
    let lines: Vec<(String, String)> = (0..25)
        .map(|index| (format!("v{index}"), format!("DB1.DBD{}", index * 4)))
        .collect();
    let lines: Vec<(&str, &str, &str, &str)> = lines
        .iter()
        .map(|(var, address)| (var.as_str(), address.as_str(), "REAL", "read"))
        .collect();
    let plan = Plan::new(&points(&lines), 960);
    assert_eq!(plan.read_requests(960), [0..20, 20..25]);
    let plan = Plan::new(&points(&lines), 240);
    assert_eq!(plan.read_requests(240), [0..19, 19..25]);
}

/// Four `STRING[100]` writes are 102 bytes each, 12 + 4 + 102 = 118 bytes of a request: three fit
/// a PDU of 480 (12 + 3 × 118 = 366; the fourth makes 484), one fits a PDU of 240.
#[test]
fn writes_fill_each_request_up_to_the_pdu_size() {
    let lines: Vec<(String, String)> = (0..4)
        .map(|index| (format!("t{index}"), format!("DB1.DBB{}", index * 102)))
        .collect();
    let lines: Vec<(&str, &str, &str, &str)> = lines
        .iter()
        .map(|(var, address)| (var.as_str(), address.as_str(), "STRING[100]", "write"))
        .collect();
    let plan = Plan::new(&points(&lines), 480);
    let items: Vec<Item> = plan.writes.iter().map(|part| part.item).collect();
    assert_eq!(write_requests(480, &items), [0..3, 3..4]);
    assert_eq!(write_requests(240, &items), [0..1, 1..2, 2..3, 3..4]);
}

/// The parts of a split string put their bytes at their offsets, and the answers of other points
/// stay apart: 222 bytes of `A` then 34 of `B` make the 256 bytes of the string in order.
#[test]
fn the_parts_of_a_point_are_put_together_at_their_offsets() {
    let points = points(&[
        ("text", "DB1.DBB0", "STRING[254]", "read"),
        ("speed", "DB2.DBD0", "REAL", "read"),
    ]);
    let plan = Plan::new(&points, 240);
    let mut gathered = Gathered::default();
    gathered.request(
        &points,
        &plan.reads,
        Ok(vec![
            Ok(vec![b'A'; 222]),
            Ok(vec![b'B'; 34]),
            Ok(vec![0x42, 0xC8, 0, 0]),
        ]),
    );
    let answers = gathered.into_points();
    let text = answers[&0].as_ref().unwrap();
    assert_eq!(text.len(), 256);
    assert!(text[..222].iter().all(|byte| *byte == b'A'));
    assert!(text[222..].iter().all(|byte| *byte == b'B'));
    assert_eq!(answers[&1].as_ref().unwrap(), &[0x42, 0xC8, 0, 0]);
}

/// A point of two parts whose second part the CPU refuses is refused whole, with the point's
/// address and global in the text, and the other point is answered (§7 items 2 and 3).
#[test]
fn a_point_with_a_refused_part_is_refused_whole() {
    let points = points(&[
        ("text", "DB1.DBB0", "STRING[254]", "read"),
        ("speed", "DB2.DBD0", "REAL", "read"),
    ]);
    let plan = Plan::new(&points, 240);
    let mut gathered = Gathered::default();
    gathered.request(
        &points,
        &plan.reads,
        Ok(vec![Ok(vec![b'A'; 222]), Err(0x05), Ok(vec![0, 0, 0, 0])]),
    );
    let answers = gathered.into_points();
    let failure = answers[&0].as_ref().unwrap_err();
    assert_eq!(failure.cause(), Cause::AddressOutOfRange);
    assert_eq!(
        failure.text(),
        "DB1.DBB0 (text): address out of range (item error 0x05)"
    );
    assert!(answers[&1].is_ok());
}

/// A request refused as a whole fails every point it carried with the one failure.
#[test]
fn a_refused_request_fails_every_point_it_carried() {
    let points = points(&[
        ("a", "DB1.DBD0", "REAL", "read"),
        ("b", "DB1.DBD4", "REAL", "read"),
    ]);
    let plan = Plan::new(&points, 480);
    let mut gathered = Gathered::default();
    let refused = Failure::refused("10.0.1.7", 0x81, 0x04);
    gathered.request(&points, &plan.reads, Err(refused.clone()));
    let answers = gathered.into_points();
    assert_eq!(answers[&0].as_ref().unwrap_err(), &refused);
    assert_eq!(answers[&1].as_ref().unwrap_err(), &refused);
}
