//! A socket block's traffic as a client reads it (specification 49 §8 item 3): the rows of the
//! answers of `comm.traffic` written out by hand, and a capture read part by part from a scripted
//! runtime.

use std::time::Duration;

use serde_json::json;

use crate::fake_runtime;
use crate::traffic::{
    capture, part, read, read_kept, row, taken, utc, Capture, Held, Part, Row, Taken, KEPT_PARTS,
};
use crate::{ControlClient, ControlEndpoint, ControlError};

/// 2026-12-13T10:15:42.123456Z in microseconds since 1970: 20,800 days (56 years with 14 leap
/// days, then 346 days of 2026) and 36,942 seconds.
const DECEMBER_13: u64 = 1_797_156_942_123_456;

/// The SHA-256 of the bytes 01 to 05 (Python's hashlib), as the trace tests work it out.
const ONE_TO_FIVE_SHA256: &str = "74f81fe167d99b4cb41d6d0ccda82278caee9f3e2f25d5e5a3936ff3dcec60d0";

fn connect(endpoint: &str) -> ControlClient {
    let endpoint = ControlEndpoint::parse(endpoint).expect("a control endpoint");
    ControlClient::connect(&endpoint, None, Duration::from_secs(2))
        .expect("connect to the fake runtime")
}

/// Bytes that went one way, as a row.
fn bytes(seq: u64, time: &str, cycle: u64, direction: &str, hex: &str, text: &str) -> Row {
    Row {
        seq,
        time: time.to_string(),
        held: Held::Bytes {
            cycle,
            direction: direction.to_string(),
            peer: None,
            length: hex.split(' ').filter(|digits| !digits.is_empty()).count(),
            hex: hex.to_string(),
            text: text.to_string(),
        },
    }
}

/// Catches a time that is not UTC, that drops its microseconds, or that is off by a day.
#[test]
fn a_time_is_iso_8601_in_utc_with_microseconds() {
    assert_eq!(utc(DECEMBER_13), "2026-12-13T10:15:42.123456Z");
    assert_eq!(utc(0), "1970-01-01T00:00:00.000000Z");
}

/// Catches a datagram's peer left out of its row or its line, shown on the wrong side of the
/// direction, or given to the bytes of a TCP connection (§8 item 3): the line of a datagram in
/// from 10.0.1.7 port 5005 reads `in from 10.0.1.7:5005`, one out to it `out to 10.0.1.7:5005`,
/// and an empty datagram shows its length 0 with no bytes. The bytes 01 02 03 are `AQID` in
/// base64, and a row of a TCP connection has no peer.
#[test]
fn a_datagram_shows_its_peer_from_or_to() {
    let time = utc(DECEMBER_13);
    let incoming = json!({
        "seq": 4, "time_us": DECEMBER_13, "cycle": 9, "direction": "in", "data": "AQID",
        "peer": "10.0.1.7:5005"
    });
    assert_eq!(
        row(&incoming).expect("a row").line(),
        format!("4 {time} cycle 9 in from 10.0.1.7:5005 3 01 02 03 |...|")
    );
    let outgoing = json!({
        "seq": 5, "time_us": DECEMBER_13, "cycle": 9, "direction": "out", "data": "",
        "peer": "10.0.1.7:5005"
    });
    assert_eq!(
        row(&outgoing).expect("a row").line(),
        format!("5 {time} cycle 9 out to 10.0.1.7:5005 0  ||")
    );
    let stream = json!({
        "seq": 6, "time_us": DECEMBER_13, "cycle": 9, "direction": "in", "data": "AQID"
    });
    assert_eq!(
        row(&stream).expect("a row").line(),
        format!("6 {time} cycle 9 in 3 01 02 03 |...|")
    );
}

/// Catches bytes not in hexadecimal, a byte outside printable ASCII shown as itself, a space shown
/// as `.`, or a piece without its cycle, direction or length; and a line that `ctl traffic` would
/// print in another order.
#[test]
fn bytes_show_their_cycle_direction_length_hexadecimal_and_text() {
    // "AB", NUL, DEL and a space: 41 42 00 7f 20, whose base64 is "QUIAfyA=".
    let piece = json!({
        "seq": 3, "time_us": DECEMBER_13, "cycle": 8, "direction": "out", "data": "QUIAfyA="
    });
    let shown = row(&piece).expect("a row");
    assert_eq!(
        shown,
        bytes(
            3,
            "2026-12-13T10:15:42.123456Z",
            8,
            "out",
            "41 42 00 7f 20",
            "AB.. "
        )
    );
    assert_eq!(
        shown.line(),
        "3 2026-12-13T10:15:42.123456Z cycle 8 out 5 41 42 00 7f 20 |AB.. |"
    );
}

/// Catches an event shown without its members, or read as bytes.
#[test]
fn an_event_shows_its_number_time_and_members() {
    let piece = json!({
        "seq": 2,
        "time_us": 0,
        "event": {"link": "tcp:Main.Client", "event": "connected", "peer": "10.0.0.5:502"}
    });
    let members = r#"{"event":"connected","link":"tcp:Main.Client","peer":"10.0.0.5:502"}"#;
    let shown = row(&piece).expect("a row");
    assert_eq!(
        shown,
        Row {
            seq: 2,
            time: "1970-01-01T00:00:00.000000Z".to_string(),
            held: Held::Event {
                event: members.to_string()
            },
        }
    );
    assert_eq!(
        shown.line(),
        format!("2 1970-01-01T00:00:00.000000Z {members}")
    );
}

/// Catches a row whose members are named otherwise than specification 25 §5.15 names them for
/// Devices & Connections, or an event row that also carries the members of bytes.
#[test]
fn a_row_has_the_members_that_devices_and_connections_lists() {
    let shown = bytes(7, "1970-01-01T00:00:00.000000Z", 1, "in", "01 02 03", "...");
    assert_eq!(
        serde_json::to_value(&shown).expect("a row's JSON"),
        json!({
            "seq": 7, "time": "1970-01-01T00:00:00.000000Z", "cycle": 1, "direction": "in",
            "length": 3, "hex": "01 02 03", "text": "..."
        })
    );
    let event = row(&json!({"seq": 8, "time_us": 0, "event": {"event": "closed"}})).expect("a row");
    assert_eq!(
        serde_json::to_value(&event).expect("a row's JSON"),
        json!({"seq": 8, "time": "1970-01-01T00:00:00.000000Z", "event": r#"{"event":"closed"}"#})
    );
}

/// Catches `next` or `lost` misread, which would make a client read a piece twice, skip pieces,
/// or hide that some were displaced.
#[test]
fn a_part_gives_its_rows_its_next_and_whether_pieces_were_lost() {
    let answer = json!({
        "pieces": [{"seq": 7, "time_us": 0, "cycle": 1, "direction": "in", "data": "AQID"}],
        "next": 7,
        "lost": true
    });
    assert_eq!(
        part(&answer).expect("a part"),
        Part {
            rows: vec![bytes(
                7,
                "1970-01-01T00:00:00.000000Z",
                1,
                "in",
                "01 02 03",
                "..."
            )],
            next: 7,
            lost: true,
        }
    );
    let caught_up = json!({"pieces": [], "next": 7});
    assert_eq!(
        part(&caught_up).expect("a part"),
        Part {
            rows: Vec::new(),
            next: 7,
            lost: false,
        }
    );
}

/// Catches an answer that is no part of the traffic, or a piece without its bytes, shown as if it
/// were whole.
#[test]
fn an_answer_that_is_no_part_of_the_traffic_is_an_error() {
    assert!(part(&json!({"pieces": []})).is_err(), "no next");
    let without_bytes = json!({"seq": 1, "time_us": 0, "cycle": 1, "direction": "in"});
    assert!(row(&without_bytes).is_err(), "no data");
    let not_base64 = json!({"seq": 1, "time_us": 0, "cycle": 1, "direction": "in", "data": "*"});
    assert!(row(&not_base64).is_err(), "not base64");
}

/// Catches a capture read without its id, its length or its SHA-256, which the parts and the file
/// are checked against.
#[test]
fn a_capture_answer_names_its_id_its_length_and_its_sha256() {
    let sha256 = "ab".repeat(32);
    assert_eq!(
        taken(&json!({ "capture": 2, "bytes": 1_234, "sha256": sha256 })).expect("a capture"),
        Taken {
            capture: 2,
            bytes: 1_234,
            sha256: sha256.clone(),
        }
    );
    for answer in [
        json!({ "bytes": 1, "sha256": sha256 }),
        json!({ "capture": 1, "sha256": sha256 }),
        json!({ "capture": 1, "bytes": 1 }),
        json!({ "capture": "1", "bytes": 1, "sha256": sha256 }),
    ] {
        assert!(taken(&answer).is_err(), "{answer}");
    }
}

/// Catches a read that does not name the link, that asks from the oldest piece when it follows
/// on, or that asks after a piece when it starts.
#[test]
fn a_read_asks_for_the_links_traffic_after_the_piece_it_follows_on_from() {
    let runtime = fake_runtime::answering(vec![
        r#"{"id":1,"ok":true,"result":{"pieces":[{"seq":4,"time_us":0,"cycle":2,"direction":"out","data":"QQ=="}],"next":4}}"#.to_string(),
        r#"{"id":2,"ok":true,"result":{"pieces":[],"next":4}}"#.to_string(),
    ]);
    let mut client = connect(&runtime.endpoint);
    let first = read(&mut client, "tcp:Main.Scale", None).expect("the first part");
    assert_eq!(
        first.rows,
        [bytes(4, "1970-01-01T00:00:00.000000Z", 2, "out", "41", "A")]
    );
    let caught_up = read(&mut client, "tcp:Main.Scale", Some(first.next)).expect("the next part");
    assert_eq!(caught_up.rows, Vec::<Row>::new(), "no piece after piece 4");
    drop(client);
    let params: Vec<_> = runtime
        .requests()
        .into_iter()
        .map(|request| (request["type"].clone(), request["params"].clone()))
        .collect();
    assert_eq!(
        params,
        [
            (json!("comm.traffic"), json!({"link": "tcp:Main.Scale"})),
            (
                json!("comm.traffic"),
                json!({"link": "tcp:Main.Scale", "after": 4})
            ),
        ]
    );
}

/// Catches a reader that stops after the first part, which would show only the oldest 256 pieces
/// or 4 KiB of what the runtime keeps; that reads a part again or skips one; or that drops a
/// part's `lost`. Worked by hand: the parts after piece 3 are pieces 4 and 5 (displaced pieces
/// before them), then piece 9, then none; the whole is pieces 4, 5 and 9, `next` 9, `lost`.
#[test]
fn a_kept_read_follows_the_parts_until_one_holds_no_piece() {
    let runtime = fake_runtime::answering(vec![
        r#"{"id":1,"ok":true,"result":{"pieces":[{"seq":4,"time_us":0,"cycle":2,"direction":"out","data":"QQ=="},{"seq":5,"time_us":0,"cycle":2,"direction":"in","data":"Qg=="}],"next":5,"lost":true}}"#.to_string(),
        r#"{"id":2,"ok":true,"result":{"pieces":[{"seq":9,"time_us":0,"cycle":3,"direction":"out","data":"Qw=="}],"next":9}}"#.to_string(),
        r#"{"id":3,"ok":true,"result":{"pieces":[],"next":9}}"#.to_string(),
    ]);
    let mut client = connect(&runtime.endpoint);
    let kept = read_kept(&mut client, "tcp:Main.Scale", Some(3)).expect("the kept traffic");
    drop(client);
    let at_1970 = "1970-01-01T00:00:00.000000Z";
    assert_eq!(
        kept,
        Part {
            rows: vec![
                bytes(4, at_1970, 2, "out", "41", "A"),
                bytes(5, at_1970, 2, "in", "42", "B"),
                bytes(9, at_1970, 3, "out", "43", "C"),
            ],
            next: 9,
            lost: true,
        }
    );
    let afters: Vec<_> = runtime
        .requests()
        .into_iter()
        .map(|request| request["params"]["after"].clone())
        .collect();
    assert_eq!(afters, [json!(3), json!(5), json!(9)]);
}

/// Catches a reader held by traffic that keeps coming: it reads at most 16 parts, what a computer
/// keeps of one block (4,096 pieces in parts of 256), and answers the last part's `next`, from
/// which the next read follows on. Here every part holds one new piece.
#[test]
fn a_kept_read_stops_after_what_the_runtime_keeps_of_one_block() {
    assert_eq!(KEPT_PARTS, 16);
    let parts: Vec<String> = (1..=17)
        .map(|seq| {
            format!(
                r#"{{"id":{seq},"ok":true,"result":{{"pieces":[{{"seq":{seq},"time_us":0,"cycle":1,"direction":"in","data":"AA=="}}],"next":{seq}}}}}"#
            )
        })
        .collect();
    let runtime = fake_runtime::answering(parts);
    let mut client = connect(&runtime.endpoint);
    let kept = read_kept(&mut client, "tcp:Main.Scale", None).expect("the kept traffic");
    drop(client);
    assert_eq!(kept.rows.len(), 16);
    assert_eq!(kept.next, 16);
    assert!(!kept.lost);
    assert_eq!(runtime.requests().len(), 16, "no 17th part is asked for");
}

/// Catches a capture read from another offset or another capture, a part dropped or repeated, and
/// a capture that the runtime was not asked to take as pcapng. Worked by hand as the trace tests
/// work their file: a capture of the bytes 01 to 05 in parts of 3 and 2 bytes, "AQID" with the
/// CRC-32 55bc801d, then "BAU=" with 55df2374.
#[test]
fn a_capture_is_taken_as_pcapng_and_read_whole_in_its_parts() {
    let runtime = fake_runtime::answering(vec![
        format!(r#"{{"id":1,"ok":true,"result":{{"capture":3,"bytes":5,"sha256":"{ONE_TO_FIVE_SHA256}"}}}}"#),
        r#"{"id":2,"ok":true,"result":{"offset":0,"data":"AQID","crc32":"55bc801d","next_offset":3}}"#.to_string(),
        r#"{"id":3,"ok":true,"result":{"offset":3,"data":"BAU=","crc32":"55df2374","next_offset":5}}"#.to_string(),
    ]);
    let mut client = connect(&runtime.endpoint);
    let taken = capture(&mut client, "tcp:Main.Scale").expect("the capture reads");
    drop(client);
    assert_eq!(
        taken,
        Capture {
            file: vec![1, 2, 3, 4, 5],
            sha256: ONE_TO_FIVE_SHA256.to_string(),
        }
    );
    let params: Vec<_> = runtime
        .requests()
        .into_iter()
        .map(|request| request["params"].clone())
        .collect();
    assert_eq!(
        params,
        [
            json!({"link": "tcp:Main.Scale", "format": "pcapng"}),
            json!({"capture": 3, "offset": 0}),
            json!({"capture": 3, "offset": 3}),
        ]
    );
}

/// Catches a capture whose file does not match the SHA-256 that the runtime gave, taken as whole.
#[test]
fn a_capture_whose_file_differs_is_refused() {
    let runtime = fake_runtime::answering(vec![
        format!(r#"{{"id":1,"ok":true,"result":{{"capture":3,"bytes":3,"sha256":"{ONE_TO_FIVE_SHA256}"}}}}"#),
        r#"{"id":2,"ok":true,"result":{"offset":0,"data":"AQID","crc32":"55bc801d","next_offset":3}}"#.to_string(),
    ]);
    let mut client = connect(&runtime.endpoint);
    let refused = capture(&mut client, "tcp:Main.Scale");
    drop(client);
    assert!(
        matches!(&refused, Err(ControlError::Malformed(text)) if text.contains("the capture read has 3 bytes")),
        "{refused:?}"
    );
}
