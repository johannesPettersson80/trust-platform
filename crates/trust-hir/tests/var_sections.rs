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
