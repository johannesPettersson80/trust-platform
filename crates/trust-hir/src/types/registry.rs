use rustc_hash::{FxHashMap, FxHashSet};
use smol_str::SmolStr;

use super::defs::{ArrayDimensionExt, ReferenceSpelling, StructField, Type, TypeId, UnionVariant};
use super::strings::DEFAULT_STRING_LENGTH;
use crate::symbols::EnumValueResolution;

/// Type registry for managing all types.
#[derive(Debug, Clone, Default)]
pub struct TypeRegistry {
    /// All types indexed by ID.
    types: FxHashMap<TypeId, Type>,
    /// Name to type ID lookup.
    names: FxHashMap<SmolStr, TypeId>,
    /// Explicit-base named integer value types.
    named_value_types: FxHashSet<TypeId>,
    /// Enumerations declared `{attribute 'to_string'}`, whose values `TO_STRING` writes as their
    /// names under the CODESYS rules (specification 07 §2.7).
    named_text_types: FxHashSet<TypeId>,
    /// IEC `STRUCT OVERLAP` types with shared addressed storage.
    overlapping_struct_types: FxHashSet<TypeId>,
    /// The pack modes of structures declared with `{attribute 'pack_mode'}`.
    struct_packs: FxHashMap<TypeId, u8>,
    /// Next type ID to assign.
    next_id: u32,
}

impl TypeRegistry {
    /// Snapshot declaration types without lowering executable code. Type identities are
    /// preserved so structures, aliases and recursive references remain in one ID domain.
    pub(crate) fn declaration_snapshot(
        types: FxHashMap<TypeId, Type>,
        names: FxHashMap<SmolStr, TypeId>,
        named_value_types: FxHashSet<TypeId>,
        named_text_types: FxHashSet<TypeId>,
        overlapping_struct_types: FxHashSet<TypeId>,
        struct_packs: FxHashMap<TypeId, u8>,
    ) -> Self {
        let next_id = types
            .keys()
            .map(|id| id.0)
            .max()
            .unwrap_or(TypeId::USER_TYPES_START - 1)
            + 1;
        Self {
            types,
            names,
            named_value_types,
            named_text_types,
            overlapping_struct_types,
            struct_packs,
            next_id,
        }
    }

    /// Creates a new type registry with built-in types.
    #[must_use]
    pub fn new() -> Self {
        let mut registry = Self {
            types: FxHashMap::default(),
            names: FxHashMap::default(),
            named_value_types: FxHashSet::default(),
            named_text_types: FxHashSet::default(),
            overlapping_struct_types: FxHashSet::default(),
            struct_packs: FxHashMap::default(),
            next_id: TypeId::USER_TYPES_START,
        };

        registry.register_builtin_types();

        registry
    }

    pub(super) fn register_builtin(&mut self, id: TypeId, name: &str, ty: Type) {
        self.types.insert(id, ty);
        self.names.insert(SmolStr::new(name), id);
    }

    /// Registers a new type and returns its ID.
    pub fn register(&mut self, name: impl Into<SmolStr>, ty: Type) -> TypeId {
        let id = TypeId(self.next_id);
        self.next_id += 1;

        let name = name.into();
        self.insert_name(name, id);
        self.types.insert(id, ty);

        id
    }

    /// Reserves a named user type ID before the full type body is available.
    ///
    /// This is used by lowerers that need to resolve self-referential reference
    /// fields such as `Node.next : REF_TO Node` while the `Node` struct body is
    /// still being lowered.
    pub fn reserve(&mut self, name: impl Into<SmolStr>) -> TypeId {
        let id = TypeId(self.next_id);
        self.next_id += 1;

        self.insert_name(name.into(), id);
        self.types.insert(id, Type::Unknown);
        id
    }

    /// Replaces a previously reserved user type body.
    pub fn replace(&mut self, id: TypeId, ty: Type) {
        self.types.insert(id, ty);
    }

    fn insert_name(&mut self, name: SmolStr, id: TypeId) {
        self.names.insert(name.clone(), id);
        let upper = name.as_str().to_ascii_uppercase();
        if upper != name {
            self.names.insert(SmolStr::new(upper), id);
        }
    }

    /// Registers a struct type with fields.
    pub fn register_struct(
        &mut self,
        name: impl Into<SmolStr>,
        fields: Vec<StructField>,
    ) -> TypeId {
        let name = name.into();
        self.register(name.clone(), Type::Struct { name, fields })
    }

    /// Registers a union type with variants.
    pub fn register_union(
        &mut self,
        name: impl Into<SmolStr>,
        variants: Vec<UnionVariant>,
    ) -> TypeId {
        let name = name.into();
        self.register(name.clone(), Type::Union { name, variants })
    }

    /// Registers an enum type with values.
    pub fn register_enum(
        &mut self,
        name: impl Into<SmolStr>,
        base: TypeId,
        values: Vec<(SmolStr, i64)>,
    ) -> TypeId {
        let name = name.into();
        self.register(name.clone(), Type::Enum { name, base, values })
    }

    /// Registers an explicit-base named integer value type.
    pub fn register_named_value_type(
        &mut self,
        name: impl Into<SmolStr>,
        base: TypeId,
        values: Vec<(SmolStr, i64)>,
    ) -> TypeId {
        let type_id = self.register_enum(name, base, values);
        self.named_value_types.insert(type_id);
        type_id
    }

    /// Marks a pre-reserved type ID as an explicit-base named integer value type.
    pub fn mark_named_value_type(&mut self, type_id: TypeId) {
        self.named_value_types.insert(type_id);
    }

    /// Returns whether the type is an explicit-base named integer value type.
    #[must_use]
    pub fn is_named_value_type(&self, type_id: TypeId) -> bool {
        self.named_value_types.contains(&type_id)
    }

    /// Marks an enumeration as declared `{attribute 'to_string'}` (specification 07 §2.7).
    pub fn mark_named_text_type(&mut self, type_id: TypeId) {
        self.named_text_types.insert(type_id);
    }

    /// Returns whether the enumeration is declared `{attribute 'to_string'}`, so that `TO_STRING`
    /// writes its values as their names under the CODESYS rules.
    #[must_use]
    pub fn is_named_text_type(&self, type_id: TypeId) -> bool {
        self.named_text_types.contains(&type_id)
    }

    /// Marks a structured type as an IEC `STRUCT OVERLAP` declaration.
    pub fn register_overlapping_struct_type(&mut self, type_id: TypeId) {
        self.overlapping_struct_types.insert(type_id);
    }

    /// Returns whether the type is an IEC `STRUCT OVERLAP` declaration.
    #[must_use]
    pub fn is_overlapping_struct_type(&self, type_id: TypeId) -> bool {
        self.overlapping_struct_types.contains(&type_id)
    }

    /// Records the pack mode of a structure declared with `{attribute 'pack_mode'}`
    /// (specification 02 §3.5.2).
    pub fn register_struct_pack(&mut self, type_id: TypeId, mode: u8) {
        self.struct_packs.insert(type_id, mode);
    }

    /// The pack mode of a structure declared with `{attribute 'pack_mode'}`.
    #[must_use]
    pub fn struct_pack(&self, type_id: TypeId) -> Option<u8> {
        self.struct_packs.get(&type_id).copied()
    }

    /// Registers an array type.
    pub fn register_array(&mut self, element: TypeId, dimensions: Vec<(i64, i64)>) -> TypeId {
        // Generate a unique name for the array type
        let elem_name = self.type_name(element).unwrap_or_else(|| "?".into());
        let dims_str: Vec<String> = dimensions
            .iter()
            .map(ArrayDimensionExt::display_bounds)
            .collect();
        let name = format!("ARRAY[{}] OF {}", dims_str.join(", "), elem_name);
        self.register(
            name,
            Type::Array {
                element,
                dimensions,
            },
        )
    }

    /// Registers a STRING type with a specific length. The default length is the built-in
    /// `STRING` itself, so `STRING[80]` and `STRING` are one type.
    pub fn register_string_with_length(&mut self, max_len: u32) -> TypeId {
        if max_len == DEFAULT_STRING_LENGTH {
            return TypeId::STRING;
        }
        let name = format!("STRING[{}]", max_len);
        self.register(
            name,
            Type::String {
                max_len: Some(max_len),
            },
        )
    }

    /// Registers a WSTRING type with a specific length. The default length is the built-in
    /// `WSTRING` itself, so `WSTRING[80]` and `WSTRING` are one type.
    pub fn register_wstring_with_length(&mut self, max_len: u32) -> TypeId {
        if max_len == DEFAULT_STRING_LENGTH {
            return TypeId::WSTRING;
        }
        let name = format!("WSTRING[{}]", max_len);
        self.register(
            name,
            Type::WString {
                max_len: Some(max_len),
            },
        )
    }

    /// Registers a pointer type.
    pub fn register_pointer(&mut self, target: TypeId) -> TypeId {
        let target_name = self.type_name(target).unwrap_or_else(|| "?".into());
        let name = format!("POINTER TO {}", target_name);
        self.register(name, Type::Pointer { target })
    }

    /// Registers a reference type, named with its spelling.
    pub fn register_reference(&mut self, target: TypeId, spelling: ReferenceSpelling) -> TypeId {
        let target_name = self.type_name(target).unwrap_or_else(|| "?".into());
        let name = format!("{} {}", spelling.keywords(), target_name);
        self.register(name, Type::Reference { target, spelling })
    }

    /// Gets the name of a type by ID.
    #[must_use]
    pub fn type_name(&self, id: TypeId) -> Option<SmolStr> {
        // Check built-in types first
        if let Some(name) = id.builtin_name() {
            return Some(SmolStr::new(name));
        }
        if let Some(name) = self.types.get(&id).and_then(canonical_type_name) {
            return Some(name);
        }
        // Look up in registered names
        self.names
            .iter()
            .find(|&(_, &tid)| tid == id)
            .map(|(name, _)| name.clone())
    }

    /// Gets a type by ID.
    #[must_use]
    pub fn get(&self, id: TypeId) -> Option<&Type> {
        self.types.get(&id)
    }

    /// Looks up a type by name.
    #[must_use]
    pub fn lookup(&self, name: &str) -> Option<TypeId> {
        // Case-insensitive lookup for built-in types
        self.names
            .get(name)
            .or_else(|| self.names.get(&SmolStr::new(name.to_uppercase())))
            .copied()
    }

    /// Resolves an unqualified enum value and reports ambiguity across enum types.
    #[must_use]
    pub fn resolve_enum_value_by_name(&self, name: &str) -> EnumValueResolution {
        let mut matched = None;
        for ty in self.types.values() {
            let Type::Enum { values, .. } = ty else {
                continue;
            };
            if let Some((_, value)) = values
                .iter()
                .find(|(value_name, _)| value_name.eq_ignore_ascii_case(name))
            {
                if matched.is_some() {
                    return EnumValueResolution::Ambiguous;
                }
                matched = Some(*value);
            }
        }
        matched.map_or(EnumValueResolution::NotFound, EnumValueResolution::Resolved)
    }

    /// Resolves a qualified enum member reference — `EnumType.Member` or
    /// the CODESYS fully qualified `Namespace.EnumType.Member` form — to
    /// its enum type, stored member name, and numeric value. The enum
    /// type is matched by exact registered name first, then by a unique
    /// `.{type_name}` suffix over registered enum names (library stubs
    /// flatten container levels); ambiguous suffix matches stay
    /// unresolved (mirrors `SymbolTable::qualified_enum_member_type`).
    #[must_use]
    pub fn resolve_qualified_enum_member(&self, name: &str) -> Option<(TypeId, SmolStr, i64)> {
        let (type_name, member) = name.rsplit_once('.')?;
        let suffix = format!(".{type_name}");
        let mut matched: Option<(TypeId, SmolStr, i64)> = None;
        for (type_id, ty) in &self.types {
            let Type::Enum { name, values, .. } = ty else {
                continue;
            };
            let type_matches = name.eq_ignore_ascii_case(type_name)
                || name
                    .to_ascii_lowercase()
                    .ends_with(&suffix.to_ascii_lowercase());
            if !type_matches {
                continue;
            }
            let Some((variant, value)) = values
                .iter()
                .find(|(value_name, _)| value_name.eq_ignore_ascii_case(member))
            else {
                continue;
            };
            if matched.is_some() {
                return None;
            }
            matched = Some((*type_id, variant.clone(), *value));
        }
        matched
    }
}

fn canonical_type_name(ty: &Type) -> Option<SmolStr> {
    match ty {
        Type::Struct { name, .. }
        | Type::Union { name, .. }
        | Type::Enum { name, .. }
        | Type::FunctionBlock { name }
        | Type::Class { name }
        | Type::Interface { name }
        | Type::Alias { name, .. } => Some(name.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    // IEC 61131-3 Ed.3 Table 10 (elementary data types)
    fn test_type_registry() {
        let registry = TypeRegistry::new();

        assert_eq!(registry.lookup("INT"), Some(TypeId::INT));
        assert_eq!(registry.lookup("int"), Some(TypeId::INT));
        assert_eq!(registry.lookup("BOOL"), Some(TypeId::BOOL));
    }

    #[test]
    fn type_name_prefers_canonical_user_type_name() {
        let mut registry = TypeRegistry::new();
        let type_id = registry.register_enum(
            "Solo",
            TypeId::INT,
            vec![(SmolStr::new("S0"), 0), (SmolStr::new("S1"), 1)],
        );

        assert_eq!(registry.lookup("SOLO"), Some(type_id));
        assert_eq!(registry.type_name(type_id).as_deref(), Some("Solo"));
    }

    #[test]
    // IEC 61131-3 Ed.3 Figure 5 (generic type hierarchy)
    fn test_type_compatibility() {
        let mut registry = TypeRegistry::new();

        // Same type is compatible
        assert!(registry.is_assignable(TypeId::INT, TypeId::INT));

        // Widening is compatible
        assert!(registry.is_assignable(TypeId::DINT, TypeId::INT));
        assert!(registry.is_assignable(TypeId::REAL, TypeId::INT));
        assert!(registry.is_assignable(TypeId::LREAL, TypeId::DINT));

        // Narrowing is not compatible
        assert!(!registry.is_assignable(TypeId::INT, TypeId::DINT));
        assert!(!registry.is_assignable(TypeId::REAL, TypeId::DINT));
        assert!(!registry.is_assignable(TypeId::LREAL, TypeId::LINT));

        // Generic types
        assert!(registry.is_assignable(TypeId::ANY_ELEMENTARY, TypeId::BOOL));
        assert!(registry.is_assignable(TypeId::ANY_UNSIGNED, TypeId::UDINT));
        assert!(!registry.is_assignable(TypeId::ANY_UNSIGNED, TypeId::DINT));
        assert!(registry.is_assignable(TypeId::ANY_DURATION, TypeId::TIME));
        assert!(registry.is_assignable(TypeId::ANY_DATE, TypeId::DATE));
        assert!(registry.is_assignable(TypeId::ANY_CHAR, TypeId::CHAR));
        assert!(registry.is_assignable(TypeId::ANY_CHARS, TypeId::WSTRING));

        let struct_id = registry.register_struct(
            "Point",
            vec![StructField {
                name: "x".into(),
                type_id: TypeId::INT,
                address: None,
                default_initializer: None,
            }],
        );
        assert!(registry.is_assignable(TypeId::ANY_DERIVED, struct_id));
    }

    #[test]
    fn missing_array_element_type_identity_is_not_assignable() {
        let mut registry = TypeRegistry::new();
        let target = registry.register(
            "BadTargetArray",
            Type::Array {
                element: TypeId(9001),
                dimensions: vec![(0, 1)],
            },
        );
        let source = registry.register(
            "BadSourceArray",
            Type::Array {
                element: TypeId(9002),
                dimensions: vec![(0, 1)],
            },
        );

        assert!(
            !registry.is_assignable(target, source),
            "missing array element TypeIds must not silently substitute Type::Unknown and become compatible"
        );
    }
}
