//! Specification 14 §7.1.3: the variables whose running values the editor shows, each with the
//! path by which the runtime names it (specification 10 §11.1.2 and §11.1.3; specification 11
//! §6.8.1) and the form of its literal. Every expected path and form is worked out by hand from the
//! sources below.

use text_size::{TextRange, TextSize};
use trust_hir::db::{FileId, SourceDatabase};
use trust_hir::Database;
use trust_ide::running_values::{running_targets, Shown};

const TYPES: &str = "\
TYPE
    Mode : (Idle, Run, Fault);
    Percent : INT (0..100);
    Delay : TIME;
    Pair : STRUCT
        First : INT;
        Second : INT;
    END_STRUCT;
END_TYPE

FUNCTION_BLOCK Valve
VAR
    Open : BOOL;
END_VAR
Open := NOT Open;
END_FUNCTION_BLOCK

FUNCTION Twice : INT
VAR_INPUT
    Value : INT;
END_VAR
Twice := Value * 2;
END_FUNCTION
";

const PROGRAM: &str = "\
PROGRAM Line
VAR
    Running : BOOL;
    Share : Percent;
    Wait : Delay;
    State : Mode;
    Data : Pair;
    Inlet : Valve;
    Since : LTIME;
    Wide : WSTRING;
    Letter : CHAR;
    Bits : WORD;
END_VAR
VAR_TEMP
    Scratch : INT;
END_VAR
VAR CONSTANT
    Limit : INT := 5;
END_VAR
VAR_EXTERNAL
    TempA : REAL;
END_VAR
Running := Share > Limit AND TempA > 1.0;
Scratch := Twice(Share);
Inlet();
Data.First := Share;
State := Mode#Run;
Wait := Wait;
Since := Since;
Wide := Wide;
Letter := Letter;
Bits := Bits;
END_PROGRAM
";

/// A configuration that runs `Line` once, as `Main`.
const ONCE: &str = "\
CONFIGURATION Plant
VAR_GLOBAL
    TempA : REAL;
END_VAR
RESOURCE Cpu ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Line;
END_RESOURCE
END_CONFIGURATION
";

/// A configuration that runs `Line` twice.
const TWICE: &str = "\
CONFIGURATION Plant
VAR_GLOBAL
    TempA : REAL;
END_VAR
RESOURCE Cpu ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM North WITH Fast : Line;
    PROGRAM South WITH Fast : Line;
END_RESOURCE
END_CONFIGURATION
";

/// A global that a project without a configuration declares in a namespace.
const NAMESPACED: &str = "\
NAMESPACE Utility
VAR_GLOBAL
    TempA : REAL;
END_VAR
END_NAMESPACE
";

/// The running targets of the whole of source `of` in a project of `sources`: each as the text it
/// stands on, its path and its form.
fn targets(sources: &[&str], of: usize) -> Vec<(String, String, Shown)> {
    let mut db = Database::new();
    for (index, source) in sources.iter().enumerate() {
        db.set_source_text(FileId(index as u32), (*source).to_string());
    }
    let text = sources[of];
    let whole = TextRange::new(TextSize::from(0), TextSize::of(text));
    running_targets(&db, FileId(of as u32), whole)
        .into_iter()
        .map(|target| {
            let named =
                text[usize::from(target.range.start())..usize::from(target.range.end())].to_owned();
            (named, target.path.to_string(), target.shown)
        })
        .collect()
}

fn expected(rows: &[(&str, &str, Shown)]) -> Vec<(String, String, Shown)> {
    rows.iter()
        .map(|(named, path, shown)| ((*named).to_owned(), (*path).to_owned(), *shown))
        .collect()
}

/// §7.1.3 items 1 to 3: a program that one instance runs names its variables after the instance,
/// a `VAR_EXTERNAL` names its global by the global's own name, an alias or a subrange is shown in
/// its base type's form; a temporary, a constant, a structure, a function block instance, a member
/// of a structure, a function's call and the parameters of a call are not read. Catches a variable
/// named after its program instead of its instance, a temporary or a constant read (no runtime path
/// holds one), an instance shown as its type, and an alias of `TIME` shown as a number.
#[test]
fn a_program_that_one_instance_runs_names_its_variables_after_the_instance() {
    let duration = Shown::Duration { long: false };
    assert_eq!(
        targets(&[TYPES, PROGRAM, ONCE], 1),
        expected(&[
            ("Running", "Main.Running", Shown::Bool),
            ("Share", "Main.Share", Shown::Number),
            ("TempA", "TempA", Shown::Number),
            ("Share", "Main.Share", Shown::Number),
            ("Share", "Main.Share", Shown::Number),
            ("State", "Main.State", Shown::Enumerator),
            ("Wait", "Main.Wait", duration),
            ("Wait", "Main.Wait", duration),
            ("Since", "Main.Since", Shown::Duration { long: true }),
            ("Since", "Main.Since", Shown::Duration { long: true }),
            ("Wide", "Main.Wide", Shown::Text { wide: true }),
            ("Wide", "Main.Wide", Shown::Text { wide: true }),
            ("Letter", "Main.Letter", Shown::Text { wide: false }),
            ("Letter", "Main.Letter", Shown::Text { wide: false }),
            ("Bits", "Main.Bits", Shown::Number),
            ("Bits", "Main.Bits", Shown::Number),
        ])
    );
}

/// §7.1.3 item 3: a program that two instances run has no path for its own variables, since the
/// source does not tell which instance is meant, while the global it names keeps its own. Catches
/// one instance's values shown as the other's.
#[test]
fn a_program_that_two_instances_run_shows_only_its_globals() {
    assert_eq!(
        targets(&[TYPES, PROGRAM, TWICE], 1),
        expected(&[("TempA", "TempA", Shown::Number)])
    );
}

/// §7.1.3 item 2: in a project without a configuration a program runs under its own name, and a
/// global in a namespace is named after the namespace. Catches a project without a configuration
/// that shows nothing, and a namespaced global read by its bare name.
#[test]
fn without_a_configuration_a_program_runs_under_its_own_name() {
    let rows = targets(&[TYPES, PROGRAM, NAMESPACED], 1);
    assert_eq!(
        rows[0],
        ("Running".into(), "Line.Running".into(), Shown::Bool)
    );
    assert_eq!(
        rows[2],
        ("TempA".into(), "Utility.TempA".into(), Shown::Number)
    );
}

/// §7.1.3 item 3: the variables of a function block and of a function have no path, since the
/// source does not tell which instance or call is meant. Catches a function block's variable read
/// by a guessed instance.
#[test]
fn a_function_blocks_and_a_functions_variables_have_no_path() {
    assert_eq!(targets(&[TYPES, PROGRAM, ONCE], 0), expected(&[]));
}
