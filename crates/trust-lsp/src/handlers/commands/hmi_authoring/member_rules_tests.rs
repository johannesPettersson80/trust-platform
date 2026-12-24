//! Specification 39, §7 items 2 and 6 (checklists G415, G458): the editor's declarations answer a
//! binding of an instance's member as the compiled program does, because both read the runtime's
//! rules. A path names a member whatever its access specifier, a property names the variable that
//! the program keeps it as an alias of, and a write is refused for the same reason, in the same
//! words. Each answer of the editor is compared with the compiled program's for the same source
//! under the same vendor profile, and the answers are also worked out by hand.

use std::sync::Arc;

use trust_hir::Dialect;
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

/// The paths of `PROPERTIES`: its properties, and the `PROTECTED` variables and constant that they
/// return, which the editor named nothing until checklist G458.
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
    "Main.V1.Position",
    "Main.V2.Position",
    "Main.V2.Extra",
    "Main.V3.Position",
    "Main.V3.Extra",
    "Main.R._speed",
    "Main.B._speed",
    "Main.B.Lot",
    "Main.R.Batches",
    "Main.B.Batches",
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

fn editor(program: &str, profile: Dialect) -> Arc<Declarations> {
    Declarations::read(
        &[LoadedSource {
            path: "/g415/main.st".into(),
            text: program.into(),
        }],
        profile,
    )
}

/// The editor's answer for `path`: `None` when it names nothing, else why it cannot be written.
fn answer(editor: &Declarations, path: &str) -> Option<Option<String>> {
    editor.resolve(path).map(|node| node.write_block.clone())
}

/// The paths of `paths` that the editor answers otherwise than the compiled program, both under
/// `profile`.
fn differences(program: &str, paths: &[&str], profile: Dialect) -> Vec<String> {
    let editor = editor(program, profile);
    let declarations = CompileSession::from_source(program)
        .with_language_profile(profile)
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
            differences.push(format!(
                "{profile:?} {text}: program {expected:?}, editor {actual:?}"
            ));
        }
    }
    differences
}

#[test]
fn the_editor_answers_a_property_binding_as_the_program_does() {
    let differences = differences(PROPERTIES, PROPERTY_PATHS, Dialect::Iec);
    assert!(differences.is_empty(), "{differences:#?}");

    // By hand (§7 item 2). Catches an editor that lists `Valve`'s alias `Max` where `BigValve`
    // declares a GET that computes, which is the one a read reaches, also from `HugeValve`.
    let editor = editor(PROPERTIES, Dialect::Iec);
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
    // The variables the properties return are a block's or class's `VAR`, `PROTECTED` under the
    // IEC rules, and named as the program names them (§7 item 2, checklist G458): written, and a
    // constant refused. Catches the editor's former answer, that they name nothing.
    for written in [
        "Main.V1.Position",
        "Main.V3.Extra",
        "Main.R._speed",
        "Main.B._speed",
        "Main.B.Lot",
    ] {
        assert_eq!(answer(&editor, written), Some(None), "{written}");
    }
    assert_eq!(
        answer(&editor, "Main.B.Batches"),
        Some(Some("is a constant".to_string()))
    );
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
    let differences = differences(MEMBERS, &paths, Dialect::Iec);
    assert!(differences.is_empty(), "{differences:#?}");

    // By hand (§7 item 6): an input and a variable of a block are written, as a program's
    // variable is; catches the editor's former refusal of a block's own variable.
    let editor = editor(MEMBERS, Dialect::Iec);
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

/// A program whose globals the configuration and its resource declare, as most projects do.
const CONFIGURED: &str = "
PROGRAM Main
VAR_EXTERNAL
    Speed : REAL;
    Rate : INT;
END_VAR
    Speed := Speed + 0.1;
    Rate := Rate + 1;
END_PROGRAM

CONFIGURATION Plant
VAR_GLOBAL
    Speed : REAL := 1.5;
END_VAR
VAR_GLOBAL CONSTANT
    Limit : INT := 10;
END_VAR
RESOURCE Line ON PLC
    VAR_GLOBAL
        Rate : INT;
    END_VAR
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
";

/// A path names a global by its own name, wherever it is declared (§7 item 2). Catches the editor that
/// said of every global of a configuration that it is not declared yet, so that a project whose display
/// works opened with an error on each value.
#[test]
fn a_global_of_the_configuration_is_named_as_the_program_names_it() {
    let paths = ["Speed", "Limit", "Rate"];
    let differences = differences(CONFIGURED, &paths, Dialect::Iec);
    assert!(differences.is_empty(), "{differences:#?}");

    let editor = editor(CONFIGURED, Dialect::Iec);
    assert_eq!(answer(&editor, "Speed"), Some(None));
    assert_eq!(answer(&editor, "rate"), Some(None));
    assert_eq!(
        answer(&editor, "Limit"),
        Some(Some("is a constant".to_string()))
    );
    let speed = editor.resolve("Speed").expect("the global");
    assert_eq!(
        (speed.path.as_str(), speed.type_name.as_str()),
        ("Speed", "REAL")
    );
}

/// A block and a class with a member in every section and of every access, and a program that
/// calls the block with its in-out.
const ACCESS: &str = "
VAR_GLOBAL
    Plant : INT;
    Spare : INT;
END_VAR

FUNCTION_BLOCK Motor
VAR_INPUT
    Start : BOOL;
END_VAR
VAR_OUTPUT
    Running : BOOL;
END_VAR
VAR
    Hours : REAL;
END_VAR
VAR PUBLIC
    Speed : REAL;
END_VAR
VAR PRIVATE
    Wear : REAL;
END_VAR
VAR PROTECTED
    Load : REAL;
END_VAR
VAR INTERNAL
    Serial : DINT;
END_VAR
VAR_IN_OUT
    Shared : INT;
END_VAR
VAR_EXTERNAL
    Plant : INT;
END_VAR
VAR_TEMP
    Scratch : INT;
END_VAR
PRIVATE PROPERTY Health : REAL
GET
    Health := Wear;
END_GET
END_PROPERTY
PROTECTED PROPERTY Effort : REAL
GET
    Effort := Load;
END_GET
END_PROPERTY
INTERNAL PROPERTY Tag : DINT
GET
    Tag := Serial;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

CLASS Meter
VAR
    Total : LREAL;
END_VAR
VAR PRIVATE
    Raw : LREAL;
END_VAR
END_CLASS

PROGRAM Main
VAR
    M : Motor;
    C : Meter;
END_VAR
    M(Shared := Spare);
END_PROGRAM
";

/// Specification 39, §7 item 2 (checklists G458, G469): a path names a member whatever its access
/// specifier, under the IEC rules, which make a block's or class's `VAR` `PROTECTED`, and under
/// the CODESYS rules, which make a block's `PUBLIC`. It names no `VAR_EXTERNAL` member, which names
/// a global the instance does not hold, no `VAR_IN_OUT` member, which refers to the variable that
/// the instance's call passes, and no `VAR_TEMP`. The editor answers each as the program compiled
/// under the same profile does. Catches the editor's former tree, which named no `PRIVATE` or
/// `PROTECTED` member and no property but a `PUBLIC` one, so that its live check called a binding
/// to `Main.M.Hours` "not declared yet" while `trust-runtime hmi check` and deployment took it,
/// and an in-out named as the `INT` it is declared as, which deployment refused as a reference.
#[test]
fn the_editor_names_a_member_whatever_its_access_as_the_program_does() {
    let paths = [
        "Main.M.Start",
        "Main.M.Running",
        "Main.M.Hours",
        "Main.M.Speed",
        "Main.M.Wear",
        "Main.M.Load",
        "Main.M.Serial",
        "Main.M.Shared",
        "Main.M.Plant",
        "Main.M.Scratch",
        "Main.M.Health",
        "Main.M.Effort",
        "Main.M.Tag",
        "Main.C.Total",
        "Main.C.Raw",
    ];
    for profile in [Dialect::Iec, Dialect::Codesys] {
        let differences = differences(ACCESS, &paths, profile);
        assert!(differences.is_empty(), "{differences:#?}");

        // By hand (§7 items 2 and 6).
        let editor = editor(ACCESS, profile);
        for written in [
            "Main.M.Start",
            "Main.M.Hours",
            "Main.M.Speed",
            "Main.M.Wear",
            "Main.M.Load",
            "Main.M.Serial",
            "Main.C.Total",
            "Main.C.Raw",
        ] {
            assert_eq!(
                answer(&editor, written),
                Some(None),
                "{profile:?} {written}"
            );
        }
        assert_eq!(
            answer(&editor, "Main.M.Running"),
            Some(Some("is an output of Motor".to_string())),
            "{profile:?}"
        );
        // Each property returns a variable of its own block and has no SET.
        for property in ["Main.M.Health", "Main.M.Effort", "Main.M.Tag"] {
            assert_eq!(
                answer(&editor, property),
                Some(Some("is a property the HMI can only read".to_string())),
                "{profile:?} {property}"
            );
        }
        for nothing in ["Main.M.Shared", "Main.M.Plant", "Main.M.Scratch"] {
            assert_eq!(answer(&editor, nothing), None, "{profile:?} {nothing}");
        }
        // A property is the variable it returns, of that variable's type.
        let typed = editor
            .resolve("Main.M.Tag")
            .map(|node| node.type_name.clone());
        assert_eq!(typed.as_deref(), Some("DINT"), "{profile:?}");
    }
}

/// Specification 14 §6.6.2 (checklist G458): the editor reads the declarations under the
/// project's vendor profile, as its build does, and a reading under one profile is not reused
/// under the other. A block's method without an access specifier is `PROTECTED` under the IEC
/// rules (IEC 61131-3 Ed.3 §6.6.7.6) and `PUBLIC` under the CODESYS rules
/// (docs/IEC_DEVIATIONS.md DEV-028). Catches declarations always read under the IEC rules, and a
/// reading reused after the project's `vendor_profile` changed.
#[test]
fn the_editor_reads_the_declarations_under_the_projects_profile() {
    use trust_hir::symbols::Visibility;
    const PUMP: &str = "FUNCTION_BLOCK Pump\nMETHOD Start : BOOL\n    Start := TRUE;\nEND_METHOD\nEND_FUNCTION_BLOCK\n";
    let start = |profile| {
        let editor = editor(PUMP, profile);
        let pump = editor.registry.lookup("Pump").expect("Pump's type");
        let method = editor
            .symbols
            .resolve_member_symbol_in_type(pump, "Start")
            .expect("Pump.Start");
        editor.symbols.get(method).expect("the method").visibility
    };
    assert_eq!(start(Dialect::Iec), Visibility::Protected);
    assert_eq!(start(Dialect::Codesys), Visibility::Public);
    // A reading is kept by its sources and its profile. The keys are compared, because the
    // cache's other entries change between two readings while other tests read declarations.
    let sources = [LoadedSource {
        path: "/g458/pump.st".into(),
        text: PUMP.into(),
    }];
    assert_ne!(
        Declarations::cache_key(&sources, Dialect::Iec),
        Declarations::cache_key(&sources, Dialect::Codesys)
    );
}

/// Specification 39 §7 items 2 and 6 (checklist G410): the runtime's variable tree, which the HMI
/// agent is offered (specification 43 AT-01), lists the members and the property aliases that the
/// editor's tree lists, in the same order, with the same types and the same reasons why a binding
/// cannot write them. Catches the runtime's tree that listed no property while the editor listed
/// each alias (G415), so that the agent kept none of them.
#[test]
fn the_runtime_tree_lists_what_the_editor_lists() {
    use trust_runtime::hmi::variable_tree::{variable_tree, VariableNode};
    type Row = (String, String, Option<String>);
    fn rows(nodes: &[VariableNode], out: &mut Vec<Row>) {
        for node in nodes {
            out.push((
                node.path.clone(),
                node.type_name.clone(),
                node.write_block.clone(),
            ));
            rows(&node.children, out);
        }
    }
    let main = |tree: &[VariableNode]| {
        let mut out = Vec::new();
        for root in tree.iter().filter(|root| root.name == "Main") {
            rows(&root.children, &mut out);
        }
        out
    };
    let declarations = CompileSession::from_source(PROPERTIES)
        .declarations()
        .expect("the program compiles");
    let runtime =
        variable_tree(declarations.metadata(), declarations.storage()).expect("the runtime's tree");
    let editor = editor(PROPERTIES, Dialect::Iec);
    let runtime_rows = main(&runtime);
    assert!(
        runtime_rows.iter().any(|(path, ..)| path == "Main.V3.Trim"),
        "the runtime's tree lists the aliases: {runtime_rows:#?}"
    );
    assert_eq!(runtime_rows, main(&editor.variables));
}
