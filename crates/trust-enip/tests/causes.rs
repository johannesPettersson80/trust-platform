//! Specification 50 §7: the values and names of the causes, which cause a reply's status is
//! (item 3), and a status in words. Each expected value is the specification's table or its
//! example, worked out by hand.

use trust_enip::cause::{Cause, Words};
use trust_enip::cip::{service, Reply};

/// The table's `ErrorID` column, in the order of its values 0 to 20.
const TABLE: [&str; 21] = [
    "None",
    "NotAllowed",
    "CannotResolve",
    "Refused",
    "NoAnswer",
    "Unreachable",
    "ConnectionLost",
    "NoReply",
    "SessionRefused",
    "RouteFailed",
    "TagNotFound",
    "TypeMismatch",
    "OutOfRange",
    "AccessDenied",
    "NoRoom",
    "BadTag",
    "BadInput",
    "CipError",
    "BadReply",
    "NoBuffer",
    "Other",
];

/// A reply with the given statuses, as a controller sends one.
fn reply(status: u8, ext: &[u8]) -> Reply<'_> {
    Reply {
        service: service::READ_TAG | service::REPLY,
        status,
        ext,
        data: &[],
    }
}

/// Catches a cause with the wrong value (the program compares `ErrorID` with the table's numbers),
/// a name that is not the table's, and a cause missing from or repeated in the list of all.
#[test]
fn each_cause_has_the_value_and_name_of_the_table() {
    assert_eq!(Cause::ALL.len(), TABLE.len());
    for (value, (cause, name)) in Cause::ALL.iter().zip(TABLE).enumerate() {
        assert_eq!(cause.value(), i64::try_from(value).expect("small"));
        assert_eq!(cause.name(), name);
    }
}

/// Catches a cause that has nothing to check (the diagnosis shows "what to check" for each) and
/// `None`, which has no failure and so nothing to check.
#[test]
fn every_cause_but_none_says_what_to_check() {
    assert_eq!(Cause::None.check(), "");
    for cause in &Cause::ALL[1..] {
        assert!(!cause.check().is_empty(), "{} has no check", cause.name());
    }
}

/// Item 3: `0x01` is `RouteFailed` whatever its extended status; `0x04` and `0x05` are
/// `TagNotFound`; `0xFF` with `0x2107` is `TypeMismatch`, with `0x2104` or `0x2105` `OutOfRange`;
/// `0x0F` is `AccessDenied`; every other is `CipError`. Catches a general error with another
/// extended status taken for one of them, a status `0x08` or `0x1E` taken for a missing tag, and a
/// success or a partial transfer taken for a failure.
#[test]
fn a_status_is_the_cause_item_3_says() {
    let cases = [
        (0x01, 0x0000, Cause::RouteFailed),
        (0x01, 0x0312, Cause::RouteFailed),
        (0x04, 0x0000, Cause::TagNotFound),
        (0x05, 0x0000, Cause::TagNotFound),
        (0xFF, 0x2107, Cause::TypeMismatch),
        (0xFF, 0x2104, Cause::OutOfRange),
        (0xFF, 0x2105, Cause::OutOfRange),
        (0x0F, 0x0000, Cause::AccessDenied),
        (0xFF, 0x0000, Cause::CipError),
        (0xFF, 0x1234, Cause::CipError),
        (0x02, 0x0000, Cause::CipError),
        (0x08, 0x0000, Cause::CipError),
        (0x1E, 0x0000, Cause::CipError),
        (0x07, 0x2107, Cause::CipError),
        (0x00, 0x0000, Cause::None),
        (0x06, 0x0000, Cause::None),
    ];
    for (status, ext, cause) in cases {
        assert_eq!(
            Cause::of_status(status, ext),
            cause,
            "status 16#{status:02X}, extended 16#{ext:04X}"
        );
    }
    // The same through a reply, which carries the extended status as bytes, low byte first.
    assert_eq!(
        Cause::of_reply(&reply(0xFF, &[0x07, 0x21])),
        Cause::TypeMismatch
    );
    assert_eq!(Cause::of_reply(&reply(0x0F, &[])), Cause::AccessDenied);
}

/// The specification's own example of a status in words (§8 item 2), and the forms around it:
/// without an extended status, a status the table does not name, and an extended status the table
/// does not name. Catches the general status shown in the wrong base or width, the extended word
/// low byte first, and a missing name.
#[test]
fn a_status_reads_in_words_and_numbers() {
    let route = reply(0x01, &[0x12, 0x03]);
    assert_eq!(
        Words::of(&route).to_string(),
        "connection failure, link address not valid (16#01, 16#0312)"
    );
    assert_eq!(
        Words::of(&reply(0x0F, &[])).to_string(),
        "privilege violation (16#0F)"
    );
    assert_eq!(
        Words::of(&reply(0x77, &[])).to_string(),
        "status 16#77 (16#77)"
    );
    assert_eq!(
        Words::of(&reply(0xFF, &[0x01, 0x20])).to_string(),
        "general error (16#FF, 16#2001)"
    );
    assert_eq!(
        Words::of(&reply(0xFF, &[0x07, 0x21])).to_string(),
        "general error, data type does not match the tag (16#FF, 16#2107)"
    );
}
