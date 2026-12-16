use smol_str::SmolStr;
use trust_hir::types::{ReferenceSpelling, StructField, TypeRegistry, UnionVariant};
use trust_hir::{Type, TypeId};

use super::{not_elementary, NotElementary};

/// A member named `name` of the type `type_id`.
fn field(name: &str, type_id: TypeId) -> StructField {
    StructField {
        name: SmolStr::new(name),
        type_id,
        address: None,
        default_initializer: None,
    }
}

/// `name`, a type that names `target`.
fn alias(registry: &mut TypeRegistry, name: &str, target: TypeId) -> TypeId {
    registry.register(
        name,
        Type::Alias {
            name: SmolStr::new(name),
            target,
        },
    )
}

/// Specification 48 RU-63 and specification 44 §5.14: a service writes a variable that holds one
/// value, whose type, through any alias, is elementary (a string, a time and a bit string
/// included), an enumeration or a subrange; it cannot write a structure, a union, an array, a
/// reference (either spelling), a pointer or an interface as one value, and each is told as what it
/// is, also through two aliases. An instance of a function block is no such value: it holds none
/// of its own, which the editor tells apart (specification 25 §12.6). Catches a kind of value that
/// the build refuses taken as one value, an alias not followed to the type that it names, and a
/// kind told as another, whose message would then name the wrong kind.
#[test]
fn a_service_writes_one_value_of_an_elementary_type_an_enumeration_or_a_subrange() {
    let mut registry = TypeRegistry::new();
    let point = registry.register_struct(
        "Point",
        vec![field("x", TypeId::REAL), field("y", TypeId::REAL)],
    );
    let word_or_bytes = registry.register_union(
        "WordOrBytes",
        vec![UnionVariant {
            name: SmolStr::new("w"),
            type_id: TypeId::WORD,
            address: None,
            default_initializer: None,
        }],
    );
    let levels = registry.register_array(TypeId::REAL, vec![(1, 3)]);
    let ref_to = registry.register_reference(TypeId::INT, ReferenceSpelling::RefTo);
    let reference_to = registry.register_reference(TypeId::INT, ReferenceSpelling::ReferenceTo);
    let pointer = registry.register_pointer(TypeId::INT);
    let drive = registry.register(
        "IDrive",
        Type::Interface {
            name: SmolStr::new("IDrive"),
        },
    );
    let pump = registry.register(
        "Pump",
        Type::FunctionBlock {
            name: SmolStr::new("Pump"),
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
    let label = registry.register_string_with_length(20);
    let speed = alias(&mut registry, "Speed", TypeId::REAL);
    let place = alias(&mut registry, "Place", point);
    let spot = alias(&mut registry, "Spot", place);

    for (type_id, expected) in [
        (TypeId::BOOL, None),
        (TypeId::INT, None),
        (TypeId::LREAL, None),
        (TypeId::WORD, None),
        (TypeId::TIME, None),
        (TypeId::STRING, None),
        (TypeId::WCHAR, None),
        (label, None),
        (mode, None),
        (percent, None),
        (speed, None),
        (pump, None),
        (point, Some(NotElementary::Structure)),
        (word_or_bytes, Some(NotElementary::Union)),
        (levels, Some(NotElementary::Array)),
        (ref_to, Some(NotElementary::Reference)),
        (reference_to, Some(NotElementary::Reference)),
        (pointer, Some(NotElementary::Pointer)),
        (drive, Some(NotElementary::Interface)),
        (place, Some(NotElementary::Structure)),
        (spot, Some(NotElementary::Structure)),
    ] {
        assert_eq!(
            not_elementary(&registry, type_id),
            expected,
            "{:?}",
            registry.get(type_id)
        );
    }
}
