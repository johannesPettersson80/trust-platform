//! A function block's overrides and its `FINAL` and `ABSTRACT` modifiers (specification 04, rule 10
//! of section 3; IEC 61131-3 Ed.3 §6.6.5.5.3 to §6.6.5.5.5, §6.6.5.8, §6.6.7.2.8 to §6.6.7.2.11 and
//! §6.6.7.5): a block's inheritance "is like the inheritance of classes", so a block gets a class's
//! override checks, and under the CODESYS profile a block's method overrides its base's by its name
//! alone (`docs/IEC_DEVIATIONS.md` DEV-064). Checklist G434: a block got none of these checks, and
//! the only `FINAL` base it refused was a class.

use super::common::*;

/// Every error of `source` under `dialect`: its message, the text at its place and that text's
/// line, in the order of their places.
fn errors_in(dialect: Dialect, source: &str) -> Vec<(String, String, usize)> {
    let mut db = Database::new();
    db.set_dialect(dialect);
    let file = FileId(0);
    db.set_source_text(file, source.to_string());
    let mut errors: Vec<(String, String, usize)> = db
        .diagnostics(file)
        .iter()
        .filter(|diagnostic| diagnostic.severity == DiagnosticSeverity::Error)
        .map(|diagnostic| {
            let start = usize::from(diagnostic.range.start());
            let end = usize::from(diagnostic.range.end());
            let line = source[..start].matches('\n').count() + 1;
            (
                diagnostic.message.to_string(),
                source[start..end].to_string(),
                line,
            )
        })
        .collect();
    errors.sort_by(|left, right| (left.2, &left.0).cmp(&(right.2, &right.0)));
    errors
}

fn expected(errors: &[(&str, &str, usize)]) -> Vec<(String, String, usize)> {
    errors
        .iter()
        .map(|(message, text, line)| ((*message).to_string(), (*text).to_string(), *line))
        .collect()
}

/// A base block whose public method `Measure` returns an `INT`, on lines 1 to 5.
const BASE: &str = "FUNCTION_BLOCK Base
METHOD PUBLIC Measure : INT
Measure := 1;
END_METHOD
END_FUNCTION_BLOCK
";

/// `base`, then a block `Derived` that extends it and declares `method`, whose name is `Measure`
/// on line 7.
fn derived(base: &str, method: &str) -> String {
    format!(
        "{base}FUNCTION_BLOCK Derived EXTENDS Base\n{method}\nMeasure := 2;\nEND_METHOD\nEND_FUNCTION_BLOCK\n"
    )
}

const MISSING_KEYWORD: &str = "method 'Measure' overrides a base method and must use OVERRIDE";
const OTHER_SIGNATURE: &str = "method 'Measure' does not match base signature";
const OTHER_ACCESS: &str = "method 'Measure' must use the same access specifier as base method";
const FINAL_BASE_METHOD: &str = "method 'Measure' cannot override FINAL base method";
const NO_BASE_METHOD: &str = "method 'Measure' marked OVERRIDE but no base method found";

/// Rule 10: an override says `OVERRIDE` under the IEC rules (§6.6.5.5.3: "The keyword OVERRIDE
/// follows the keyword METHOD"), while under the CODESYS profile the name alone overrides
/// (DEV-064); with the keyword both accept it. Catches a block left without the check (the IEC
/// list empty), the keyword demanded under the CODESYS profile, and the error put at the base's
/// method (line 2).
#[test]
fn block_override_without_the_keyword_is_an_error_under_the_iec_rules_only() {
    let by_name = derived(BASE, "METHOD PUBLIC Measure : INT");
    assert_eq!(
        errors_in(Dialect::Iec, &by_name),
        expected(&[(MISSING_KEYWORD, "Measure", 7)])
    );
    assert_eq!(errors_in(Dialect::Codesys, &by_name), expected(&[]));
    let with_keyword = derived(BASE, "METHOD PUBLIC OVERRIDE Measure : INT");
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(
            errors_in(dialect, &with_keyword),
            expected(&[]),
            "{dialect:?}"
        );
    }
}

/// Rule 10: an override keeps the inherited signature (§6.6.5.5.3 rule 1), and under the CODESYS
/// profile a method of the base method's name is that override, so it keeps it too, as the
/// CODESYS help asks for "the same inputs and the same output" (DEV-064). Without the keyword the
/// IEC rules report the missing keyword alone, as they do for a class. Catches the signature left
/// unchecked for a block, and the by-name override taken for a new method under the CODESYS
/// profile.
#[test]
fn block_override_keeps_the_base_methods_signature() {
    let with_keyword = derived(BASE, "METHOD PUBLIC OVERRIDE Measure : DINT");
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(
            errors_in(dialect, &with_keyword),
            expected(&[(OTHER_SIGNATURE, "Measure", 7)]),
            "{dialect:?}"
        );
    }
    let by_name = derived(BASE, "METHOD PUBLIC Measure : DINT");
    assert_eq!(
        errors_in(Dialect::Codesys, &by_name),
        expected(&[(OTHER_SIGNATURE, "Measure", 7)])
    );
    assert_eq!(
        errors_in(Dialect::Iec, &by_name),
        expected(&[(MISSING_KEYWORD, "Measure", 7)])
    );
}

/// Rule 10: an override repeats the inherited access specifier (§6.6.5.5.3: "The new method shall
/// have the same access specifiers"), under both profiles. A method without one is PROTECTED in a
/// block under the IEC rules and PUBLIC under the CODESYS profile (rule 9, DEV-028), so the
/// override of the public `Measure` without one is refused by the first and accepted by the
/// second, as the CODESYS help reads a blank specifier as PUBLIC. Catches the access left
/// unchecked for a block, and the CODESYS default read as PROTECTED.
#[test]
fn block_override_repeats_the_base_methods_access_specifier() {
    let protected = derived(BASE, "METHOD PROTECTED OVERRIDE Measure : INT");
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(
            errors_in(dialect, &protected),
            expected(&[(OTHER_ACCESS, "Measure", 7)]),
            "{dialect:?}"
        );
    }
    let protected_by_name = derived(BASE, "METHOD PROTECTED Measure : INT");
    assert_eq!(
        errors_in(Dialect::Codesys, &protected_by_name),
        expected(&[(OTHER_ACCESS, "Measure", 7)])
    );
    let blank = derived(BASE, "METHOD OVERRIDE Measure : INT");
    assert_eq!(
        errors_in(Dialect::Iec, &blank),
        expected(&[(OTHER_ACCESS, "Measure", 7)])
    );
    assert_eq!(errors_in(Dialect::Codesys, &blank), expected(&[]));
}

/// Rule 10: a `FINAL` method is not overridden (§6.6.7.2.11: "A method with the specifier FINAL
/// shall not be overridden"), by the keyword or, under the CODESYS profile, by the name. Catches
/// a block's override of a `FINAL` method accepted.
#[test]
fn block_override_of_a_final_method_is_an_error() {
    let final_base = BASE.replace("METHOD PUBLIC Measure", "METHOD PUBLIC FINAL Measure");
    let with_keyword = derived(&final_base, "METHOD PUBLIC OVERRIDE Measure : INT");
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(
            errors_in(dialect, &with_keyword),
            expected(&[(FINAL_BASE_METHOD, "Measure", 7)]),
            "{dialect:?}"
        );
    }
    let by_name = derived(&final_base, "METHOD PUBLIC Measure : INT");
    assert_eq!(
        errors_in(Dialect::Codesys, &by_name),
        expected(&[(FINAL_BASE_METHOD, "Measure", 7)])
    );
}

/// Rule 10: `OVERRIDE` on a method that overrides none is an error (§6.6.5.5.5 item 4), and a base's
/// `PRIVATE` method is not inherited, so a method of its name is a new method that overrides
/// nothing. Catches the keyword accepted without a base method in a block, and a `PRIVATE` base
/// method taken for an inherited one (an error for the new method under the IEC rules).
#[test]
fn block_override_keyword_without_an_inherited_method_is_an_error() {
    let alone = "FUNCTION_BLOCK Alone
METHOD PUBLIC OVERRIDE Measure : INT
Measure := 1;
END_METHOD
END_FUNCTION_BLOCK
";
    let private_base = BASE.replace("METHOD PUBLIC Measure", "METHOD PRIVATE Measure");
    let new_method = derived(&private_base, "METHOD PUBLIC Measure : INT");
    let with_keyword = derived(&private_base, "METHOD PUBLIC OVERRIDE Measure : INT");
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(
            errors_in(dialect, alone),
            expected(&[(NO_BASE_METHOD, "Measure", 2)]),
            "{dialect:?}"
        );
        assert_eq!(
            errors_in(dialect, &new_method),
            expected(&[]),
            "{dialect:?}"
        );
        assert_eq!(
            errors_in(dialect, &with_keyword),
            expected(&[(NO_BASE_METHOD, "Measure", 7)]),
            "{dialect:?}"
        );
    }
}

/// Rule 10: "A function block with the specifier FINAL cannot be a base function block"
/// (§6.6.7.2.11), an error at the base's name in the `EXTENDS` clause. Catches the check of a
/// `FINAL` class base alone (the block's list empty).
#[test]
fn block_extending_a_final_block_is_an_error() {
    let source = "FUNCTION_BLOCK FINAL Base
END_FUNCTION_BLOCK
FUNCTION_BLOCK Derived EXTENDS Base
END_FUNCTION_BLOCK
";
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(
            errors_in(dialect, source),
            expected(&[("cannot extend FINAL function block 'Base'", "Base", 3)]),
            "{dialect:?}"
        );
    }
}

/// Rule 10: an `ABSTRACT` method is declared only in an `ABSTRACT` block and not with `OVERRIDE`
/// (§6.6.5.8.3, which truST applies to blocks as §6.6.7.5 leaves it to the implementer). Catches
/// either rule left out for a block, and the message naming a class.
#[test]
fn block_abstract_method_needs_an_abstract_block_and_no_override() {
    let concrete = "FUNCTION_BLOCK Device
METHOD PUBLIC ABSTRACT Start
END_METHOD
END_FUNCTION_BLOCK
";
    let abstract_override = "FUNCTION_BLOCK Device
METHOD PUBLIC Start
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK ABSTRACT Pump EXTENDS Device
METHOD PUBLIC ABSTRACT OVERRIDE Start
END_METHOD
END_FUNCTION_BLOCK
";
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(
            errors_in(dialect, concrete),
            expected(&[(
                "abstract method requires an ABSTRACT function block",
                "Start",
                2
            )]),
            "{dialect:?}"
        );
        assert_eq!(
            errors_in(dialect, abstract_override),
            expected(&[("ABSTRACT cannot be combined with OVERRIDE", "Start", 6)]),
            "{dialect:?}"
        );
    }
}

/// Rule 10: a block that is not `ABSTRACT` implements every `ABSTRACT` method it inherits (E208 at
/// its name), while an `ABSTRACT` block may leave one to the blocks below it (§6.6.5.8.3). Worked
/// by hand: `Pump` implements nothing (the error), `Valve` is abstract and `Fan` implements
/// `Start`. Catches the inherited abstract methods left unchecked for a block, and an abstract
/// block held to them.
#[test]
fn block_implements_the_abstract_methods_it_inherits_unless_abstract() {
    let source = "FUNCTION_BLOCK ABSTRACT Device
METHOD PUBLIC ABSTRACT Start
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK Pump EXTENDS Device
END_FUNCTION_BLOCK
FUNCTION_BLOCK ABSTRACT Valve EXTENDS Device
END_FUNCTION_BLOCK
FUNCTION_BLOCK Fan EXTENDS Device
METHOD PUBLIC OVERRIDE Start
END_METHOD
END_FUNCTION_BLOCK
";
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(
            errors_in(dialect, source),
            expected(&[(
                "function block 'Pump' must implement abstract method 'Start'",
                "Pump",
                5
            )]),
            "{dialect:?}"
        );
    }
}

/// Rule 10: an `ABSTRACT` block cannot be instantiated, but may be the type of an input or in-out
/// parameter and the target type of a reference; unlike an abstract class it need not declare an
/// abstract method. Worked by hand: only `held` instantiates `Device`. Catches the instance
/// accepted, the parameters or the reference refused, and the abstract class's need of an
/// abstract method applied to a block (an error at `Device` on line 1).
#[test]
fn block_that_is_abstract_is_not_instantiated() {
    let source = "FUNCTION_BLOCK ABSTRACT Device
VAR_OUTPUT
    running : BOOL;
END_VAR
METHOD PUBLIC Start
running := TRUE;
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK Starter
VAR_INPUT
    given : Device;
END_VAR
VAR_IN_OUT
    shared : Device;
END_VAR
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    held : Device;
    seen : REF_TO Device;
END_VAR
END_PROGRAM
";
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(
            errors_in(dialect, source),
            expected(&[(
                "cannot instantiate ABSTRACT function block 'Device' here",
                "held",
                19
            )]),
            "{dialect:?}"
        );
    }
}

/// Rule 10 with specification 10 §4.8: under the CODESYS profile each part of an instance runs its
/// own `FB_init` and `FB_exit`, so a derived block's methods of those names override nothing; its
/// `FB_init` here adds an input and its `FB_exit` returns nothing. Under the IEC rules they are
/// ordinary methods, so each needs `OVERRIDE`. Catches the two taken for by-name overrides under
/// the CODESYS profile (a signature error each) or exempted under the IEC rules.
#[test]
fn block_fb_init_and_fb_exit_override_nothing_under_the_codesys_profile() {
    let source = "FUNCTION_BLOCK Port
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
    port : INT;
END_VAR
FB_init := TRUE;
END_METHOD
METHOD FB_exit : BOOL
VAR_INPUT
    bInCopyCode : BOOL;
END_VAR
FB_exit := TRUE;
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK NamedPort EXTENDS Port
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
    port : INT;
    code : DINT;
END_VAR
FB_init := TRUE;
END_METHOD
METHOD FB_exit
VAR_INPUT
    bInCopyCode : BOOL;
END_VAR
END_METHOD
END_FUNCTION_BLOCK
";
    assert_eq!(errors_in(Dialect::Codesys, source), expected(&[]));
    assert_eq!(
        errors_in(Dialect::Iec, source),
        expected(&[
            (
                "method 'FB_init' overrides a base method and must use OVERRIDE",
                "FB_init",
                18
            ),
            (
                "method 'FB_exit' overrides a base method and must use OVERRIDE",
                "FB_exit",
                27
            ),
        ])
    );
}

/// Specification 10 §4.8: a call of `FB_reinit` reaches the nearest declaration, as a call of any
/// method does, so under the CODESYS profile a derived block's `FB_reinit` overrides its base's and
/// keeps its signature. Catches `FB_reinit` exempted with `FB_init` and `FB_exit`.
#[test]
fn block_fb_reinit_overrides_its_bases_under_the_codesys_profile() {
    let source = "FUNCTION_BLOCK Port
METHOD FB_reinit : BOOL
FB_reinit := TRUE;
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK NamedPort EXTENDS Port
METHOD FB_reinit : INT
FB_reinit := 1;
END_METHOD
END_FUNCTION_BLOCK
";
    assert_eq!(
        errors_in(Dialect::Codesys, source),
        expected(&[(
            "method 'FB_reinit' does not match base signature",
            "FB_reinit",
            7
        )])
    );
}

/// Rule 10: "A class keeps the `OVERRIDE` rule under every profile": CODESYS has no classes, so
/// its by-name override gives a class no exception. Catches DEV-064's exception widened to
/// classes.
#[test]
fn block_exception_leaves_a_class_override_without_the_keyword_an_error() {
    let source = "CLASS Base
METHOD PUBLIC Measure : INT
Measure := 1;
END_METHOD
END_CLASS
CLASS Derived EXTENDS Base
METHOD PUBLIC Measure : INT
Measure := 2;
END_METHOD
END_CLASS
";
    assert_eq!(
        errors_in(Dialect::Codesys, source),
        expected(&[(MISSING_KEYWORD, "Measure", 7)])
    );
}
