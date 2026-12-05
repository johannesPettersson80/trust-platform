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
use trust_runtime_core::ports::{MonotonicInstant, TimeSpan};

use super::HashBudget;
use crate::tests::runner_ports::{ms, Fixture, TestPlatform};
use crate::transfer::TransferSession;

/// The key the device trusts, so that its loop does the work on an image upload's signature.
static KEYS: [TrustedKey; 1] = [TrustedKey::Signer {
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

/// While the work on an upload's signature holds the requests back and the time before the next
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
    let (answered, scans) = replies_while_uploading(&KEYS);
    let mut expected = vec![Vec::new(), vec![json!(2)]];
    expected.extend((0..8).map(|_| Vec::new()));
    expected.push(vec![json!(3)]);
    assert_eq!(answered, expected, "the replies of each pass");
    assert_eq!(
        scans,
        (1..=11).map(|scan| scan * 10).collect::<Vec<u128>>(),
        "a scan in every pass"
    );
}

/// A chip whose list of trusted keys holds an entry it cannot read admits no image, so it does none
/// of the work on an upload's signature, as a chip that trusts no key does none (specification 44
/// §5.11). Without the work, nothing holds the requests back but the boundary: the first pass holds
/// the part and `status` back for the due boundary and scans, and each later pass, its boundary
/// due again, lets one request through, so `status` is answered in the third pass, where the work
/// held it back until the eleventh. Wrong behaviour caught: a chip that hashed and verified the
/// signature of an image that its check then refuses for the unreadable entry, holding every
/// request, `stop` among them, back for the whole verification.
#[test]
fn a_chip_that_cannot_read_a_trusted_key_does_none_of_the_work() {
    static UNREADABLE: [TrustedKey; 1] = [TrustedKey::Unreadable("a key form of a later firmware")];
    let expected = vec![Vec::new(), vec![json!(2)], vec![json!(3)]];
    for (what, keys) in [
        ("no trusted key", &[][..]),
        ("an unreadable entry", &UNREADABLE[..]),
    ] {
        let (answered, scans) = replies_while_uploading(keys);
        assert_eq!(answered, expected, "the replies of each pass, {what}");
        assert_eq!(scans, vec![10, 20, 30], "a scan in every pass, {what}");
    }
}

/// The ids that each pass answers, and the times of the scans, while a device that trusts `keys`
/// takes the upload of a 1,000-byte image in one part and is asked for its `status`, both sent at
/// 10 ms, when a boundary is due, on a program whose scans take the board probe's whole cycle of
/// 10 ms; until `status` is answered, or 20 passes.
fn replies_while_uploading(keys: &'static [TrustedKey]) -> (Vec<Vec<Value>>, Vec<u128>) {
    let fixture = Fixture::with_frames_of(8_192);
    let defaults = TestPlatform::default();
    let platform = TestPlatform {
        device_descriptor: trust_runtime_core::deployment::DeviceDescriptor {
            trusted_keys: keys,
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
    (answered, fixture.take_scan_times())
}

/// The instant `value` milliseconds after the clock's origin.
fn at(value: u64) -> MonotonicInstant {
    MonotonicInstant::from_origin(ms(value))
}

/// A step that takes `value` milliseconds.
fn block(value: u64) -> TimeSpan {
    TimeSpan::new(ms(value))
}

/// A pass takes a step that does not end by the next boundary only when no step fits in it: once
/// after each boundary, or in each pass while no boundary is due, and only while the work holds the
/// requests back, so that a scan is late by one step at most (specification 44 §5.11). The times
/// are milliseconds since the clock's origin.
///
/// - Boundary at 100, the last step 10 ms: a step at 85 ends at 95 and runs. It took 20 ms, so the
///   next starts at 105 and would end at 125; it does not run. Wrong behaviour caught: the grant
///   still held after steps that fitted, which ran that step and made the scan 25 ms late, more than
///   the 20 ms of the longest step.
/// - A second pass before the same boundary, as a request on the link starts one, at 98: a step of
///   10 ms would end at 108 and does not run, as the first pass took the boundary's grant. Wrong
///   behaviour caught: a grant in every pass, which ran a step past the boundary in every pass that
///   the link started between two scans.
/// - After the next boundary, at 200, a pass at 195 where 10 ms end at 205: the step runs on the
///   grant only while the work holds the requests back, and the next, at 205, does not.
/// - No boundary due, as when no program runs: a pass of 5 ms, from 300 and from 312, takes one
///   step of 6 ms each. Wrong behaviour caught: no grant without a boundary, which held the requests
///   back for good once a step took longer than 5 ms with no program running.
#[test]
fn a_pass_takes_a_step_that_does_not_fit_only_when_none_fits_in_it() {
    let mut boundary_grant = true;
    let mut pass = HashBudget::new(at(80), Some(at(100)), &mut boundary_grant);
    assert!(pass.admits(at(85), block(10), true), "a step that fits");
    assert!(
        !pass.admits(at(105), block(20), true),
        "a step past the boundary after one that fitted"
    );

    let mut next = HashBudget::new(at(98), Some(at(100)), &mut boundary_grant);
    assert!(
        !next.admits(at(98), block(10), true),
        "a second step past the boundary on one boundary's grant"
    );

    boundary_grant = true;
    let mut late = HashBudget::new(at(195), Some(at(200)), &mut boundary_grant);
    assert!(
        !late.admits(at(195), block(10), false),
        "a step past the boundary while the work holds no request back"
    );
    assert!(
        late.admits(at(195), block(10), true),
        "no step at all while none fits"
    );
    assert!(
        !late.admits(at(205), block(10), true),
        "a second step past the boundary in one pass"
    );
    assert!(!boundary_grant, "the pass took the boundary's grant");

    for start in [300, 312] {
        let mut idle = HashBudget::new(at(start), None, &mut boundary_grant);
        assert!(
            idle.admits(at(start), block(6), true),
            "no step in a pass at {start} without a boundary, where none fits"
        );
        assert!(
            !idle.admits(at(start + 6), block(6), true),
            "a second step that does not fit in a pass at {start} without a boundary"
        );
    }
}
