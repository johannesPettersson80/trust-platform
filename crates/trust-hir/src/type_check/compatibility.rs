use super::bit_literals::without_parentheses;
use super::*;
use crate::semantic::SemanticOutcome;
use crate::types::{is_accuracy_preserving_implicit_conversion, ArrayDimensionExt};

impl<'a> TypeChecker<'a> {
    pub(super) fn resolve_alias_type(&self, type_id: TypeId) -> TypeId {
        self.symbols.resolve_alias_type(type_id)
    }

    pub(super) fn resolve_alias_type_outcome(&self, type_id: TypeId) -> SemanticOutcome<TypeId> {
        self.symbols.resolve_alias_type_outcome(type_id)
    }

    pub(super) fn resolve_subrange_base(&self, type_id: TypeId) -> TypeId {
        let resolved = match self.resolve_alias_type_outcome(type_id) {
            SemanticOutcome::Resolved(type_id) => type_id,
            _ => type_id,
        };
        if self.symbols.is_named_value_type(resolved)
            && let Some(Type::Enum { base, .. }) = self.symbols.type_by_id(resolved)
        {
            return self.resolve_alias_type(*base);
        }
        match self.symbols.type_by_id(resolved) {
            Some(Type::Subrange { base, .. }) => *base,
            _ => resolved,
        }
    }

    pub(super) fn subrange_bounds(&self, type_id: TypeId) -> Option<(TypeId, i64, i64)> {
        let resolved = self.resolve_alias_type(type_id);
        match self.symbols.type_by_id(resolved) {
            Some(Type::Subrange { base, lower, upper }) => Some((*base, *lower, *upper)),
            _ => None,
        }
    }

    pub(super) fn normalize_subrange<'b>(&'b self, ty: &'b Type) -> &'b Type {
        if let Type::Subrange { base, .. } = ty {
            return self.symbols.type_by_id(*base).unwrap_or(ty);
        }
        ty
    }

    pub(super) fn resolved_type(&self, type_id: TypeId) -> Option<&Type> {
        let resolved = self.resolve_alias_type(type_id);
        self.symbols.type_by_id(resolved)
    }

    pub(super) fn is_generic_type(&self, type_id: TypeId) -> bool {
        matches!(
            self.symbols.type_by_id(type_id),
            Some(
                Type::Any
                    | Type::AnyDerived
                    | Type::AnyElementary
                    | Type::AnyMagnitude
                    | Type::AnyInt
                    | Type::AnyUnsigned
                    | Type::AnySigned
                    | Type::AnyReal
                    | Type::AnyNum
                    | Type::AnyDuration
                    | Type::AnyBit
                    | Type::AnyChars
                    | Type::AnyString
                    | Type::AnyChar
                    | Type::AnyDate
            )
        )
    }

    pub(super) fn is_reference_like_type(&self, type_id: TypeId) -> bool {
        let resolved = self.resolve_alias_type(type_id);
        matches!(
            self.symbols.type_by_id(resolved),
            Some(Type::Reference { .. } | Type::Pointer { .. } | Type::Interface { .. })
        )
    }

    /// Under the CODESYS profile a reference in value position denotes the value it references
    /// (`REFERENCE TO T` denotes `T`); pointers are not dereferenced. IEC dereferences explicitly
    /// with `^` (IEC 61131-3 Ed.3 §6.4.4.10.3; docs/IEC_DEVIATIONS.md DEV-031).
    pub(super) fn deref_reference_type(&self, type_id: TypeId) -> TypeId {
        if !self.symbols.dialect().is_codesys() {
            return type_id;
        }
        let resolved = self.resolve_alias_type(type_id);
        match self.symbols.type_by_id(resolved) {
            Some(Type::Reference { target, .. }) => *target,
            _ => type_id,
        }
    }

    /// CODESYS DUT inheritance: returns true when `derived` (transitively)
    /// extends `base`.
    pub(super) fn struct_inherits_from(&self, derived: &str, base: &str) -> bool {
        let mut current = SmolStr::new(derived);
        let mut visited: Vec<SmolStr> = Vec::new();
        loop {
            if visited
                .iter()
                .any(|name| name.eq_ignore_ascii_case(current.as_str()))
            {
                return false;
            }
            visited.push(current.clone());
            let Some(symbol_id) = self
                .symbols
                .resolve_global_or_qualified_name(current.as_str())
            else {
                return false;
            };
            let Some(parent_name) = self.symbols.extends_name(symbol_id) else {
                return false;
            };
            if parent_name.eq_ignore_ascii_case(base) {
                return true;
            }
            current = parent_name.clone();
        }
    }

    pub(crate) fn is_assignable(&self, target: TypeId, source: TypeId) -> bool {
        let target = self.resolve_alias_type(target);
        let source = self.resolve_alias_type(source);
        if target == source {
            return true;
        }

        if self.symbols.is_named_value_type(target) {
            if self.symbols.is_named_value_type(source) {
                return false;
            }
            if let Some(Type::Enum { base, .. }) = self.symbols.type_by_id(target) {
                return self.is_assignable(*base, source);
            }
        }
        // CODESYS treats an enum as its base type freely in value position
        // (E202 enum-as-value parity): any enum source converts to its base
        // integer, not only explicit-base "named value" enums. The target
        // side above keeps closed (base-less) enums rejecting integer
        // assignment.
        if let Some(Type::Enum { base, .. }) = self.symbols.type_by_id(source)
            && (self.symbols.is_named_value_type(source) || self.symbols.dialect().is_codesys())
        {
            if self.is_generic_type(target) {
                return matches!(
                    self.symbols.type_by_id(target),
                    Some(Type::Any | Type::AnyDerived)
                );
            }
            return self.is_assignable(target, *base);
        }

        if target == TypeId::UNKNOWN || source == TypeId::UNKNOWN {
            return true; // Allow unknown types
        }

        let target_ty = self.symbols.type_by_id(target);
        let source_ty = self.symbols.type_by_id(source);

        match (target_ty, source_ty) {
            (Some(t), Some(s)) => self.types_compatible(t, s),
            _ => false,
        }
    }

    /// CODESYS silent-narrowing parity (IEC_DEVIATIONS 2026-10-28): a binding
    /// between two integer/bit-string types is value-changing but legal —
    /// the vendor toolchain compiles it with a warning. Used to demote
    /// assignment and call-argument mismatch diagnostics from error to
    /// warning; everything else (REAL, enums, strings, aggregates) keeps
    /// the error.
    pub(crate) fn is_integer_bit_string_binding(&self, target: TypeId, source: TypeId) -> bool {
        // Only the CODESYS profile narrows integer/bit-string values with a
        // warning; other profiles keep the rejection, so this demotion
        // decision itself is the profile gate.
        if !self.symbols.dialect().is_codesys() {
            return false;
        }
        self.is_whole_number(target) && self.is_whole_number(source)
    }

    /// Whether a type is an integer or a bit string of several bits: no `BOOL`, and no subrange or
    /// enumeration, which hold only some of the values.
    fn is_whole_number(&self, type_id: TypeId) -> bool {
        self.symbols
            .type_by_id(self.resolve_alias_type(type_id))
            .is_some_and(|ty| {
                ty.is_signed() || ty.is_unsigned() || ty.is_bit_string() && *ty != Type::Bool
            })
    }

    /// CODESYS pointer-compatibility parity (IEC_DEVIATIONS 2026-10-29 (DEV-039)): the
    /// vendor toolchain binds pointers whose pointees differ by a 1-byte
    /// scalar class (`CHAR` ↔ `BYTE`, the vendor `MemCopy` idiom) and
    /// accepts `ADR(STRING)` against byte-buffer pointers — a
    /// `POINTER TO ARRAY OF BYTE` (the vendor JSON-parser idiom) or a
    /// plain `POINTER TO BYTE` at the string's base address (the vendor
    /// `MemCopy` copy-loop idiom) — diagnosing the implicit conversion
    /// with a warning. A `POINTER TO BYTE` also takes the address of an
    /// array, a structure or any other value, and reaches its bytes from
    /// the first (the vendor buffer idiom, specification 02 §4.4), when a
    /// running program holds it in the bytes that `SIZEOF` counts; and a
    /// pointer to an integer or a bit string takes one of the same size.
    /// Every other mismatch keeps the error, and so does the address of a
    /// `WSTRING`'s element as `value`: such a pointer names the text, whose
    /// length a write through it sets (DEV-046), and no bytes.
    pub(crate) fn is_pointer_target_lenient_binding(
        &self,
        target: TypeId,
        source: TypeId,
        value: &SyntaxNode,
    ) -> bool {
        // Only the CODESYS profile lenient-binds these vendor pointer
        // idioms; other profiles keep the rejection, so this demotion
        // decision itself is the profile gate.
        if !self.symbols.dialect().is_codesys() {
            return false;
        }
        let (Some(target), Some(source)) = (self.pointee(target), self.pointee(source)) else {
            return false;
        };
        let (Some(formal), Some(actual)) = (
            self.symbols.type_by_id(target),
            self.symbols.type_by_id(source),
        ) else {
            return false;
        };
        match (formal, actual) {
            (Type::Char, Type::Byte) | (Type::Byte, Type::Char) => true,
            (Type::Byte, Type::String { .. }) | (Type::String { .. }, Type::Byte) => true,
            (Type::Array { element, .. }, Type::String { .. })
            | (Type::String { .. }, Type::Array { element, .. }) => {
                matches!(
                    self.symbols.type_by_id(self.resolve_alias_type(*element)),
                    Some(Type::Byte)
                )
            }
            // An unresolved element type is reported where it is declared.
            (Type::Byte, Type::Array { element, .. })
                if matches!(self.symbols.type_by_id(*element), Some(Type::Unknown)) =>
            {
                true
            }
            (Type::Byte, _) => {
                self.symbols.held_as_counted(source) && !self.is_address_of_code_unit(value)
            }
            _ => {
                self.is_whole_number(target)
                    && self.is_whole_number(source)
                    && self.symbols.size_in_bytes(target) == self.symbols.size_in_bytes(source)
            }
        }
    }

    /// Whether `value` is the address of an element of a `WSTRING`, a code unit.
    fn is_address_of_code_unit(&self, value: &SyntaxNode) -> bool {
        let value = without_parentheses(value);
        if value.kind() != SyntaxKind::AddrExpr {
            return false;
        }
        let element = value
            .children()
            .next()
            .map(|node| without_parentheses(&node));
        element
            .filter(|element| element.kind() == SyntaxKind::IndexExpr)
            .and_then(|element| self.recorded_type(&element.children().next()?))
            .map(|text| self.deref_reference_type(text))
            .is_some_and(|text| matches!(self.resolved_type(text), Some(Type::WString { .. })))
    }

    /// The type a `POINTER TO` type points to, through its aliases; `None` for any other type.
    fn pointee(&self, pointer: TypeId) -> Option<TypeId> {
        match self.symbols.type_by_id(self.resolve_alias_type(pointer))? {
            Type::Pointer { target } => Some(self.resolve_alias_type(*target)),
            _ => None,
        }
    }

    /// Whether `value`, of type `source`, is a pointer to a pointer that gives a `target` the
    /// pointer it points at, as `value^` does (specification 02 §4.4; docs/IEC_DEVIATIONS.md
    /// DEV-039): under the CODESYS profile, and never from an `ADR`, which names the address of a
    /// pointer on purpose.
    pub(crate) fn gives_the_pointer_behind(
        &self,
        target: TypeId,
        source: TypeId,
        value: &SyntaxNode,
    ) -> bool {
        if !self.symbols.dialect().is_codesys() || is_explicit_adr(value) {
            return false;
        }
        self.pointee(source).is_some_and(|inner| {
            self.pointee(inner).is_some()
                && (self.is_assignable(target, inner)
                    || self.is_pointer_target_lenient_binding(target, inner, value))
        })
    }

    /// The warning for `value` where [`Self::gives_the_pointer_behind`] it.
    pub(crate) fn pointer_behind_message(&self, target: TypeId, value: &SyntaxNode) -> String {
        let value = value.text().to_string();
        let value = value.trim();
        format!(
            "'{value}' points at a pointer: '{value}^', the pointer behind it, is taken as '{}'",
            self.type_name(target)
        )
    }

    /// Whether a variable of type `source` holds a value of type `target` as it lies in memory, as
    /// an array's elements and what a pointer points at must: nothing converts those (specification
    /// 09 §2.2 and §4.4).
    fn stored_alike(&self, target: &Type, source: &Type) -> bool {
        let is_reference = |ty: &Type| matches!(ty, Type::Reference { .. });
        // A reference is not the value that it names where nothing reads it.
        is_reference(target) == is_reference(source)
            && !is_accuracy_preserving_implicit_conversion(
                self.normalize_subrange(target),
                self.normalize_subrange(source),
            )
            && self.types_compatible(target, source)
    }

    pub(super) fn types_compatible(&self, target: &Type, source: &Type) -> bool {
        let target = self.normalize_subrange(target);
        let source = self.normalize_subrange(source);

        match (target, source) {
            // Same type
            (a, b) if a == b => true,

            (
                Type::Array {
                    element: te,
                    dimensions: td,
                },
                Type::Array {
                    element: se,
                    dimensions: sd,
                },
            ) => {
                if td.len() != sd.len() {
                    return false;
                }
                for ((t_lower, t_upper), (s_lower, s_upper)) in td.iter().zip(sd.iter()) {
                    let wildcard_target = (*t_lower, *t_upper).is_wildcard();
                    let wildcard_source = (*s_lower, *s_upper).is_wildcard();
                    if wildcard_target || wildcard_source {
                        continue;
                    }
                    if t_lower != s_lower || t_upper != s_upper {
                        return false;
                    }
                }
                let Some(target_element) = self.symbols.type_by_id(*te) else {
                    return false;
                };
                let Some(source_element) = self.symbols.type_by_id(*se) else {
                    return false;
                };
                self.stored_alike(target_element, source_element)
            }

            (Type::Pointer { target: tt }, Type::Pointer { target: ts }) => {
                let Some(target) = self.symbols.type_by_id(self.resolve_alias_type(*tt)) else {
                    return false;
                };
                let Some(source) = self.symbols.type_by_id(self.resolve_alias_type(*ts)) else {
                    return false;
                };
                self.stored_alike(target, source)
            }

            (Type::Reference { target: tt, .. }, Type::Reference { target: ts, .. }) => {
                self.reference_types_compatible(*tt, *ts)
            }

            // NULL assignment to references/pointers
            (Type::Pointer { .. } | Type::Reference { .. }, Type::Null) => true,

            // Under the CODESYS profile, with exactly one reference side the reference denotes the
            // referenced value (DEV-031). Reference-to-reference above rebinds; `REF=` rebinds
            // explicitly.
            (Type::Reference { target: tt, .. }, source) if self.symbols.dialect().is_codesys() => {
                let Some(deref) = self.symbols.type_by_id(self.resolve_alias_type(*tt)) else {
                    return false;
                };
                self.types_compatible(deref, source)
            }
            (target, Type::Reference { target: ts, .. }) if self.symbols.dialect().is_codesys() => {
                let Some(deref) = self.symbols.type_by_id(self.resolve_alias_type(*ts)) else {
                    return false;
                };
                self.types_compatible(target, deref)
            }

            // Interface assignment compatibility
            (Type::Interface { .. }, Type::Null) => true,
            (
                Type::Interface { name: target },
                Type::Class { name: source }
                | Type::FunctionBlock { name: source }
                | Type::Interface { name: source },
            ) => {
                let Some(target_id) = self
                    .symbols
                    .resolve_global_or_qualified_name(target.as_str())
                else {
                    return false;
                };
                let Some(source_id) = self
                    .symbols
                    .resolve_global_or_qualified_name(source.as_str())
                else {
                    return false;
                };
                self.is_interface_assignable(target_id, source_id)
            }

            // CODESYS DUT inheritance: a derived STRUCT is assignable to its
            // base STRUCT type.
            (
                Type::Struct {
                    name: target_name, ..
                },
                Type::Struct {
                    name: source_name, ..
                },
            ) => target_name == source_name || self.struct_inherits_from(source_name, target_name),

            // IEC 61131-3 6.6.1.6: implicit conversion preserves value and accuracy.
            (target, source) if is_accuracy_preserving_implicit_conversion(target, source) => true,

            // String types are compatible regardless of declared length.
            (Type::String { .. }, Type::String { .. }) => true,
            (Type::WString { .. }, Type::WString { .. }) => true,

            // Generic type matching
            (Type::Any, _) => true,
            (Type::AnyDerived, t) if t.is_derived() => true,
            (Type::AnyElementary, t) if t.is_elementary() => true,
            (Type::AnyMagnitude, t) if t.is_numeric() || t.is_duration() => true,
            (Type::AnyInt, t) if t.is_integer() => true,
            (Type::AnyUnsigned, t) if t.is_unsigned() => true,
            (Type::AnySigned, t) if t.is_signed() => true,
            (Type::AnyReal, t) if t.is_float() => true,
            (Type::AnyNum, t) if t.is_numeric() => true,
            (Type::AnyDuration, t) if t.is_duration() => true,
            (Type::AnyBit, t) if t.is_bit_string() => true,
            (Type::AnyChars, t) if t.is_chars() => true,
            (Type::AnyString, t) if t.is_string() => true,
            (Type::AnyChar, t) if t.is_char() => true,
            (Type::AnyDate, t) if t.is_date() => true,

            _ => false,
        }
    }

    pub(super) fn reference_types_compatible(&self, target: TypeId, source: TypeId) -> bool {
        let target = self.resolve_subrange_base(self.resolve_alias_type(target));
        let source = self.resolve_subrange_base(self.resolve_alias_type(source));
        if target == source {
            return true;
        }

        let Some(target_symbol) = self.type_owner_symbol(target) else {
            return false;
        };
        let Some(source_symbol) = self.type_owner_symbol(source) else {
            return false;
        };

        if self.is_interface_assignable(target_symbol, source_symbol) {
            return true;
        }
        self.resolve_ref()
            .is_same_or_derived(source_symbol, target_symbol)
    }

    /// REF= lvalue binding parity (vendor extension): CODESYS binds a
    /// reference to a string variable of any declared size and to a
    /// derived-STRUCT variable behind a base-STRUCT reference. Deliberately
    /// narrower than `types_compatible`: numeric widening must not alias —
    /// a WORD variable behind an INT reference would corrupt stores.
    pub(super) fn reference_target_binds_lvalue(&self, target: TypeId, value: TypeId) -> bool {
        let resolved_target = self.resolve_alias_type(target);
        let resolved_value = self.resolve_alias_type(value);
        if resolved_target == resolved_value {
            return true;
        }
        match (
            self.symbols.type_by_id(resolved_target),
            self.symbols.type_by_id(resolved_value),
        ) {
            (Some(Type::String { .. }), Some(Type::String { .. }))
            | (Some(Type::WString { .. }), Some(Type::WString { .. })) => true,
            (
                Some(Type::Struct {
                    name: target_name, ..
                }),
                Some(Type::Struct {
                    name: source_name, ..
                }),
            ) => self.struct_inherits_from(source_name, target_name),
            _ => false,
        }
    }

    pub(super) fn type_owner_symbol(&self, type_id: TypeId) -> Option<SymbolId> {
        let resolved = self.resolve_alias_type(type_id);
        let name = match self.symbols.type_by_id(resolved)? {
            Type::Class { name } | Type::FunctionBlock { name } | Type::Interface { name } => name,
            _ => return None,
        };
        self.symbols.resolve_global_or_qualified_name(name.as_str())
    }

    fn is_interface_assignable(&self, target_id: SymbolId, source_id: SymbolId) -> bool {
        let Some(target_symbol) = self.symbols.get(target_id) else {
            return false;
        };
        if !matches!(target_symbol.kind, SymbolKind::Interface) {
            return false;
        }
        let Some(source_symbol) = self.symbols.get(source_id) else {
            return false;
        };
        if matches!(source_symbol.kind, SymbolKind::Interface) {
            return self.resolve_ref().is_same_or_derived(source_id, target_id);
        }
        self.implements_interface(source_id, target_id)
    }

    fn implements_interface(&self, owner_id: SymbolId, interface_id: SymbolId) -> bool {
        let mut visited = FxHashSet::default();
        let mut current = Some(owner_id);

        while let Some(symbol_id) = current {
            if !visited.insert(symbol_id) {
                break;
            }

            if let Some(interfaces) = self.symbols.implements_names(symbol_id) {
                for name in interfaces {
                    let Some(iface_id) = self
                        .symbols
                        .resolve_oop_reference_for_owner(symbol_id, name.as_str())
                    else {
                        continue;
                    };
                    if self
                        .resolve_ref()
                        .is_same_or_derived(iface_id, interface_id)
                    {
                        return true;
                    }
                }
            }

            current = self.symbols.extends_name(symbol_id).and_then(|name| {
                self.symbols
                    .resolve_oop_reference_for_owner(symbol_id, name.as_str())
            });
        }

        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::DiagnosticBuilder;

    #[test]
    fn missing_array_element_type_identity_is_not_assignment_compatible() {
        let mut symbols = SymbolTable::new();
        let target = symbols.register_type(
            "BadTargetArray",
            Type::Array {
                element: TypeId(9001),
                dimensions: vec![(0, 1)],
            },
        );
        let source = symbols.register_type(
            "BadSourceArray",
            Type::Array {
                element: TypeId(9002),
                dimensions: vec![(0, 1)],
            },
        );
        let mut diagnostics = DiagnosticBuilder::new();
        let checker = TypeChecker::new(&mut symbols, &mut diagnostics, ScopeId::GLOBAL);

        assert!(
            !checker.is_assignable(target, source),
            "missing array element TypeIds must not silently substitute Type::Unknown and become compatible"
        );
    }

    #[test]
    fn missing_pointer_target_type_identity_is_not_assignment_compatible() {
        let mut symbols = SymbolTable::new();
        let target = symbols.register_type(
            "BadTargetPointer",
            Type::Pointer {
                target: TypeId(9101),
            },
        );
        let source = symbols.register_type(
            "BadSourcePointer",
            Type::Pointer {
                target: TypeId(9102),
            },
        );
        let mut diagnostics = DiagnosticBuilder::new();
        let checker = TypeChecker::new(&mut symbols, &mut diagnostics, ScopeId::GLOBAL);

        assert!(
            !checker.is_assignable(target, source),
            "missing pointer target TypeIds must not silently substitute Type::Unknown and become compatible"
        );
    }
}
