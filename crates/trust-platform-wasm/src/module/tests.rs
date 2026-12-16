//! Specification 44 NX-18: a program's module, assembled here from the WebAssembly binary format,
//! independent of truST's code generator, checked before any of it runs.

use super::{inspect, placement, region_bytes, Layout, Placement};

const START_OR_OWN_MEMORY: &str =
    "the module has a start function, or a memory or table of its own";

fn section(id: u8, payload: &[u8]) -> Vec<u8> {
    let mut section = vec![id, u8::try_from(payload.len()).unwrap()];
    section.extend_from_slice(payload);
    section
}

/// A module of one function of type `(argument) -> i32` exported as `export`, that imports the
/// instance's memory and `__memory_base` and asks for 32 bytes of data aligned to 2^3 and 2 table
/// slots aligned to 2^0; `before_code` (a start section) and `after_code` (a data section) take
/// their places in the binary format's order.
fn module(argument: u8, export: &str, before_code: &[Vec<u8>], after_code: &[Vec<u8>]) -> Vec<u8> {
    exporting(argument, &[export], before_code, after_code)
}

/// [`module`] with its one function exported under each name of `exports`.
fn exporting(
    argument: u8,
    exports: &[&str],
    before_code: &[Vec<u8>],
    after_code: &[Vec<u8>],
) -> Vec<u8> {
    let mut module = b"\0asm\x01\0\0\0".to_vec();
    module.extend(section(0, b"\x08dylink.0\x01\x04\x20\x03\x02\x00"));
    module.extend(section(1, &[1, 0x60, 1, argument, 1, 0x7f]));
    module.extend(section(
        2,
        b"\x02\x03env\x06memory\x02\x00\x00\x03env\x0d__memory_base\x03\x7f\x00",
    ));
    module.extend(section(3, &[1, 0]));
    let mut section_bytes = vec![u8::try_from(exports.len()).unwrap()];
    for export in exports {
        section_bytes.push(u8::try_from(export.len()).unwrap());
        section_bytes.extend_from_slice(export.as_bytes());
        section_bytes.extend([0, 0]);
    }
    module.extend(section(7, &section_bytes));
    for extra in before_code {
        module.extend(extra);
    }
    module.extend(section(10, &[1, 4, 0, 0x41, 0, 0x0b]));
    for extra in after_code {
        module.extend(extra);
    }
    module
}

fn valid(bytes: &[u8]) {
    wasmparser::Validator::new()
        .validate_all(bytes)
        .expect("the test's module is valid WebAssembly");
}

#[test]
fn the_layout_is_the_modules_dylink_sizes_with_alignments_as_powers_of_two() {
    // Catches `dylink.0`'s alignment exponent 3 taken as 3 bytes: the data would then be placed off
    // its 8-byte alignment.
    let bytes = module(0x7f, "trust_entry_0", &[], &[]);
    valid(&bytes);
    assert_eq!(
        inspect(&bytes, 1),
        Ok(Layout {
            data: 32,
            alignment: 8,
            table: 2,
            table_alignment: 1,
        })
    );
}

#[test]
fn an_entry_of_another_type_and_a_missing_extra_or_misnamed_entry_are_refused() {
    // Catches an entry the kernel would call with the wrong argument (an `i64`), an image entry the
    // module does not give, an export past the image's entries, and `trust_entry_00` taken as entry
    // 0, which would bind two exports to one entry.
    let wide = module(0x7e, "trust_entry_0", &[], &[]);
    valid(&wide);
    assert_eq!(
        inspect(&wide, 1).unwrap_err(),
        "the module's trust_entry_0 is not one function of type (i32) -> i32"
    );
    let one = module(0x7f, "trust_entry_0", &[], &[]);
    assert_eq!(
        inspect(&one, 2).unwrap_err(),
        "the module does not export trust_entry_1"
    );
    assert_eq!(
        inspect(&module(0x7f, "trust_entry_1", &[], &[]), 1).unwrap_err(),
        "the module exports trust_entry_1, beyond the image's entries"
    );
    assert_eq!(
        inspect(&module(0x7f, "trust_entry_00", &[], &[]), 1).unwrap_err(),
        "the module exports trust_entry_00"
    );
}

#[test]
fn the_builds_other_symbols_beside_the_entries_are_not_entries() {
    // Specification 44 §4.4: the build exports its own entry symbols (`trust_entry_p0`,
    // `trust_entry_cold`, `trust_entry_warm`) beside `trust_entry_<i>`. Catches a check that takes
    // them for misnamed entries, which refused every program the build writes.
    let built = exporting(
        0x7f,
        &[
            "trust_entry_0",
            "trust_entry_p0",
            "trust_entry_cold",
            "trust_entry_warm",
        ],
        &[],
        &[],
    );
    valid(&built);
    assert!(inspect(&built, 1).is_ok(), "{:?}", inspect(&built, 1));
}

#[test]
fn a_module_that_needs_a_loader_to_run_its_relocations_or_constructors_is_refused() {
    // Specification 44 NX-18 rule 2: a dynamic loader calls these after it instantiates a module,
    // and no host does. Catches a module whose data pointers would stay unrelocated, or whose
    // constructors would never run, and that would then run with wrong values.
    for name in ["__wasm_apply_data_relocs", "__wasm_call_ctors"] {
        let needs_a_loader = exporting(0x7f, &["trust_entry_0", name], &[], &[]);
        valid(&needs_a_loader);
        assert_eq!(
            inspect(&needs_a_loader, 1).unwrap_err(),
            format!("the module exports {name}, which no host runs")
        );
    }
}

#[test]
fn a_start_function_or_a_memory_of_its_own_is_refused_before_it_runs() {
    // Catches a module whose start function the host would run as it instantiates it, before the
    // runtime decided to load it, and one that keeps its own memory, out of the runtime's sight.
    let start = module(0x7f, "trust_entry_0", &[section(8, &[0])], &[]);
    assert_eq!(inspect(&start, 1).unwrap_err(), START_OR_OWN_MEMORY);
    let mut own_memory = b"\0asm\x01\0\0\0".to_vec();
    own_memory.extend(section(5, &[1, 0, 1]));
    assert_eq!(inspect(&own_memory, 0).unwrap_err(), START_OR_OWN_MEMORY);
}

#[test]
fn a_data_segment_lies_inside_the_modules_own_allocation() {
    // Catches a candidate of an online change whose data the host would write over the running
    // program's: all three modules are valid WebAssembly, and only the first keeps its segment
    // inside the 32 bytes it declared from its imported `__memory_base` (global 0).
    let cases: [(u8, u8, Result<(), &str>); 3] = [
        (0x23, 32, Ok(())),
        (
            0x23,
            33,
            Err("a segment of the module lies outside the module's allocation"),
        ),
        (
            0x41,
            1,
            Err("a segment of the module does not start at the module's own base"),
        ),
    ];
    for (operator, length, expected) in cases {
        let mut data = vec![1, 0, operator, 0, 0x0b, length];
        data.resize(6 + usize::from(length), 0xff);
        let bytes = module(0x7f, "trust_entry_0", &[], &[section(11, &data)]);
        valid(&bytes);
        assert_eq!(
            inspect(&bytes, 1).map(|_| ()),
            expected.map_err(String::from),
            "{operator:#x} {length}"
        );
    }
}

#[test]
fn an_import_the_runtime_does_not_give_is_refused() {
    // Catches a module that would call a host function of its own choosing, outside the kernel
    // interface.
    let mut bytes = b"\0asm\x01\0\0\0".to_vec();
    bytes.extend(section(1, &[1, 0x60, 0, 0]));
    bytes.extend(section(2, b"\x01\x03env\x05abort\x00\x00"));
    valid(&bytes);
    assert_eq!(
        inspect(&bytes, 0).unwrap_err(),
        "the module imports env.abort, which the runtime does not give"
    );
}

#[test]
fn the_data_is_aligned_to_at_least_16_bytes_with_the_stack_above_it() {
    // Catches data placed at the module's own smaller alignment (8) where the kernel's context
    // needs 16, and a stack top that is not above the data and the whole stack.
    let small = Layout {
        data: 32,
        alignment: 8,
        table: 0,
        table_alignment: 1,
    };
    assert_eq!(
        placement(1, &small, 64),
        Some(Placement {
            data: 16,
            stack_top: 112,
        })
    );
    let wide = Layout {
        alignment: 64,
        ..small
    };
    assert_eq!(
        placement(1, &wide, 64),
        Some(Placement {
            data: 64,
            stack_top: 160,
        })
    );
    // 64 + 15 + 15 + 32 and 64 + 63 + 15 + 32: from any start, the placement fits.
    assert_eq!(region_bytes(&small, 64), Some(126));
    assert_eq!(region_bytes(&wide, 64), Some(174));
    for layout in [small, wide] {
        let region = region_bytes(&layout, 64).unwrap();
        for start in 0..128 {
            let placed = placement(start, &layout, 64).unwrap();
            assert!(placed.stack_top <= start + region, "{layout:?} {start}");
        }
    }
    assert_eq!(placement(usize::MAX - 8, &small, 64), None);
}
