//! SIZEOF of variables and types in a running program, and the operands the build refuses.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use trust_hir::types::POINTER_REFERENCE_HANDLE_SIZE_BYTES;
use trust_runtime::harness::{SourceFile, TestHarness};

#[test]
fn sizeof_variable_and_type_operands_build_and_run() {
    let source = r#"
        TYPE Pair :
        STRUCT
            a : DINT;
            b : BOOL;
        END_STRUCT
        END_TYPE

        PROGRAM Main
        VAR
            x : DINT;
            s : STRING[20];
            ws : WSTRING[3];
            out_x : DINT := DINT#0;
            out_type : DINT := DINT#0;
            out_s : DINT := DINT#0;
            out_ws : DINT := DINT#0;
        END_VAR

        out_x := SIZEOF(x);
        out_type := SIZEOF(Pair);
        out_s := SIZEOF(s);
        out_ws := SIZEOF(ws);
        END_PROGRAM
    "#;

    let mut harness = TestHarness::from_source(source).expect("build harness");
    let cycle = harness.cycle();
    assert!(
        cycle.errors.is_empty(),
        "runtime errors: {:?}",
        cycle.errors
    );
    harness.assert_eq("out_x", 4i32);
    // The DINT at 0 and the BOOL at 4, padded to the DINT's 4 (specification 29 §1).
    harness.assert_eq("out_type", 8i32);
    harness.assert_eq("out_s", 20i32);
    harness.assert_eq("out_ws", 6i32);
}

/// Specification 29 §1, worked from Beckhoff's "Alignment" for TwinCAT 3: `LREAL, DINT, SINT` at
/// 0, 8 and 12 with 3 filler bytes at its end, 16 bytes; `SINT, DINT, LREAL` at 0, 4 and 8, 16;
/// `SINT, LREAL, DINT` at 0, 8 and 16 with 4 filler bytes at its end, 24; `DWORD, LWORD` at 0 and
/// 8, 16. `BOOL, INT` puts the INT at 2, 4 bytes; three `DINT, BOOL` take 8 each, 24; a `BOOL`
/// and then a `DINT, BOOL` put the structure at 4, 12. An array bound of `SIZEOF(ST_Test3)` is the
/// same constant, so the buffer takes 24 bytes. The types keep Beckhoff's names, which no variable
/// shadows (a bare name that is also a variable selects the variable). Wrong behaviour caught: the members' sizes summed
/// (13, 13, 13, 12, 3, 15, 6), a size without its end padding (13 and 20), an alignment capped
/// at 4 (12 for `DWORD, LWORD`), and the constant evaluator and the compiled program disagreeing.
#[test]
fn sizeof_lays_a_structure_out_at_natural_alignment() {
    let source = r#"
        TYPE ST_Test1 :
        STRUCT
            f : LREAL; d : DINT; s : SINT;
        END_STRUCT
        END_TYPE

        TYPE ST_Test2 :
        STRUCT
            s : SINT; d : DINT; f : LREAL;
        END_STRUCT
        END_TYPE

        TYPE ST_Test3 :
        STRUCT
            s : SINT; f : LREAL; d : DINT;
        END_STRUCT
        END_TYPE

        TYPE ST_Sample2 :
        STRUCT
            w : DWORD; l : LWORD;
        END_STRUCT
        END_TYPE

        TYPE ST_Flags :
        STRUCT
            b : BOOL; i : INT;
        END_STRUCT
        END_TYPE

        TYPE ST_Pair :
        STRUCT
            a : DINT; b : BOOL;
        END_STRUCT
        END_TYPE

        TYPE ST_Holder :
        STRUCT
            b : BOOL; p : ST_Pair;
        END_STRUCT
        END_TYPE

        PROGRAM Main
        VAR
            pairs : ARRAY[0..2] OF ST_Pair;
            buffer : ARRAY[1..SIZEOF(ST_Test3)] OF BYTE;
            test1 : DINT := DINT#0;
            test2 : DINT := DINT#0;
            test3 : DINT := DINT#0;
            sample2 : DINT := DINT#0;
            flags : DINT := DINT#0;
            pairBytes : DINT := DINT#0;
            holder : DINT := DINT#0;
            bufferBytes : DINT := DINT#0;
        END_VAR

        test1 := SIZEOF(ST_Test1);
        test2 := SIZEOF(ST_Test2);
        test3 := SIZEOF(ST_Test3);
        sample2 := SIZEOF(ST_Sample2);
        flags := SIZEOF(ST_Flags);
        pairBytes := SIZEOF(pairs);
        holder := SIZEOF(ST_Holder);
        bufferBytes := SIZEOF(buffer);
        END_PROGRAM
    "#;

    let mut harness = TestHarness::from_source(source).expect("build harness");
    let cycle = harness.cycle();
    assert!(
        cycle.errors.is_empty(),
        "runtime errors: {:?}",
        cycle.errors
    );
    for (name, bytes) in [
        ("test1", 16i32),
        ("test2", 16),
        ("test3", 24),
        ("sample2", 16),
        ("flags", 4),
        ("pairBytes", 24),
        ("holder", 12),
        ("bufferBytes", 24),
    ] {
        assert_eq!(
            harness.get_output(name),
            Some(bytes.into()),
            "SIZEOF for {name}"
        );
    }
}

#[test]
fn sizeof_variable_shadows_type_name_and_qualified_type_remains_available() {
    let sources = [
        r#"
        NAMESPACE Demo
        TYPE Packet : LWORD; END_TYPE
        END_NAMESPACE
        "#,
        r#"
        PROGRAM Main
        VAR
            Packet : INT;
            out_var : DINT := DINT#0;
            out_type : DINT := DINT#0;
        END_VAR

        out_var := SIZEOF(Packet);
        out_type := SIZEOF(Demo.Packet);
        END_PROGRAM
        "#,
    ];

    let mut harness = TestHarness::from_sources(&sources).expect("build harness");
    let cycle = harness.cycle();
    assert!(
        cycle.errors.is_empty(),
        "runtime errors: {:?}",
        cycle.errors
    );
    harness.assert_eq("out_var", 2i32);
    harness.assert_eq("out_type", 8i32);
}

#[test]
fn sizeof_works_in_array_bounds_for_variable_operands() {
    let source = r#"
        TYPE Packet :
        STRUCT
            a : DINT;
            b : BOOL;
        END_STRUCT
        END_TYPE

        PROGRAM Main
        VAR
            packet : Packet;
            bytes : ARRAY[0..SIZEOF(packet)-1] OF BYTE;
            out_packet : DINT := DINT#0;
            out_bytes : DINT := DINT#0;
        END_VAR

        out_packet := SIZEOF(packet);
        out_bytes := SIZEOF(bytes);
        END_PROGRAM
    "#;

    let mut harness = TestHarness::from_source(source).expect("build harness");
    let cycle = harness.cycle();
    assert!(
        cycle.errors.is_empty(),
        "runtime errors: {:?}",
        cycle.errors
    );
    // The DINT at 0 and the BOOL at 4, padded to 8 (specification 29 §1), in the constant of the
    // array bound as in the program.
    harness.assert_eq("out_packet", 8i32);
    harness.assert_eq("out_bytes", 8i32);
}

#[test]
fn sizeof_bare_name_prefers_variable_over_top_level_type_name() {
    let source = r#"
        TYPE Packet : LWORD; END_TYPE

        PROGRAM Main
        VAR
            Packet : INT;
            bytes : ARRAY[0..SIZEOF(Packet)-1] OF BYTE;
            out_var : DINT := DINT#0;
            out_bytes : DINT := DINT#0;
        END_VAR

        out_var := SIZEOF(Packet);
        out_bytes := SIZEOF(bytes);
        END_PROGRAM
    "#;

    let mut harness = TestHarness::from_source(source).expect("build harness");
    let cycle = harness.cycle();
    assert!(
        cycle.errors.is_empty(),
        "runtime errors: {:?}",
        cycle.errors
    );
    harness.assert_eq("out_var", 2i32);
    harness.assert_eq("out_bytes", 2i32);
}

#[test]
fn sizeof_pointer_operands_const_fold_in_array_bounds() {
    let source = r#"
        PROGRAM Main
        VAR
            p : POINTER TO INT;
            bytes : ARRAY[0..SIZEOF(p)-1] OF BYTE;
            out_p : DINT := DINT#0;
            out_bytes : DINT := DINT#0;
        END_VAR

        out_p := SIZEOF(p);
        out_bytes := SIZEOF(bytes);
        END_PROGRAM
    "#;

    let expected = i32::try_from(POINTER_REFERENCE_HANDLE_SIZE_BYTES).expect("pointer size fits");
    let mut harness = TestHarness::from_source(source).expect("build harness");
    let cycle = harness.cycle();
    assert!(
        cycle.errors.is_empty(),
        "runtime errors: {:?}",
        cycle.errors
    );
    harness.assert_eq("out_p", expected);
    harness.assert_eq("out_bytes", expected);
}

#[test]
fn sizeof_pointer_and_reference_operands_use_platform_pointer_size() {
    let source = r#"
        PROGRAM Main
        VAR
            p : POINTER TO INT;
            r : REF_TO INT;
            out_p : DINT := DINT#0;
            out_r : DINT := DINT#0;
        END_VAR

        out_p := SIZEOF(p);
        out_r := SIZEOF(r);
        END_PROGRAM
    "#;

    let expected = i32::try_from(POINTER_REFERENCE_HANDLE_SIZE_BYTES).expect("pointer size fits");
    let mut harness = TestHarness::from_source(source).expect("build harness");
    let cycle = harness.cycle();
    assert!(
        cycle.errors.is_empty(),
        "runtime errors: {:?}",
        cycle.errors
    );
    harness.assert_eq("out_p", expected);
    harness.assert_eq("out_r", expected);
}

#[test]
fn sizeof_pointer_contract_matches_platform_word_size() {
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
fn sizeof_rejects_call_operands_during_build() {
    let source = r#"
        FUNCTION Value : DINT
        Value := DINT#1;
        END_FUNCTION

        PROGRAM Main
        VAR out_size : DINT; END_VAR
        out_size := SIZEOF(Value());
        END_PROGRAM
    "#;

    let Err(err) = TestHarness::from_source(source) else {
        panic!("SIZEOF(call) should fail");
    };
    let rendered = err.to_string();
    assert!(rendered.contains("SIZEOF"), "{rendered}");
}

#[test]
fn sizeof_rejects_function_block_instance_operands_during_build() {
    let source = r#"
        FUNCTION_BLOCK Counter
        VAR
            value : DINT;
        END_VAR
        END_FUNCTION_BLOCK

        PROGRAM Main
        VAR
            fb : Counter;
            out_size : DINT;
        END_VAR
        out_size := SIZEOF(fb);
        END_PROGRAM
    "#;

    let Err(err) = TestHarness::from_source(source) else {
        panic!("SIZEOF(fb instance) should fail");
    };
    let rendered = err.to_string();
    assert!(rendered.contains("SIZEOF"), "{rendered}");
}

#[test]
fn sizeof_rejects_unknown_identifiers_during_build() {
    let source = r#"
        PROGRAM Main
        VAR out_size : DINT; END_VAR
        out_size := SIZEOF(DoesNotExist);
        END_PROGRAM
    "#;

    let Err(err) = TestHarness::from_source(source) else {
        panic!("unknown SIZEOF operand should fail");
    };
    let rendered = err.to_string();
    assert!(rendered.contains("SIZEOF"), "{rendered}");
}

#[test]
fn sizeof_complete_program_fixture_supports_variable_and_type_operands() {
    let sources = [
        SourceFile::with_path(
            "types.st",
            include_str!("fixtures/complete_program/types.st"),
        ),
        SourceFile::with_path("lib.st", include_str!("fixtures/complete_program/lib.st")),
        SourceFile::with_path("api.st", include_str!("fixtures/complete_program/api.st")),
        SourceFile::with_path("impl.st", include_str!("fixtures/complete_program/impl.st")),
        SourceFile::with_path("main.st", include_str!("fixtures/complete_program/main.st")),
        SourceFile::with_path(
            "config.st",
            include_str!("fixtures/complete_program/config.st"),
        ),
    ];

    let texts = sources
        .iter()
        .map(|source| source.text.as_str())
        .collect::<Vec<_>>();
    if let Err(error) = TestHarness::from_sources(&texts) {
        panic!("complete program with SIZEOF should compile: {error}");
    }
}
