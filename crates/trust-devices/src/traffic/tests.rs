//! What a socket block's connection carries, read from a scripted runtime (specification 25 §5.13).
//! The expected values are worked out from specification 49 §8.

use serde_json::{json, Value};

use super::{answer, capture_name, test, Place, TrafficReply, TrafficRequest};
use crate::fake_runtime::{FakeRuntime, Reply, Script};
use crate::request::HostFacts;
use crate::test_project::TempFolder;

/// 2026-12-13T10:15:42.123456Z in microseconds since 1970: 20,800 days (56 years with 14 leap
/// days, then 346 days of 2026) and 36,942 seconds.
const DECEMBER_13: u64 = 1_797_156_942_123_456;

/// The SHA-256 of the bytes 01 02 03 (Python's hashlib).
const ONE_TO_THREE_SHA256: &str =
    "039058c6f2c0cb492c533b0a4d14ef77cc0f78abccced5287d84a1a2011cfb81";

fn place(runtime: &FakeRuntime) -> Place {
    Place {
        endpoint: runtime.endpoint.clone(),
        link: "tcp:Main.Scale".to_owned(),
    }
}

fn request() -> TrafficRequest {
    TrafficRequest {
        session: "dc-test".to_owned(),
        item: "scale".to_owned(),
        after: None,
        file: None,
        host: HostFacts::default(),
    }
}

/// The type and parameters of each request that `runtime` received.
fn asked(runtime: &FakeRuntime) -> Vec<(Value, Value)> {
    runtime
        .requests()
        .into_iter()
        .map(|request| (request["type"].clone(), request["params"].clone()))
        .collect()
}

/// Catches bytes in other words than `ctl traffic` prints, an event shown as the runtime's raw members, a
/// `next` or `lost` that is dropped, which would read a piece twice or hide displaced ones, and a read
/// that does not go on after the last piece that the panel has. The runtime answers the part after piece
/// 3, then none.
#[test]
fn a_read_answers_what_followed_the_last_piece() {
    let runtime = FakeRuntime::start(Script::default().answer_in_turn(
        "comm.traffic",
        vec![
            Reply::Result(json!({
                "pieces": [
                    // "AB", whose base64 is "QUI=".
                    {"seq": 4, "time_us": DECEMBER_13, "cycle": 2, "direction": "out", "data": "QUI="},
                    {"seq": 5, "time_us": 0, "event": {"event": "closed", "link": "tcp:Main.Scale"}}
                ],
                "next": 5,
                "lost": true
            })),
            Reply::Result(json!({"pieces": [], "next": 5})),
        ],
    ));
    let read = answer(
        &place(&runtime),
        &TrafficRequest {
            after: Some(3),
            ..request()
        },
        &HostFacts::default(),
    )
    .expect("the traffic");
    let mut read = serde_json::to_value(read).expect("its JSON");
    let name = read["capture_name"].take();
    assert_eq!(
        read,
        json!({
            "rows": [
                {"seq": 4, "time": "2026-12-13T10:15:42.123456Z", "cycle": 2, "direction": "out",
                 "length": 2, "hex": "41 42", "text": "AB"},
                {"seq": 5, "time": "1970-01-01T00:00:00.000000Z", "event": "Closed by the program"}
            ],
            "next": 5,
            "lost": true,
            "capture_name": null
        })
    );
    assert!(
        name.as_str()
            .is_some_and(|name| name.starts_with("traffic-") && name.ends_with("Z.pcapng")),
        "{name}"
    );
    let read = |after: u64| {
        (
            json!("comm.traffic"),
            json!({"link": "tcp:Main.Scale", "after": after}),
        )
    };
    assert_eq!(asked(&runtime), [read(3), read(5)]);
}

/// Catches a refusal of the runtime replaced by another text, or answered as no traffic.
#[test]
fn a_refusal_keeps_the_runtimes_words() {
    let runtime = FakeRuntime::start(Script::default().answer(
        "comm.traffic",
        Reply::Raw(
            r#"{"id":1,"ok":false,"error":"no traffic for 'tcp:Main.Scale': no TCP or UDP block has this link"}"#,
        ),
    ));
    let refused =
        answer(&place(&runtime), &request(), &HostFacts::default()).expect_err("a refusal");
    assert_eq!(refused.code, "traffic_refused");
    assert_eq!(
        refused.message,
        "no traffic for 'tcp:Main.Scale': no TCP or UDP block has this link"
    );
}

/// Catches a capture whose bytes are answered instead of written, or written elsewhere than the user
/// chose. The runtime answers the capture's length and SHA-256, then its one part, 01 02 03 with the
/// CRC-32 55bc801d (Python's zlib).
#[test]
fn a_capture_is_written_to_the_file_that_the_user_chose() {
    let runtime = FakeRuntime::start(Script::default().answer_in_turn(
        "comm.traffic",
        vec![
            Reply::Result(json!({"capture": 1, "bytes": 3, "sha256": ONE_TO_THREE_SHA256})),
            Reply::Result(
                json!({"offset": 0, "data": "AQID", "crc32": "55bc801d", "next_offset": 3}),
            ),
        ],
    ));
    let folder = TempFolder::new("traffic-capture");
    let file = folder.join("scale.pcapng");
    let saved = answer(
        &place(&runtime),
        &TrafficRequest {
            file: Some(file.clone()),
            ..request()
        },
        &HostFacts::default(),
    )
    .expect("the capture");
    assert_eq!(
        saved,
        TrafficReply::Saved {
            saved: format!("Saved 3 B to {}. Wireshark opens it.", file.display())
        }
    );
    assert_eq!(std::fs::read(&file).expect("the saved file"), [1, 2, 3]);
}

/// Catches a capture that lands in the language server's own folder.
#[test]
fn a_capture_needs_an_absolute_file() {
    let runtime = FakeRuntime::start(Script::default());
    let refused = answer(
        &place(&runtime),
        &TrafficRequest {
            file: Some("scale.pcapng".into()),
            ..request()
        },
        &HostFacts::default(),
    )
    .expect_err("no absolute file");
    assert_eq!(refused.code, "invalid_file");
    assert_eq!(asked(&runtime), []);
}

/// Catches a runtime that is gone read as one without traffic.
#[test]
fn a_runtime_that_is_gone_is_said_to_be_unavailable() {
    let gone = place(&FakeRuntime::start(Script::default()));
    let refused = answer(&gone, &request(), &HostFacts::default()).expect_err("no runtime");
    assert_eq!(refused.code, "runtime_unavailable");
    assert_ne!(refused.message, "");
}

/// Catches a capture's default name in another form than `ctl traffic --pcapng` gives it:
/// 1,797,156,942 s from 1970 is 2026-12-13T10:15:42Z, as [`DECEMBER_13`] works out.
#[test]
fn a_captures_file_is_named_after_the_time() {
    assert_eq!(
        capture_name(1_797_156_942),
        "traffic-20261213T101542Z.pcapng"
    );
}

/// Catches a test that is sent for another connection, one whose steps or cause get lost, and one
/// that reads as working while a step failed (specification 49 §8 item 4).
#[test]
fn a_test_answers_its_steps_and_the_cause() {
    let runtime = FakeRuntime::start(Script::default().answer(
        "comm.diagnose",
        Reply::Result(json!({
            "steps": [
                {"step": "name", "result": "scale.local resolves to 10.0.1.7", "ok": true, "ms": 3},
                {"step": "port", "result": "connection refused by 10.0.1.7:4001", "ok": false, "ms": 1}
            ],
            "cause": "Nothing listens on port 4001 of 10.0.1.7."
        })),
    ));
    let diagnosis = test(&place(&runtime), &HostFacts::default()).expect("a diagnosis");
    assert!(!diagnosis.ok());
    assert_eq!(diagnosis.cause, "Nothing listens on port 4001 of 10.0.1.7.");
    assert_eq!(diagnosis.steps.len(), 2);
    assert_eq!(
        asked(&runtime),
        [(json!("comm.diagnose"), json!({"link": "tcp:Main.Scale"}))]
    );
}
