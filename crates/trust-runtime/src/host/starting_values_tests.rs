//! Which declared types the OPC UA and ADS servers publish, read through their own rules: the OPC
//! UA server's from the starting value of a variable of each, the ADS server's from the declared
//! type, each expected value read from specification 11's lists ("OPC UA server surface, security,
//! and cold start" and "ADS server runtime publication and lifecycle").

use smol_str::SmolStr;
use trust_hir::types::{ReferenceSpelling, StructField, TypeRegistry, UnionVariant};
use trust_hir::{Type, TypeId};

use super::{starting_value, value_count, whole_starting_value};
use crate::value::Value;

/// Whether the OPC UA server publishes a variable of `type_id`: its projection keeps the value.
fn opcua_publishes(registry: &TypeRegistry, type_id: TypeId) -> bool {
    starting_value(registry, type_id)
        .as_ref()
        .and_then(crate::opcua::map_iec_value)
        .is_some()
}

/// Whether the ADS server publishes a global of `type_id`: its declared type, the shape that the
/// compiled program gives it, has a descriptor at the default limit of 4,096 characters of a
/// `STRING`.
fn ads_publishes(registry: &TypeRegistry, type_id: TypeId) -> bool {
    crate::native::declared_shape(registry, type_id).is_some_and(|shape| {
        crate::ads::server::descriptor_for_shape(
            &shape,
            crate::ads::server::DEFAULT_ADS_SERVER_MAX_STRING_BYTES,
        )
        .is_some()
    })
}

/// A field of a structure, of type `type_id`.
fn field(name: &str, type_id: TypeId) -> StructField {
    StructField {
        name: SmolStr::new(name),
        type_id,
        address: None,
        default_initializer: None,
    }
}

/// For each type as Structured Text writes it: whether the OPC UA server publishes a variable of
/// it, and whether the ADS server publishes a global of it. The OPC UA server takes `BOOL`, the
/// integers and bit strings, `REAL`, `LREAL`, the four character types and an enum, also a type
/// of named values, which it exports by its value's name, and nothing else. The ADS server takes
/// `BOOL`, the integers and bit strings, `REAL`, `LREAL`, a `STRING` of at most 4,096 characters
/// and an array of one of them, but no `WSTRING`, `CHAR`, `WCHAR`, enum or array of arrays. Neither
/// takes a time or date value, a structure, a reference or an instance. Catches a type of named
/// values taken as its base integer (as the default value is, so that the ADS server would seem to
/// publish it), an array that the ADS server would seem not to publish, a derived type not
/// followed to the type that it names, and a `STRING` published by the text that it holds rather
/// than by its declared length.
#[test]
fn each_server_publishes_the_types_that_specification_11_names() {
    let mut registry = TypeRegistry::new();
    let mode = registry.register_enum(
        "Mode",
        TypeId::INT,
        vec![(SmolStr::new("Off"), 0), (SmolStr::new("On"), 1)],
    );
    let level = registry.register_named_value_type(
        "Level",
        TypeId::INT,
        vec![(SmolStr::new("Low"), 1), (SmolStr::new("High"), 2)],
    );
    let speed = registry.register(
        "Speed",
        Type::Alias {
            name: SmolStr::new("Speed"),
            target: TypeId::REAL,
        },
    );
    let percent = registry.register(
        "Percent",
        Type::Subrange {
            base: TypeId::INT,
            lower: 0,
            upper: 100,
        },
    );
    let short_text = registry.register_string_with_length(20);
    let long_text = registry.register_string_with_length(5000);
    let counts = registry.register_array(TypeId::INT, vec![(1, 3)]);
    let texts = registry.register_array(TypeId::STRING, vec![(0, 1)]);
    let grid = registry.register_array(TypeId::DINT, vec![(0, 1), (1, 2)]);
    let rows = registry.register_array(counts, vec![(1, 2)]);
    let modes = registry.register_array(mode, vec![(1, 2)]);
    let wide_texts = registry.register_array(TypeId::WSTRING, vec![(1, 2)]);
    let pair = registry.register_struct("Pair", vec![field("A", TypeId::INT)]);
    let reference = registry.register_reference(TypeId::INT, ReferenceSpelling::RefTo);
    let pump = registry.register(
        "Pump",
        Type::FunctionBlock {
            name: SmolStr::new("Pump"),
        },
    );
    let cases = [
        ("BOOL", TypeId::BOOL, true, true),
        ("SINT", TypeId::SINT, true, true),
        ("INT", TypeId::INT, true, true),
        ("DINT", TypeId::DINT, true, true),
        ("LINT", TypeId::LINT, true, true),
        ("USINT", TypeId::USINT, true, true),
        ("UINT", TypeId::UINT, true, true),
        ("UDINT", TypeId::UDINT, true, true),
        ("ULINT", TypeId::ULINT, true, true),
        ("BYTE", TypeId::BYTE, true, true),
        ("WORD", TypeId::WORD, true, true),
        ("DWORD", TypeId::DWORD, true, true),
        ("LWORD", TypeId::LWORD, true, true),
        ("REAL", TypeId::REAL, true, true),
        ("LREAL", TypeId::LREAL, true, true),
        ("STRING", TypeId::STRING, true, true),
        ("STRING[20]", short_text, true, true),
        ("STRING[5000]", long_text, true, false),
        ("WSTRING", TypeId::WSTRING, true, false),
        ("CHAR", TypeId::CHAR, true, false),
        ("WCHAR", TypeId::WCHAR, true, false),
        ("TIME", TypeId::TIME, false, false),
        ("LTIME", TypeId::LTIME, false, false),
        ("DATE", TypeId::DATE, false, false),
        ("LDATE", TypeId::LDATE, false, false),
        ("TOD", TypeId::TOD, false, false),
        ("LTOD", TypeId::LTOD, false, false),
        ("DT", TypeId::DT, false, false),
        ("LDT", TypeId::LDT, false, false),
        ("Mode, an enum", mode, true, false),
        ("Level, a type of named values", level, true, false),
        ("Speed, a REAL", speed, true, true),
        ("Percent, an INT (0..100)", percent, true, true),
        ("ARRAY[1..3] OF INT", counts, false, true),
        ("ARRAY[0..1] OF STRING", texts, false, true),
        ("ARRAY[0..1, 1..2] OF DINT", grid, false, true),
        ("ARRAY[1..2] OF ARRAY[1..3] OF INT", rows, false, false),
        ("ARRAY[1..2] OF Mode", modes, false, false),
        ("ARRAY[1..2] OF WSTRING", wide_texts, false, false),
        ("Pair, a structure", pair, false, false),
        ("REF_TO INT", reference, false, false),
        ("Pump, a function block", pump, false, false),
    ];
    let wrong: Vec<String> = cases
        .iter()
        .filter(|(_, type_id, opcua, ads)| {
            opcua_publishes(&registry, *type_id) != *opcua
                || ads_publishes(&registry, *type_id) != *ads
        })
        .map(|(written, type_id, ..)| {
            format!(
                "{written}: OPC UA {}, ADS {}",
                opcua_publishes(&registry, *type_id),
                ads_publishes(&registry, *type_id)
            )
        })
        .collect();
    assert_eq!(wrong, Vec::<String>::new(), "the types published otherwise");
}

/// A type that holds itself, which a program being written can declare, has no starting value, and
/// asking for one ends: an alias of an alias of itself, a structure with a member of its own type,
/// and one with an array of its own type. A structure with a reference to its own type holds a
/// value. Catches a starting value that follows such a type without end, which overflows the
/// language server's stack as it lists what an `expose` pattern of `runtime.toml` matches.
#[test]
fn a_type_that_holds_itself_has_no_starting_value() {
    let mut registry = TypeRegistry::new();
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
    let node = registry.reserve("Node");
    registry.replace(
        node,
        Type::Struct {
            name: SmolStr::new("Node"),
            fields: vec![field("Next", node)],
        },
    );
    let chain = registry.reserve("Chain");
    let links = registry.register_array(chain, vec![(1, 2)]);
    registry.replace(
        chain,
        Type::Struct {
            name: SmolStr::new("Chain"),
            fields: vec![field("Links", links)],
        },
    );
    let linked = registry.reserve("Linked");
    let next = registry.register_reference(linked, ReferenceSpelling::RefTo);
    registry.replace(
        linked,
        Type::Struct {
            name: SmolStr::new("Linked"),
            fields: vec![field("Count", TypeId::INT), field("Next", next)],
        },
    );
    assert!(starting_value(&registry, first).is_none(), "First");
    assert!(starting_value(&registry, node).is_none(), "Node");
    assert!(starting_value(&registry, chain).is_none(), "Chain");
    assert!(starting_value(&registry, links).is_none(), "ARRAY OF Chain");
    assert!(starting_value(&registry, linked).is_some(), "Linked");
}

/// A structure and a union hold each member's starting value, and an array within them one
/// element in each dimension, which stands for its elements, as an array of its own does: within
/// `Frame`, `Data : ARRAY[0..999] OF BYTE` holds the one element `Data[0]` and `Length` its `INT`,
/// and within the union `Overlay`, `Raw : ARRAY[0..999] OF BYTE` holds `Raw[0]`. Catches an array
/// built whole within a structure or a union, for which a large array, or a bound mistyped as one,
/// would leave the language server without memory as it lists what an `expose` pattern matches.
#[test]
fn an_array_within_a_structure_holds_one_element_in_each_dimension() {
    let mut registry = TypeRegistry::new();
    let bytes = registry.register_array(TypeId::BYTE, vec![(0, 999)]);
    let frame = registry.register_struct(
        "Frame",
        vec![field("Length", TypeId::INT), field("Data", bytes)],
    );
    let overlay = registry.register(
        "Overlay",
        Type::Union {
            name: SmolStr::new("Overlay"),
            variants: vec![UnionVariant {
                name: SmolStr::new("Raw"),
                type_id: bytes,
                address: None,
                default_initializer: None,
            }],
        },
    );
    let one = |value: Option<&Value>| {
        let Some(Value::Array(array)) = value else {
            panic!("an array's starting value: {value:?}");
        };
        (array.elements().to_vec(), array.dimensions().to_vec())
    };
    let Some(Value::Struct(frame)) = starting_value(&registry, frame) else {
        panic!("a structure's starting value");
    };
    assert_eq!(frame.field("Length"), Some(&Value::Int(0)));
    assert_eq!(
        one(frame.field("Data")),
        (vec![Value::Byte(0)], vec![(0, 0)])
    );
    let Some(Value::Struct(overlay)) = starting_value(&registry, overlay) else {
        panic!("a union's starting value");
    };
    assert_eq!(
        one(overlay.field("Raw")),
        (vec![Value::Byte(0)], vec![(0, 0)])
    );
}

/// A whole starting value holds every element of an array, each its element type's starting
/// value, under the array's declared bounds, within a structure too: `ARRAY[1..2, 0..1] OF INT`
/// holds four `INT`s, and `Frame`'s `Data : ARRAY[0..2] OF BYTE` its three `BYTE`s. Catches an
/// array whose one element stands for the rest, whose other elements the historian would then not
/// name (specification 11).
#[test]
fn a_whole_starting_value_holds_every_element() {
    let mut registry = TypeRegistry::new();
    let grid = registry.register_array(TypeId::INT, vec![(1, 2), (0, 1)]);
    let bytes = registry.register_array(TypeId::BYTE, vec![(0, 2)]);
    let frame = registry.register_struct("Frame", vec![field("Data", bytes)]);
    let Some(Value::Array(grid)) = whole_starting_value(&registry, grid) else {
        panic!("an array's whole starting value");
    };
    assert_eq!(
        grid.elements(),
        &[Value::Int(0), Value::Int(0), Value::Int(0), Value::Int(0)]
    );
    assert_eq!(grid.dimensions(), &[(1, 2), (0, 1)]);
    let Some(Value::Struct(frame)) = whole_starting_value(&registry, frame) else {
        panic!("a structure's whole starting value");
    };
    let Some(Value::Array(data)) = frame.field("Data") else {
        panic!("an array's whole starting value within a structure");
    };
    assert_eq!(
        data.elements(),
        &[Value::Byte(0), Value::Byte(0), Value::Byte(0)]
    );
}

/// The values of a whole starting value are counted before it is built: one for an `INT`, four for
/// `ARRAY[1..2, 0..1] OF INT`, five for `Pair`, a structure of that array and a `DINT`, fifteen for
/// `ARRAY[1..3] OF Pair`, none for an instance of a function block, which holds no value of its
/// own, and as many as can be counted for `Node`, which holds itself. Each element of an array
/// counts one at least: `Empty`, a structure without members, holds no value, yet
/// `ARRAY[1..200000] OF Empty` counts 200,000, `ARRAY[1..4] OF ARRAY[1..0] OF INT` four and
/// `ARRAY[1..3] OF Pump` three, an instance each. Catches an array, or a structure, counted as one
/// value, an instance counted as one, a type that holds itself counted without end, and an array
/// whose elements hold no value counted as none, which passes a limit and is then built element by
/// element.
#[test]
fn the_values_of_a_whole_starting_value_are_counted() {
    let mut registry = TypeRegistry::new();
    let grid = registry.register_array(TypeId::INT, vec![(1, 2), (0, 1)]);
    let pair = registry.register_struct(
        "Pair",
        vec![field("Left", grid), field("Count", TypeId::DINT)],
    );
    let pairs = registry.register_array(pair, vec![(1, 3)]);
    let pump = registry.register(
        "Pump",
        Type::FunctionBlock {
            name: SmolStr::new("Pump"),
        },
    );
    let node = registry.reserve("Node");
    registry.replace(
        node,
        Type::Struct {
            name: SmolStr::new("Node"),
            fields: vec![field("Next", node)],
        },
    );
    assert_eq!(value_count(&registry, TypeId::INT), 1);
    assert_eq!(value_count(&registry, grid), 4);
    assert_eq!(value_count(&registry, pair), 5);
    assert_eq!(value_count(&registry, pairs), 15);
    assert_eq!(value_count(&registry, pump), 0);
    assert_eq!(value_count(&registry, node), u64::MAX);
    let empty = registry.register_struct("Empty", Vec::new());
    let empties = registry.register_array(empty, vec![(1, 200_000)]);
    let hollow = registry.register_array(TypeId::INT, vec![(1, 0)]);
    let hollows = registry.register_array(hollow, vec![(1, 4)]);
    let pumps = registry.register_array(pump, vec![(1, 3)]);
    assert_eq!(value_count(&registry, empty), 0);
    assert_eq!(value_count(&registry, empties), 200_000);
    assert_eq!(value_count(&registry, hollow), 0);
    assert_eq!(value_count(&registry, hollows), 4);
    assert_eq!(value_count(&registry, pumps), 3);
}
