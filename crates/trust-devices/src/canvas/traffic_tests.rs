//! `trust-lsp.devicesTraffic` (specification 25 §5.15): a socket block's traffic read from a
//! scripted runtime as rows, a capture saved to the file the user chose, and the default name of
//! that file. The expected values are worked out from specification 49 §8 item 3.

use serde_json::{json, Value};

use super::{default_name, traffic, CanvasTrafficRequest, TrafficAction};
use crate::canvas::LiveRuntime;
use crate::fake_runtime::{FakeRuntime, Reply, Script};
use crate::test_project::TempFolder;

/// 2026-12-13T10:15:42.123456Z in microseconds since 1970: 20,800 days (56 years with 14 leap
/// days, then 346 days of 2026) and 36,942 seconds.
const DECEMBER_13: u64 = 1_797_156_942_123_456;

/// The SHA-256 of the bytes 01 02 03 (Python's hashlib).
const ONE_TO_THREE_SHA256: &str =
    "039058c6f2c0cb492c533b0a4d14ef77cc0f78abccced5287d84a1a2011cfb81";

fn request(action: TrafficAction, runtime: Option<&FakeRuntime>) -> CanvasTrafficRequest {
    CanvasTrafficRequest {
        action,
        link: "tcp:Main.Scale".to_string(),
        after: None,
        file: None,
        runtime: runtime.map(|runtime| LiveRuntime {
            endpoint: runtime.endpoint.clone(),
            token: None,
        }),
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

/// Catches rows that Devices & Connections would show in other words than `ctl traffic` prints
/// (time, cycle, direction, length, hexadecimal and text), a `next` or `lost` dropped, which would
/// read a piece twice or hide displaced pieces, a read that does not follow on from `after`, and
/// one that stops after its first part. The runtime answers the part after piece 3, then none.
#[test]
fn a_read_answers_the_rows_of_the_traffic_that_follows() {
    let runtime = FakeRuntime::start(Script::default().answer_in_turn(
        "comm.traffic",
        vec![
            Reply::Result(json!({
                "pieces": [
                    // "AB", whose base64 is "QUI=".
                    {"seq": 4, "time_us": DECEMBER_13, "cycle": 2, "direction": "out", "data": "QUI="},
                    {"seq": 5, "time_us": 0, "event": {"event": "closed"}}
                ],
                "next": 5,
                "lost": true
            })),
            Reply::Result(json!({"pieces": [], "next": 5})),
        ],
    ));
    let answer = traffic(&CanvasTrafficRequest {
        after: Some(3),
        ..request(TrafficAction::Read, Some(&runtime))
    })
    .expect("the traffic");
    assert_eq!(
        answer,
        json!({
            "rows": [
                {"seq": 4, "time": "2026-12-13T10:15:42.123456Z", "cycle": 2, "direction": "out",
                 "length": 2, "hex": "41 42", "text": "AB"},
                {"seq": 5, "time": "1970-01-01T00:00:00.000000Z", "event": r#"{"event":"closed"}"#}
            ],
            "next": 5,
            "lost": true
        })
    );
    assert_eq!(
        asked(&runtime),
        [
            (
                json!("comm.traffic"),
                json!({"link": "tcp:Main.Scale", "after": 3})
            ),
            (
                json!("comm.traffic"),
                json!({"link": "tcp:Main.Scale", "after": 5})
            ),
        ]
    );
}

/// Catches a refusal of the runtime replaced by another text, or answered as an empty part.
#[test]
fn a_link_that_no_block_has_answers_the_runtimes_refusal() {
    let runtime = FakeRuntime::start(Script::default().answer(
        "comm.traffic",
        Reply::Raw(
            r#"{"id":1,"ok":false,"error":"no traffic for 'tcp:Main.Scale': no TCP or UDP block has this link"}"#,
        ),
    ));
    let refused = traffic(&request(TrafficAction::Read, Some(&runtime))).expect_err("a refusal");
    assert_eq!(refused.code, "traffic_refused");
    assert_eq!(
        refused.message,
        "no traffic for 'tcp:Main.Scale': no TCP or UDP block has this link"
    );
}

/// Catches a capture whose bytes are answered instead of written, written elsewhere than the file
/// the user chose, or answered without its length, SHA-256 and notice; and a capture not taken as
/// pcapng.
/// The runtime answers the capture's id, length and SHA-256, then its one part, 01 02 03 with the
/// CRC-32 55bc801d (Python's zlib), from offset 0.
#[test]
fn a_capture_is_written_to_the_file_the_user_chose() {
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
    let answer = traffic(&CanvasTrafficRequest {
        file: Some(file.clone()),
        ..request(TrafficAction::Capture, Some(&runtime))
    })
    .expect("the capture");
    assert_eq!(
        answer,
        json!({
            "file": file, "bytes": 3, "sha256": ONE_TO_THREE_SHA256,
            "notice": format!("Saved the traffic of tcp:Main.Scale to {}, 3 bytes.", file.display())
        })
    );
    assert_eq!(std::fs::read(&file).expect("the saved file"), [1, 2, 3]);
    assert_eq!(
        asked(&runtime),
        [
            (
                json!("comm.traffic"),
                json!({"link": "tcp:Main.Scale", "format": "pcapng"})
            ),
            (json!("comm.traffic"), json!({"capture": 1, "offset": 0})),
        ]
    );
}

/// Catches a capture saved under a path that the server would resolve against its own folder, and
/// a runtime asked to take a capture that cannot be saved.
#[test]
fn a_capture_without_an_absolute_file_asks_the_runtime_nothing() {
    let runtime = FakeRuntime::start(Script::default());
    for file in [None, Some("scale.pcapng".into())] {
        let refused = traffic(&CanvasTrafficRequest {
            file,
            ..request(TrafficAction::Capture, Some(&runtime))
        })
        .expect_err("no file to write");
        assert_eq!(refused.code, "invalid_arguments");
    }
    assert_eq!(
        asked(&runtime),
        Vec::<(Value, Value)>::new(),
        "the runtime was asked"
    );
}

/// Catches a read sent nowhere, or to a runtime that the request does not name.
#[test]
fn without_a_runtime_the_traffic_is_not_read() {
    for runtime in [
        None,
        Some(LiveRuntime {
            endpoint: " ".to_string(),
            token: None,
        }),
    ] {
        let refused = traffic(&CanvasTrafficRequest {
            runtime,
            ..request(TrafficAction::Read, None)
        })
        .expect_err("no runtime");
        assert_eq!(refused.code, "runtime_unavailable");
    }
}

/// Catches a capture's default name in another form than `ctl traffic --pcapng` gives it:
/// `traffic-` and the UTC date and time in the basic form of ISO 8601; 1,797,156,942 s from 1970
/// is 2026-12-13T10:15:42Z, as [`DECEMBER_13`] works out.
#[test]
fn a_captures_file_is_named_after_the_traffic_and_the_utc_time() {
    assert_eq!(
        default_name(1_797_156_942),
        "traffic-20261213T101542Z.pcapng"
    );
    let named = traffic(&request(TrafficAction::Name, None)).expect("a name");
    let name = named["file"].as_str().expect("the name");
    assert!(
        name.starts_with("traffic-") && name.ends_with("Z.pcapng") && name.len() == 31,
        "{name}"
    );
}
