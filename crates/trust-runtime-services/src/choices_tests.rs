//! A value list's description of its values and its tie to a check (specification 25 §12.2). Each
//! expected text is written out by hand.

use alloc::string::String;

use serde_json::json;

use super::{one_of, tie_mismatch, Choice};

const LEVELS: [Choice; 3] = [
    Choice::new("fault", "Faults the resource."),
    Choice::new("warn", "Keeps it running.").also(&["warning"]),
    Choice::new("ignore", "Keeps it running quietly.").also(&["off", "none", "silent"]),
];

/// A check that takes the values of `LEVELS` and their spellings as their places, in any case.
fn check(text: &str) -> Result<usize, String> {
    match text.to_ascii_lowercase().as_str() {
        "fault" => Ok(0),
        "warn" | "warning" => Ok(1),
        "ignore" | "off" | "none" | "silent" => Ok(2),
        other => Err(other.into()),
    }
}

/// Each value's branch holds the value and what it means, followed by its other spellings, the
/// last after `or`. Wrong behaviour caught: a spelling that the check takes missing from the hover,
/// or the spellings run into the meaning without a sentence of their own.
#[test]
fn each_branch_gives_the_value_its_meaning_and_its_other_spellings() {
    assert_eq!(
        one_of(&LEVELS),
        json!([
            { "const": "fault", "description": "Faults the resource." },
            { "const": "warn", "description": "Keeps it running. Also written `warning`." },
            {
                "const": "ignore",
                "description": "Keeps it running quietly. Also written `off`, `none` or `silent`."
            }
        ])
    );
}

/// The list agrees with a check that takes each value and spelling to its own variant and refuses
/// another word. It disagrees with a check that refuses a spelling, takes a value to another
/// variant or takes a word of none of them, and with variants that the list leaves one out of.
/// Wrong behaviour caught: a hover that offers a value that the runtime refuses, or one that
/// leaves out a value that the runtime takes.
#[test]
fn the_tie_finds_each_way_in_which_a_list_and_its_check_differ() {
    assert_eq!(tie_mismatch(&LEVELS, check, &[0, 1, 2]), None);
    let refuses_warning = |text: &str| {
        if text == "warning" {
            Err(String::new())
        } else {
            check(text)
        }
    };
    assert_eq!(
        tie_mismatch(&LEVELS, refuses_warning, &[0, 1, 2]),
        Some("\"warning\" is refused".into())
    );
    assert_eq!(
        tie_mismatch(&LEVELS, check, &[0, 2, 1]),
        Some("\"warn\" is 1, not 2".into())
    );
    let takes_anything = |text: &str| check(text).or(Ok::<usize, String>(0));
    assert_eq!(
        tie_mismatch(&LEVELS, takes_anything, &[0, 1, 2]),
        Some("a value of none of them is 0".into())
    );
    assert_eq!(
        tie_mismatch(&LEVELS, check, &[0, 1, 2, 3]),
        Some("3 values for 4 variants".into())
    );
}
