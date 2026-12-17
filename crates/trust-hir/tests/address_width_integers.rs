//! CODESYS's integers as wide as an address, `__XINT`, `__UXINT` and `__XWORD` (specification 02
//! §1, "Address-Width Integers"; specification 07 §2.11; specification 29 §1): the language server
//! checks each as the 64-bit type of a computer, keeps its name, and gives `SIZEOF` the address
//! width.

mod common;

use common::*;
use trust_hir::types::POINTER_REFERENCE_HANDLE_SIZE_BYTES;

/// The values, operators and standard functions of `LINT`, `ULINT` and `LWORD`, and assignment both
/// ways with each, under every profile. Catches a type that takes none of them, or that `LINT`
/// does not assign to, which refuses CODESYS code that moves an address to and from a 64-bit
/// integer.
#[test]
fn address_width_integers_are_the_64_bit_types_under_every_profile() {
    let source = r#"
PROGRAM Main
VAR
    a : __XINT := -5;
    b : __UXINT := 7;
    c : __XWORD := 16#F0;
    big : LINT;
    ubig : ULINT;
    bits : LWORD;
    flag : BOOL;
    p : POINTER TO __XINT;
END_VAR
a := a + 1;
a := -a;
a := ABS(a) MOD 3;
b := b * 2 + ubig;
c := (c AND 16#FF) OR 16#1;
c := SHL(c, 2);
c := NOT c;
flag := (a < big) AND (b >= ubig) AND (c = bits);
big := a;
a := big;
ubig := b;
b := ubig;
bits := c;
c := bits;
p := ADR(big);
a := p^;
END_PROGRAM
"#;
    check_no_errors_in(Dialect::Iec, source);
    check_no_errors_in(Dialect::Codesys, source);
}

/// The three are the types of `LINT`, `ULINT` and `LWORD`, not one type among them: a `REAL` and a
/// bit string do not go into an integer without a conversion. Catches `__XINT` taking a `__XWORD`
/// or a `REAL`.
#[test]
fn address_width_integers_keep_the_distinctions_of_their_64_bit_types() {
    for statement in ["a := r;", "a := c;", "c := a;", "b := a;"] {
        let source = format!(
            "PROGRAM Main\nVAR a : __XINT; b : __UXINT; c : __XWORD; r : REAL; END_VAR\n{statement}\nEND_PROGRAM\n"
        );
        let errors = check_errors(&source);
        assert!(
            !errors.is_empty(),
            "{statement} is no assignment: {errors:?}"
        );
    }
}

/// The typed and the overloaded conversions that CODESYS names for them (specification 07 §2.11):
/// the result of `DINT_TO___XINT` is `__XINT`, which `LINT` takes, and the result of
/// `__XINT_TO_DINT` is `DINT`. Catches a conversion name read as unknown (one that no standard
/// function has), or a result of the wrong type.
#[test]
fn address_width_conversions_are_the_typed_and_overloaded_conversions() {
    let source = r#"
PROGRAM Main
VAR
    a : __XINT;
    b : __UXINT;
    c : __XWORD;
    d : DINT;
    u : UDINT;
    w : DWORD;
    big : LINT;
    bits : LWORD;
    r : REAL;
END_VAR
a := DINT_TO___XINT(d);
d := __XINT_TO_DINT(a);
b := UDINT_TO___UXINT(u);
u := __UXINT_TO_UDINT(b);
c := DWORD_TO___XWORD(w);
w := __XWORD_TO_DWORD(c);
a := TO___XINT(d);
b := TO___UXINT(u);
c := TO___XWORD(w);
c := __UXINT_TO___XWORD(b);
b := __xint_to___uxint(a);
big := __XINT_TO_LINT(a);
bits := LWORD_TO___XWORD(bits);
r := __XINT_TO_REAL(a);
a := REAL_TO___XINT(r);
END_PROGRAM
"#;
    check_no_errors_in(Dialect::Iec, source);
    check_no_errors_in(Dialect::Codesys, source);
}

/// `DINT_TO___XINT` gives the 64-bit type, so a `DINT` takes no result of it without
/// `__XINT_TO_DINT`; the name of the type in a message is the one declared. Catches the result typed
/// as the source or as `DINT`, and a diagnostic that names `LINT` for what the program declares
/// `__XINT`.
#[test]
fn address_width_conversion_results_and_messages_keep_the_declared_type() {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(
        file,
        r#"
PROGRAM Main
VAR
    d : DINT;
    r : REAL;
END_VAR
d := DINT_TO___XINT(d);
d := __XINT_TO_DINT(r);
END_PROGRAM
"#
        .to_string(),
    );
    let messages: Vec<String> = db
        .diagnostics(file)
        .iter()
        .filter(|diagnostic| diagnostic.severity == DiagnosticSeverity::Error)
        .map(ToString::to_string)
        .collect();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(
        messages.iter().any(|message| message.contains("__XINT")),
        "the message names the declared type: {messages:?}"
    );
}

/// `SIZEOF` of each, of a variable of it and of an alias of it is the address width, as a pointer's
/// is (specification 29 §1). Catches the alias followed to `LINT`'s 8 bytes on a 32-bit target, and
/// a size of 0 or none for a type the table does not know.
#[test]
fn sizeof_an_address_width_integer_is_the_address_width() {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(
        file,
        r#"
TYPE Handle : __XINT; END_TYPE

PROGRAM Main
VAR
    a : __XINT;
    inType : ARRAY[1..SIZEOF(__XINT)] OF BYTE;
    inUnsigned : ARRAY[1..SIZEOF(__UXINT)] OF BYTE;
    inBits : ARRAY[1..SIZEOF(__XWORD)] OF BYTE;
    inValue : ARRAY[1..SIZEOF(a)] OF BYTE;
    inAlias : ARRAY[1..SIZEOF(Handle)] OF BYTE;
    inLong : ARRAY[1..SIZEOF(LINT)] OF BYTE;
END_VAR
END_PROGRAM
"#
        .to_string(),
    );
    let symbols = db.file_symbols(file);
    let address = i64::try_from(POINTER_REFERENCE_HANDLE_SIZE_BYTES).unwrap();
    for (name, expected) in [
        ("inType", address),
        ("inUnsigned", address),
        ("inBits", address),
        ("inValue", address),
        ("inAlias", address),
        ("inLong", 8),
    ] {
        let variable = symbols.iter().find(|s| s.name == name).unwrap();
        let type_id = symbols.resolve_alias_type(variable.type_id);
        let Type::Array { dimensions, .. } = symbols.type_by_id(type_id).unwrap() else {
            panic!("expected an array for {name}");
        };
        assert_eq!(dimensions, &vec![(1, expected)], "{name}");
    }
}

/// A hover names a variable's type as it is declared: the symbol's type is `__XINT`, `__UXINT` or
/// `__XWORD`, not `LINT`, `ULINT` or `LWORD`. Catches the three registered as no types of their
/// own, which hid the names the program wrote.
#[test]
fn address_width_integers_keep_their_names() {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(
        file,
        "PROGRAM Main\nVAR a : __XINT; b : __UXINT; c : __XWORD; END_VAR\nEND_PROGRAM\n"
            .to_string(),
    );
    let symbols = db.file_symbols(file);
    for (name, expected) in [("a", "__XINT"), ("b", "__UXINT"), ("c", "__XWORD")] {
        let variable = symbols.iter().find(|s| s.name == name).unwrap();
        assert_eq!(
            symbols.type_name(variable.type_id).as_deref(),
            Some(expected),
            "{name}"
        );
    }
}
