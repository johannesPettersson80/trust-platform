//! The shape of a declared type, each expected shape worked out by hand from the type table that
//! specification 44 §5.8 describes: what `type_shape` reads from a compiled program's image for a
//! variable of the type.

use smol_str::SmolStr;
use trust_hir::types::TypeRegistry;
use trust_hir::{Type, TypeId};
use trust_runtime_core::native::image::type_kind;
use trust_runtime_core::native::memory::TypeShape;

use super::declared_shape;

/// Text of `capacity` characters, a `WSTRING`'s when `wide`.
fn text(wide: bool, capacity: u32) -> Option<TypeShape> {
    Some(TypeShape::Text { wide, capacity })
}

/// Each type as Structured Text writes it, with its shape: an elementary type by its kind; `STRING`
/// with the default length of 80 characters (`docs/IEC_DECISIONS.md` 2026-10-17), `STRING[255]`
/// with 255 whatever text a variable holds, `WSTRING[10]` as wide text; an alias of `STRING[20]` as
/// the text that it names; `Mode`, an enumeration of `INT` values, with the 2 bytes of an `INT`; a
/// subrange of `INT` by the `INT`; arrays with their element's shape and their declared bounds, an
/// array of arrays too; a structure and a function block as another type. Catches a declared length
/// lost to the default, an alias not followed, an enumeration sized other than its base, and an
/// array's bounds or element taken from anything but the declaration.
#[test]
fn a_declared_type_has_the_shape_that_the_program_gives_it() {
    let mut registry = TypeRegistry::new();
    let long_text = registry.register_string_with_length(255);
    let short_text = registry.register_string_with_length(20);
    let wide_text = registry.register("WSTRING[10]", Type::WString { max_len: Some(10) });
    let label = registry.register(
        "Label",
        Type::Alias {
            name: SmolStr::new("Label"),
            target: short_text,
        },
    );
    let mode = registry.register_enum(
        "Mode",
        TypeId::INT,
        vec![(SmolStr::new("Off"), 0), (SmolStr::new("On"), 1)],
    );
    let percent = registry.register(
        "Percent",
        Type::Subrange {
            base: TypeId::INT,
            lower: 0,
            upper: 100,
        },
    );
    let names = registry.register_array(short_text, vec![(1, 2)]);
    let grid = registry.register_array(TypeId::DINT, vec![(0, 1), (1, 2)]);
    let counts = registry.register_array(TypeId::INT, vec![(1, 3)]);
    let rows = registry.register_array(counts, vec![(1, 2)]);
    let pair = registry.register_struct("Pair", Vec::new());
    let pump = registry.register(
        "Pump",
        Type::FunctionBlock {
            name: SmolStr::new("Pump"),
        },
    );
    let array = |element: Option<TypeShape>, dimensions: Vec<(i64, i64)>| {
        Some(TypeShape::Array {
            element: Box::new(element.expect("an element")),
            dimensions,
        })
    };
    let int = Some(TypeShape::Elementary(type_kind::INT));
    let cases = [
        (
            "BOOL",
            TypeId::BOOL,
            Some(TypeShape::Elementary(type_kind::BOOL)),
        ),
        ("INT", TypeId::INT, int.clone()),
        (
            "LREAL",
            TypeId::LREAL,
            Some(TypeShape::Elementary(type_kind::LREAL)),
        ),
        (
            "TIME",
            TypeId::TIME,
            Some(TypeShape::Elementary(type_kind::TIME)),
        ),
        (
            "CHAR",
            TypeId::CHAR,
            Some(TypeShape::Elementary(type_kind::CHAR)),
        ),
        ("STRING", TypeId::STRING, text(false, 80)),
        ("STRING[255]", long_text, text(false, 255)),
        ("WSTRING[10]", wide_text, text(true, 10)),
        ("Label, a STRING[20]", label, text(false, 20)),
        (
            "Mode, an enumeration of INT",
            mode,
            Some(TypeShape::Enumeration {
                name: SmolStr::new("Mode"),
                size: 2,
            }),
        ),
        (
            "Percent, an INT (0..100)",
            percent,
            Some(TypeShape::Subrange(type_kind::INT)),
        ),
        (
            "ARRAY[1..2] OF STRING[20]",
            names,
            array(text(false, 20), vec![(1, 2)]),
        ),
        (
            "ARRAY[0..1, 1..2] OF DINT",
            grid,
            array(
                Some(TypeShape::Elementary(type_kind::DINT)),
                vec![(0, 1), (1, 2)],
            ),
        ),
        (
            "ARRAY[1..2] OF ARRAY[1..3] OF INT",
            rows,
            array(array(int, vec![(1, 3)]), vec![(1, 2)]),
        ),
        ("Pair, a structure", pair, Some(TypeShape::Other)),
        ("Pump, a function block", pump, Some(TypeShape::Other)),
    ];
    let wrong: Vec<String> = cases
        .iter()
        .filter(|(_, type_id, shape)| declared_shape(&registry, *type_id) != *shape)
        .map(|(written, type_id, _)| {
            format!("{written}: {:?}", declared_shape(&registry, *type_id))
        })
        .collect();
    assert_eq!(wrong, Vec::<String>::new(), "the types shaped otherwise");
}

/// A type that a program cannot lay out has no shape, and asking for one ends: an array of no
/// elements, `ARRAY[2..1] OF INT`, which the compiler refuses, and an alias of an alias of itself,
/// which a program being written can declare. Catches a shape given to a type that no compiled
/// program holds, and one followed without end.
#[test]
fn a_type_that_no_program_lays_out_has_no_shape() {
    let mut registry = TypeRegistry::new();
    let empty = registry.register_array(TypeId::INT, vec![(2, 1)]);
    let first = registry.reserve("First");
    let second = registry.register(
        "Second",
        Type::Alias {
            name: SmolStr::new("Second"),
            target: first,
        },
    );
    registry.replace(
        first,
        Type::Alias {
            name: SmolStr::new("First"),
            target: second,
        },
    );
    assert_eq!(declared_shape(&registry, empty), None, "ARRAY[2..1] OF INT");
    assert_eq!(declared_shape(&registry, first), None, "an alias of itself");
}
