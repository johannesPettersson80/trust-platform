mod common;
use common::*;

// Type Definition Tests
#[test]
fn test_struct_type_fields() {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(
        file,
        r#"
TYPE Point : STRUCT
    x : REAL;
    y : REAL;
END_STRUCT
END_TYPE
"#
        .to_string(),
    );

    let symbols = db.file_symbols(file);

    // Find the type symbol
    let point_sym = symbols.iter().find(|s| s.name == "Point").unwrap();
    assert!(matches!(point_sym.kind, SymbolKind::Type));

    // Check that the type was registered
    let type_id = symbols.lookup_registered_type_name("Point");
    assert!(type_id.is_some(), "Point type should be registered");
}

#[test]
fn test_struct_field_access() {
    check_no_errors(
        r#"
TYPE Point : STRUCT
    x : DINT;
END_STRUCT
END_TYPE

PROGRAM Test
    VAR p : Point; END_VAR
    p.x := 1;
END_PROGRAM
"#,
    );
}

#[test]
fn test_enum_type() {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(
        file,
        r#"
TYPE Color : (Red, Green, Blue)
END_TYPE
"#
        .to_string(),
    );

    let symbols = db.file_symbols(file);

    // Find the type symbol
    let color_sym = symbols.iter().find(|s| s.name == "Color").unwrap();
    assert!(matches!(color_sym.kind, SymbolKind::Type));

    // Check that the type was registered
    let type_id = symbols.lookup_registered_type_name("Color");
    assert!(type_id.is_some(), "Color type should be registered");
}

#[test]
fn test_class_type_registered() {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(
        file,
        r#"
CLASS Motor
VAR
    Speed : INT;
END_VAR
METHOD Start
END_METHOD
END_CLASS
"#
        .to_string(),
    );

    let symbols = db.file_symbols(file);
    let class_sym = symbols.iter().find(|s| s.name == "Motor").unwrap();
    assert!(matches!(class_sym.kind, SymbolKind::Class));

    let speed_sym = symbols.iter().find(|s| s.name == "Speed").unwrap();
    assert_eq!(speed_sym.parent, Some(class_sym.id));

    let type_id = symbols.lookup_registered_type_name("Motor");
    assert!(type_id.is_some(), "Motor type should be registered");
    let ty = symbols.type_by_id(type_id.unwrap()).unwrap();
    assert!(matches!(ty, Type::Class { .. }));
}

#[test]
fn test_class_modifiers_and_visibility_collected() {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(
        file,
        r#"
CLASS ABSTRACT Motor
VAR
    Speed : INT;
END_VAR
VAR PRIVATE
    Secret : INT;
END_VAR
METHOD Start
END_METHOD
METHOD PUBLIC ABSTRACT Calibrate
END_METHOD
END_CLASS
"#
        .to_string(),
    );

    let symbols = db.file_symbols(file);
    let class_sym = symbols.iter().find(|s| s.name == "Motor").unwrap();
    assert!(matches!(class_sym.kind, SymbolKind::Class));
    assert!(class_sym.modifiers.is_abstract);
    assert!(!class_sym.modifiers.is_final);

    let speed_sym = symbols.iter().find(|s| s.name == "Speed").unwrap();
    assert_eq!(speed_sym.visibility, Visibility::Protected);

    let secret_sym = symbols.iter().find(|s| s.name == "Secret").unwrap();
    assert_eq!(secret_sym.visibility, Visibility::Private);

    let start_sym = symbols
        .iter()
        .find(|s| s.name == "Start" && matches!(s.kind, SymbolKind::Method { .. }))
        .unwrap();
    assert_eq!(start_sym.visibility, Visibility::Protected);

    let calibrate_sym = symbols
        .iter()
        .find(|s| s.name == "Calibrate" && matches!(s.kind, SymbolKind::Method { .. }))
        .unwrap();
    assert!(calibrate_sym.modifiers.is_abstract);
    assert_eq!(calibrate_sym.visibility, Visibility::Public);
}

#[test]
fn test_method_override_modifier_collected() {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(
        file,
        r#"
CLASS Base
METHOD PUBLIC DoIt
END_METHOD
END_CLASS

CLASS Derived EXTENDS Base
METHOD PUBLIC OVERRIDE DoIt
END_METHOD
END_CLASS
"#
        .to_string(),
    );

    let symbols = db.file_symbols(file);
    let derived_sym = symbols.iter().find(|s| s.name == "Derived").unwrap();
    let override_sym = symbols
        .iter()
        .find(|s| s.name == "DoIt" && s.parent == Some(derived_sym.id))
        .unwrap();
    assert!(override_sym.modifiers.is_override);
}

#[test]
fn test_class_extends_final_error() {
    check_has_error(
        r#"
CLASS FINAL Base
END_CLASS

CLASS Derived EXTENDS Base
END_CLASS
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_override_requires_base_method() {
    check_has_error(
        r#"
CLASS Derived
METHOD PUBLIC OVERRIDE DoIt
END_METHOD
END_CLASS
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_override_requires_override_keyword() {
    check_has_error(
        r#"
CLASS Base
METHOD PUBLIC DoIt
END_METHOD
END_CLASS

CLASS Derived EXTENDS Base
METHOD PUBLIC DoIt
END_METHOD
END_CLASS
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_override_signature_mismatch_error() {
    check_has_error(
        r#"
CLASS Base
METHOD PUBLIC DoIt : INT
END_METHOD
END_CLASS

CLASS Derived EXTENDS Base
METHOD PUBLIC OVERRIDE DoIt : DINT
END_METHOD
END_CLASS
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_override_visibility_mismatch_error() {
    check_has_error(
        r#"
CLASS Base
METHOD PUBLIC DoIt
END_METHOD
END_CLASS

CLASS Derived EXTENDS Base
METHOD PROTECTED OVERRIDE DoIt
END_METHOD
END_CLASS
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_abstract_class_requires_abstract_method() {
    check_has_error(
        r#"
CLASS ABSTRACT Base
METHOD PUBLIC DoIt
END_METHOD
END_CLASS
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_abstract_method_requires_abstract_class() {
    check_has_error(
        r#"
CLASS Base
METHOD PUBLIC ABSTRACT DoIt
END_METHOD
END_CLASS
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_override_final_method_error() {
    check_has_error(
        r#"
CLASS Base
METHOD PUBLIC FINAL DoIt
END_METHOD
END_CLASS

CLASS Derived EXTENDS Base
METHOD PUBLIC OVERRIDE DoIt
END_METHOD
END_CLASS
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_non_abstract_class_missing_abstract_base_method_error() {
    check_has_error(
        r#"
CLASS ABSTRACT Base
METHOD PUBLIC ABSTRACT DoIt
END_METHOD
END_CLASS

CLASS Derived EXTENDS Base
END_CLASS
"#,
        DiagnosticCode::InterfaceConformance,
    );
}

#[test]
fn test_abstract_class_instantiation_error() {
    check_has_error(
        r#"
CLASS ABSTRACT Base
METHOD PUBLIC ABSTRACT DoIt
END_METHOD
END_CLASS

PROGRAM Test
VAR
    x: Base;
END_VAR
END_PROGRAM
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_inherited_variable_name_conflict_error() {
    check_has_error(
        r#"
CLASS Base
VAR
    Value: INT;
END_VAR
END_CLASS

CLASS Derived EXTENDS Base
VAR
    Value: INT;
END_VAR
END_CLASS
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_method_conflicts_with_inherited_variable_error() {
    check_has_error(
        r#"
CLASS Base
VAR
    Value: INT;
END_VAR
END_CLASS

CLASS Derived EXTENDS Base
METHOD PUBLIC Value
END_METHOD
END_CLASS
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_dut_extends_inherits_struct_fields() {
    check_no_errors(
        r#"
TYPE BaseEntity : STRUCT
    sID : STRING;
    xCover : INT;
END_STRUCT END_TYPE
TYPE EntityBinSen EXTENDS BaseEntity : STRUCT
    bSen : BOOL;
END_STRUCT END_TYPE
PROGRAM Test
    VAR
        entity : EntityBinSen;
        name : STRING;
        count : INT;
    END_VAR
    name := entity.sID;
    count := entity.xCover;
    entity.bSen := TRUE;
END_PROGRAM
"#,
    );
}

#[test]
fn test_dut_extends_allows_base_assignment_direction() {
    check_no_errors(
        r#"
TYPE BaseEntity : STRUCT
    sID : STRING;
END_STRUCT END_TYPE
TYPE EntityBinSen EXTENDS BaseEntity : STRUCT
    bSen : BOOL;
END_STRUCT END_TYPE
PROGRAM Test
    VAR
        base : BaseEntity;
        derived : EntityBinSen;
    END_VAR
    base := derived;
END_PROGRAM
"#,
    );
}

#[test]
fn test_dut_upcast_assignment_does_not_warn_implicit_conversion() {
    // RED pin 2026-10-28: a derived -> base STRUCT assignment is a
    // well-defined inheritance upcast (base-part copy; types_compatible
    // already accepts it) and must not additionally fire a W005
    // implicit-conversion warning. Measured on the consumer project:
    // 23 such sites (uniform-entity interface architecture).
    let codes = check_warnings(
        r#"
TYPE BaseEntity : STRUCT
    sID : STRING;
END_STRUCT END_TYPE
TYPE EntityBinSen EXTENDS BaseEntity : STRUCT
    bSen : BOOL;
END_STRUCT END_TYPE
PROGRAM Test
    VAR
        base : BaseEntity;
        derived : EntityBinSen;
    END_VAR
    base := derived;
END_PROGRAM
"#,
    );

    assert!(
        !codes.contains(&DiagnosticCode::ImplicitConversion),
        "inheritance upcast must not warn W005: {codes:?}"
    );
}

#[test]
fn test_dut_upcast_call_argument_does_not_warn_implicit_conversion() {
    let codes = check_warnings(
        r#"
TYPE BaseEntity : STRUCT
    sID : STRING;
END_STRUCT END_TYPE
TYPE EntityBinSen EXTENDS BaseEntity : STRUCT
    bSen : BOOL;
END_STRUCT END_TYPE
FUNCTION_BLOCK fbPublisher
METHOD PUBLIC mPublish
VAR_INPUT
    uiIdx : UINT;
    stEntityIn : BaseEntity;
END_VAR
    uiIdx := uiIdx;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM Test
    VAR
        pub : fbPublisher;
        entities : ARRAY[0..1] OF EntityBinSen;
    END_VAR
    pub.mPublish(uiIdx := 0, stEntityIn := entities[0]);
END_PROGRAM
"#,
    );

    assert!(
        !codes.contains(&DiagnosticCode::ImplicitConversion),
        "derived struct passed to a base-typed call parameter must not warn W005: {codes:?}"
    );
}

#[test]
fn test_dut_conversion_without_ancestor_relation_stays_rejected() {
    // The upcast carve-out covers the EXTENDS chain only: two DUTs with no
    // ancestor relation keep the incompatible-assignment error, so the
    // upcast relief cannot mask an accidental lookalike-struct assignment.
    // Sibling DUTs (a shared base, no ancestor line between them) stay
    // rejected too - only the derived -> ancestor direction is accepted.
    let errors = check_errors(
        r#"
TYPE Entity : STRUCT
    sID : STRING;
END_STRUCT END_TYPE
TYPE Reading : STRUCT
    rValue : REAL;
END_STRUCT END_TYPE
PROGRAM Test
    VAR
        entity : Entity;
        reading : Reading;
    END_VAR
    entity := reading;
END_PROGRAM
"#,
    );

    assert!(
        errors.contains(&DiagnosticCode::IncompatibleAssignment),
        "DUTs without an ancestor relation keep the assignment error: {errors:?}"
    );

    let errors = check_errors(
        r#"
TYPE BaseEntity : STRUCT
    sID : STRING;
END_STRUCT END_TYPE
TYPE LeftDut EXTENDS BaseEntity : STRUCT
    lValue : INT;
END_STRUCT END_TYPE
TYPE RightDut EXTENDS BaseEntity : STRUCT
    rValue : REAL;
END_STRUCT END_TYPE
PROGRAM Test
    VAR
        left : LeftDut;
        right : RightDut;
    END_VAR
    left := right;
END_PROGRAM
"#,
    );

    assert!(
        errors.contains(&DiagnosticCode::IncompatibleAssignment),
        "sibling DUTs with no ancestor line between them keep the assignment error: {errors:?}"
    );
}

#[test]
fn test_dut_extends_rejects_base_to_derived_assignment() {
    check_has_error(
        r#"
TYPE BaseEntity : STRUCT
    sID : STRING;
END_STRUCT END_TYPE
TYPE EntityBinSen EXTENDS BaseEntity : STRUCT
    bSen : BOOL;
END_STRUCT END_TYPE
PROGRAM Test
    VAR
        base : BaseEntity;
        derived : EntityBinSen;
    END_VAR
    derived := base;
END_PROGRAM
"#,
        DiagnosticCode::IncompatibleAssignment,
    );
}

#[test]
fn test_dut_extends_across_files() {
    check_no_errors_multi(&[
        r#"
TYPE BaseEntity : STRUCT
    sID : STRING;
END_STRUCT END_TYPE
"#,
        r#"
TYPE EntityBinSen EXTENDS BaseEntity : STRUCT
    bSen : BOOL;
END_STRUCT END_TYPE
PROGRAM Test
    VAR
        entity : EntityBinSen;
        name : STRING;
    END_VAR
    name := entity.sID;
END_PROGRAM
"#,
    ]);
}

#[test]
fn test_dut_extends_rejects_non_struct_base() {
    check_has_error(
        r#"
TYPE Color : (Red, Green);
TYPE Bad EXTENDS Color : STRUCT
    x : INT;
END_STRUCT END_TYPE
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_dut_extends_reports_unknown_base() {
    // An EXTENDS base that names no declared type must be diagnosed, not
    // silently ignored: the derived struct would otherwise inherit from
    // nothing while looking valid to the author.
    check_has_error(
        r#"
TYPE EntityBinSen EXTENDS MissingBase : STRUCT
    bSen : BOOL;
END_STRUCT END_TYPE
"#,
        DiagnosticCode::UndefinedType,
    );
}

#[test]
fn test_dut_extends_rejects_field_shadowing() {
    check_has_error(
        r#"
TYPE BaseEntity : STRUCT
    sID : STRING;
END_STRUCT END_TYPE
TYPE EntityBinSen EXTENDS BaseEntity : STRUCT
    sID : STRING;
END_STRUCT END_TYPE
"#,
        DiagnosticCode::DuplicateDeclaration,
    );
}

#[test]
fn test_dut_extends_rejects_inheritance_cycle() {
    check_has_error(
        r#"
TYPE A EXTENDS B : STRUCT
    x : INT;
END_STRUCT END_TYPE
TYPE B EXTENDS A : STRUCT
    y : INT;
END_STRUCT END_TYPE
"#,
        DiagnosticCode::CyclicDependency,
    );
}

#[test]
fn each_declaration_of_a_type_block_has_its_own_extends_clause_checked() {
    // Specification 02 §3.5.1 declares a derived structure in one `TYPE` block with its base,
    // after it. Each rule applies to the declaration that an `EXTENDS` clause belongs to.
    // Catches: pairing a block's first type name with its first `EXTENDS` clause, which checked
    // the base's declaration in place of the derived one and missed the first two errors, and
    // missed all three once the base was looked up from that first declaration's record.
    let cases = [
        (
            "a derived structure that redeclares an inherited field",
            r#"
TYPE
    BaseEntity : STRUCT
        sID : STRING;
    END_STRUCT;
    EntityBinSen EXTENDS BaseEntity : STRUCT
        sID : STRING;
    END_STRUCT;
END_TYPE
"#,
            DiagnosticCode::DuplicateDeclaration,
        ),
        (
            "an enumeration declared with EXTENDS",
            r#"
TYPE
    BaseEntity : STRUCT
        sID : STRING;
    END_STRUCT;
    Colour EXTENDS BaseEntity : (Red, Green);
END_TYPE
"#,
            DiagnosticCode::InvalidOperation,
        ),
        (
            "a base that names no type",
            r#"
TYPE
    BaseEntity : STRUCT
        sID : STRING;
    END_STRUCT;
    EntityBinSen EXTENDS MissingBase : STRUCT
        bSen : BOOL;
    END_STRUCT;
END_TYPE
"#,
            DiagnosticCode::UndefinedType,
        ),
    ];
    let mut missing = Vec::new();
    for (case, source, expected) in cases {
        let errors = check_errors(source);
        if !errors.contains(&expected) {
            missing.push((case, expected, errors));
        }
    }
    assert!(
        missing.is_empty(),
        "each case whose error is missing, with the errors it got: {missing:?}"
    );
}
