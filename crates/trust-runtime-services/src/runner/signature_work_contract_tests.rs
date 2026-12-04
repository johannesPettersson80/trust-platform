//! The loop's work on an image upload's signature between scans (specification 44 §5.11): it never
//! ends up holding the requests back for good, however little time the program's scans leave.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::fmt::Write as _;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde_json::{json, Value};
use trust_runtime_core::crc32;
use trust_runtime_core::deployment::sha256;
use trust_runtime_core::native::signature::TrustedKey;

use crate::tests::runner_ports::{ms, Fixture, TestPlatform};
use crate::transfer::TransferSession;

/// The key the device trusts, so that its loop does the work on an image upload's signature.
static KEYS: [TrustedKey; 1] = [TrustedKey {
    ed25519: [9; 32],
    slh_dsa: None,
}];

/// The lowercase hexadecimal digits of `bytes`.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// While the requests wait for the work on an upload's signature and the time before the next
/// boundary leaves no room for a step, the loop takes one step after each boundary, so that the work
/// ends however little time the scans leave, each scan then late by one step at most (specification
/// 44 §5.11). The board probe's scans take its whole cycle of 10 ms, so no time is left after any
/// of them. The 1,000-byte image's 900 signed bytes (those before `SIGN`, at 900 in the section
/// table) are 8 blocks of 128 (900 / 128 = 7.03), and the step that reads `SIGN` makes 9. The part
/// and `status` are sent at 10 ms, when a boundary is due: the first pass holds them back for the
/// boundary and scans; the second answers the part, as the boundary that is due again lets one
/// request through, holds `status` back, scans and takes the first step; the next 8 passes scan and
/// take one step each, `status` held back; the eleventh answers it. Every pass scans. Wrong
/// behaviour caught: a loop that takes no step while none fits, which held every request back for
/// good on a program whose scans leave less time than a step; and one that takes every step at once
/// when none fits, which would hold the next scan back for all of the work.
#[test]
fn a_program_whose_scans_leave_no_time_lets_the_owed_work_take_a_step_after_each_boundary() {
    let fixture = Fixture::with_frames_of(8_192);
    let defaults = TestPlatform::default();
    let platform = TestPlatform {
        device_descriptor: trust_runtime_core::deployment::DeviceDescriptor {
            trusted_keys: &KEYS,
            ..defaults.device_descriptor.clone()
        },
        ..defaults
    };
    let mut runner = fixture
        .runner_with(platform)
        .with_transfers(TransferSession::new(1, 65_536, 8_192));
    fixture.pass_at(&mut runner, 0);
    let mut image = b"TRSTI001".to_vec();
    image.resize(1_000, 0x5A);
    // The header's section count (1) at 112, the section table's offset (128) at 116, and the
    // table's one entry: `SIGN` (16), its flags, its offset (900) and its length (100).
    for (at, word) in [
        (112, 1u32),
        (116, 128),
        (128, 16),
        (132, 0),
        (136, 900),
        (140, 100),
    ] {
        image[at..at + 4].copy_from_slice(&word.to_le_bytes());
    }
    let begin = fixture.call_at(
        &mut runner,
        1,
        &json!({
            "id": 1,
            "type": "transfer.begin",
            "params": {"bytes": image.len(), "sha256": hex(&sha256(&image))},
        }),
    );
    let transfer = begin["result"]["transfer"]
        .as_str()
        .expect("begin names the transfer")
        .to_string();
    let _ = fixture.take_calls();
    fixture.script.borrow_mut().scan_time = ms(10);
    fixture.clock.set(ms(10));
    fixture.link.send(&json!({
        "id": 2,
        "type": "transfer.part",
        "params": {
            "transfer": transfer,
            "offset": 0,
            "data": STANDARD.encode(&image),
            "crc32": format!("{:08x}", crc32::checksum(&image)),
        },
    }));
    fixture.link.send(&json!({"id": 3, "type": "status"}));
    let mut answered: Vec<Vec<Value>> = Vec::new();
    while answered.len() < 20 {
        runner.run_pass().expect("the test wait does not fail");
        let replies: Vec<Value> = fixture
            .link
            .take_replies()
            .iter()
            .map(|reply| reply["id"].clone())
            .collect();
        let done = replies.contains(&json!(3));
        answered.push(replies);
        if done {
            break;
        }
    }
    let mut expected = vec![Vec::new(), vec![json!(2)]];
    expected.extend((0..8).map(|_| Vec::new()));
    expected.push(vec![json!(3)]);
    assert_eq!(answered, expected, "the replies of each pass");
    assert_eq!(
        fixture.take_scan_times(),
        (1..=11).map(|scan| scan * 10).collect::<Vec<u128>>(),
        "a scan in every pass"
    );
}
