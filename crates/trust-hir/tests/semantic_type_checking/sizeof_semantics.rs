use super::common::*;
use trust_hir::types::POINTER_REFERENCE_HANDLE_SIZE_BYTES;

fn error_messages(source: &str) -> Vec<String> {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(file, source.to_string());
    db.diagnostics(file)
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .map(ToString::to_string)
        .collect()
}

#[test]
fn test_sizeof_accepts_variable_operand() {
    check_no_errors(
        r#"
PROGRAM Test
    VAR
        size : DINT;
        x : DINT;
    END_VAR
    size := SIZEOF(x);
END_PROGRAM
"#,
    );
}

#[test]
fn test_sizeof_accepts_explicit_type_operand() {
    check_no_errors(
        r#"
PROGRAM Test
    VAR size : DINT; END_VAR
    size := SIZEOF(DINT);
    size := SIZEOF(ARRAY[0..3] OF BYTE);
END_PROGRAM
"#,
    );
}

#[test]
fn test_sizeof_string_length_const_eval_error_reports_primary_diagnostic() {
    let messages = error_messages(
        r#"
PROGRAM Test
    VAR size : DINT; END_VAR
    size := SIZEOF(STRING[1 / 0]);
END_PROGRAM
"#,
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("constant expression divides by zero")),
        "expected divide-by-zero const-eval diagnostic, got {messages:?}"
    );
}

#[test]
fn test_sizeof_accepts_this_field_operand_inside_method() {
    check_no_errors(
        r#"
CLASS Counter
VAR
    value : DINT;
END_VAR

METHOD PUBLIC Measure : DINT
Measure := SIZEOF(THIS.value);
END_METHOD
END_CLASS
"#,
    );
}

#[test]
fn test_sizeof_accepts_variable_operand_in_array_bounds() {
    check_no_errors(
        r#"
TYPE Packet :
STRUCT
    a : DINT;
    b : BOOL;
END_STRUCT
END_TYPE

PROGRAM Test
VAR
    packet : Packet;
    bytes : ARRAY[0..SIZEOF(packet)-1] OF BYTE;
END_VAR
END_PROGRAM
"#,
    );
}

/// Specification 29 §1: a structure without `pack_mode` lies at natural alignment in a constant
/// too. `DINT, BOOL` puts the BOOL at 4 and pads to 8, so `ARRAY[0..SIZEOF(Packet)-1] OF BYTE`
/// ends at 7. Wrong behaviour caught: the members' sizes summed (5, ending at 4).
#[test]
fn test_sizeof_of_a_structure_counts_its_padding_in_array_bounds() {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(
        file,
        r#"
TYPE Packet :
STRUCT
    a : DINT;
    b : BOOL;
END_STRUCT
END_TYPE

PROGRAM Test
VAR
    bytes : ARRAY[0..SIZEOF(Packet)-1] OF BYTE;
END_VAR
END_PROGRAM
"#
        .to_string(),
    );

    let symbols = db.file_symbols(file);
    let bytes = symbols.iter().find(|s| s.name == "bytes").unwrap();
    let type_id = symbols.resolve_alias_type(bytes.type_id);
    let Type::Array { dimensions, .. } = symbols.type_by_id(type_id).unwrap() else {
        panic!("expected array type");
    };
    assert_eq!(dimensions, &vec![(0, 7)]);
}

#[test]
fn test_sizeof_bare_name_prefers_variable_over_top_level_type_in_array_bounds() {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(
        file,
        r#"
TYPE Packet : LWORD; END_TYPE

PROGRAM Test
VAR
    Packet : INT;
    bytes : ARRAY[0..SIZEOF(Packet)-1] OF BYTE;
END_VAR
END_PROGRAM
"#
        .to_string(),
    );

    let symbols = db.file_symbols(file);
    let bytes = symbols.iter().find(|s| s.name == "bytes").unwrap();
    let type_id = symbols.resolve_alias_type(bytes.type_id);
    let Type::Array { dimensions, .. } = symbols.type_by_id(type_id).unwrap() else {
        panic!("expected array type");
    };
    assert_eq!(dimensions, &vec![(0, 1)]);
}

#[test]
fn test_sizeof_pointer_operand_const_folds_in_array_bounds() {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(
        file,
        r#"
PROGRAM Test
VAR
    p : POINTER TO INT;
    bytes : ARRAY[0..SIZEOF(p)-1] OF BYTE;
END_VAR
END_PROGRAM
"#
        .to_string(),
    );

    let symbols = db.file_symbols(file);
    let bytes = symbols.iter().find(|s| s.name == "bytes").unwrap();
    let type_id = symbols.resolve_alias_type(bytes.type_id);
    let Type::Array { dimensions, .. } = symbols.type_by_id(type_id).unwrap() else {
        panic!("expected array type");
    };
    let expected_upper =
        i64::try_from(POINTER_REFERENCE_HANDLE_SIZE_BYTES).expect("handle size fits") - 1;
    assert_eq!(dimensions, &vec![(0, expected_upper)]);
}

#[test]
fn test_sizeof_pointer_contract_matches_platform_word_size() {
    assert_eq!(
        POINTER_REFERENCE_HANDLE_SIZE_BYTES,
        std::mem::size_of::<usize>() as u64
    );
    #[cfg(target_pointer_width = "64")]
    assert_eq!(POINTER_REFERENCE_HANDLE_SIZE_BYTES, 8);
    #[cfg(target_pointer_width = "32")]
    assert_eq!(POINTER_REFERENCE_HANDLE_SIZE_BYTES, 4);
}

#[test]
fn test_sizeof_rejects_call_operand() {
    check_has_error(
        r#"
FUNCTION Value : DINT
Value := DINT#1;
END_FUNCTION

PROGRAM Test
    VAR size : DINT; END_VAR
    size := SIZEOF(Value());
END_PROGRAM
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_sizeof_rejects_non_lvalue_expression_operand() {
    check_has_error(
        r#"
PROGRAM Test
    VAR
        size : DINT;
        x : DINT;
    END_VAR
    size := SIZEOF(x + DINT#1);
END_PROGRAM
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_sizeof_rejects_unknown_identifier_cleanly() {
    let messages = error_messages(
        r#"
PROGRAM Test
    VAR size : DINT; END_VAR
    size := SIZEOF(DoesNotExist);
END_PROGRAM
"#,
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("SIZEOF") && message.contains("DoesNotExist")),
        "expected SIZEOF-specific unknown-identifier diagnostic, got {messages:?}"
    );
}

#[test]
fn test_sizeof_ambiguous_using_value_reports_primary_only() {
    let codes = check_errors(
        r#"
NAMESPACE A
VAR_GLOBAL
    Shared : INT;
END_VAR
END_NAMESPACE

NAMESPACE B
VAR_GLOBAL
    Shared : INT;
END_VAR
END_NAMESPACE

USING A;
USING B;

PROGRAM Test
    VAR size : DINT; END_VAR
    size := SIZEOF(Shared);
END_PROGRAM
"#,
    );
    assert!(
        codes.contains(&DiagnosticCode::CannotResolve),
        "expected CannotResolve for ambiguous SIZEOF operand, got {codes:?}"
    );
    assert_eq!(
        codes
            .iter()
            .filter(|code| **code == DiagnosticCode::CannotResolve)
            .count(),
        1,
        "ambiguous SIZEOF operand must emit one primary CannotResolve, got {codes:?}"
    );
    assert!(
        !codes.contains(&DiagnosticCode::InvalidOperation),
        "ambiguous SIZEOF operand must not degrade into InvalidOperation, got {codes:?}"
    );
}

#[test]
fn test_sizeof_rejects_open_array_operand() {
    check_has_error(
        r#"
FUNCTION_BLOCK BufferUser
VAR_IN_OUT
    arr : ARRAY[*] OF BYTE;
END_VAR
VAR
    size : DINT;
END_VAR
size := SIZEOF(arr);
END_FUNCTION_BLOCK
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_sizeof_rejects_function_block_instance_operand() {
    check_has_error(
        r#"
FUNCTION_BLOCK Counter
VAR
    value : DINT;
END_VAR
END_FUNCTION_BLOCK

PROGRAM Test
    VAR
        size : DINT;
        fb : Counter;
    END_VAR
    size := SIZEOF(fb);
END_PROGRAM
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_sizeof_rejects_this_operand_for_unsupported_receiver_storage_size() {
    check_has_error(
        r#"
CLASS Counter
VAR
    value : DINT;
END_VAR

METHOD PUBLIC Measure : DINT
Measure := SIZEOF(THIS);
END_METHOD
END_CLASS
"#,
        DiagnosticCode::InvalidOperation,
    );
}

/// The dimensions of the array type `name`, which `source` declares without an error.
fn declared_array_dimensions(source: &str, name: &str) -> Vec<(i64, i64)> {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(file, source.to_string());
    let diagnostics = db.diagnostics(file);
    assert!(
        !diagnostics.iter().any(|diagnostic| diagnostic.is_error()),
        "{diagnostics:?}"
    );
    let symbols = db.file_symbols(file);
    let symbol = symbols
        .get(symbols.lookup(name).expect("type declaration"))
        .expect("declared symbol");
    let resolved = symbols.resolve_alias_type(symbol.type_id);
    let Some(Type::Array { dimensions, .. }) = symbols.type_by_id(resolved) else {
        panic!("expected array type")
    };
    dimensions.clone()
}

#[test]
fn test_sizeof_temporal_types_are_eight_bytes_in_array_bounds() {
    // TIME, DATE, TOD and DT occupy eight bytes on every platform, so SIZEOF(..)-1 is 7; a
    // four-byte type would give 3.
    for type_name in ["TIME", "DATE", "TOD", "DT"] {
        let dimensions = declared_array_dimensions(
            &format!("TYPE Bytes : ARRAY[0..SIZEOF({type_name})-1] OF BYTE; END_TYPE"),
            "Bytes",
        );
        assert_eq!(dimensions, vec![(0, 7)], "{type_name}");
    }
}

#[test]
fn test_sizeof_located_structure_includes_gaps_and_temporal_extent() {
    // marker takes byte 0 and stamp takes bytes 8 through 15, so the structure extends over 16
    // bytes, the gap included. Summing the field sizes would give 9.
    let dimensions = declared_array_dimensions(
        r#"
TYPE Packet :
STRUCT
    marker AT %B0 : BYTE;
    stamp AT %B8 : TIME;
END_STRUCT;
Bytes : ARRAY[0..SIZEOF(Packet)-1] OF BYTE;
END_TYPE
"#,
        "Bytes",
    );
    assert_eq!(dimensions, vec![(0, 15)]);
}

#[test]
fn test_relative_layout_gives_a_temporal_field_eight_bytes() {
    // stamp takes bytes 0 through 7: a field at byte 4 overlaps it (a four-byte TIME would not)
    // and a field at byte 8 does not (a longer TIME would).
    let overlaps = |tail_address: &str| {
        error_messages(&format!(
            "TYPE Packet : STRUCT stamp AT %B0 : TIME; tail AT {tail_address} : INT; \
             END_STRUCT; END_TYPE"
        ))
        .iter()
        .any(|message| message.contains("relative structure fields overlap"))
    };
    assert!(overlaps("%B4"));
    assert!(!overlaps("%B8"));
}

/// Specification 29 §1: a structure's padding follows each member's alignment. Worked by hand, P
/// being the address width: `Late` (a BYTE, then `Inner`, a BOOL and a DINT: 8 bytes aligned at
/// 4, so at 4) 12; `WithArray` (a BOOL, then two DINTs aligned at 4) 12; `WithWide` (a BYTE,
/// then a `WSTRING[2]` of 4 bytes aligned at 2) 6; `WithSubrange` (a BYTE, then an INT subrange
/// aligned at 2) 4; `WithUnion` (a BYTE, then a union of INT and LREAL: 8 bytes aligned at 8) 16;
/// `WithReference` (a BOOL, then a reference of P bytes aligned at P) 2P; `Packed2` (pack mode 2:
/// a BYTE, then `Inner` aligned at 2, so at 2) 10. Catches a nested structure aligned by its first
/// member (9), an array aligned by its whole size (16) or at 1 (9), a `WSTRING` aligned at 1 (5),
/// a union aligned at 1 (9), and a pack mode that does not cap a member's alignment (12).
#[test]
fn test_sizeof_aligns_each_kind_of_member_in_array_bounds() {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(
        file,
        r#"
TYPE
    Inner : STRUCT f : BOOL; d : DINT; END_STRUCT;
    Late : STRUCT b : BYTE; inner : Inner; END_STRUCT;
    WithArray : STRUCT b : BOOL; a : ARRAY[0..1] OF DINT; END_STRUCT;
    WithWide : STRUCT b : BYTE; w : WSTRING[2]; END_STRUCT;
    Small : INT(0..10);
    WithSubrange : STRUCT b : BYTE; s : Small; END_STRUCT;
    Choice : UNION count : INT; big : LREAL; END_UNION;
    WithUnion : STRUCT b : BYTE; u : Choice; END_STRUCT;
    WithReference : STRUCT b : BOOL; r : REF_TO INT; END_STRUCT;
END_TYPE

{attribute 'pack_mode' := '2'}
TYPE Packed2 : STRUCT b : BYTE; p : Inner; END_STRUCT; END_TYPE

PROGRAM Test
VAR
    late : ARRAY[1..SIZEOF(Late)] OF BYTE;
    withArray : ARRAY[1..SIZEOF(WithArray)] OF BYTE;
    withWide : ARRAY[1..SIZEOF(WithWide)] OF BYTE;
    withSubrange : ARRAY[1..SIZEOF(WithSubrange)] OF BYTE;
    withUnion : ARRAY[1..SIZEOF(WithUnion)] OF BYTE;
    withReference : ARRAY[1..SIZEOF(WithReference)] OF BYTE;
    packed2 : ARRAY[1..SIZEOF(Packed2)] OF BYTE;
END_VAR
END_PROGRAM
"#
        .to_string(),
    );

    let symbols = db.file_symbols(file);
    let address = i64::try_from(POINTER_REFERENCE_HANDLE_SIZE_BYTES).unwrap();
    for (name, expected) in [
        ("late", 12),
        ("withArray", 12),
        ("withWide", 6),
        ("withSubrange", 4),
        ("withUnion", 16),
        ("withReference", 2 * address),
        ("packed2", 10),
    ] {
        let variable = symbols.iter().find(|s| s.name == name).unwrap();
        let type_id = symbols.resolve_alias_type(variable.type_id);
        let Type::Array { dimensions, .. } = symbols.type_by_id(type_id).unwrap() else {
            panic!("expected array type for {name}");
        };
        assert_eq!(dimensions, &vec![(1, expected)], "{name}");
    }
}

/// Specification 29 §1 and specification 02 §3.6: a structure without relative addresses spans its
/// `SIZEOF` in a relatively addressed structure too, its padding included. `Pair` (a DINT, then a
/// BOOL) takes bytes 0 to 7 at `p AT %B0`: a field at byte 5 lies in its padding and overlaps it,
/// and a field at byte 8 does not. Catches the members' sizes summed (5 bytes, so byte 5 free),
/// which `SIZEOF` contradicts.
#[test]
fn test_relative_layout_gives_a_nested_structure_its_padding() {
    let overlaps = |tail_address: &str| {
        error_messages(&format!(
            "TYPE Pair : STRUCT d : DINT; b : BOOL; END_STRUCT; \
             Frame : STRUCT p AT %B0 : Pair; q AT {tail_address} : BYTE; END_STRUCT; END_TYPE"
        ))
        .iter()
        .any(|message| message.contains("relative structure fields overlap"))
    };
    assert!(overlaps("%B5"));
    assert!(!overlaps("%B8"));
}

/// Specification 29 §1 and specification 02 §3.6: a `STRUCT OVERLAP` is aligned to 1, so it lies
/// at the next byte of a structure that holds it. `Ov4` is a `DINT` at `%B0` (4 bytes) and `Ov5` a
/// `DINT` at `%B0` and a `BYTE` at `%B4` (5 bytes). A `BYTE` and then `Ov4` take 5 bytes (`Ov4` at
/// byte 1); `Ov4` and then a `BYTE` 5 (every alignment being 1, nothing pads the end); a `BYTE`,
/// `Ov5` and a `DINT` 12 (`Ov5` at bytes 1 to 5, the `DINT` at 8, the end at 12, a multiple of 4);
/// and three of the first 15. Catches an overlap aligned at its `DINT` (8, 8, 16 and 24), which
/// the bytes of the program's storage contradict.
#[test]
fn test_sizeof_lays_an_overlap_at_the_next_byte_in_array_bounds() {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(
        file,
        r#"
TYPE
    Ov4 : STRUCT OVERLAP d AT %B0 : DINT; END_STRUCT;
    Ov5 : STRUCT OVERLAP d AT %B0 : DINT; b AT %B4 : BYTE; END_STRUCT;
    ByteThenOv : STRUCT b : BYTE; o : Ov4; END_STRUCT;
    OvThenByte : STRUCT o : Ov4; b : BYTE; END_STRUCT;
    OvBetween : STRUCT b : BYTE; o : Ov5; d : DINT; END_STRUCT;
    ThreeByteThenOv : ARRAY[0..2] OF ByteThenOv;
END_TYPE

PROGRAM Test
VAR
    sizeOv4 : ARRAY[1..SIZEOF(Ov4)] OF BYTE;
    sizeOv5 : ARRAY[1..SIZEOF(Ov5)] OF BYTE;
    sizeByteThenOv : ARRAY[1..SIZEOF(ByteThenOv)] OF BYTE;
    sizeOvThenByte : ARRAY[1..SIZEOF(OvThenByte)] OF BYTE;
    sizeOvBetween : ARRAY[1..SIZEOF(OvBetween)] OF BYTE;
    sizeThree : ARRAY[1..SIZEOF(ThreeByteThenOv)] OF BYTE;
END_VAR
END_PROGRAM
"#
        .to_string(),
    );

    let symbols = db.file_symbols(file);
    for (name, expected) in [
        ("sizeOv4", 4),
        ("sizeOv5", 5),
        ("sizeByteThenOv", 5),
        ("sizeOvThenByte", 5),
        ("sizeOvBetween", 12),
        ("sizeThree", 15),
    ] {
        let variable = symbols.iter().find(|s| s.name == name).unwrap();
        let type_id = symbols.resolve_alias_type(variable.type_id);
        let Type::Array { dimensions, .. } = symbols.type_by_id(type_id).unwrap() else {
            panic!("expected array type for {name}");
        };
        assert_eq!(dimensions, &vec![(1, expected)], "{name}");
    }
}

#[test]
fn test_sizeof_result_binds_unsigned_and_warns_into_narrower_integers() {
    // CODESYS parity: SIZEOF yields an unsigned magnitude (the vendor
    // udiSize idiom), and narrower integer destinations take it under the
    // codesys narrowing warning — never an error. Under the default
    // profile the DINT-typed pins above keep governing.
    check_no_errors_in(
        Dialect::Codesys,
        r#"
PROGRAM Test
VAR
    x : DINT;
    unsignedSize : UDINT;
    signedSize : DINT;
    byteSize : BYTE;
END_VAR
unsignedSize := SIZEOF(x);
signedSize := SIZEOF(x);
byteSize := SIZEOF(x);
END_PROGRAM
"#,
    );
}

/// Specification 04: `THIS^` is `THIS`, so SIZEOF reaches the same rule for it, the instance's
/// storage size. Catches `THIS^` refused as an operand that is no variable.
#[test]
fn test_sizeof_takes_this_with_a_caret_as_this() {
    let errors = error_messages(
        r#"
FUNCTION_BLOCK Counter
VAR
    value : DINT;
END_VAR
METHOD PUBLIC Measure : DINT
Measure := SIZEOF(THIS^);
END_METHOD
END_FUNCTION_BLOCK
"#,
    );
    assert!(
        errors.iter().any(
            |error| error.contains("function block, class, or interface instance storage size")
        ),
        "{errors:?}"
    );
}
