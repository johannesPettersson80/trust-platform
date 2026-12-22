//! Integers as operands of the bit operators and functions (specification 05 §4.3; specification 07
//! §4 and §5; docs/IEC_DEVIATIONS.md DEV-065): the CODESYS profile takes them and gives each result
//! the type that the specification names; the IEC rules refuse them.

use super::common::*;
use trust_hir::TypeId;

const VARIABLES: &str = "
    same : BOOL;
    flag : BOOL;
    ratio : REAL;
    s : SINT;
    i : INT;
    d : DINT;
    l : LINT;
    us : USINT;
    u : UINT;
    ud : UDINT;
    b : BYTE;
    w : WORD;
    dw : DWORD;
    range : INT (0..100);
    named : REFERENCE TO UINT;
";

/// The type that `expression` has beside itself, where nothing asks for another one, and the
/// messages of the errors, under `dialect`.
fn checked(dialect: Dialect, expression: &str) -> (TypeId, Vec<String>) {
    let head = format!("PROGRAM Main\nVAR{VARIABLES}END_VAR\nsame := (");
    let source = format!("{head}{expression}) = ({expression});\nEND_PROGRAM\n");
    let mut db = Database::new();
    db.set_dialect(dialect);
    let file = FileId(0);
    db.set_source_text(file, source);
    let errors = db
        .diagnostics(file)
        .iter()
        .filter(|diagnostic| diagnostic.severity == DiagnosticSeverity::Error)
        .map(|diagnostic| diagnostic.message.to_string())
        .collect();
    let start = head.len() as u32;
    let id = db
        .expr_id_for_range(file, start, start + expression.len() as u32)
        .unwrap_or_else(|| panic!("an expression at '{expression}'"));
    (db.type_of(file, id), errors)
}

/// The forms whose result has a type of its own, each with that type.
const TYPED: [(&str, TypeId); 35] = [
    // Two integers give their common type.
    ("i AND i", TypeId::INT),
    ("i & s", TypeId::INT),
    ("us XOR i", TypeId::INT),
    ("u OR us", TypeId::UINT),
    ("u OR d", TypeId::DINT),
    ("ud OR l", TypeId::LINT),
    ("SHL(BYTE_TO_UINT(b), 8) OR BYTE_TO_UINT(b)", TypeId::UINT),
    ("range AND i", TypeId::INT),
    // An integer and a bit string give the wider type, of one width the bit string's.
    ("w AND i", TypeId::WORD),
    ("i AND w", TypeId::WORD),
    ("b OR u", TypeId::UINT),
    ("dw XOR i", TypeId::DWORD),
    ("l AND dw", TypeId::LINT),
    // A literal takes the integer's type; one that it does not hold is the smallest bit string.
    ("i AND 16#0F", TypeId::INT),
    ("16#0F AND i", TypeId::INT),
    ("i AND 16#FFFF", TypeId::WORD),
    ("16#FFFF AND i", TypeId::WORD),
    ("us OR 16#100", TypeId::WORD),
    ("i AND -2", TypeId::INT),
    // NOT, a shift and a rotation give the operand's type.
    ("NOT i", TypeId::INT),
    ("NOT ud", TypeId::UDINT),
    ("SHL(u, 8)", TypeId::UINT),
    ("SHR(i, 1)", TypeId::INT),
    ("ROL(us, 1)", TypeId::USINT),
    ("ROR(d, i)", TypeId::DINT),
    // The functions take the common type of all their inputs.
    ("AND(i, s, d)", TypeId::DINT),
    ("OR(b, u)", TypeId::UINT),
    ("XOR(i, 16#FFFF)", TypeId::WORD),
    ("OR(s, w, ud)", TypeId::UDINT),
    ("AND(s, -128)", TypeId::SINT),
    ("OR(SHL(1, 8), u, dw)", TypeId::DWORD),
    ("NOT(i)", TypeId::INT),
    // A reference is the value it names.
    ("named AND 16#FF", TypeId::UINT),
    ("SHL(named, 1)", TypeId::UINT),
    ("NOT named", TypeId::UINT),
];

// Catches a result in the wrong operand's type, `INT` for a mask of 16 bits, and a literal that
// widens an operand it fits.
#[test]
fn the_codesys_profile_takes_integers_in_the_bit_operators() {
    for (expression, expected) in TYPED {
        assert_eq!(
            checked(Dialect::Codesys, expression),
            (expected, Vec::new()),
            "{expression}"
        );
    }
}

// IEC 61131-3 Tables 30 and 31 define these for ANY_BIT. Catches the CODESYS rule under the IEC
// rules.
#[test]
fn the_iec_rules_refuse_integers_in_the_bit_operators() {
    for (expression, _) in TYPED {
        let (_, errors) = checked(Dialect::Iec, expression);
        assert!(!errors.is_empty(), "{expression}");
    }
}

// Catches a pair without a common type that one of its types decides silently, BOOL read as a
// number, and a negative literal read as a bit pattern.
#[test]
fn the_codesys_profile_refuses_operands_without_one_reading() {
    let no_common_type = "'INT' and 'UINT' have no common type; convert one of the operands";
    let boolean = "BOOL cannot be mixed with an integer";
    let negative = "a negative literal is no bit string literal";
    for (expression, expected) in [
        ("i OR u", no_common_type),
        ("OR(i, u)", no_common_type),
        ("i AND flag", boolean),
        ("AND(i, flag)", boolean),
        ("w AND -1", negative),
        ("AND(w, -1)", negative),
        ("NOT -1", negative),
        ("SHL(-1, 2)", negative),
    ] {
        let (_, errors) = checked(Dialect::Codesys, expression);
        assert!(
            errors.iter().any(|message| message.contains(expected)),
            "{expression}: {errors:?}"
        );
    }
    for expression in ["ratio AND i", "SHL(ratio, 1)", "NOT ratio"] {
        let (_, errors) = checked(Dialect::Codesys, expression);
        assert!(!errors.is_empty(), "{expression}");
    }
}

// Specification 05 §4.3 and specification 03 §3: the operators' operands in an initial value are
// constants, `NOT`'s too, whose value the build works out. Catches a check that takes any operand
// because it cannot work the value out, also one behind an operand that the build works out, and
// one that takes a constant for a variable because it does not know the constant's number.
#[test]
fn an_initial_value_of_a_bit_operator_takes_constants_only() {
    let source = |value: &str| {
        format!(
            "VAR_GLOBAL CONSTANT C : INT := NOT INT#1; D : INT := C OR C; END_VAR\n\
             TYPE Kept : STRUCT member : INT := NOT C; END_STRUCT; END_TYPE\n\
             PROGRAM Main\nVAR v : INT; held : Kept; x : INT := {value}; END_VAR\nEND_PROGRAM\n"
        )
    };
    for constant in ["NOT INT#1", "C", "D", "NOT C", "INT#-1 AND INT#6", "C OR 1"] {
        check_no_errors_in(Dialect::Codesys, &source(constant));
    }
    for variable in [
        "NOT v",
        "v AND INT#6",
        "INT#-1 OR v",
        "(NOT INT#1) OR v",
        "D OR v",
    ] {
        assert_eq!(
            check_errors_in(Dialect::Codesys, &source(variable)),
            [DiagnosticCode::InvalidOperation],
            "{variable}"
        );
    }
}

/// The declarations of a starting value, as the text before and behind it.
const DECLARATIONS: [(&str, &str); 4] = [
    ("PROGRAM Main\nVAR x : DINT := ", "; END_VAR\nEND_PROGRAM\n"),
    (
        "PROGRAM Main\nVAR x : DWORD := ",
        "; END_VAR\nEND_PROGRAM\n",
    ),
    (
        "PROGRAM Main\nVAR x : ARRAY[0..1] OF DINT := [1, ",
        "]; END_VAR\nEND_PROGRAM\n",
    ),
    (
        "VAR_GLOBAL CONSTANT K : DINT := ",
        "; END_VAR\nPROGRAM Main\nEND_PROGRAM\n",
    ),
];

/// The errors of `source` under the CODESYS profile, each the place where it starts and its words.
fn errors_at(source: &str) -> Vec<(usize, String)> {
    let mut db = Database::new();
    db.set_dialect(Dialect::Codesys);
    let file = FileId(0);
    db.set_source_text(file, source.to_owned());
    db.diagnostics(file)
        .iter()
        .filter(|diagnostic| diagnostic.severity == DiagnosticSeverity::Error)
        .map(|error| {
            (
                u32::from(error.range.start()) as usize,
                error.message.clone(),
            )
        })
        .collect()
}

// Specification 05 §4.3: a declaration's bit operators are a statement's. Catches operands that a
// statement refuses taken in a declaration, whose value the build then refuses without a place or
// works out in one of two readings; and a refusal that stands beside its operands or is told twice.
#[test]
fn a_declaration_refuses_the_operands_that_a_statement_refuses() {
    for (expression, expected) in [
        (
            "INT#1 OR UINT#2",
            "'INT' and 'UINT' have no common type; convert one of the operands",
        ),
        ("BOOL#1 OR INT#2", "BOOL cannot be mixed with an integer"),
        (
            "BYTE#1 OR -1",
            "a negative literal is no bit string literal",
        ),
        ("NOT -1", "a negative literal is no bit string literal"),
    ] {
        for (head, tail) in DECLARATIONS {
            let source = format!("{head}{expression}{tail}");
            let errors = errors_at(&source);
            let [(start, message)] = &errors[..] else {
                panic!("one error, not {errors:?}, in {source}");
            };
            assert!(message.contains(expected), "{message} in {source}");
            assert!(
                (head.len()..head.len() + expression.len()).contains(start),
                "{message} stands beside the operands in {source}"
            );
        }
    }
}

// Specification 05 §4.3 and 09: a name that is not declared is an error of the name. Catches the
// check of the operators telling it once more: with an operator before it, it is told as often as
// without one.
#[test]
fn an_undefined_name_behind_an_operator_is_told_as_often_as_alone() {
    for (head, tail) in DECLARATIONS {
        let alone = errors_at(&format!("{head}missing{tail}"));
        let negated = errors_at(&format!("{head}NOT missing{tail}"));
        assert!(!alone.is_empty(), "{head}");
        assert!(
            negated
                .iter()
                .all(|(_, message)| message.contains("missing")),
            "{negated:?}"
        );
        assert_eq!(negated.len(), alone.len(), "{negated:?}, {alone:?}");
    }
}
