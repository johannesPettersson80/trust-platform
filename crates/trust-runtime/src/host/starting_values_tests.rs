//! Which declared types the OPC UA and ADS servers publish, read through their own rules from the
//! starting value of a variable of each, each expected value read from specification 11's lists
//! ("OPC UA server surface, security, and cold start" and "ADS server runtime publication and
//! lifecycle").

use smol_str::SmolStr;
use trust_hir::types::{ReferenceSpelling, StructField, TypeRegistry};
use trust_hir::{Type, TypeId};

use super::starting_value;

/// Whether the OPC UA server publishes a variable of `type_id`: its projection keeps the value.
fn opcua_publishes(registry: &TypeRegistry, type_id: TypeId) -> bool {
    starting_value(registry, type_id)
        .as_ref()
        .and_then(crate::opcua::map_iec_value)
        .is_some()
}

/// Whether the ADS server publishes a global of `type_id`: the value has a descriptor, at the
/// default limit on a text's bytes, which sizes a `STRING` symbol and publishes one at any limit.
fn ads_publishes(registry: &TypeRegistry, type_id: TypeId) -> bool {
    starting_value(registry, type_id)
        .is_some_and(|value| crate::ads::server::descriptor_for_value(&value, 1024).is_some())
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
/// `BOOL`, the integers and bit strings, `REAL`, `LREAL`, `STRING` and an array of one of them, but
/// no `WSTRING`, `CHAR`, `WCHAR` or enum. Neither takes a time or date value, a structure, a
/// reference or an instance. Catches a type of named values taken as its base integer (as the
/// default value is, so that the ADS server would seem to publish it), an array that the ADS server
/// would seem not to publish, and a derived type not followed to the type that it names.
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
    let counts = registry.register_array(TypeId::INT, vec![(1, 3)]);
    let texts = registry.register_array(TypeId::STRING, vec![(0, 1)]);
    let grid = registry.register_array(TypeId::DINT, vec![(0, 1), (1, 2)]);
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
