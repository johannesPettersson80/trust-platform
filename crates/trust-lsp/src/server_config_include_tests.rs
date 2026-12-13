//! Specification 25 §12.6: hovering an `include` entry of `[runtime.observability]` lists the
//! names that the historian records for it, and in `allowlist` mode an entry that records nothing
//! is underlined. The names that the historian can record of the program of `SOURCES`, worked out
//! by hand from specification 11 ("Runtime historian recording and export contract"), are 15: the
//! globals `TempA` and `Utility.Pressure`; `Backup.Mode`; and of `Main`, `Main.Speed`,
//! `Main.Mode`, the constant `Main.Limit`, the structure's member `Main.Tank.Level`, each
//! element's member `Main.Tanks[1].Level` and `Main.Tanks[2].Level`, the elements
//! `Main.Levels[1]` to `Main.Levels[3]`, `Main.Bounds[1]` and `Main.Bounds[2]`, and the
//! instance's member `Main.P101.Running`; neither the temporary `Main.Scratch` nor the instance
//! `Main.P101` itself.

use super::patterns::{listed, pattern_underlines, project};
use super::underline::pulled;
use super::{range, SOURCES};

/// A file that the runtime takes, whose historian records in `allowlist` mode.
const ALLOWLIST_TOML: &str = "\
[runtime.observability]
enabled = true
mode = \"allowlist\"
include = [\"Main.*\", \"Main.Tanks[2].Level\", \"Main.P101.Running\", \"main.speed\", \"Main.Lvl*\", \
\"Main.Scratch\", \"Main.P101\"]
";

/// The names of `Main` that the historian can record, in the order of their names.
const MAIN_NAMES: [&str; 12] = [
    "Main.Bounds[1]",
    "Main.Bounds[2]",
    "Main.Levels[1]",
    "Main.Levels[2]",
    "Main.Levels[3]",
    "Main.Limit",
    "Main.Mode",
    "Main.P101.Running",
    "Main.Speed",
    "Main.Tank.Level",
    "Main.Tanks[1].Level",
    "Main.Tanks[2].Level",
];

/// The hover of an entry that records `names` of the `of` names that the historian can record.
fn records(names: &[&str], of: usize) -> String {
    let lines: Vec<String> = names.iter().map(|name| format!("- `{name}`")).collect();
    format!(
        "**Matches {} of the {of} variables that the historian can record**\n\n{}",
        names.len(),
        lines.join("\n")
    )
}

/// Hovering an `include` entry lists the names that the historian records for it, each value that
/// it records named as it names it: `Main.*` the 12 of `Main`, a structure's member and an
/// array's elements among them; `Main.Tanks[2].Level`, which equals a name, that element's member,
/// though as a pattern its `[2]` matches only the character `2`; and `Main.P101.Running`, an
/// instance's member. Catches a structure, an array or an instance listed as one name or not at
/// all, an array's elements numbered from 0, a temporary listed, and an entry that equals a name
/// not taken as naming it.
#[tokio::test]
async fn hovering_an_include_entry_lists_the_names_that_the_historian_records() {
    let (server, runtime) = project(&SOURCES, ALLOWLIST_TOML).await;
    let entries: [(&str, &[&str]); 3] = [
        ("Main.*", &MAIN_NAMES),
        ("Main.Tanks[2].Level", &["Main.Tanks[2].Level"]),
        ("Main.P101.Running", &["Main.P101.Running"]),
    ];
    for (entry, names) in entries {
        assert_eq!(
            listed(&server, &runtime, ALLOWLIST_TOML, entry).await,
            Some(records(names, 15)),
            "{entry}"
        );
    }
}

/// In `allowlist` mode each entry that records nothing is underlined as a warning with the message
/// of specification 25 §12.6: `main.speed`, with the hint that `Main.Speed` differs from it only in
/// case; `Main.Lvl*`; `Main.Scratch`, a temporary, of which the compiled program holds no value
/// between cycles; and `Main.P101`, an instance, which the historian records by its members.
/// Catches an entry that records nothing left without its underline, a temporary or an instance
/// counted as recorded, and the letter case hint missing or given where case is not the difference.
#[tokio::test]
async fn an_include_entry_that_records_nothing_is_underlined_in_allowlist_mode() {
    let (server, runtime) = project(&SOURCES, ALLOWLIST_TOML).await;
    let nothing = |entry: &str, hint: &str| {
        (
            format!(
                "No variable that the historian can record matches `{entry}`: the historian \
                 records nothing for it.{hint}"
            ),
            range(ALLOWLIST_TOML, &format!("\"{entry}\""), entry),
        )
    };
    assert_eq!(
        pattern_underlines(&pulled(&server, runtime).await),
        vec![
            nothing(
                "main.speed",
                " Letter case counts: `Main.Speed` differs from it only in case."
            ),
            nothing("Main.Lvl*", ""),
            nothing("Main.Scratch", ""),
            nothing("Main.P101", ""),
        ]
    );
}

/// While `mode` is `all`, the default, the historian records every variable and `include`
/// chooses nothing: an entry is not underlined, and its hover ends by saying so. Where `mode`
/// names no mode, which the runtime refuses, an entry is neither underlined nor said to choose
/// nothing. Catches an underline for an entry that chooses nothing, a hover that leaves the mode
/// unsaid, and a text that names no mode read as `all`.
#[tokio::test]
async fn an_include_entry_chooses_nothing_while_mode_is_all() {
    let levels = records(&["Main.Levels[1]", "Main.Levels[2]", "Main.Levels[3]"], 15);
    let all = "[runtime.observability]\ninclude = [\"Main.Lvl*\", \"Main.Levels*\"]\n";
    let (server, runtime) = project(&SOURCES, all).await;
    assert_eq!(
        pattern_underlines(&pulled(&server, runtime.clone()).await),
        Vec::new()
    );
    assert_eq!(
        listed(&server, &runtime, all, "Main.Levels*").await,
        Some(format!(
            "{levels}\n\nWhile `mode` is `all`, the historian records every variable: `include` \
             chooses what it records only in `allowlist` mode."
        ))
    );

    let unknown =
        "[runtime.observability]\nmode = \"every\"\ninclude = [\"Main.Lvl*\", \"Main.Levels*\"]\n";
    let (server, runtime) = project(&SOURCES, unknown).await;
    assert_eq!(
        pattern_underlines(&pulled(&server, runtime.clone()).await),
        Vec::new()
    );
    assert_eq!(
        listed(&server, &runtime, unknown, "Main.Levels*").await,
        Some(levels)
    );
}

/// The program of `samples(count)`: a global array of `count` elements and an instance of a block
/// that holds one value.
fn samples(count: u32) -> String {
    format!(
        "FUNCTION_BLOCK Probe\nVAR\n    Level : INT;\nEND_VAR\nEND_FUNCTION_BLOCK\n\n\
         VAR_GLOBAL\n    Samples : ARRAY[1..{count}] OF BOOL;\n    Probe1 : Probe;\nEND_VAR\n"
    )
}

/// The editor lists the historian's names of a program that holds at most 100,000 values,
/// counting the value of each variable, member and element and each instance, and tells nothing
/// of an `include` entry beyond. With an array of 99,998 elements and an instance whose block holds
/// one value, the program holds 100,000: the elements, the instance and its member; `Samples[1]`
/// is listed among the 99,999 names that the historian can record, and `Nothing` is underlined.
/// With 99,999 elements it holds 100,001, and neither entry is listed or underlined. Catches a
/// limit off by one, an instance left uncounted, and a program too large to list underlined as if
/// it held nothing.
#[tokio::test]
async fn an_include_entry_is_told_up_to_a_hundred_thousand_values() {
    let text =
        "[runtime.observability]\nmode = \"allowlist\"\ninclude = [\"Samples[1]\", \"Nothing\"]\n";
    let source = samples(99_998);
    let (server, runtime) = project(&[("src/Samples.st", source.as_str())], text).await;
    assert_eq!(
        listed(&server, &runtime, text, "Samples[1]").await,
        Some(
            "**Matches 1 of the 99999 variables that the historian can record**\n\n- `Samples[1]`"
                .to_owned()
        )
    );
    let underlined = pattern_underlines(&pulled(&server, runtime).await);
    assert_eq!(
        underlined
            .iter()
            .map(|(message, _)| message.as_str())
            .collect::<Vec<_>>(),
        vec![
            "No variable that the historian can record matches `Nothing`: the historian records \
             nothing for it."
        ]
    );

    let source = samples(99_999);
    let (server, runtime) = project(&[("src/Samples.st", source.as_str())], text).await;
    let shown = listed(&server, &runtime, text, "Samples[1]").await;
    assert!(
        shown
            .as_deref()
            .is_none_or(|text| !text.starts_with("**Matches")),
        "{shown:?}"
    );
    assert_eq!(
        pattern_underlines(&pulled(&server, runtime).await),
        Vec::new()
    );
}

/// Each element of an array counts one value at least, also an element of a structure without
/// members, which holds no value but which the editor would build to list the historian's names:
/// a program with 100,001 of them holds more than 100,000 values, and its `include` entries are
/// neither listed nor underlined. Catches such an array counted as no value, which passes the
/// limit, so that a large one, or one whose structure is empty while it is being written, is built
/// element by element and holds up the editor or exhausts its memory.
#[tokio::test]
async fn an_array_of_an_empty_structure_counts_its_elements() {
    let text =
        "[runtime.observability]\nmode = \"allowlist\"\ninclude = [\"Empties[1]\", \"Nothing\"]\n";
    let source = "TYPE\n    Empty : STRUCT\n    END_STRUCT;\nEND_TYPE\n\n\
                  VAR_GLOBAL\n    Empties : ARRAY[1..100001] OF Empty;\nEND_VAR\n";
    let (server, runtime) = project(&[("src/Empties.st", source)], text).await;
    let shown = listed(&server, &runtime, text, "Empties[1]").await;
    assert!(
        shown
            .as_deref()
            .is_none_or(|text| !text.starts_with("**Matches")),
        "{shown:?}"
    );
    assert_eq!(
        pattern_underlines(&pulled(&server, runtime).await),
        Vec::new()
    );
}

/// A program being written whose blocks hold each other: `Outer` holds a `Looped`, which holds an
/// `Outer`.
const NESTED: &str = "\
FUNCTION_BLOCK Outer
VAR
    Inner : Looped;
    Level : INT;
END_VAR
END_FUNCTION_BLOCK

FUNCTION_BLOCK Looped
VAR
    Back : Outer;
END_VAR
END_FUNCTION_BLOCK

VAR_GLOBAL
    Cell : Outer;
END_VAR
";

/// Hovering an `include` entry answers in a program whose blocks hold each other, and lists the
/// values that the historian can record: `Cell.*` matches `Cell.Level`, as the instance that holds
/// itself again, `Cell.Inner.Back`, has no members listed. Catches a listing that follows such
/// blocks without end, which overflows the language server's stack and ends its process.
#[tokio::test]
async fn an_include_entry_is_listed_in_a_program_whose_blocks_hold_each_other() {
    let text = "[runtime.observability]\nmode = \"allowlist\"\ninclude = [\"Cell.*\"]\n";
    let (server, runtime) = project(&[("src/Nested.st", NESTED)], text).await;
    assert_eq!(
        listed(&server, &runtime, text, "Cell.*").await,
        Some(
            "**Matches 1 of the 1 variable that the historian can record**\n\n- `Cell.Level`"
                .to_owned()
        )
    );
}
