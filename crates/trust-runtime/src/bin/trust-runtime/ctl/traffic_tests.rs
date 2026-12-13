//! The lines of `trust-runtime ctl traffic` (specification 49 §8 item 3), from answers of
//! `comm.traffic` written out by hand.

use std::path::PathBuf;

use clap::Parser as _;
use serde_json::json;

use super::{default_file, line, part, taken, utc, Part, Taken};
use crate::cli::{Cli, Command, ControlAction};

/// 2026-12-13T10:15:42.123456Z in microseconds since 1970: 20,800 days (56 years with 14 leap
/// days, then 346 days of 2026) and 36,942 seconds.
const DECEMBER_13: u64 = 1_797_156_942_123_456;

/// Catches a time that is not UTC, that drops its microseconds, or that is off by a day.
#[test]
fn a_time_is_iso_8601_in_utc_with_microseconds() {
    assert_eq!(utc(DECEMBER_13), "2026-12-13T10:15:42.123456Z");
    assert_eq!(utc(0), "1970-01-01T00:00:00.000000Z");
}

/// Catches bytes not in hexadecimal, a byte outside printable ASCII shown as itself, a space shown
/// as `.`, or a piece without its cycle, direction or length.
#[test]
fn bytes_show_their_cycle_direction_length_hexadecimal_and_text() {
    // "AB", NUL, DEL and a space: 41 42 00 7f 20, whose base64 is "QUIAfyA=".
    let piece = json!({
        "seq": 3, "time_us": DECEMBER_13, "cycle": 8, "direction": "out", "data": "QUIAfyA="
    });
    assert_eq!(
        line(&piece).expect("a line"),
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
    assert_eq!(
        line(&piece).expect("a line"),
        r#"2 1970-01-01T00:00:00.000000Z {"event":"connected","link":"tcp:Main.Client","peer":"10.0.0.5:502"}"#
    );
}

/// Catches `next` or `lost` misread, which would make the command read a piece twice, skip
/// pieces, or hide that some were displaced.
#[test]
fn a_part_gives_its_lines_its_next_and_whether_pieces_were_lost() {
    let answer = json!({
        "pieces": [{"seq": 7, "time_us": 0, "cycle": 1, "direction": "in", "data": "AQID"}],
        "next": 7,
        "lost": true
    });
    assert_eq!(
        part(&answer).expect("a part"),
        Part {
            lines: vec!["7 1970-01-01T00:00:00.000000Z cycle 1 in 3 01 02 03 |...|".to_string()],
            next: 7,
            lost: true,
        }
    );
    let caught_up = json!({"pieces": [], "next": 7});
    assert_eq!(
        part(&caught_up).expect("a part"),
        Part {
            lines: Vec::new(),
            next: 7,
            lost: false,
        }
    );
}

/// Catches an answer that is no part of the traffic, or a piece without its bytes, printed as if
/// it were whole.
#[test]
fn an_answer_that_is_no_part_of_the_traffic_is_an_error() {
    assert!(part(&json!({"pieces": []})).is_err(), "no next");
    let without_bytes = json!({"seq": 1, "time_us": 0, "cycle": 1, "direction": "in"});
    assert!(line(&without_bytes).is_err(), "no data");
    let not_base64 = json!({"seq": 1, "time_us": 0, "cycle": 1, "direction": "in", "data": "*"});
    assert!(line(&not_base64).is_err(), "not base64");
}

/// Catches a capture saved under another name than a trace's form: `traffic-` and the UTC date and
/// time in the basic form of ISO 8601 (specification 49 §8 item 3, as specification 11 names a
/// trace's file); 1,797,156,942 s from 1970 is 2026-12-13T10:15:42Z, as [`DECEMBER_13`] works out.
#[test]
fn a_capture_is_saved_by_default_as_traffic_and_the_utc_time() {
    assert_eq!(
        default_file(1_797_156_942),
        PathBuf::from("traffic-20261213T101542Z.pcapng")
    );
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

/// Catches `--pcapng` that demands a file, or a file taken for the link: the flag stands alone,
/// for the default file, or with its file, before or after the link.
#[test]
fn pcapng_comes_with_its_file_or_alone() {
    let file = || Some(Some(PathBuf::from("scale.pcapng")));
    for (args, expected) in [
        (vec!["traffic", "tcp:Main.Client"], None),
        (vec!["traffic", "tcp:Main.Client", "--pcapng"], Some(None)),
        (
            vec!["traffic", "tcp:Main.Client", "--pcapng", "scale.pcapng"],
            file(),
        ),
        (
            vec!["traffic", "--pcapng", "scale.pcapng", "tcp:Main.Client"],
            file(),
        ),
    ] {
        let line = ["trust-runtime", "ctl"]
            .into_iter()
            .chain(args.iter().copied());
        let cli = Cli::try_parse_from(line).expect("ctl traffic");
        let Some(Command::Ctl {
            action: ControlAction::Traffic { link, pcapng },
            ..
        }) = cli.command
        else {
            panic!("expected ctl traffic: {args:?}");
        };
        assert_eq!(
            (link.as_str(), pcapng),
            ("tcp:Main.Client", expected),
            "{args:?}"
        );
    }
}
