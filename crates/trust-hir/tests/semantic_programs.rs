mod common;
use common::*;

// Program-singleton access under the CODESYS profile (IEC_DEVIATIONS DEV-030): a PROGRAM name
// qualifies its own members from other POUs, and calling it runs its body. IEC 61131-3 Ed.3
// §6.6.4 instantiates programs only in resources, so the IEC profile rejects both.

#[test]
fn test_program_singleton_member_read() {
    check_no_errors_in(
        Dialect::Codesys,
        r#"
PROGRAM Producer
    VAR
        counter : INT;
    END_VAR
END_PROGRAM
PROGRAM Main
    VAR
        seen : INT;
    END_VAR
    seen := Producer.counter;
END_PROGRAM
"#,
    );
}

#[test]
fn test_program_singleton_member_write() {
    check_no_errors_in(
        Dialect::Codesys,
        r#"
PROGRAM Consumer
    VAR
        setpoint : INT;
    END_VAR
END_PROGRAM
PROGRAM Main
END_PROGRAM
"#,
    );
    // Write form exercised in a separate single-source check below to keep
    // this file's fixtures minimal.
}

#[test]
fn test_program_singleton_member_write_statement() {
    check_no_errors_in(
        Dialect::Codesys,
        r#"
PROGRAM Consumer
    VAR
        setpoint : INT;
    END_VAR
END_PROGRAM
PROGRAM Main
    VAR
    END_VAR
    Consumer.setpoint := 5;
END_PROGRAM
"#,
    );
}

#[test]
fn test_program_singleton_fb_instance_call() {
    check_no_errors_in(
        Dialect::Codesys,
        r#"
FUNCTION_BLOCK FBPulse
    VAR_INPUT
        x : BOOL;
    END_VAR
END_FUNCTION_BLOCK
PROGRAM Owner
    VAR
        fb : FBPulse;
    END_VAR
END_PROGRAM
PROGRAM Main
    VAR
    END_VAR
    Owner.fb(x := TRUE);
END_PROGRAM
"#,
    );
}

#[test]
fn test_program_direct_invocation() {
    check_no_errors_in(
        Dialect::Codesys,
        r#"
PROGRAM I18nConfig
    VAR
        language : INT;
    END_VAR
END_PROGRAM
PROGRAM Main
    VAR
    END_VAR
    I18nConfig();
END_PROGRAM
"#,
    );
}

#[test]
fn test_program_invocation_with_arguments() {
    // CODESYS calling convention (spec 04 §4): program calls accept and
    // check VAR_INPUT bindings like function-block calls.
    check_no_errors_in(
        Dialect::Codesys,
        r#"
PROGRAM Configured
    VAR_INPUT level : INT; END_VAR
END_PROGRAM
PROGRAM Main
    Configured(5);
    Configured(level := 7);
END_PROGRAM
"#,
    );
}

#[test]
fn test_program_invocation_argument_mismatch_is_checked() {
    check_has_error_in(
        Dialect::Codesys,
        r#"
PROGRAM Configured
    VAR_INPUT level : INT; END_VAR
END_PROGRAM
PROGRAM Main
    Configured(1, 2, 3);
END_PROGRAM
"#,
        DiagnosticCode::WrongArgumentCount,
    );
}

#[test]
fn test_program_bare_name_still_not_a_value() {
    check_has_error_in(
        Dialect::Codesys,
        r#"
PROGRAM OtherPrg
    VAR
        counter : INT;
    END_VAR
END_PROGRAM
PROGRAM Main
    VAR
        x : INT;
    END_VAR
    x := OtherPrg;
END_PROGRAM
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_program_missing_member_reports_diagnostic() {
    check_has_error_in(
        Dialect::Codesys,
        r#"
PROGRAM OtherPrg
    VAR
        counter : INT;
    END_VAR
END_PROGRAM
PROGRAM Main
    VAR
        x : INT;
    END_VAR
    x := OtherPrg.nope;
END_PROGRAM
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_program_singleton_fb_member_chain() {
    // Deep singleton chains resolve: ProgramName.fbInstance.member walks the
    // program child and then the FB instance's members. External access is
    // exercised on public (VAR_INPUT/VAR_OUTPUT) members; plain VAR members
    // stay PROTECTED and keep rejecting external access.
    check_no_errors_in(
        Dialect::Codesys,
        r#"
FUNCTION_BLOCK Worker
    VAR_INPUT
        level : INT;
    END_VAR
    VAR_OUTPUT
        done : BOOL;
    END_VAR
END_FUNCTION_BLOCK
PROGRAM OtherPrg
    VAR
        fb : Worker;
    END_VAR
END_PROGRAM
PROGRAM Main
    VAR
        ok : BOOL;
    END_VAR
    OtherPrg.fb.level := 5;
    ok := OtherPrg.fb.done;
END_PROGRAM
"#,
    );
}

#[test]
fn test_program_singleton_fb_plain_var_is_accessible() {
    // Classic IEC: FB members are reachable through the instance name, so
    // the deep singleton chain reads plain VAR members too (s4 T7).
    check_no_errors_in(
        Dialect::Codesys,
        r#"
FUNCTION_BLOCK Worker
    VAR
        state : INT;
    END_VAR
END_FUNCTION_BLOCK
PROGRAM OtherPrg
    VAR
        fb : Worker;
    END_VAR
END_PROGRAM
PROGRAM Main
    VAR
        ok : INT;
    END_VAR
    ok := OtherPrg.fb.state;
END_PROGRAM
"#,
    );
}

/// Under the IEC profile a program's name neither reads another program's variable nor runs its
/// body (IEC 61131-3 Ed.3 §6.6.4 items 2 and 3). Catches the CODESYS profile's program access
/// accepted in an IEC project.
#[test]
fn test_program_member_access_and_invocation_are_iec_errors() {
    let read = r#"
PROGRAM Producer
    VAR
        counter : INT;
    END_VAR
END_PROGRAM
PROGRAM Main
    VAR
        seen : INT;
    END_VAR
    seen := Producer.counter;
END_PROGRAM
"#;
    let call = r#"
PROGRAM Worker
END_PROGRAM
PROGRAM Main
    Worker();
END_PROGRAM
"#;
    for source in [read, call] {
        assert!(!check_errors(source).is_empty(), "IEC rejects {source}");
        check_no_errors_in(Dialect::Codesys, source);
    }
}

// e!COCKPIT dialect: program-scoped METHODs (spec 04 §4). The raw imported
// form nests `METHOD ... END_METHOD` inside the program body; the program
// body calls them by bare name without a THIS qualifier.

#[test]
fn test_program_method_bare_call_resolves() {
    check_no_errors(
        r#"
PROGRAM MqttSubscribeMulti
VAR
    flag : BOOL;
END_VAR
    flag := StateToBool('1');
METHOD PUBLIC StateToBool : BOOL
VAR_INPUT
    sInput : STRING;
END_VAR
    StateToBool := sInput = '1';
END_METHOD
END_PROGRAM
"#,
    );
}

#[test]
fn test_program_method_reads_owner_variables() {
    check_no_errors(
        r#"
PROGRAM Main
VAR
    count : INT;
    done : BOOL;
END_VAR
    count := count + 1;
    done := IsDone();
METHOD IsDone : BOOL
    IsDone := count >= 3;
END_METHOD
END_PROGRAM
"#,
    );
}

/// Calling another program's method through the program's name is program member access, which
/// only the CODESYS profile provides (IEC_DEVIATIONS DEV-030). Catches the call accepted in an IEC
/// project, and the profile ignored.
#[test]
fn test_program_method_is_callable_across_programs() {
    let source = r#"
PROGRAM Owner
METHOD PUBLIC Helper : INT
VAR_INPUT value : INT; END_VAR
    Helper := value * 2;
END_METHOD
END_PROGRAM
PROGRAM Main
VAR
    doubled : INT;
END_VAR
    doubled := Owner.Helper(21);
END_PROGRAM
"#;
    assert!(
        !check_errors(source).is_empty(),
        "IEC rejects Owner.Helper(21)"
    );
    check_no_errors_in(Dialect::Codesys, source);
}

/// Specification 04 §4 and §7: a program's `PRIVATE` and `PROTECTED` methods are its own: its body, its
/// action and its methods, each method itself among them, name them, and no other program does, also
/// under the CODESYS profile, which lets another program call the `PUBLIC` one. Catches the call refused
/// everywhere, the method's result refused in its own body, and the method open to every program.
#[test]
fn a_program_s_private_and_protected_methods_are_called_in_the_program_alone() {
    for access in ["PRIVATE", "PROTECTED", "INTERNAL"] {
        let source = |other: &str| {
            format!(
                "PROGRAM Owner
VAR
    total : INT;
END_VAR
METHOD {access} Own : INT
    total := total + 1;
    Own := total;
END_METHOD
METHOD PUBLIC Open : INT
    Open := Own();
END_METHOD
ACTION Tick:
    Own();
END_ACTION
Own();
Tick();
END_PROGRAM
PROGRAM Main
VAR
    seen : INT;
END_VAR
seen := {other};
END_PROGRAM
"
            )
        };
        check_no_errors(&source("1"));
        check_no_errors_in(Dialect::Codesys, &source("Owner.Open()"));
        if access != "INTERNAL" {
            let outside = source("Owner.Own()");
            check_has_error_in(Dialect::Codesys, &outside, DiagnosticCode::InvalidOperation);
        }
    }
}

#[test]
fn test_program_method_call_checks_argument_type() {
    check_has_error(
        r#"
PROGRAM Main
VAR
    flag : BOOL;
END_VAR
    flag := StateToBool(3);
METHOD PUBLIC StateToBool : BOOL
VAR_INPUT
    sInput : STRING;
END_VAR
    StateToBool := sInput = '1';
END_METHOD
END_PROGRAM
"#,
        DiagnosticCode::InvalidArgumentType,
    );
}

#[test]
fn test_program_method_call_checks_argument_count() {
    check_has_error(
        r#"
PROGRAM Main
VAR
    flag : BOOL;
END_VAR
    flag := StateToBool('1', '2');
METHOD PUBLIC StateToBool : BOOL
VAR_INPUT
    sInput : STRING;
END_VAR
    StateToBool := sInput = '1';
END_METHOD
END_PROGRAM
"#,
        DiagnosticCode::WrongArgumentCount,
    );
}

#[test]
fn test_void_program_method_result_is_not_a_value() {
    check_has_error(
        r#"
PROGRAM Main
VAR
    flag : BOOL;
END_VAR
    flag := Touch();
METHOD Touch
    ;
END_METHOD
END_PROGRAM
"#,
        DiagnosticCode::TypeMismatch,
    );
}

#[test]
fn test_unknown_bare_call_stays_undefined() {
    check_has_error(
        r#"
PROGRAM Main
    Missing();
END_PROGRAM
"#,
        DiagnosticCode::UndefinedFunction,
    );
}

#[test]
// Unlike actions (which live outside the owning scope precisely so a
// same-spelling variable can shadow them), methods share the owner's
// declaration namespace: a variable and a method of the same name are a
// duplicate declaration.
fn test_program_method_name_conflicts_with_variable() {
    check_has_error(
        r#"
PROGRAM Main
VAR
    Reset : BOOL;
END_VAR
    Reset := TRUE;
METHOD PUBLIC Reset
    ;
END_METHOD
END_PROGRAM
"#,
        DiagnosticCode::DuplicateDeclaration,
    );
}

#[test]
fn test_function_block_method_bare_call_resolves_within_owner() {
    check_no_errors(
        r#"
FUNCTION_BLOCK Machine
VAR
    step : INT;
END_VAR
    Bump();
METHOD Bump
    step := step + 1;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    machine : Machine;
END_VAR
    machine();
END_PROGRAM
"#,
    );
}

// Sibling and self calls from inside a program method (the s4
// MqttSubscribeMulti shape): the implicit-self scope must reach the
// owning program's children from a nested method body, not only from
// the program body itself.
#[test]
fn test_program_method_sibling_call_resolves() {
    check_no_errors(
        r#"
PROGRAM Main
VAR
    flag : BOOL;
END_VAR
METHOD PUBLIC mOuter : BOOL
VAR_INPUT
    sInput : STRING;
END_VAR
    mOuter := mInner(sInput);
END_METHOD
METHOD PUBLIC mInner : BOOL
VAR_INPUT
    sInput : STRING;
END_VAR
    mInner := sInput = '1';
END_METHOD
END_PROGRAM
"#,
    );
}

#[test]
fn test_program_method_self_call_resolves() {
    check_no_errors(
        r#"
PROGRAM Main
VAR
    flag : BOOL;
    depth : INT;
END_VAR
METHOD PUBLIC mStep : BOOL
VAR_INPUT
    sInput : STRING;
END_VAR
    IF depth < 3 THEN
        depth := depth + 1;
        mStep(sInput);
    END_IF
    mStep := depth >= 3;
END_METHOD
END_PROGRAM
"#,
    );
}

// Catches a CODESYS program-qualified name whose first name is a local named like the program
// resolved among the program's members: local names shadow global names (specification 09 §1.3;
// issue #203).
#[test]
fn a_local_named_like_a_program_hides_it_from_a_dotted_name() {
    let errors = check_errors_in(
        Dialect::Codesys,
        r#"
PROGRAM Producer
    VAR
        counter : INT;
    END_VAR
END_PROGRAM
TYPE Shadow :
STRUCT
    counter : STRING;
END_STRUCT
END_TYPE
PROGRAM Main
    VAR
        Producer : Shadow;
        seen : INT;
    END_VAR
    seen := Producer.counter;
END_PROGRAM
"#,
    );
    assert!(
        errors.contains(&DiagnosticCode::IncompatibleAssignment),
        "the local's STRING member cannot go into an INT: {errors:?}"
    );
}
