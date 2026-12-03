//! The names along a base chain (specification 04, rule 6 of sections 3 and 5, and its property
//! section; IEC 61131-3 Ed.3 §6.6.5.5.5 items 1 and 2, §6.6.7.2.8, §6.6.7.2.9 item 3): a derived
//! class or function block may not declare a variable named like a variable of its base chain, nor
//! a method or property named like one, nor a variable named like a property of the chain. A
//! `PRIVATE` member leaves its name free; under the CODESYS profile a base's `VAR_TEMP` does too
//! (`docs/IEC_DEVIATIONS.md` DEV-050). Checklist G416: a function block got none of these checks,
//! and a class missed the property cases and a base's `INTERNAL` variable in another namespace.

use super::common::*;

/// Every error of `source` under `dialect`, with its message.
fn errors_in(dialect: Dialect, source: &str) -> Vec<String> {
    let mut db = Database::new();
    db.set_dialect(dialect);
    let file = FileId(0);
    db.set_source_text(file, source.to_string());
    db.diagnostics(file)
        .iter()
        .filter(|diagnostic| diagnostic.severity == DiagnosticSeverity::Error)
        .map(|diagnostic| diagnostic.message.to_string())
        .collect()
}

/// Every error of `source` under the IEC rules.
fn errors(source: &str) -> Vec<String> {
    errors_in(Dialect::Iec, source)
}

/// `Base` with the members `base`, and `Derived EXTENDS Base` with the members `derived`, both
/// function blocks.
fn blocks(base: &str, derived: &str) -> String {
    format!(
        "FUNCTION_BLOCK Base\n{base}\nEND_FUNCTION_BLOCK\n\n\
         FUNCTION_BLOCK Derived EXTENDS Base\n{derived}\nEND_FUNCTION_BLOCK\n"
    )
}

/// The same pair as classes.
fn classes(base: &str, derived: &str) -> String {
    format!("CLASS Base\n{base}\nEND_CLASS\n\nCLASS Derived EXTENDS Base\n{derived}\nEND_CLASS\n")
}

/// Rule 6 of section 3: a derived block's variable, in any section, named like a base variable of
/// any section is an error at the derived declaration; names compare without case. Catches the
/// check that ran for classes alone, one that looks only at `VAR` sections (a block's inputs,
/// outputs and in-outs are parameters), and a comparison with case.
#[test]
fn a_derived_block_may_not_declare_a_variable_named_like_a_base_variable_in_any_section() {
    // Each pair: the base's section and the derived block's, both declaring `x`.
    let sections = [
        ("VAR", "VAR"),
        ("VAR_INPUT", "VAR_INPUT"),
        ("VAR_OUTPUT", "VAR"),
        ("VAR_IN_OUT", "VAR_OUTPUT"),
        ("VAR", "VAR_IN_OUT"),
        ("VAR", "VAR_TEMP"),
        ("VAR CONSTANT", "VAR"),
    ];
    for (base, derived) in sections {
        let initial = if base.ends_with("CONSTANT") {
            " := 1"
        } else {
            ""
        };
        let source = blocks(
            &format!("{base} x : INT{initial}; END_VAR"),
            &format!("{derived} x : INT; END_VAR"),
        );
        assert_eq!(
            errors(&source),
            ["member 'x' conflicts with inherited variable 'x'"],
            "base {base}, derived {derived}"
        );
    }
    assert_eq!(
        errors(&blocks("VAR x : INT; END_VAR", "VAR X : INT; END_VAR")),
        ["member 'X' conflicts with inherited variable 'x'"],
        "names compare without case"
    );
    let externals = format!(
        "VAR_GLOBAL g : INT; END_VAR\n\n{}",
        blocks(
            "VAR_EXTERNAL g : INT; END_VAR",
            "VAR_EXTERNAL g : INT; END_VAR"
        )
    );
    assert_eq!(
        errors(&externals),
        ["member 'g' conflicts with inherited variable 'g'"],
        "the derived block reaches g through its base's VAR_EXTERNAL already"
    );
}

/// IEC §6.6.5.5.5 item 2, and the property section: a method, or a property, which counts as its
/// accessor methods, named like a base variable is an error, in a block and in a class. Catches the
/// block that was never checked and a property left out of the methods.
#[test]
fn a_method_or_property_may_not_take_a_base_variables_name() {
    let method = "METHOD PUBLIC x : INT\nx := 1;\nEND_METHOD";
    let property = "PUBLIC PROPERTY x : INT\nGET\nx := 1;\nEND_GET\nEND_PROPERTY";
    let base = "VAR x : INT; END_VAR";
    let method_error = ["method 'x' conflicts with inherited variable 'x'"];
    let property_error = ["property 'x' conflicts with inherited variable 'x'"];
    assert_eq!(errors(&blocks(base, method)), method_error, "block method");
    assert_eq!(
        errors(&blocks(base, property)),
        property_error,
        "block property"
    );
    assert_eq!(errors(&classes(base, method)), method_error, "class method");
    assert_eq!(
        errors(&classes(base, property)),
        property_error,
        "class property"
    );
}

/// The property section: a property is read and written as a variable is, so a derived variable
/// named like a base property is an error, unless the property is `PRIVATE`. Catches the
/// `instance.P` that would name the derived variable and the inherited property at once.
#[test]
fn a_variable_may_not_take_a_base_propertys_name_unless_it_is_private() {
    let property = "PUBLIC PROPERTY P : INT\nGET\nP := 1;\nEND_GET\nEND_PROPERTY";
    let derived = "VAR p : INT; END_VAR";
    let error = ["member 'p' conflicts with inherited property 'P'"];
    assert_eq!(errors(&blocks(property, derived)), error, "block");
    assert_eq!(errors(&classes(property, derived)), error, "class");
    let private = "PRIVATE PROPERTY P : INT\nGET\nP := 1;\nEND_GET\nEND_PROPERTY";
    assert_eq!(
        errors(&blocks(private, derived)),
        Vec::<String>::new(),
        "a PRIVATE property is not inherited"
    );
}

/// Rule 6: the base chain is every block or class above the derived one, a grandbase, a base class
/// of a block (Table 48 feature 7d) and a base named through its namespace alike. Catches a check
/// that reads only the direct base, only blocks, or an unqualified base name.
#[test]
fn the_base_chain_reaches_grandbases_base_classes_and_qualified_bases() {
    let error = ["member 'x' conflicts with inherited variable 'x'"];
    let grandbase = "FUNCTION_BLOCK Base\nVAR x : INT; END_VAR\nEND_FUNCTION_BLOCK\n\n\
                     FUNCTION_BLOCK Mid EXTENDS Base\nEND_FUNCTION_BLOCK\n\n\
                     FUNCTION_BLOCK Derived EXTENDS Mid\nVAR x : INT; END_VAR\nEND_FUNCTION_BLOCK\n";
    assert_eq!(errors(grandbase), error, "grandbase");
    let base_class = "CLASS Base\nVAR x : INT; END_VAR\nEND_CLASS\n\n\
                      FUNCTION_BLOCK Derived EXTENDS Base\nVAR x : INT; END_VAR\nEND_FUNCTION_BLOCK\n";
    assert_eq!(errors(base_class), error, "base class of a block");
    let qualified = "NAMESPACE Lib\nFUNCTION_BLOCK Base\nVAR x : INT; END_VAR\nEND_FUNCTION_BLOCK\n\
                     END_NAMESPACE\n\n\
                     FUNCTION_BLOCK Derived EXTENDS Lib.Base\nVAR x : INT; END_VAR\nEND_FUNCTION_BLOCK\n";
    assert_eq!(errors(qualified), error, "qualified base");
}

/// IEC §6.6.5.5.5 item 1 exempts only `PRIVATE` variables (`docs/IEC_DECISIONS.md`, "Unique names
/// along a function block's base chain"): a `PRIVATE` base variable leaves its name free for a
/// variable and a method, while an `INTERNAL` one of a base in another namespace, which the derived
/// type does not inherit, still reserves it. Catches the exemption of an `INTERNAL` variable that
/// the inheritance rule gave, and a `PRIVATE` one that reserves its name.
#[test]
fn a_private_base_variable_leaves_its_name_free_and_an_internal_one_does_not() {
    let private = "VAR PRIVATE x : INT; END_VAR";
    for derived in [
        "VAR x : INT; END_VAR",
        "METHOD PUBLIC x : INT\nx := 1;\nEND_METHOD",
    ] {
        assert_eq!(
            errors(&blocks(private, derived)),
            Vec::<String>::new(),
            "block: {derived}"
        );
        assert_eq!(
            errors(&classes(private, derived)),
            Vec::<String>::new(),
            "class: {derived}"
        );
    }
    let error = ["member 'x' conflicts with inherited variable 'x'"];
    let class =
        "NAMESPACE A\nCLASS Base\nVAR INTERNAL x : INT; END_VAR\nEND_CLASS\nEND_NAMESPACE\n\n\
                 NAMESPACE B\nCLASS Derived EXTENDS A.Base\nVAR x : INT; END_VAR\nEND_CLASS\n\
                 END_NAMESPACE\n";
    assert_eq!(errors(class), error, "class");
    let block = "NAMESPACE A\nFUNCTION_BLOCK Base\nVAR INTERNAL x : INT; END_VAR\n\
                 END_FUNCTION_BLOCK\nEND_NAMESPACE\n\n\
                 NAMESPACE B\nFUNCTION_BLOCK Derived EXTENDS A.Base\nVAR x : INT; END_VAR\n\
                 END_FUNCTION_BLOCK\nEND_NAMESPACE\n";
    assert_eq!(errors(block), error, "block");
}

/// IEC §6.6.7.2.9 item 3 names every variable, a base's `VAR_TEMP` among them; under the CODESYS
/// profile the derived block may name a variable like a base's `VAR_TEMP` variable, and its body's
/// `x` is then its own `STRING`, not the base's `INT` (DEV-050). The exception is the base's
/// `VAR_TEMP` alone: a derived `VAR_TEMP` named like a base `VAR` stays an error. Catches the
/// exception under the IEC rules, its loss under CODESYS, and its use for the derived side.
#[test]
fn a_base_var_temp_reserves_its_name_under_iec_rules_but_not_under_codesys() {
    let temp_base = "VAR_TEMP x : INT; END_VAR\nx := 1;";
    let own = blocks(temp_base, "VAR x : STRING; END_VAR\nx := 'own';");
    let both_temp = blocks(temp_base, "VAR_TEMP x : INT; END_VAR\nx := 2;");
    let error = ["member 'x' conflicts with inherited variable 'x'"];
    assert_eq!(errors_in(Dialect::Iec, &own), error, "IEC, VAR");
    assert_eq!(errors_in(Dialect::Iec, &both_temp), error, "IEC, VAR_TEMP");
    assert_eq!(
        errors_in(Dialect::Codesys, &own),
        Vec::<String>::new(),
        "CODESYS, VAR"
    );
    assert_eq!(
        errors_in(Dialect::Codesys, &both_temp),
        Vec::<String>::new(),
        "CODESYS, VAR_TEMP"
    );
    let temp_derived = blocks("VAR x : INT; END_VAR", "VAR_TEMP x : INT; END_VAR");
    assert_eq!(
        errors_in(Dialect::Codesys, &temp_derived),
        error,
        "CODESYS, a derived VAR_TEMP named like a base VAR"
    );
}

/// What the rule leaves alone: names that differ, a method's parameter, which is the method's and
/// not the block's, and a property that the derived block declares again. Catches a check that
/// takes a method's variables for the block's members or a property for a variable.
#[test]
fn distinct_names_method_parameters_and_a_redeclared_property_are_accepted() {
    let source = blocks(
        "VAR_INPUT x : INT; END_VAR\n\
         PUBLIC PROPERTY P : INT\nGET\nP := x;\nEND_GET\nEND_PROPERTY",
        "VAR y : INT; END_VAR\n\
         METHOD PUBLIC M\nVAR_INPUT x : INT; END_VAR\ny := x;\nEND_METHOD\n\
         PUBLIC PROPERTY P : INT\nGET\nP := y;\nEND_GET\nEND_PROPERTY",
    );
    assert_eq!(errors(&source), Vec::<String>::new());
}

/// A cycle is its own error (rule 6 of section 3's EXTENDS rules); the name check stops where the
/// chain comes back, so a member never conflicts with itself. Catches the walk that read the
/// derived block's own `x` as inherited when the chain returned to it.
#[test]
fn an_inheritance_cycle_does_not_make_a_member_conflict_with_itself() {
    let source = "FUNCTION_BLOCK A EXTENDS B\nVAR x : INT; END_VAR\nEND_FUNCTION_BLOCK\n\n\
                  FUNCTION_BLOCK B EXTENDS A\nEND_FUNCTION_BLOCK\n";
    let found = errors(source);
    assert!(
        found
            .iter()
            .any(|message| message == "function block inheritance cycle detected"),
        "the cycle is reported: {found:?}"
    );
    assert!(
        !found
            .iter()
            .any(|message| message.contains("conflicts with inherited")),
        "no member conflicts with itself: {found:?}"
    );
}
