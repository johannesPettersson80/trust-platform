//! Specification 39, §7 items 2 and 6 (checklist G415): the editor's declarations answer a binding
//! of an instance's member as the compiled program does, because both read the runtime's rules. A
//! property names the variable that the program keeps it as an alias of, and a write is refused
//! for the same reason, in the same words. Each answer of the editor is compared with the compiled
//! program's for the same source, and the answers are also worked out by hand.

use std::sync::Arc;

use trust_runtime::harness::CompileSession;
use trust_runtime::hmi::binding_checks::{CheckedProgram, Program};
use trust_runtime::hmi::member_paths::MemberPath;

use super::super::LoadedSource;
use super::declarations::Declarations;

/// The program of trust-runtime's `running_property_tests`, which works out the running program's
/// answers by hand: properties of function blocks and classes, their own and inherited, aliases
/// and not, with and without a SET, and a SET that a derived block declares again.
const PROPERTIES: &str =
    include_str!("../../../../../trust-runtime/tests/fixtures/hmi/property-aliases.st");

/// The paths of `PROPERTIES` that the editor lists. The others name a member that the editor
/// keeps out of its tree as `PROTECTED`, which the program's tree lists (checklist G458).
const PROPERTY_PATHS: &[&str] = &[
    "Main.V1.Setpoint",
    "Main.V1.Max",
    "Main.V1.IsOpen",
    "Main.V1.Twice",
    "Main.V1.Trim",
    "Main.V1.Open",
    "Main.V2.Setpoint",
    "Main.V2.IsOpen",
    "Main.V2.Max",
    "Main.V2.Twice",
    "Main.V2.Level",
    "Main.V2.Opened",
    "Main.V2.Outside",
    "Main.V2.Open",
    "main.v2.SETPOINT",
    "Main.V3.Setpoint",
    "Main.V3.Max",
    "Main.V3.IsOpen",
    "Main.V3.Shut",
    "Main.V3.Trim",
    "Main.V3.Level",
    "Main.V3.Opened",
    "Main.V3.Open",
    "Main.R.Speed",
    "Main.B.Speed",
    "Main.B.Pace",
    "Main.B.Count",
];

/// `Pump`'s input, output, public variable and public constant, and `Main`'s variable and
/// constant.
const MEMBERS: &str = "
FUNCTION_BLOCK Pump
VAR_INPUT
    Start : BOOL;
END_VAR
VAR_OUTPUT
    Running : BOOL;
END_VAR
VAR PUBLIC
    Speed : REAL;
END_VAR
VAR PUBLIC CONSTANT
    Rated : REAL := 1450.0;
END_VAR
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    P : Pump;
    Count : INT;
END_VAR
VAR CONSTANT
    Limit : INT := 10;
END_VAR
    P();
END_PROGRAM
";

fn editor(program: &str) -> Arc<Declarations> {
    Declarations::read(&[LoadedSource {
        path: "/g415/main.st".into(),
        text: program.into(),
    }])
}

/// The editor's answer for `path`: `None` when it names nothing, else why it cannot be written.
fn answer(editor: &Declarations, path: &str) -> Option<Option<String>> {
    editor.resolve(path).map(|node| node.write_block.clone())
}

/// The paths of `paths` that the editor answers otherwise than the compiled program.
fn differences(program: &str, paths: &[&str]) -> Vec<String> {
    let editor = editor(program);
    let declarations = CompileSession::from_source(program)
        .declarations()
        .expect("the program compiles");
    let compiled = Program {
        metadata: declarations.metadata(),
        storage: declarations.storage(),
    };
    let mut differences = Vec::new();
    for text in paths {
        let path = MemberPath::parse(text).expect("a member path");
        let expected = compiled.named(&path).map(|_| compiled.write_block(&path));
        let actual = answer(&editor, text);
        if expected != actual {
            differences.push(format!("{text}: program {expected:?}, editor {actual:?}"));
        }
    }
    differences
}

#[test]
fn the_editor_answers_a_property_binding_as_the_program_does() {
    let differences = differences(PROPERTIES, PROPERTY_PATHS);
    assert!(differences.is_empty(), "{differences:#?}");

    // By hand (§7 item 2). Catches an editor that lists `Valve`'s alias `Max` where `BigValve`
    // declares a GET that computes, which is the one a read reaches, also from `HugeValve`.
    let editor = editor(PROPERTIES);
    for nothing in [
        "Main.V1.Twice",
        "Main.V2.Max",
        "Main.V3.Max",
        "Main.V2.Outside",
    ] {
        assert_eq!(answer(&editor, nothing), None, "{nothing}");
    }
    // A property is the variable it returns, of that variable's type.
    let typed = |path: &str| editor.resolve(path).map(|node| node.type_name.clone());
    assert_eq!(typed("Main.R.Speed").as_deref(), Some("REAL"));
    assert_eq!(typed("Main.V3.Opened").as_deref(), Some("BOOL"));
    // §7 item 6, in the runtime's words. Catches the editor's former refusal of every property and
    // of every output as a "Read-only declaration", and one that ignores `HugeValve`'s SET of
    // `Trim`, which a write reaches.
    let only_read = Some(Some("is a property the HMI can only read".to_string()));
    assert_eq!(answer(&editor, "Main.V1.Setpoint"), Some(None));
    assert_eq!(answer(&editor, "Main.V3.Level"), Some(None));
    assert_eq!(answer(&editor, "Main.V1.Max"), only_read);
    assert_eq!(answer(&editor, "Main.V3.Trim"), only_read);
    assert_eq!(answer(&editor, "Main.B.Count"), only_read);
    let output_of = |block: &str| Some(Some(format!("is an output of {block}")));
    assert_eq!(answer(&editor, "Main.V2.IsOpen"), output_of("Valve"));
    assert_eq!(answer(&editor, "Main.V3.IsOpen"), output_of("HugeValve"));
    assert_eq!(answer(&editor, "Main.V3.Opened"), output_of("Valve"));
    assert_eq!(answer(&editor, "Main.V3.Open"), output_of("Valve"));
}

#[test]
fn the_editor_refuses_a_write_for_the_programs_reason() {
    let paths = [
        "Main.P.Start",
        "Main.P.Running",
        "Main.P.Speed",
        "Main.P.Rated",
        "Main.Count",
        "Main.Limit",
    ];
    let differences = differences(MEMBERS, &paths);
    assert!(differences.is_empty(), "{differences:#?}");

    // By hand (§7 item 6): an input and a variable of a block are written, as a program's
    // variable is; catches the editor's former refusal of a block's own variable.
    let editor = editor(MEMBERS);
    assert_eq!(answer(&editor, "Main.P.Start"), Some(None));
    assert_eq!(answer(&editor, "Main.P.Speed"), Some(None));
    assert_eq!(answer(&editor, "Main.Count"), Some(None));
    assert_eq!(
        answer(&editor, "Main.P.Running"),
        Some(Some("is an output of Pump".to_string()))
    );
    let constant = Some(Some("is a constant".to_string()));
    assert_eq!(answer(&editor, "Main.P.Rated"), constant);
    assert_eq!(answer(&editor, "Main.Limit"), constant);
}
