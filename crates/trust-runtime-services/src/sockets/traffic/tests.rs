//! `comm.traffic` through the control request pipeline (specification 49 §8 item 3): the answer's
//! members, following with `after`, `lost`, a link without traffic, and the Engineer role. The
//! expected values are written out from the specification's piece form.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt::Write as _;
use core::net::{Ipv4Addr, SocketAddrV4};

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde_json::{json, Value};
use trust_runtime_core::crc32;
use trust_runtime_core::deployment::sha256;
use trust_runtime_core::sockets::client::Ends;
use trust_runtime_core::sockets::history::{Kind, Record};
use trust_runtime_core::sockets::traffic::{Bytes, Direction, Limits, Traffic};

use crate::access::AccessRole;
use crate::dispatch::prepare_line;
use crate::tests::fake_host::FakeHost;

const LINK: &str = "tcp:Main.Client";

fn connected() -> Record {
    Record {
        link: String::from(LINK),
        kind: Kind::Connected,
        local: None,
        peer: String::from("10.0.0.5:502"),
        address: None,
        error: None,
        text: None,
        attempts: None,
        down_ms: None,
        open_ms: None,
        carried: None,
        repeats: None,
    }
}

/// `data`, which went `direction` in `cycle` on the block's connection; the answer does not show
/// the connection's ends.
fn sent(cycle: u64, direction: Direction, data: alloc::vec::Vec<u8>) -> Bytes {
    Bytes {
        direction,
        cycle,
        ends: Ends {
            local: Some(SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 2), 50_312)),
            peer: SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 5), 502),
        },
        data,
        datagram: false,
    }
}

/// A datagram that went `direction` in `cycle` between this computer and `peer`, port `port`.
fn datagram(cycle: u64, direction: Direction, peer: [u8; 4], port: u16, data: Vec<u8>) -> Bytes {
    Bytes {
        direction,
        cycle,
        ends: Ends {
            local: Some(SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 2), 5_005)),
            peer: SocketAddrV4::new(Ipv4Addr::from(peer), port),
        },
        data,
        datagram: true,
    }
}

fn host_with(traffic: Traffic) -> FakeHost {
    FakeHost {
        traffic: Some((LINK, traffic)),
        ..FakeHost::running()
    }
}

fn answer(host: &FakeHost, line: &str) -> Value {
    serde_json::from_str(&prepare_line(line, host, Some("unix")).response).expect("response JSON")
}

/// Catches a piece without its number, time, cycle or direction, bytes not in base64, or an event
/// that does not carry the event store's members.
#[test]
fn comm_traffic_answers_the_pieces_in_order_with_their_members() {
    let mut traffic = Traffic::new(Limits::COMPUTER);
    traffic.bytes(1, 1_000, sent(7, Direction::Out, vec![1, 2, 3]));
    traffic.event(2, 1_500, connected());
    traffic.bytes(3, 2_000, sent(8, Direction::In, vec![0x41, 0x42]));
    let host = host_with(traffic);
    let answer = answer(
        &host,
        r#"{"id":1,"type":"comm.traffic","params":{"link":"tcp:Main.Client"}}"#,
    );
    assert_eq!(answer["ok"], json!(true), "{answer}");
    assert_eq!(
        answer["result"],
        json!({
            "pieces": [
                {"seq": 1, "time_us": 1_000, "cycle": 7, "direction": "out", "data": "AQID"},
                {"seq": 2, "time_us": 1_500, "event": {
                    "link": "tcp:Main.Client", "event": "connected", "peer": "10.0.0.5:502"
                }},
                {"seq": 3, "time_us": 2_000, "cycle": 8, "direction": "in", "data": "QUI="},
            ],
            "next": 3,
        })
    );
}

/// Catches a datagram piece without its peer, or an empty datagram that no piece shows, and a peer
/// given to the pieces of a TCP connection (§8 item 3): a datagram of 0 bytes came in from
/// 10.0.0.9 port 40000, and one of 3 bytes went out to 10.0.0.5 port 5005. The peer is
/// `<address>:<port>`, and the bytes 1, 2, 3 are `AQID` in base64.
#[test]
fn a_datagram_piece_gives_its_peer_also_without_bytes() {
    let mut traffic = Traffic::new(Limits::COMPUTER);
    traffic.bytes(
        1,
        1_000,
        datagram(7, Direction::In, [10, 0, 0, 9], 40_000, vec![]),
    );
    traffic.bytes(
        2,
        2_000,
        datagram(8, Direction::Out, [10, 0, 0, 5], 5_005, vec![1, 2, 3]),
    );
    traffic.bytes(3, 3_000, sent(9, Direction::Out, vec![1, 2, 3]));
    let host = host_with(traffic);
    let answer = answer(
        &host,
        r#"{"id":1,"type":"comm.traffic","params":{"link":"tcp:Main.Client"}}"#,
    );
    assert_eq!(answer["ok"], json!(true), "{answer}");
    assert_eq!(
        answer["result"],
        json!({
            "pieces": [
                {"seq": 1, "time_us": 1_000, "cycle": 7, "direction": "in", "data": "",
                 "peer": "10.0.0.9:40000"},
                {"seq": 2, "time_us": 2_000, "cycle": 8, "direction": "out", "data": "AQID",
                 "peer": "10.0.0.5:5005"},
                {"seq": 3, "time_us": 3_000, "cycle": 9, "direction": "out", "data": "AQID"},
            ],
            "next": 3,
        })
    );
}

/// Catches `after` ignored, `lost` missing after a displacement, or `lost` given when nothing was
/// lost: two pieces of 3 bytes in a traffic of 4 bytes keep only the second.
#[test]
fn after_follows_on_and_lost_says_that_pieces_were_displaced() {
    let mut traffic = Traffic::new(Limits {
        bytes: 4,
        pieces: 10,
    });
    traffic.bytes(1, 10, sent(1, Direction::In, vec![1, 2, 3]));
    traffic.bytes(2, 20, sent(1, Direction::In, vec![4, 5, 6]));
    let host = host_with(traffic);
    let behind = answer(
        &host,
        r#"{"id":2,"type":"comm.traffic","params":{"link":"tcp:Main.Client","after":0}}"#,
    );
    assert_eq!(
        behind["result"],
        json!({
            "pieces": [{"seq": 2, "time_us": 20, "cycle": 1, "direction": "in", "data": "BAUG"}],
            "next": 2,
            "lost": true,
        })
    );
    let caught_up = answer(
        &host,
        r#"{"id":3,"type":"comm.traffic","params":{"link":"tcp:Main.Client","after":2}}"#,
    );
    assert_eq!(caught_up["result"], json!({"pieces": [], "next": 2}));
}

/// Catches a link without traffic answered as an empty traffic, which would hide a mistyped name.
#[test]
fn a_link_that_no_tcp_or_udp_block_has_is_refused() {
    let host = host_with(Traffic::new(Limits::COMPUTER));
    let answer = answer(
        &host,
        r#"{"id":4,"type":"comm.traffic","params":{"link":"udp:Main.Other"}}"#,
    );
    assert_eq!(answer["ok"], json!(false));
    assert_eq!(
        answer["error"],
        json!("no traffic for 'udp:Main.Other': no TCP or UDP block has this link")
    );
    assert_eq!(answer["error_code"], json!("no_traffic"));
}

/// Catches a request without a link, with a link that is no text, with an `after` that is no
/// piece's number, with another format than pcapng, or that mixes the members of a part of the
/// traffic, of a capture and of a part of a capture, answered as if it were well formed.
#[test]
fn malformed_parameters_are_refused() {
    let host = host_with(Traffic::new(Limits::COMPUTER));
    for (params, error) in [
        (r"{}", "invalid params: missing link"),
        (
            r#"{"link":5}"#,
            "invalid params: link must be a link's name",
        ),
        (
            r#"{"link":"tcp:Main.Client","after":-1}"#,
            "invalid params: after must be a piece's number",
        ),
        (
            r#"{"link":"tcp:Main.Client","part":0}"#,
            "invalid params: unknown parameter field",
        ),
        (
            r#"{"link":"tcp:Main.Client","offset":0}"#,
            "invalid params: offset goes with capture",
        ),
        (
            r#"{"link":"tcp:Main.Client","format":"pcap"}"#,
            "invalid params: format must be \"pcapng\"",
        ),
        (
            r#"{"link":"tcp:Main.Client","format":"pcapng","after":1}"#,
            "invalid params: after goes without format",
        ),
        (r#"{"capture":1}"#, "invalid params: missing offset"),
        (
            r#"{"capture":1,"offset":-1}"#,
            "invalid params: offset must be a whole number of bytes",
        ),
        (
            r#"{"capture":"1","offset":0}"#,
            "invalid params: capture must be a capture's id",
        ),
        (
            r#"{"capture":1,"offset":0,"link":"tcp:Main.Client"}"#,
            "invalid params: capture goes with offset alone",
        ),
    ] {
        let line = alloc::format!(r#"{{"id":5,"type":"comm.traffic","params":{params}}}"#);
        let answer = answer(&host, &line);
        assert_eq!(answer["error"], json!(error), "{params}");
    }
}

/// Catches the traffic, which may hold a protocol's passwords, given to a role below Engineer.
#[test]
fn only_the_engineer_role_reads_the_traffic() {
    let host = FakeHost {
        requires_auth: true,
        pairing: Some(("viewer-token", AccessRole::Viewer)),
        ..host_with(Traffic::new(Limits::COMPUTER))
    };
    let answer = answer(
        &host,
        r#"{"id":6,"type":"comm.traffic","auth":"viewer-token","params":{"link":"tcp:Main.Client"}}"#,
    );
    assert_eq!(answer["ok"], json!(false));
    assert_eq!(answer["error"], json!("forbidden: requires role engineer"));
}

/// The client's traffic for a capture: its connection's opening from 10.0.0.2 port 50312, 10,000
/// bytes out, so that the file takes several parts, and 2 bytes in.
fn client_traffic() -> Traffic {
    let mut traffic = Traffic::new(Limits::COMPUTER);
    traffic.event(
        1,
        1_000,
        Record {
            local: Some(SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 2), 50_312)),
            ..connected()
        },
    );
    traffic.bytes(2, 2_000, sent(7, Direction::Out, vec![0x55; 10_000]));
    traffic.bytes(3, 3_000, sent(8, Direction::In, vec![0x41, 0x42]));
    traffic
}

fn request(host: &FakeHost, params: &str) -> Value {
    answer(
        host,
        &alloc::format!(r#"{{"id":7,"type":"comm.traffic","params":{params}}}"#),
    )
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// Catches a capture whose parts do not follow on from offset 0, carry more than a trace's part
/// of 4,096 bytes, give another CRC-32 than their bytes', or add up to another file than the one
/// whose length and SHA-256 the capture gave; and a file without the section header first or
/// without the event's members as its comment (§8 item 3).
#[test]
fn comm_traffic_takes_a_capture_and_answers_its_file_in_parts() {
    let host = host_with(client_traffic());
    let taken = request(&host, r#"{"link":"tcp:Main.Client","format":"pcapng"}"#);
    assert_eq!(taken["ok"], json!(true), "{taken}");
    assert_eq!(taken["result"]["capture"], json!(1));
    let bytes = usize::try_from(taken["result"]["bytes"].as_u64().expect("bytes")).expect("bytes");
    assert!(bytes > 10_000, "the 10,000 bytes and more: {bytes}");
    let mut file = Vec::new();
    let mut sizes = Vec::new();
    while file.len() < bytes {
        let part = request(
            &host,
            &alloc::format!(r#"{{"capture":1,"offset":{}}}"#, file.len()),
        );
        let result = &part["result"];
        assert_eq!(result["offset"], json!(file.len()), "{part}");
        let data = STANDARD
            .decode(result["data"].as_str().expect("data"))
            .expect("base64");
        assert_eq!(
            result["crc32"],
            json!(alloc::format!("{:08x}", crc32::checksum(&data)))
        );
        assert_eq!(result["next_offset"], json!(file.len() + data.len()));
        sizes.push(data.len());
        file.extend(data);
    }
    assert_eq!(
        sizes,
        [4_096, 4_096, bytes - 8_192],
        "parts of 4,096 bytes, the last the rest"
    );
    assert_eq!(taken["result"]["sha256"], json!(hex(&sha256(&file))));
    assert_eq!(
        file[..4],
        [0x0A, 0x0D, 0x0D, 0x0A],
        "the section header first"
    );
    let comment = br#"{"event":"connected","link":"tcp:Main.Client","local":"10.0.0.2:50312","peer":"10.0.0.5:502"}"#;
    assert!(
        file.windows(comment.len()).any(|window| window == comment),
        "the opening's comment holds the event's members"
    );
}

/// Catches a runtime that keeps more than its latest capture, or numbers a new one as the old:
/// the parts of capture 1 are refused once capture 2 is taken.
#[test]
fn a_new_capture_takes_the_place_of_the_one_before() {
    let host = host_with(client_traffic());
    let first = request(&host, r#"{"link":"tcp:Main.Client","format":"pcapng"}"#);
    let second = request(&host, r#"{"link":"tcp:Main.Client","format":"pcapng"}"#);
    assert_eq!(
        (&first["result"]["capture"], &second["result"]["capture"]),
        (&json!(1), &json!(2))
    );
    let old = request(&host, r#"{"capture":1,"offset":0}"#);
    assert_eq!(old["ok"], json!(false));
    assert_eq!(
        old["error"],
        json!("no capture 1: the runtime keeps its latest capture only")
    );
    assert_eq!(old["error_code"], json!("unknown_capture"));
    assert_eq!(
        request(&host, r#"{"capture":2,"offset":0}"#)["ok"],
        json!(true)
    );
}

/// Catches a part asked for past the file's end answered as an empty part, and a capture of a
/// link that no block has answered as an empty file.
#[test]
fn an_offset_past_the_file_and_a_link_without_traffic_are_refused() {
    let host = host_with(client_traffic());
    let taken = request(&host, r#"{"link":"tcp:Main.Client","format":"pcapng"}"#);
    let bytes = taken["result"]["bytes"].as_u64().expect("bytes");
    let past = request(
        &host,
        &alloc::format!(r#"{{"capture":1,"offset":{bytes}}}"#),
    );
    assert_eq!(
        past["error"],
        json!(alloc::format!(
            "invalid params: offset {bytes} is past the capture's {bytes} bytes"
        ))
    );
    let none = request(&host, r#"{"link":"udp:Main.Other","format":"pcapng"}"#);
    assert_eq!(none["error_code"], json!("no_traffic"));
}
