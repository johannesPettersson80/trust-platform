mod common;

use common::*;

#[test]
fn iec_table13() {
    check_no_errors(
        r#"
FUNCTION_BLOCK DemoFb
VAR_INPUT
    i : INT;
END_VAR
VAR_OUTPUT
    o : INT;
END_VAR
VAR_IN_OUT
    io : INT;
END_VAR
VAR_TEMP
    t : INT;
END_VAR
VAR
    v : INT;
END_VAR
END_FUNCTION_BLOCK

PROGRAM Main
VAR_EXTERNAL
    g : INT;
END_VAR
END_PROGRAM

CONFIGURATION Conf
VAR_GLOBAL
    g : INT;
END_VAR
END_CONFIGURATION
"#,
    );
}

#[test]
fn program_var_global_is_accepted() {
    check_no_errors(
        r#"
PROGRAM Main
VAR_GLOBAL
    G : INT;
END_VAR
END_PROGRAM
"#,
    );
}

#[test]
fn file_scope_var_global_is_accepted_across_files() {
    let gvl = r#"
VAR_GLOBAL
    G : INT;
END_VAR
"#;
    let consumer = r#"
PROGRAM Main
VAR_EXTERNAL
    G : INT;
END_VAR
END_PROGRAM
"#;
    check_no_errors_multi(&[gvl, consumer]);
}

#[test]
fn multiple_file_scope_gvls_are_aggregated() {
    let gvl_a = r#"
VAR_GLOBAL
    G_A : INT;
END_VAR
"#;
    let gvl_b = r#"
VAR_GLOBAL
    G_B : INT;
END_VAR
"#;
    let consumer = r#"
PROGRAM Main
VAR_EXTERNAL
    G_A : INT;
    G_B : INT;
END_VAR
END_PROGRAM
    "#;
    check_no_errors_multi(&[gvl_a, gvl_b, consumer]);
}

#[test]
fn duplicate_global_names_across_scopes_are_rejected() {
    check_has_error(
        r#"
VAR_GLOBAL
    G : INT;
END_VAR

PROGRAM Main
VAR_GLOBAL
    G : INT;
END_VAR
END_PROGRAM
"#,
        DiagnosticCode::DuplicateDeclaration,
    );
}

#[test]
fn duplicate_file_scope_global_names_are_rejected_by_collector_path() {
    check_has_error(
        r#"
VAR_GLOBAL
    G : INT;
END_VAR

VAR_GLOBAL
    G : DINT;
END_VAR
"#,
        DiagnosticCode::DuplicateDeclaration,
    );
}

/// Specification 03 §8 and IEC 61131-3 §6.5.2.2: only a `VAR_GLOBAL` section declares a global, and
/// every other declaration is local to its program organization unit. A program's own
/// `VAR CONSTANT` and `VAR_STAT CONSTANT` are local to the program, so a configuration's global
/// constants of the same names repeat nothing, and a `VAR_EXTERNAL` finds no global in a program's
/// own constant. A program's `VAR_GLOBAL CONSTANT` is a global, which a `VAR_EXTERNAL CONSTANT`
/// finds. Catches a program's own constant taken for a global (checklist G678), which refused the
/// first project with 'duplicate global declaration' and linked the second's `VAR_EXTERNAL` to it,
/// a fix that leaves `VAR_STAT CONSTANT` a global, and one that takes no constant for a global.
#[test]
fn a_programs_own_constant_is_local_to_the_program() {
    let own_constants = r#"
PROGRAM Main
VAR CONSTANT
    Default : INT := 1;
END_VAR
VAR_STAT CONSTANT
    Limit : INT := 3;
END_VAR
END_PROGRAM

CONFIGURATION Conf
VAR_GLOBAL CONSTANT
    Default : INT := 2;
    Limit : INT := 4;
END_VAR
END_CONFIGURATION
"#;
    assert_eq!(
        error_messages_by_file(&[own_constants]),
        vec![Vec::<String>::new()]
    );

    let external_of_an_own_constant = r#"
PROGRAM Main
VAR CONSTANT
    Default : INT := 1;
END_VAR
END_PROGRAM

FUNCTION_BLOCK Reader
VAR_EXTERNAL CONSTANT
    Default : INT;
END_VAR
END_FUNCTION_BLOCK
"#;
    assert_eq!(
        error_messages_by_file(&[external_of_an_own_constant]),
        vec![vec![
            "VAR_EXTERNAL 'Default' has no matching VAR_GLOBAL".to_string()
        ]]
    );

    let global_constant_of_a_program = r#"
PROGRAM Main
VAR_GLOBAL CONSTANT
    Shared : INT := 1;
END_VAR
END_PROGRAM

FUNCTION_BLOCK Reader
VAR_EXTERNAL CONSTANT
    Shared : INT;
END_VAR
END_FUNCTION_BLOCK
"#;
    assert_eq!(
        error_messages_by_file(&[global_constant_of_a_program]),
        vec![Vec::<String>::new()]
    );
}

/// The messages of the errors of `source`.
fn messages(source: &str) -> Vec<String> {
    error_messages_by_file(&[source]).remove(0)
}

/// Specification 03 §5, "Symbolic Mapping with AT". Catches: an address that is taken without a word
/// where no variable of the declaration's own can lie at it, as every such address was until
/// 24 December 2026.
#[test]
fn an_address_is_refused_where_the_declaration_has_no_variable_of_its_own() {
    let globals = "VAR_GLOBAL
    Level : INT;
END_VAR
";
    let external = "a VAR_EXTERNAL variable takes no address: it is the global of its name, whose \
                    declaration gives the address";
    let in_out = "a VAR_IN_OUT variable takes no address: it is the variable that the call gives";
    let of_a_call = "an input or an output of a function or a method takes no address: its value \
                     belongs to the call; declare the variable in VAR";
    let block = |section: &str| {
        format!(
            "{globals}FUNCTION_BLOCK Block
{section}
    Level AT %MW2 : INT;
END_VAR
END_FUNCTION_BLOCK
"
        )
    };
    let function = |section: &str| {
        format!(
            "FUNCTION Reading : INT
{section}
    Level AT %MW2 : INT;
END_VAR
Reading := Level;
END_FUNCTION
"
        )
    };
    let method = |section: &str| {
        format!(
            "FUNCTION_BLOCK Block
METHOD PUBLIC Read : INT
{section}
    Level AT %MW2 : INT;
END_VAR
Read := Level;
END_METHOD
END_FUNCTION_BLOCK
"
        )
    };
    for (source, message) in [
        (block("VAR_EXTERNAL"), external),
        (block("VAR_IN_OUT"), in_out),
        (function("VAR_IN_OUT"), in_out),
        (function("VAR_INPUT"), of_a_call),
        (function("VAR_OUTPUT"), of_a_call),
        (method("VAR_INPUT"), of_a_call),
        (method("VAR_OUTPUT"), of_a_call),
    ] {
        assert_eq!(messages(&source), [message], "{source}");
    }
    for source in [
        block("VAR_INPUT"),
        block("VAR_OUTPUT"),
        block("VAR"),
        block("VAR_STAT"),
        block("VAR_TEMP"),
        function("VAR"),
        function("VAR_TEMP"),
        function("VAR_STAT"),
        method("VAR"),
        method("VAR_STAT"),
    ] {
        assert_eq!(messages(&source), Vec::<String>::new(), "{source}");
    }
}

/// IEC 61131-3 §6.4.4.8. Catches: such a structure in one of the three sections, by itself or inside
/// an array or another structure, where no `VAR_CONFIG` entry can give each variable its address.
#[test]
fn a_structure_with_an_incomplete_component_stays_out_of_three_sections() {
    let source = |section: &str, ty: &str| {
        format!(
            "TYPE Channel : STRUCT
    Raw AT %I* : INT;
    Scaled : REAL;
END_STRUCT; END_TYPE
TYPE Card : STRUCT
    Name : STRING[8];
    Front : Channel;
END_STRUCT; END_TYPE
FUNCTION_BLOCK Block
{section}
    Value : {ty};
END_VAR
END_FUNCTION_BLOCK
"
        )
    };
    let refused = "a structure with a component at an incomplete address is not allowed in \
                   VAR_INPUT, VAR_IN_OUT or VAR_TEMP";
    for section in ["VAR_INPUT", "VAR_IN_OUT", "VAR_TEMP"] {
        for ty in ["Channel", "Card", "ARRAY[1..2] OF Card"] {
            let source = source(section, ty);
            assert_eq!(messages(&source), [refused], "{source}");
        }
    }
    let source = source("VAR", "Card");
    assert_eq!(messages(&source), Vec::<String>::new(), "{source}");
}

/// The configuration of the tests below: the program instance `P1` of `Main`, and `entries`.
fn configuration(entries: &str) -> String {
    format!(
        "CONFIGURATION Cell
RESOURCE Station ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
END_RESOURCE
VAR_CONFIG
{entries}
END_VAR
END_CONFIGURATION
"
    )
}

const LAMP: &str = "FUNCTION_BLOCK Lamp
VAR
    Lit AT %Q* : BOOL;
END_VAR
Lit := TRUE;
END_FUNCTION_BLOCK
";

const UNMAPPED: &str = "direct address '%Q*' requires VAR_CONFIG mapping";

/// The messages of the errors of each of `sources`, whatever file the analysis begins with.
fn messages_by_file(sources: &[&str]) -> Vec<Vec<String>> {
    let messages = error_messages_by_file(sources);
    let reversed: Vec<&str> = sources.iter().rev().copied().collect();
    let mut again = error_messages_by_file(&reversed);
    again.reverse();
    assert_eq!(messages, again, "the files' order");
    messages
}

/// Specification 03 §5, "Incomplete Address Specification": an entry completes the variable that its path
/// names, in whatever file the block, the program and the configuration stand. Catches: a block in a file of
/// its own refused although an entry completes it, as it was until 24 December 2026, because its file
/// names neither the program nor the configuration.
#[test]
fn an_entry_completes_the_address_of_a_block_in_another_file() {
    let none = || vec![Vec::<String>::new(); 3];
    let program = "PROGRAM Main
VAR
    Lamp1 : Lamp;
END_VAR
Lamp1();
END_PROGRAM
";
    let entry = configuration("    P1.Lamp1.Lit AT %QX0.1 : BOOL;");
    assert_eq!(messages_by_file(&[LAMP, program, &entry]), none());

    // A library's block, which its namespace names.
    let library = format!("NAMESPACE Lights\n{LAMP}END_NAMESPACE\n");
    let using = format!("USING Lights;\n{program}");
    assert_eq!(messages_by_file(&[&library, &using, &entry]), none());
    let qualified = program.replace(": Lamp;", ": Lights.Lamp;");
    assert_eq!(messages_by_file(&[&library, &qualified, &entry]), none());

    // Three files deep: the block in an array in a structure of a block that a second one extends.
    let panel = "TYPE Row : STRUCT
    Lamps : ARRAY[1..2] OF Lamp;
END_STRUCT; END_TYPE
FUNCTION_BLOCK Frame
VAR
    Top : Row;
END_VAR
Top.Lamps[1]();
Top.Lamps[2]();
END_FUNCTION_BLOCK
";
    let program = "FUNCTION_BLOCK Panel EXTENDS Frame
SUPER^();
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    Front : Panel;
END_VAR
Front();
END_PROGRAM
";
    let entry = configuration(
        "    P1.Front.Top.Lamps[1].Lit AT %QX0.1 : BOOL;
    P1.Front.Top.Lamps[2].Lit AT %QX0.2 : BOOL;",
    );
    assert_eq!(
        messages_by_file(&[LAMP, panel, program, &entry]),
        vec![Vec::<String>::new(); 4]
    );

    // A global's instance, which the entry names from the global.
    let globals = "VAR_GLOBAL
    Beacon : Lamp;
END_VAR
";
    let program = "PROGRAM Main
VAR_EXTERNAL
    Beacon : Lamp;
END_VAR
Beacon();
END_PROGRAM
";
    let entry = configuration("    Beacon.Lit AT %QX0.1 : BOOL;");
    assert_eq!(
        messages_by_file(&[LAMP, globals, program, &entry]),
        vec![Vec::<String>::new(); 4]
    );
}

/// The same rule. Catches: an instance whose output drives nothing, taken without a word because
/// the block stands in a file of its own, and a block refused that nobody uses, which every library
/// may bring.
#[test]
fn an_address_that_an_instance_has_and_no_entry_completes_is_reported_at_its_declaration() {
    let program = "PROGRAM Main
VAR
    Lamp1 : Lamp;
    Level : INT;
END_VAR
Lamp1();
END_PROGRAM
";
    let other = configuration("    P1.Level : INT := 3;");
    let without_address = configuration("    P1.Lamp1.Lit : BOOL := TRUE;");
    for entries in [&other, &without_address] {
        assert_eq!(
            messages_by_file(&[LAMP, program, entries]),
            [vec![UNMAPPED.to_owned()], vec![], vec![]],
            "{entries}"
        );
    }
    // The program and the block in one file, the configuration in another.
    let one = format!("{LAMP}{program}");
    let entry = configuration("    P1.Lamp1.Lit AT %QX0.1 : BOOL;");
    assert_eq!(
        messages_by_file(&[&one, &entry]),
        [Vec::<String>::new(), vec![]]
    );
    assert_eq!(
        messages_by_file(&[&one, &other]),
        [vec![UNMAPPED.to_owned()], vec![]]
    );

    // Nobody has an instance of the block: nothing drives an output, so nothing needs an address.
    let without = "PROGRAM Main
VAR
    Level : INT;
END_VAR
Level := Level + 1;
END_PROGRAM
";
    assert_eq!(
        messages_by_file(&[LAMP, without, &other]),
        vec![Vec::<String>::new(); 3]
    );

    // Nor has a block one that takes it in a VAR_IN_OUT, which names the variable that a call gives.
    let taker = "FUNCTION_BLOCK Taker
VAR_IN_OUT
    Given : Lamp;
END_VAR
Given();
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    Uncalled : Taker;
    Level : INT;
END_VAR
Level := Level + 1;
END_PROGRAM
";
    assert_eq!(
        messages_by_file(&[LAMP, taker, &other]),
        vec![Vec::<String>::new(); 3]
    );

    // A global at an incomplete address is a variable that exists, in a list of its own too.
    let globals = "VAR_GLOBAL
    Horn AT %Q* : BOOL;
END_VAR
";
    assert_eq!(messages(globals), [UNMAPPED]);
    let entry = configuration("    Horn AT %QX0.3 : BOOL;");
    let program = "PROGRAM Main
VAR_EXTERNAL
    Horn : BOOL;
END_VAR
Horn := TRUE;
END_PROGRAM
";
    assert_eq!(
        messages_by_file(&[globals, program, &entry]),
        vec![Vec::<String>::new(); 3]
    );
}

/// The same rule. Catches: a variable of a call, or an input, refused for want of an entry that no
/// `VAR_CONFIG` can hold; and the same declaration reported twice.
#[test]
fn an_incomplete_address_is_refused_where_no_entry_can_name_the_variable() {
    let of_a_call =
        "an incomplete direct address is for a variable of a program, a function block or \
                     a class: no VAR_CONFIG entry can name this one";
    let of_an_input = "incomplete direct address not allowed in VAR_INPUT or VAR_IN_OUT";
    let program = |section: &str| {
        format!(
            "PROGRAM Main
{section}
    Lit AT %Q* : BOOL;
END_VAR
END_PROGRAM
"
        )
    };
    let function = |section: &str| {
        format!(
            "FUNCTION Shine : BOOL
{section}
    Lit AT %Q* : BOOL;
END_VAR
Shine := TRUE;
END_FUNCTION
"
        )
    };
    for (source, message) in [
        (program("VAR_INPUT"), of_an_input),
        (program("VAR_IN_OUT"), of_an_input),
        (program("VAR_TEMP"), of_a_call),
        (function("VAR_INPUT"), of_an_input),
        (function("VAR"), of_a_call),
        (function("VAR_STAT"), of_a_call),
        (function("VAR_TEMP"), of_a_call),
        (program("VAR"), UNMAPPED),
        (program("VAR_OUTPUT"), UNMAPPED),
    ] {
        assert_eq!(messages(&source), [message], "{source}");
    }
}

/// Specification 03 §5. Catches: an entry that is itself incomplete taken as the variable's address.
#[test]
fn an_entry_without_a_complete_address_completes_nothing() {
    let program = "PROGRAM Main
VAR
    Lit AT %Q* : BOOL;
END_VAR
END_PROGRAM
";
    let entry = configuration("    P1.Lit AT %Q* : BOOL;");
    assert_eq!(
        messages_by_file(&[program, &entry]),
        [
            vec![UNMAPPED.to_owned()],
            vec!["VAR_CONFIG must provide a fully specified direct address".to_owned()]
        ]
    );
}

/// The analysis keeps the project's answer between edits. Catches: a block's file that keeps the report of
/// an entry which was added since, or loses it although the entry is gone.
#[test]
fn an_entry_that_comes_and_goes_is_seen_by_the_blocks_file() {
    let program = "PROGRAM Main
VAR
    Lamp1 : Lamp;
END_VAR
Lamp1();
END_PROGRAM
";
    let with = configuration("    P1.Lamp1.Lit AT %QX0.1 : BOOL;");
    let without = with.replace("AT %QX0.1 : BOOL;", ": BOOL := TRUE;");
    let mut db = Database::new();
    for (index, source) in [LAMP, program, &without].into_iter().enumerate() {
        let index = u32::try_from(index).expect("three files");
        db.set_source_text(FileId(index), source.to_owned());
    }
    let reported = |db: &Database| {
        let diagnostics = db.diagnostics(FileId(0));
        let errors = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == DiagnosticSeverity::Error);
        errors
            .map(|diagnostic| diagnostic.message.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(reported(&db), [UNMAPPED]);
    db.set_source_text(FileId(2), with);
    assert_eq!(reported(&db), Vec::<String>::new());
    db.set_source_text(FileId(2), without);
    assert_eq!(reported(&db), [UNMAPPED]);
}

/// Specification 10 §11.1 and 03 §2: the first name of an entry's path. Catches: a global that a program
/// declares in `VAR_EXTERNAL`, the standard's only way to use it (IEC 61131-3 §6.5.2.2), taken for
/// two variables and its entry refused, as it was until 24 December 2026; and a variable named alone that
/// is refused because a block, or a program whose variable has an address, has one of its name.
#[test]
fn an_entrys_first_name_is_a_global_before_it_is_a_programs_variable() {
    let project = |globals: &str, program: &str, entry: &str| {
        let source = format!(
            "{LAMP}{program}CONFIGURATION Cell
{globals}RESOURCE Station ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
    PROGRAM P2 WITH Fast : Other;
END_RESOURCE
VAR_CONFIG
    {entry}
END_VAR
END_CONFIGURATION
"
        );
        messages(&source)
    };
    let programs = |main: &str, other: &str| {
        format!("PROGRAM Main\n{main}\nEND_PROGRAM\nPROGRAM Other\n{other}\nEND_PROGRAM\n")
    };
    let external = "VAR_EXTERNAL Horn : BOOL; Beacon : Lamp; END_VAR";
    let globals = "VAR_GLOBAL
    Horn AT %Q* : BOOL;
    Beacon : Lamp;
END_VAR
";
    // Both programs declare the globals, and `Horn` and a block's variable are completed.
    let both = programs(external, external);
    assert_eq!(
        project(
            globals,
            &both,
            "Horn AT %QX0.3 : BOOL; Beacon.Lit AT %QX0.1 : BOOL;"
        ),
        Vec::<String>::new()
    );
    // An entry's initial value reaches the global too, and its type is the global's.
    assert_eq!(
        project(
            globals,
            &both,
            "Horn AT %QX0.3 : INT; Beacon.Lit AT %QX0.1 : BOOL;"
        ),
        ["VAR_CONFIG type 'INT' does not match target type 'BOOL'"]
    );

    // `Lit` alone: the program's, though the block `Lamp` has a `Lit` too.
    let lit = "VAR Lit AT %Q* : BOOL; END_VAR";
    assert_eq!(
        project("", &programs(lit, ""), "Lit AT %QX0.1 : BOOL;"),
        Vec::<String>::new()
    );
    // Two programs have a `Lit`, one of them at an incomplete address: that one.
    assert_eq!(
        project(
            "",
            &programs(lit, "VAR Lit : BOOL; END_VAR"),
            "Lit AT %QX0.1 : BOOL;"
        ),
        Vec::<String>::new()
    );
    // Two at an incomplete address: the entry names neither.
    assert_eq!(
        project("", &programs(lit, lit), "Lit AT %QX0.1 : BOOL;"),
        [
            "VAR_CONFIG target 'Lit' cannot be resolved",
            UNMAPPED,
            UNMAPPED
        ]
    );
}
