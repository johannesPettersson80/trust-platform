#[cfg(feature = "hir")]
use trust_hir::types::TypeRegistry;
const POINTER_REFERENCE_HANDLE_SIZE_BYTES: u64 = core::mem::size_of::<usize>() as u64;
#[cfg(feature = "hir")]
use trust_hir::{Type, TypeId};

use crate::value::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeOfError {
    UnknownType,
    UnsupportedType,
    Overflow,
}

#[cfg(feature = "hir")]
pub fn size_of_type(type_id: TypeId, registry: &TypeRegistry) -> Result<u64, SizeOfError> {
    size_of_type_in(type_id, registry, POINTER_REFERENCE_HANDLE_SIZE_BYTES)
}

/// The bytes `SIZEOF` gives for `type_id` in a program built for a target whose references and
/// pointers take `pointer_bytes` (specification 29 §1): as [`size_of_type`], with the address
/// width of the target the program runs on rather than of the computer that builds it.
#[cfg(feature = "hir")]
pub fn size_of_type_for_target(
    type_id: TypeId,
    registry: &TypeRegistry,
    pointer_bytes: u64,
) -> Result<u64, SizeOfError> {
    size_of_type_in(type_id, registry, pointer_bytes)
}

#[cfg(feature = "hir")]
fn size_of_type_in(
    type_id: TypeId,
    registry: &TypeRegistry,
    pointer_bytes: u64,
) -> Result<u64, SizeOfError> {
    let size_of = |type_id| size_of_type_in(type_id, registry, pointer_bytes);
    let ty = registry.get(type_id).ok_or(SizeOfError::UnknownType)?;
    match ty {
        Type::Alias { target, .. } => size_of(*target),
        Type::Subrange { base, .. } => size_of(*base),
        Type::Enum { base, .. } => size_of(*base),
        Type::Array {
            element,
            dimensions,
        } => {
            if dimensions
                .iter()
                .any(|(lower, upper)| *lower == 0 && *upper == i64::MAX)
            {
                return Err(SizeOfError::UnsupportedType);
            }
            let element_size = size_of(*element)?;
            let len = array_len_bits(dimensions).ok_or(SizeOfError::UnsupportedType)?;
            element_size.checked_mul(len).ok_or(SizeOfError::Overflow)
        }
        Type::Struct { fields, .. } => {
            if fields.iter().any(|field| field.address.is_some()) {
                let mut end = 0u64;
                for field in fields {
                    let address = field
                        .address
                        .as_deref()
                        .ok_or(SizeOfError::UnsupportedType)?;
                    let suffix = address
                        .strip_prefix('%')
                        .ok_or(SizeOfError::UnsupportedType)?;
                    let address = crate::io_address::IoAddress::parse(
                        &alloc::format!("%M{suffix}").to_ascii_uppercase(),
                    )
                    .map_err(|_| SizeOfError::UnsupportedType)?;
                    if address.wildcard || address.path.len() != 1 {
                        return Err(SizeOfError::UnsupportedType);
                    }
                    let boolean = hir_is_bool(field.type_id, registry)?;
                    if address.bit != 0 && !boolean {
                        return Err(SizeOfError::UnsupportedType);
                    }
                    let size = size_of(field.type_id)?;
                    let width = if boolean {
                        1
                    } else {
                        size.checked_mul(8).ok_or(SizeOfError::Overflow)?
                    };
                    let offset = u64::from(address.byte)
                        .checked_mul(8)
                        .and_then(|offset| offset.checked_add(u64::from(address.bit)))
                        .ok_or(SizeOfError::Overflow)?;
                    end = end.max(offset.checked_add(width).ok_or(SizeOfError::Overflow)?);
                }
                return Ok(end.div_ceil(8));
            }
            // A packed structure is laid out by its pack mode (specification 02 §3.5.2), and any
            // other at natural alignment, its padding included (specification 29 §1).
            let mode = registry
                .struct_pack(type_id)
                .unwrap_or(trust_hir::types::NATURAL_PACK_MODE);
            let mut members = alloc::vec::Vec::with_capacity(fields.len());
            for field in fields {
                members.push((
                    size_of(field.type_id)?,
                    alignment_in(field.type_id, registry, pointer_bytes, 0)?,
                ));
            }
            trust_hir::types::packed_layout(&members, mode)
                .map(|layout| layout.size)
                .ok_or(SizeOfError::Overflow)
        }
        Type::Union { variants, .. } => {
            let mut max = 0u64;
            for variant in variants {
                let size = size_of(variant.type_id)?;
                max = max.max(size);
            }
            Ok(max)
        }
        Type::String { max_len } => max_len.map(u64::from).ok_or(SizeOfError::UnsupportedType),
        Type::WString { max_len } => max_len
            .map(|len| u64::from(len) * 2)
            .ok_or(SizeOfError::UnsupportedType),
        Type::Reference { .. } | Type::Pointer { .. } => Ok(pointer_bytes),
        // Every temporal type occupies eight bytes, on every platform.
        Type::Time
        | Type::Date
        | Type::Tod
        | Type::Dt
        | Type::LTime
        | Type::LDate
        | Type::LTod
        | Type::Ldt => Ok(8),
        _ => {
            let bits = ty.bit_size().ok_or(SizeOfError::UnsupportedType)?;
            Ok(u64::from(bits.div_ceil(8)))
        }
    }
}

/// The alignment a member of type `type_id` keeps in a structure (specification 02 §3.5.2,
/// specification 29 §1): an elementary value's size, 1 for a `STRING`, 2 for a `WSTRING`,
/// `pointer_bytes` for a reference or a pointer, an array's element's, a structure's largest member
/// alignment, at most its own pack mode's, and 1 for a `STRUCT OVERLAP`.
#[cfg(feature = "hir")]
fn alignment_in(
    type_id: TypeId,
    registry: &TypeRegistry,
    pointer_bytes: u64,
    depth: usize,
) -> Result<u64, SizeOfError> {
    if depth > 128 {
        return Err(SizeOfError::UnsupportedType);
    }
    let alignment = |type_id| alignment_in(type_id, registry, pointer_bytes, depth + 1);
    match registry.get(type_id).ok_or(SizeOfError::UnknownType)? {
        Type::Alias { target, .. } => alignment(*target),
        Type::Subrange { base, .. } | Type::Enum { base, .. } => alignment(*base),
        Type::Array { element, .. } => alignment(*element),
        // An overlap is held as the bytes of its backing, where its members' relative addresses
        // place them, so it lies at the next byte wherever it is held (specification 29 §1;
        // specification 34 MEM-12).
        Type::Struct { .. } if registry.is_overlapping_struct_type(type_id) => Ok(1),
        Type::Struct { fields, .. } => {
            let mut align = 1;
            for field in fields {
                align = align.max(alignment(field.type_id)?);
            }
            Ok(match registry.struct_pack(type_id) {
                Some(mode) => align.min(trust_hir::types::pack_alignment(mode)),
                None => align,
            })
        }
        Type::Union { variants, .. } => {
            let mut align = 1;
            for variant in variants {
                align = align.max(alignment(variant.type_id)?);
            }
            Ok(align)
        }
        Type::String { .. } => Ok(1),
        Type::WString { .. } => Ok(2),
        _ => size_of_type_in(type_id, registry, pointer_bytes),
    }
}

#[cfg(feature = "hir")]
fn hir_is_bool(mut ty: TypeId, registry: &TypeRegistry) -> Result<bool, SizeOfError> {
    for _ in 0..128 {
        match registry.get(ty).ok_or(SizeOfError::UnknownType)? {
            Type::Alias { target, .. } => ty = *target,
            Type::Bool => return Ok(true),
            _ => return Ok(false),
        }
    }
    Err(SizeOfError::UnsupportedType)
}

#[cfg(feature = "hir")]
pub fn size_of_value(registry: &TypeRegistry, value: &Value) -> Result<u64, SizeOfError> {
    layout_of_value(
        value,
        &mut |name| {
            let type_id = registry.lookup(name).ok_or(SizeOfError::UnsupportedType)?;
            size_of_type(type_id, registry)
        },
        // A structure or a union that the registry knows takes its type's size and alignment:
        // its pack mode, its relative addresses and a union's largest variant decide them, as
        // `SIZEOF` of its type counts them (specification 29 §1).
        &mut |name| {
            let Some(type_id) = registry.lookup(name) else {
                return Ok(None);
            };
            match registry.get(type_id) {
                Some(Type::Struct { .. } | Type::Union { .. }) => Ok(Some((
                    size_of_type(type_id, registry)?,
                    alignment_in(type_id, registry, POINTER_REFERENCE_HANDLE_SIZE_BYTES, 0)?,
                ))),
                _ => Ok(None),
            }
        },
        &mut |_| Ok(()),
        0,
    )
    .map(|(size, _)| size)
}

/// Shared runtime-value traversal; enum storage size comes from immutable type metadata.
/// The visitor permits the portable execution context to charge traversal work. Without a type
/// registry, every structure lays its fields out at natural alignment: a packed structure's pack
/// mode, a structure's relative addresses and a union's variants need [`size_of_value`].
pub fn size_of_value_with<E: From<SizeOfError>>(
    value: &Value,
    enum_size: &mut impl FnMut(&str) -> Result<u64, E>,
    visit: &mut impl FnMut(usize) -> Result<(), E>,
) -> Result<u64, E> {
    layout_of_value(value, enum_size, &mut |_| Ok(None), visit, 0).map(|(size, _)| size)
}

impl From<SizeOfError> for crate::error::RuntimeError {
    fn from(error: SizeOfError) -> Self {
        match error {
            SizeOfError::Overflow => Self::Overflow,
            SizeOfError::UnknownType | SizeOfError::UnsupportedType => Self::TypeMismatch,
        }
    }
}

/// The traversal behind `size_of_value` and `size_of_value_with`: a value's size and the alignment
/// at which a structure holding it lays it out, its elementary size, 1 for a `STRING` and 2 for a
/// `WSTRING`. `structure_layout` supplies the size and the alignment of a structure or a union by
/// its type; without one, a structure lays its fields out at natural alignment (specification 29
/// §1).
fn layout_of_value<E: From<SizeOfError>>(
    value: &Value,
    enum_size: &mut impl FnMut(&str) -> Result<u64, E>,
    structure_layout: &mut impl FnMut(&str) -> Result<Option<(u64, u64)>, E>,
    visit: &mut impl FnMut(usize) -> Result<(), E>,
    depth: usize,
) -> Result<(u64, u64), E> {
    if depth >= 128 {
        return Err(SizeOfError::UnsupportedType.into());
    }
    visit(1)?;
    let size = match value {
        Value::Bool(_) => 1,
        Value::SInt(_) | Value::USInt(_) | Value::Byte(_) | Value::Char(_) => 1,
        Value::Int(_) | Value::UInt(_) | Value::Word(_) | Value::WChar(_) => 2,
        Value::DInt(_) | Value::UDInt(_) | Value::DWord(_) | Value::Real(_) => 4,
        Value::LInt(_) | Value::ULInt(_) | Value::LWord(_) | Value::LReal(_) => 8,
        // Every temporal type occupies eight bytes, on every platform.
        Value::Time(_)
        | Value::Date(_)
        | Value::Tod(_)
        | Value::Dt(_)
        | Value::LTime(_)
        | Value::LDate(_)
        | Value::LTod(_)
        | Value::Ldt(_) => 8,
        // A text occupies its UTF-8 bytes (STRING) or two bytes per UTF-16 code unit (WSTRING),
        // the units of its capacity (docs/IEC_DECISIONS.md 2026-10-17).
        Value::String(value) => {
            visit(value.len())?;
            return Ok((value.len() as u64, 1));
        }
        Value::WString(value) => {
            visit(value.len())?;
            return Ok(((value.encode_utf16().count() as u64) * 2, 2));
        }
        Value::Array(array) => {
            let (element_size, align) = match array.elements().first() {
                Some(value) => {
                    layout_of_value(value, enum_size, structure_layout, visit, depth + 1)?
                }
                None => (0, 1),
            };
            visit(array.dimensions().len())?;
            let len = array_len_bits(array.dimensions()).ok_or(SizeOfError::UnsupportedType)?;
            let size = element_size.checked_mul(len).ok_or(SizeOfError::Overflow)?;
            return Ok((size, align));
        }
        Value::Struct(struct_value) => {
            let mut end = 0u64;
            let mut align = 1u64;
            for value in struct_value.fields().values() {
                let (size, field_align) =
                    layout_of_value(value, enum_size, structure_layout, visit, depth + 1)?;
                end = end
                    .checked_next_multiple_of(field_align)
                    .and_then(|at| at.checked_add(size))
                    .ok_or(SizeOfError::Overflow)?;
                align = align.max(field_align);
            }
            return match structure_layout(struct_value.type_name())? {
                Some(layout) => Ok(layout),
                None => Ok((
                    end.checked_next_multiple_of(align)
                        .ok_or(SizeOfError::Overflow)?,
                    align,
                )),
            };
        }
        Value::Enum(enum_value) => enum_size(enum_value.type_name().as_str())?,
        Value::Reference(_) => POINTER_REFERENCE_HANDLE_SIZE_BYTES,
        Value::Instance(_) => u64::try_from(core::mem::size_of::<crate::memory::InstanceId>())
            .map_err(|_| SizeOfError::Overflow)?,
        Value::Null => return Err(SizeOfError::UnsupportedType.into()),
    };
    // An elementary value, an enumeration, a reference or an instance aligns at its size.
    Ok((size, size.max(1)))
}

fn array_len_bits(dimensions: &[(i64, i64)]) -> Option<u64> {
    let mut total: i128 = 1;
    for (lower, upper) in dimensions {
        let len = i128::from(*upper) - i128::from(*lower) + 1;
        if len <= 0 {
            return None;
        }
        total = total.checked_mul(len)?;
    }
    u64::try_from(total).ok()
}

#[cfg(all(test, feature = "hir"))]
mod tests {
    use super::{array_len_bits, size_of_type, size_of_value, SizeOfError};
    use crate::value::{ArrayValue, Duration, StructValue, Value};
    use alloc::{boxed::Box, sync::Arc, vec};
    use smol_str::SmolStr;
    use trust_hir::types::{
        StructField, TypeRegistry, UnionVariant, POINTER_REFERENCE_HANDLE_SIZE_BYTES,
    };
    #[cfg(feature = "hir")]
    use trust_hir::{ReferenceSpelling, Type, TypeId};

    #[test]
    fn string_value_size_counts_utf8_bytes_and_utf16_code_units() {
        // "Ä" is two UTF-8 bytes and one UTF-16 code unit; "🙂" four bytes and two units.
        let registry = TypeRegistry::default();
        assert_eq!(
            size_of_value(&registry, &Value::String("ÄB".into())).unwrap(),
            3
        );
        assert_eq!(
            size_of_value(&registry, &Value::WString("ÄB".into())).unwrap(),
            4
        );
        assert_eq!(
            size_of_value(&registry, &Value::String("🙂".into())).unwrap(),
            4
        );
        assert_eq!(
            size_of_value(&registry, &Value::WString("🙂".into())).unwrap(),
            4
        );
    }

    /// Specification 29 §1: a structure without `pack_mode` lies at natural alignment, as TwinCAT 3
    /// aligns it (Beckhoff Information System, "Alignment"): `LREAL, DINT, SINT` at 0, 8 and 12,
    /// padded to 16; `SINT, LREAL, DINT` at 0, 8 and 16, padded to 24; `DINT, BOOL` padded from 5
    /// to 8, so three of them take 24; a `BOOL` and then that structure at 4, 12 bytes; packed by
    /// 1, that structure and then a `BYTE` at 8, 9 bytes. A value of each shape has the same size,
    /// and a `STRING` holding 'ab' takes its 2 bytes at alignment 1, so an `INT` after it lies at 2,
    /// 4 bytes. Catches the members' sizes summed (13, 13, 5, 15, 6), a size without its end
    /// padding (13, 20, 5), a nested structure aligned at 1 (9 for the `BOOL` and the structure),
    /// and values summed while types pad.
    #[test]
    fn a_structure_lies_at_natural_alignment_by_type_and_by_value() {
        fn structure(registry: &mut TypeRegistry, name: &str, fields: &[(&str, TypeId)]) -> TypeId {
            let fields = fields
                .iter()
                .map(|(name, type_id)| StructField {
                    name: (*name).into(),
                    type_id: *type_id,
                    address: None,
                    default_initializer: None,
                })
                .collect();
            registry.register_struct(name, fields)
        }
        fn value(name: &str, fields: vec::Vec<(&str, Value)>) -> Value {
            let fields = fields
                .into_iter()
                .map(|(name, value)| (SmolStr::new(name), value))
                .collect();
            Value::Struct(Arc::new(StructValue::from_canonical_parts(
                name.into(),
                fields,
            )))
        }

        let mut registry = TypeRegistry::new();
        let (lreal, dint, sint) = (TypeId::LREAL, TypeId::DINT, TypeId::SINT);
        let first = structure(
            &mut registry,
            "Test1",
            &[("f", lreal), ("d", dint), ("s", sint)],
        );
        let third = structure(
            &mut registry,
            "Test3",
            &[("s", sint), ("f", lreal), ("d", dint)],
        );
        let pair = structure(&mut registry, "Pair", &[("d", dint), ("b", TypeId::BOOL)]);
        let pairs = registry.register_array(pair, vec![(0, 2)]);
        let holder = structure(&mut registry, "Holder", &[("b", TypeId::BOOL), ("p", pair)]);
        let packed = structure(
            &mut registry,
            "Packed",
            &[("p", pair), ("last", TypeId::BYTE)],
        );
        registry.register_struct_pack(packed, 1);
        for (type_id, expected) in [
            (first, 16),
            (third, 24),
            (pair, 8),
            (pairs, 24),
            (holder, 12),
            (packed, 9),
        ] {
            assert_eq!(
                size_of_type(type_id, &registry),
                Ok(expected),
                "{type_id:?}"
            );
        }

        let pair_value = value(
            "Pair",
            vec![("d", Value::DInt(1)), ("b", Value::Bool(true))],
        );
        for (value, expected) in [
            (
                value(
                    "Test1",
                    vec![
                        ("f", Value::LReal(1.0)),
                        ("d", Value::DInt(2)),
                        ("s", Value::SInt(3)),
                    ],
                ),
                16,
            ),
            (
                value(
                    "Test3",
                    vec![
                        ("s", Value::SInt(3)),
                        ("f", Value::LReal(1.0)),
                        ("d", Value::DInt(2)),
                    ],
                ),
                24,
            ),
            (pair_value.clone(), 8),
            (
                value("Holder", vec![("b", Value::Bool(false)), ("p", pair_value)]),
                12,
            ),
            (
                value(
                    "Text",
                    vec![("s", Value::String("ab".into())), ("i", Value::Int(4))],
                ),
                4,
            ),
        ] {
            assert_eq!(size_of_value(&registry, &value), Ok(expected), "{value:?}");
        }
    }

    /// Specification 29 §1: a structure or a union that the registry knows has one size, by its
    /// type and by the value a program holds for it, whatever lays it out. Worked by hand, P being
    /// the address width:
    /// - `Packed` {p : Pair (DINT, BOOL: 8, aligned at 4); last : BYTE}, pack mode 1: 8 + 1 = 9;
    /// - `Packed2` {b : BYTE; p : Pair}, pack mode 2: Pair aligned at 2 lies at 2, so 10;
    /// - `Late` {b : BYTE; inner : Inner (BOOL, DINT: 8, aligned at 4)}: inner at 4, so 12;
    /// - `WithArray` {b : BOOL; a : ARRAY[0..1] OF DINT (8, aligned at 4)}: a at 4, so 12;
    /// - `WithWide` {b : BYTE; w : WSTRING[2] (4, aligned at 2)}: w at 2, so 6;
    /// - `WithReference` {b : BOOL; r : REF_TO INT (P, aligned at P)}: r at P, so 2P;
    /// - `WithEnum` {b : BYTE; e : Color (INT: 2)}: e at 2, so 4;
    /// - `Choice`, a union of INT and LREAL: its largest variant, 8, aligned at 8;
    /// - `WithUnion` {b : BYTE; u : Choice}: u at 8, so 16.
    ///
    /// Catches a value laid out from its fields alone, which pads a packed structure at natural
    /// alignment (12 for `Packed`) and lays a union's variants end to end (16 for `Choice`); a
    /// nested structure aligned by its first member (9 for `Late`); an array aligned by its whole
    /// size (16 for `WithArray`); a `WSTRING` aligned at 1 (5) or by its size (8); and an outer
    /// pack mode that does not cap a member's alignment (12 for `Packed2`).
    #[test]
    fn a_registered_structure_or_union_has_one_size_by_type_and_by_value() {
        use crate::value::{default_value_for_type_id, DateTimeProfile};
        fn field(name: &str, type_id: TypeId) -> StructField {
            StructField {
                name: name.into(),
                type_id,
                address: None,
                default_initializer: None,
            }
        }
        fn variant(name: &str, type_id: TypeId) -> UnionVariant {
            UnionVariant {
                name: name.into(),
                type_id,
                address: None,
                default_initializer: None,
            }
        }

        let mut registry = TypeRegistry::new();
        let (byte, bool, dint) = (TypeId::BYTE, TypeId::BOOL, TypeId::DINT);
        let pair = registry.register_struct("Pair", vec![field("d", dint), field("b", bool)]);
        let packed =
            registry.register_struct("Packed", vec![field("p", pair), field("last", byte)]);
        registry.register_struct_pack(packed, 1);
        let packed2 = registry.register_struct("Packed2", vec![field("b", byte), field("p", pair)]);
        registry.register_struct_pack(packed2, 2);
        let inner = registry.register_struct("Inner", vec![field("f", bool), field("d", dint)]);
        let late = registry.register_struct("Late", vec![field("b", byte), field("inner", inner)]);
        let dints = registry.register_array(dint, vec![(0, 1)]);
        let with_array =
            registry.register_struct("WithArray", vec![field("b", bool), field("a", dints)]);
        let wide = registry.register_wstring_with_length(2);
        let with_wide =
            registry.register_struct("WithWide", vec![field("b", byte), field("w", wide)]);
        let reference = registry.register_reference(TypeId::INT, ReferenceSpelling::RefTo);
        let with_reference = registry.register_struct(
            "WithReference",
            vec![field("b", bool), field("r", reference)],
        );
        let color = registry.register_enum("Color", TypeId::INT, vec![("Red".into(), 0)]);
        let with_enum =
            registry.register_struct("WithEnum", vec![field("b", byte), field("e", color)]);
        let choice = registry.register_union(
            "Choice",
            vec![variant("count", TypeId::INT), variant("big", TypeId::LREAL)],
        );
        let with_union =
            registry.register_struct("WithUnion", vec![field("b", byte), field("u", choice)]);

        let address = POINTER_REFERENCE_HANDLE_SIZE_BYTES;
        let profile = DateTimeProfile::default();
        for (name, type_id, expected) in [
            ("Packed", packed, 9),
            ("Packed2", packed2, 10),
            ("Late", late, 12),
            ("WithArray", with_array, 12),
            ("WithWide", with_wide, 6),
            ("WithReference", with_reference, 2 * address),
            ("WithEnum", with_enum, 4),
            ("Choice", choice, 8),
            ("WithUnion", with_union, 16),
        ] {
            assert_eq!(
                size_of_type(type_id, &registry),
                Ok(expected),
                "{name} by type"
            );
            let value = default_value_for_type_id(type_id, &registry, &profile).expect(name);
            assert_eq!(
                size_of_value(&registry, &value),
                Ok(expected),
                "{name} by value"
            );
        }
    }

    #[test]
    fn source_metadata_and_dynamic_values_agree_on_relative_extent() {
        let mut registry = TypeRegistry::new();
        let structure = registry.register_struct(
            "LocatedTime",
            vec![
                StructField {
                    name: "bit".into(),
                    type_id: TypeId::BOOL,
                    address: Some("%x0.3".into()),
                    default_initializer: None,
                },
                StructField {
                    name: "time".into(),
                    type_id: TypeId::TIME,
                    address: Some("%l8".into()),
                    default_initializer: None,
                },
            ],
        );
        let array = registry.register_array(structure, vec![(2, 4)]);
        let value = Value::Struct(Arc::new(StructValue::from_canonical_parts(
            "LocatedTime".into(),
            [
                ("bit".into(), Value::Bool(false)),
                ("time".into(), Value::Time(Duration::from_nanos(i64::MIN))),
            ]
            .into_iter()
            .collect(),
        )));
        let expected = 16;
        assert_eq!(size_of_type(structure, &registry), Ok(expected));
        assert_eq!(size_of_value(&registry, &value), Ok(expected));
        assert_eq!(size_of_type(array, &registry), Ok(expected * 3));
    }

    #[test]
    fn sizeof_contract_covers_declared_and_runtime_shapes_and_rejections() {
        let mut registry = TypeRegistry::new();

        for (type_id, expected) in [
            (TypeId::BOOL, 1),
            (TypeId::INT, 2),
            (TypeId::DINT, 4),
            (TypeId::LREAL, 8),
            (TypeId::TIME, 8),
            (TypeId::LDT, 8),
        ] {
            assert_eq!(size_of_type(type_id, &registry), Ok(expected));
        }

        let string = registry.register_string_with_length(13);
        let wstring = registry.register_wstring_with_length(13);
        let array = registry.register_array(TypeId::INT, vec![(1, 2), (-1, 0)]);
        let structure = registry.register_struct(
            "SizedStruct",
            vec![
                StructField {
                    name: "a".into(),
                    type_id: TypeId::INT,
                    address: None,
                    default_initializer: None,
                },
                StructField {
                    name: "b".into(),
                    type_id: TypeId::LREAL,
                    address: None,
                    default_initializer: None,
                },
            ],
        );
        let union = registry.register_union(
            "SizedUnion",
            vec![
                UnionVariant {
                    name: "small".into(),
                    type_id: TypeId::INT,
                    address: None,
                    default_initializer: None,
                },
                UnionVariant {
                    name: "large".into(),
                    type_id: TypeId::LREAL,
                    address: None,
                    default_initializer: None,
                },
            ],
        );
        let enumeration =
            registry.register_enum("SizedEnum", TypeId::INT, vec![("Zero".into(), 0)]);
        let subrange = registry.register(
            "SizedSubrange",
            Type::Subrange {
                base: TypeId::DINT,
                lower: -10,
                upper: 10,
            },
        );
        let alias = registry.register(
            "SizedAlias",
            Type::Alias {
                name: "SizedAlias".into(),
                target: TypeId::LINT,
            },
        );
        let reference = registry.register_reference(TypeId::INT, ReferenceSpelling::RefTo);
        let pointer = registry.register_pointer(TypeId::INT);

        for (type_id, expected) in [
            (string, 13),
            (wstring, 26),
            (array, 8),
            // The INT at 0 and the LREAL at 8 (specification 29 §1).
            (structure, 16),
            (union, 8),
            (enumeration, 2),
            (subrange, 4),
            (alias, 8),
            (reference, POINTER_REFERENCE_HANDLE_SIZE_BYTES),
            (pointer, POINTER_REFERENCE_HANDLE_SIZE_BYTES),
        ] {
            assert_eq!(size_of_type(type_id, &registry), Ok(expected));
        }

        let wildcard = registry.register_array(TypeId::INT, vec![(0, i64::MAX)]);
        let reversed = registry.register_array(TypeId::INT, vec![(1, 0)]);
        let overflowing = registry.register_array(TypeId::LREAL, vec![(i64::MIN, 0)]);
        // A STRING without a length is STRING[80]; only a hand-built type has none.
        assert_eq!(size_of_type(TypeId::STRING, &registry), Ok(80));
        assert_eq!(size_of_type(TypeId::WSTRING, &registry), Ok(160));
        let no_length = registry.register("NoLength", Type::String { max_len: None });
        assert_eq!(
            size_of_type(no_length, &registry),
            Err(SizeOfError::UnsupportedType)
        );
        assert_eq!(
            size_of_type(wildcard, &registry),
            Err(SizeOfError::UnsupportedType)
        );
        assert_eq!(
            size_of_type(reversed, &registry),
            Err(SizeOfError::UnsupportedType)
        );
        assert_eq!(
            size_of_type(overflowing, &registry),
            Err(SizeOfError::Overflow)
        );
        assert_eq!(
            size_of_type(TypeId(900_001), &registry),
            Err(SizeOfError::UnknownType)
        );

        assert_eq!(array_len_bits(&[(1, 2), (-1, 0)]), Some(4));
        assert_eq!(array_len_bits(&[(1, 0)]), None);
        assert_eq!(array_len_bits(&[(i64::MIN, i64::MAX)]), None);

        let array_value = Value::Array(Box::new(ArrayValue::from_canonical_parts(
            vec![Value::Int(1), Value::Int(2)],
            vec![(0, 1)],
        )));
        let struct_value = Value::Struct(Arc::new(StructValue::from_canonical_parts(
            SmolStr::new("RuntimeShape"),
            [
                (SmolStr::new("a"), Value::Int(1)),
                (SmolStr::new("b"), Value::LReal(2.0)),
            ]
            .into_iter()
            .collect(),
        )));
        for (value, expected) in [
            (Value::Bool(false), 1),
            (Value::DInt(1), 4),
            (Value::LReal(1.0), 8),
            (Value::String("ÄB".into()), 3),
            (Value::WString("ÄB".into()), 4),
            (array_value, 4),
            (struct_value, 16),
            (Value::Reference(None), POINTER_REFERENCE_HANDLE_SIZE_BYTES),
        ] {
            assert_eq!(size_of_value(&registry, &value), Ok(expected), "{value:?}");
        }
        assert_eq!(
            size_of_value(&registry, &Value::Null),
            Err(SizeOfError::UnsupportedType)
        );
    }

    #[test]
    fn lreal_array_of_two_pow_twenty_nine_elements_has_the_same_size_on_every_target() {
        // 2^29 LREAL elements occupy 2^32 bytes, one more than a 32-bit usize holds. Sizes are
        // computed in u64, so a 32-bit target (the i686 lane) reports the exact extent instead
        // of wrapping to zero.
        let mut registry = TypeRegistry::new();
        let array = registry.register_array(TypeId::LREAL, vec![(0, (1_i64 << 29) - 1)]);
        assert_eq!(size_of_type(array, &registry), Ok(4_294_967_296));
    }
}
