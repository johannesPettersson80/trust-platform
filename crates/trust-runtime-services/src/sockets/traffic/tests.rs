//! `comm.traffic` through the control request pipeline (specification 49 §8 item 3): the answer's
//! members, following with `after`, `lost`, a link without traffic, and the Engineer role. The
//! expected values are written out from the specification's piece form.

use alloc::string::String;
use alloc::vec;

use core::net::{Ipv4Addr, SocketAddrV4};

use serde_json::{json, Value};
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

/// Catches a request without a link, with a link that is no text, or with an `after` that is no
/// piece's number, answered as if it were well formed.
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
            r#"{"link":"tcp:Main.Client","offset":0}"#,
            "invalid params: unknown parameter field",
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
