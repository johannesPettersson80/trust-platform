//! The hover of a key in `simulation.toml` (specification 14 §6.6.12, specification 25 §12.2): its
//! full name, the kind of value it takes, whether the file must give it, and its description. Each
//! expected text is the runtime's description of the setting, written out by hand from the field
//! that it reads the setting into; each kind and requirement follows from that field's type.

use std::sync::LazyLock;

use serde_json::{json, Value};

use super::describe;

static SCHEMA: LazyLock<Value> = LazyLock::new(trust_runtime::simulation::simulation_toml_schema);

/// The hover of `path` as its reader sees it: its paragraphs, each with its line breaks read as
/// spaces, as Markdown shows them.
fn hover(path: &[&str]) -> Option<Vec<String>> {
    let path: Vec<String> = path.iter().map(|part| (*part).to_owned()).collect();
    describe(&SCHEMA, &path).map(|hover| {
        hover
            .split("\n\n")
            .map(|paragraph| paragraph.split('\n').collect::<Vec<_>>().join(" "))
            .collect()
    })
}

fn shows(lines: &[&str]) -> Option<Vec<String>> {
    Some(lines.iter().map(|line| (*line).to_owned()).collect())
}

/// Each table of the file says what it is for, and each may be left out, as the runtime reads a
/// file without any of them: `[simulation]`, the list `[[couplings]]`, and `[[physics.joints]]`
/// inside `[physics]`. Wrong behaviour caught: a table without a hover, or a table called required.
#[test]
fn each_table_says_what_it_is_for_and_that_it_may_be_left_out() {
    assert_eq!(
        hover(&["simulation"]),
        shows(&[
            "**`simulation`** · section · optional",
            "How the simulation runs: whether it is on, the seed of its random values, how much \
             faster than real time it runs, and how its plants step.",
        ])
    );
    assert_eq!(
        hover(&["couplings"]),
        shows(&[
            "**`couplings`** · list of sections · optional",
            "Virtual wiring: each entry gives an input of the program the value of one of its \
             outputs, or one of two values by a threshold, after a delay.",
        ])
    );
    assert_eq!(
        hover(&["physics", "joints"]),
        shows(&[
            "**`physics.joints`** · list of sections · optional",
            "The joints, each turned by one output of the program and reporting its angle on one \
             input. Absent: none.",
        ])
    );
}

/// `seed` takes a whole number or the text `"random"`, and its hover names both kinds;
/// `time_scale` is a whole number, the only kind that the runtime accepts there. Wrong behaviour
/// caught: a setting of two kinds left without a hover, or shown as one of its kinds alone.
#[test]
fn the_seed_takes_a_whole_number_or_text() {
    assert_eq!(
        hover(&["simulation", "seed"]),
        shows(&[
            "**`simulation.seed`** · whole number or text · optional",
            "The seed of the simulation's random values, such as a plant's noise, so that a run \
             can be replayed: a whole number from 0 to 18446744073709551615, or `\"random\"` for \
             a new seed from the operating system at each start, which the simulation's status \
             and its trace give. Absent: `0`.",
        ])
    );
    assert_eq!(
        hover(&["simulation", "time_scale"]),
        shows(&[
            "**`simulation.time_scale`** · whole number · optional",
            "How many times faster than real time the simulation runs: a whole number from 1 to \
             100. It applies only while the simulation runs; `trust-runtime run --time-scale` \
             above 1 replaces it. Absent: `1`.",
        ])
    );
}

/// A setting whose schema offers no kind besides the null of an optional setting has no hover,
/// rather than one that names no kind. Wrong behaviour caught: a hover that reads "**`x`** ·  ·
/// optional".
#[test]
fn a_choice_that_offers_no_kind_has_no_hover() {
    let schema = json!({ "properties": { "x": { "anyOf": [{ "type": "null" }] } } });
    assert_eq!(describe(&schema, &["x".to_owned()]), None);
}

/// A setting of a list's entry is named below the list and says whether the entry must give it:
/// a coupling's `source` is required and its `threshold` is a number that may be left out, a
/// disturbance's `kind` may be left out, and a joint's `feedback_target` is required. Wrong
/// behaviour caught: a setting that the runtime refuses to do without shown as optional, a number
/// shown as a whole number, or the entry's setting named as if the list were one table.
#[test]
fn a_setting_of_an_entry_is_named_below_its_list() {
    assert_eq!(
        hover(&["couplings", "source"]),
        shows(&[
            "**`couplings[].source`** · text · required",
            "The output of the program that the coupling reads: a `%Q` address, such as `%QX0.0` \
             or `%QW2`.",
        ])
    );
    assert_eq!(
        hover(&["couplings", "threshold"]),
        shows(&[
            "**`couplings[].threshold`** · number · optional",
            "A finite number that makes the coupling a switch: a source value at or above it \
             writes `on_true` to the target, a lower one `on_false`. Absent: the target gets the \
             source's value, a bit `TRUE` for any value other than zero; a value that does not fit \
             the target, such as 256 for a byte, faults the runtime.",
        ])
    );
    assert_eq!(
        hover(&["disturbances", "kind"]),
        shows(&[
            "**`disturbances[].kind`** · text · optional",
            "What the event does: `set` writes `value` to the input `target`, and `fault` faults \
             the runtime with `message`. Upper or lower case. Absent: `set`.",
        ])
    );
    assert_eq!(
        hover(&["physics", "joints", "feedback_target"]),
        shows(&[
            "**`physics.joints[].feedback_target`** · text · required",
            "The input word of the program that gets the joint's angle as encoder counts: the \
             angle in radians times `encoder_counts_per_radian`, rounded and kept within 0 to \
             65535, so that an angle below 0 gives 0. A `%IW` address, such as `%IW0`. It is \
             written on each scan in which the joint is enabled; a joint that is switched off \
             keeps its angle, and the input its last value. No coupling and no other joint may \
             write it, nor a plant while physics is on.",
        ])
    );
}

/// The `[[plants]]` and `[[plant_events]]` headings are described as lists of sections, while the
/// settings inside an entry have no hover: the file's schema leaves them open. Wrong behaviour
/// caught: a hover that invents a plant's setting, or none on the list's heading.
#[test]
fn a_plant_list_is_described_and_the_settings_of_its_entries_are_left_open() {
    assert_eq!(
        hover(&["plants"]),
        shows(&[
            "**`plants`** · list of sections · optional",
            "The simulated plants: models of the process, each of which reads commands of the \
             program, from its outputs, memory or variables, and writes its measurements back to \
             the program. Each entry names its model and that model's settings; the example on \
             the `simulation.toml` reference page shows a plant.",
        ])
    );
    assert_eq!(hover(&["plants", "model"]), None);
    assert_eq!(hover(&["plant_events", "kind"]), None);
}
