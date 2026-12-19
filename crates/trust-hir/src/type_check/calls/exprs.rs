use super::*;
use crate::semantic::SemanticOutcome;
use crate::type_check::property_access::PropertyAccessor;

impl<'a, 'b> CallChecker<'a, 'b> {
    pub(in crate::type_check) fn infer_index_expr(&mut self, node: &SyntaxNode) -> TypeId {
        let outcome = self.infer_index_expr_outcome(node);
        self.checker.legacy_type_from_outcome(outcome)
    }

    fn infer_index_expr_outcome(&mut self, node: &SyntaxNode) -> SemanticOutcome<TypeId> {
        let rules = self.checker.symbols.dialect().rules();
        let children: Vec<_> = node.children().collect();
        if children.is_empty() {
            return self.checker.unknown_type_outcome(node.text_range());
        }

        let base_type = self.checker.expr().check_expression(&children[0]);
        let resolved_base = self.checker.resolve_alias_type(base_type);
        // Under the CODESYS profile, indexing a reference to an array or string indexes the
        // referenced value (DEV-031).
        let resolved_base = match self.checker.symbols.type_by_id(resolved_base) {
            Some(Type::Reference { target, .. }) if rules.references.implicit_reference_deref => {
                self.checker.resolve_alias_type(*target)
            }
            _ => resolved_base,
        };
        let index_count = children.len().saturating_sub(1);
        let mut index_exprs = Vec::new();

        // Check index expression types (must be integers).
        for idx_expr in children.iter().skip(1) {
            let idx_type_raw = self.checker.expr().check_expression(idx_expr);
            let idx_type = self.checker.resolve_alias_type(idx_type_raw);
            index_exprs.push((idx_expr.clone(), idx_type_raw, idx_type));
            // CODESYS parity (vendor extension): enum-typed subscripts
            // are accepted alongside integer subscripts.
            if let Some(ty) = self.checker.symbols.type_by_id(idx_type)
                && !ty.is_integer()
                && !matches!(ty, Type::Enum { .. })
            {
                self.checker.diagnostics.error(
                    DiagnosticCode::InvalidArrayIndex,
                    idx_expr.text_range(),
                    "array index must be an integer type",
                );
            }
        }

        if resolved_base == TypeId::UNKNOWN {
            return self
                .checker
                .suppressed_type_outcome(DiagnosticCode::CannotResolve, children[0].text_range());
        }

        if let Some(base_type) = self.checker.symbols.type_by_id(resolved_base) {
            match base_type {
                Type::Array {
                    element,
                    dimensions,
                } => {
                    let element = *element;
                    let dimensions = dimensions.clone();
                    if index_count != dimensions.len() {
                        return self.checker.diagnostic_type_outcome(
                            DiagnosticCode::InvalidArrayIndex,
                            node.text_range(),
                            format!(
                                "expected {} index value(s), found {}",
                                dimensions.len(),
                                index_count
                            ),
                        );
                    }
                    for ((expr, _, _), (lower, upper)) in index_exprs.iter().zip(dimensions.iter())
                    {
                        self.check_index_bounds(
                            expr,
                            *lower,
                            *upper,
                            DiagnosticCode::InvalidArrayIndex,
                            "array",
                        );
                    }
                    return SemanticOutcome::Resolved(element);
                }
                Type::String { max_len } => {
                    let max_len = *max_len;
                    return self.string_element(node, &index_exprs, max_len, false);
                }
                Type::WString { max_len } => {
                    let max_len = *max_len;
                    return self.string_element(node, &index_exprs, max_len, true);
                }
                // `p[i]` is the `T` that lies `i` places on from the one a `POINTER TO T` points at
                // (specification 02 §4.2), as CODESYS indexes a pointer: one index of any integer
                // type, and the run-time bound of the object the pointer reaches.
                Type::Pointer { target } => {
                    let target = *target;
                    if index_count != 1 {
                        return self.checker.diagnostic_type_outcome(
                            DiagnosticCode::InvalidArrayIndex,
                            node.text_range(),
                            format!("expected 1 index value, found {index_count}"),
                        );
                    }
                    return SemanticOutcome::Resolved(target);
                }
                _ => {}
            }
        }

        self.checker.diagnostic_type_outcome(
            DiagnosticCode::TypeMismatch,
            node.text_range(),
            "indexing requires an array, a pointer, STRING, or WSTRING type",
        )
    }

    /// `s[i]` of a `STRING`, or of a `WSTRING` when `wide`, of capacity `max_len`. IEC 61131-3
    /// §6.4.2.2 gives the `CHAR` or `WCHAR` at position `i`, counted from 1. Under the CODESYS
    /// profile `i` is an offset, counted from 0, up to the 0 after a full text: a `STRING` gives the
    /// `BYTE` there and a `WSTRING` the `WORD` (docs/IEC_DEVIATIONS.md DEV-046).
    fn string_element(
        &mut self,
        node: &SyntaxNode,
        index_exprs: &[(SyntaxNode, TypeId, TypeId)],
        max_len: Option<u32>,
        wide: bool,
    ) -> SemanticOutcome<TypeId> {
        if index_exprs.len() != 1 {
            return self.checker.diagnostic_type_outcome(
                DiagnosticCode::InvalidArrayIndex,
                node.text_range(),
                format!("expected 1 index value, found {}", index_exprs.len()),
            );
        }
        let by_offset = self.checker.symbols.dialect().rules().values.string_index
            == crate::dialect::StringIndex::CodeUnitOffset;
        if let Some(max_len) = max_len {
            self.check_index_bounds(
                &index_exprs[0].0,
                if by_offset { 0 } else { 1 },
                i64::from(max_len),
                DiagnosticCode::OutOfRange,
                if wide { "wstring" } else { "string" },
            );
        }
        SemanticOutcome::Resolved(match (wide, by_offset) {
            (false, true) => TypeId::BYTE,
            (false, false) => TypeId::CHAR,
            (true, true) => TypeId::WORD,
            (true, false) => TypeId::WCHAR,
        })
    }

    pub(in crate::type_check) fn infer_field_expr(&mut self, node: &SyntaxNode) -> TypeId {
        let outcome = self.infer_field_expr_outcome(node);
        self.checker.legacy_type_from_outcome(outcome)
    }

    fn infer_field_expr_outcome(&mut self, node: &SyntaxNode) -> SemanticOutcome<TypeId> {
        let rules = self.checker.symbols.dialect().rules();
        let children: Vec<_> = node.children().collect();
        if children.len() < 2 {
            return self.checker.unknown_type_outcome(node.text_range());
        }

        if let Some(symbol_id) = self
            .checker
            .resolve_ref()
            .resolve_program_qualified_member(node)
            && let Some(symbol) = self.checker.symbols.get(symbol_id)
        {
            return SemanticOutcome::Resolved(symbol.type_id);
        }

        // CODESYS qualified enum member access (`EnumType.Member`): the base
        // names a type, not a value, so resolve the member directly to the
        // enum type instead of reporting the type as a value.
        if let Some(enum_type) = self
            .checker
            .resolve_ref()
            .resolve_qualified_enum_member(node)
        {
            // The member's value is the expression's symbol, as for a bare member, so that the
            // build and the editor see an enumeration value, not a type used as a variable.
            if let Some(member) = children.last().and_then(|member| {
                member
                    .descendants_with_tokens()
                    .filter_map(|element| element.into_token())
                    .find(|token| token.kind() == SyntaxKind::Ident)
            }) && let Some(symbol) = self
                .checker
                .symbols
                .enum_member_symbol(enum_type, member.text())
            {
                self.checker.record_resolved_symbol(node, symbol);
            }
            return SemanticOutcome::Resolved(enum_type);
        }

        if let Some(symbol_id) = self
            .checker
            .resolve_ref()
            .resolve_namespace_qualified_symbol(node)
        {
            self.checker.record_resolved_symbol(node, symbol_id);
            if let Some(symbol) = self.checker.symbols.get(symbol_id) {
                if let Some(role) = non_value_role(&symbol.kind) {
                    let name = symbol.name.clone();
                    return self.checker.diagnostic_type_outcome(
                        DiagnosticCode::InvalidOperation,
                        node.text_range(),
                        format!("{role} '{name}' cannot be used as a value"),
                    );
                }
                return SemanticOutcome::Resolved(symbol.type_id);
            }
        }

        let base = &children[0];
        let member = &children[1];
        let base_type = self.checker.expr().check_expression(base);
        let field_name = self.checker.resolve_ref().get_name_from_ref(member);

        if field_name.is_none() {
            if let Some(outcome) = self.infer_partial_bit_access_outcome(base_type, base, member) {
                return outcome;
            }
            return self.checker.unknown_type_outcome(member.text_range());
        }

        let field_name = field_name.unwrap();
        let resolved_base = self.checker.resolve_alias_type(base_type);

        if base_type == TypeId::UNKNOWN || resolved_base == TypeId::UNKNOWN {
            return self
                .checker
                .suppressed_type_outcome(DiagnosticCode::CannotResolve, base.text_range());
        }

        // Under the CODESYS profile, member access on a reference resolves against the referenced
        // type (DEV-031).
        let (base_type, resolved_base) = match self.checker.symbols.type_by_id(resolved_base) {
            Some(Type::Reference { target, .. }) if rules.references.implicit_reference_deref => {
                let deref_type = *target;
                (deref_type, self.checker.resolve_alias_type(deref_type))
            }
            _ => (base_type, resolved_base),
        };

        if let Some(ty) = self.checker.symbols.type_by_id(resolved_base) {
            match ty {
                Type::Struct { .. } | Type::Union { .. } => {
                    if let Some(field_type) = self
                        .checker
                        .resolve_ref()
                        .resolve_member_in_type(base_type, &field_name)
                    {
                        return SemanticOutcome::Resolved(field_type);
                    }
                    return self.checker.diagnostic_type_outcome(
                        DiagnosticCode::CannotResolve,
                        member.text_range(),
                        format!("no field '{}' on struct", field_name),
                    );
                }
                Type::FunctionBlock { .. } | Type::Class { .. } | Type::Interface { .. } => {
                    if let Some(resolved) = self.checker.resolve().resolve_member_symbol_in_type(
                        base_type,
                        &field_name,
                        member.text_range(),
                    ) {
                        self.checker.record_resolved_symbol(node, resolved.id);
                        let Some(symbol) = self.checker.symbols.get(resolved.id) else {
                            return self.checker.unknown_type_outcome(member.text_range());
                        };
                        let type_id = symbol.type_id;
                        if resolved.accessible && matches!(symbol.kind, SymbolKind::Property { .. })
                        {
                            self.checker.resolve().check_property_accessor(
                                resolved.id,
                                PropertyAccessor::Get,
                                member.text_range(),
                            );
                        }
                        return SemanticOutcome::Resolved(type_id);
                    }
                    return self.checker.diagnostic_type_outcome(
                        DiagnosticCode::CannotResolve,
                        member.text_range(),
                        format!("no member '{}' on type", field_name),
                    );
                }
                _ => {
                    return self.checker.diagnostic_type_outcome(
                        DiagnosticCode::TypeMismatch,
                        node.text_range(),
                        "field access requires struct, function block, or class type",
                    );
                }
            }
        }

        SemanticOutcome::InvariantViolation {
            message: SmolStr::new(format!("type id {:?} has no registry entry", resolved_base)),
            range: Some(base.text_range()),
        }
    }

    fn infer_partial_bit_access_outcome(
        &mut self,
        base_type: TypeId,
        base: &SyntaxNode,
        member: &SyntaxNode,
    ) -> Option<SemanticOutcome<TypeId>> {
        let access = parse_partial_access(member.text().to_string().trim())?;
        if base.kind() == SyntaxKind::NameRef
            && base
                .descendants_with_tokens()
                .filter_map(|element| element.into_token())
                .any(|token| token.kind() == SyntaxKind::DirectAddress)
        {
            return Some(self.checker.diagnostic_type_outcome(
                DiagnosticCode::InvalidOperation,
                base.text_range(),
                "partial access is not valid on a directly represented address",
            ));
        }
        let resolved = self.checker.resolve_alias_type(base_type);
        if base_type == TypeId::UNKNOWN || resolved == TypeId::UNKNOWN {
            return Some(
                self.checker
                    .suppressed_type_outcome(DiagnosticCode::CannotResolve, member.text_range()),
            );
        }

        let Some(ty) = self.checker.symbols.type_by_id(resolved) else {
            return Some(SemanticOutcome::InvariantViolation {
                message: SmolStr::new(format!("type id {:?} has no registry entry", resolved)),
                range: Some(member.text_range()),
            });
        };

        let (result, max_index) = match (ty, access) {
            (Type::Byte, PartialAccess::Bit(_)) => (TypeId::BOOL, 7u8),
            (Type::Word, PartialAccess::Bit(_)) => (TypeId::BOOL, 15u8),
            (Type::DWord, PartialAccess::Bit(_)) => (TypeId::BOOL, 31u8),
            (Type::LWord, PartialAccess::Bit(_)) => (TypeId::BOOL, 63u8),
            (Type::Word, PartialAccess::Byte(_)) => (TypeId::BYTE, 1u8),
            (Type::DWord, PartialAccess::Byte(_)) => (TypeId::BYTE, 3u8),
            (Type::LWord, PartialAccess::Byte(_)) => (TypeId::BYTE, 7u8),
            (Type::DWord, PartialAccess::Word(_)) => (TypeId::WORD, 1u8),
            (Type::LWord, PartialAccess::Word(_)) => (TypeId::WORD, 3u8),
            (Type::LWord, PartialAccess::DWord(_)) => (TypeId::DWORD, 1u8),
            _ => {
                return Some(self.checker.diagnostic_type_outcome(
                    DiagnosticCode::TypeMismatch,
                    member.text_range(),
                    "partial access selector is not valid for the base type",
                ));
            }
        };
        let index = access.index();
        if index > max_index {
            return Some(self.checker.diagnostic_type_outcome(
                DiagnosticCode::OutOfRange,
                member.text_range(),
                "partial access index out of range",
            ));
        }
        Some(SemanticOutcome::Resolved(result))
    }

    pub(in crate::type_check) fn infer_deref_expr(&mut self, node: &SyntaxNode) -> TypeId {
        let outcome = self.infer_deref_expr_outcome(node);
        self.checker.legacy_type_from_outcome(outcome)
    }

    fn infer_deref_expr_outcome(&mut self, node: &SyntaxNode) -> SemanticOutcome<TypeId> {
        let operand = match node.children().next() {
            Some(child) => {
                let operand = self.checker.expr().check_expression(&child);
                // CODESYS's `THIS^` and `SUPER^` name the instance and its base part, as `THIS`
                // and `SUPER` do (specification 04).
                if is_this_or_super(node) && operand != TypeId::UNKNOWN {
                    return SemanticOutcome::Resolved(operand);
                }
                operand
            }
            None => return self.checker.unknown_type_outcome(node.text_range()),
        };

        let operand = self.checker.resolve_alias_type(operand);
        if operand == TypeId::UNKNOWN {
            return self
                .checker
                .suppressed_type_outcome(DiagnosticCode::CannotResolve, node.text_range());
        }
        if let Some(Type::Pointer { target } | Type::Reference { target, .. }) =
            self.checker.symbols.type_by_id(operand)
        {
            return SemanticOutcome::Resolved(*target);
        }

        self.checker.diagnostic_type_outcome(
            DiagnosticCode::TypeMismatch,
            node.text_range(),
            "dereference requires pointer type",
        )
    }

    pub(in crate::type_check) fn infer_addr_expr(&mut self, node: &SyntaxNode) -> TypeId {
        let outcome = self.infer_addr_expr_outcome(node);
        self.checker.legacy_type_from_outcome(outcome)
    }

    fn infer_addr_expr_outcome(&mut self, node: &SyntaxNode) -> SemanticOutcome<TypeId> {
        let operand = match node.children().next() {
            Some(child) => child,
            None => return self.checker.unknown_type_outcome(node.text_range()),
        };

        if !self.checker.is_valid_lvalue(&operand) {
            return self.checker.diagnostic_type_outcome(
                DiagnosticCode::InvalidOperation,
                operand.text_range(),
                "ADR expects an assignable operand",
            );
        }
        if self.checker.is_constant_target(&operand) {
            return self.checker.diagnostic_type_outcome(
                DiagnosticCode::InvalidOperation,
                operand.text_range(),
                "ADR cannot take the address of a constant",
            );
        }

        let operand = self.checker.expr().check_expression(&operand);

        // Pointer model: pointers are typed and non-arithmetic. ADR produces a
        // `POINTER TO <operand_type>`. Dereference (`^`) is a valid lvalue and
        // may be assigned to regardless of the parameter direction of the
        // pointer variable itself; only the pointer slot is direction-bound.
        // `ARRAY[*]` is the only bound-agnostic form; implicit bound widening
        // between concrete arrays is intentionally not supported.
        if operand == TypeId::UNKNOWN {
            return self
                .checker
                .suppressed_type_outcome(DiagnosticCode::CannotResolve, node.text_range());
        }

        SemanticOutcome::Resolved(self.checker.symbols.register_pointer_type(operand))
    }

    fn check_index_bounds(
        &mut self,
        expr: &SyntaxNode,
        lower: i64,
        upper: i64,
        diagnostic: DiagnosticCode,
        kind: &str,
    ) {
        if let Some(value_int) = self.checker.eval_const_int_expr_or_report(expr)
            && (value_int < lower || value_int > upper)
        {
            self.checker.diagnostics.error(
                diagnostic,
                expr.text_range(),
                format!("{kind} index {value_int} outside bounds {lower}..{upper}"),
            );
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum PartialAccess {
    Bit(u8),
    Byte(u8),
    Word(u8),
    DWord(u8),
}

impl PartialAccess {
    fn index(self) -> u8 {
        match self {
            Self::Bit(idx) | Self::Byte(idx) | Self::Word(idx) | Self::DWord(idx) => idx,
        }
    }
}

fn parse_partial_access(text: &str) -> Option<PartialAccess> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(stripped) = trimmed.strip_prefix('%') {
        let mut chars = stripped.chars();
        let prefix = chars.next()?;
        let digits: String = chars.collect();
        let index = parse_access_index(&digits)?;
        return match prefix.to_ascii_uppercase() {
            'X' => Some(PartialAccess::Bit(index)),
            'B' => Some(PartialAccess::Byte(index)),
            'W' => Some(PartialAccess::Word(index)),
            'D' => Some(PartialAccess::DWord(index)),
            _ => None,
        };
    }
    if trimmed.chars().all(|c| c.is_ascii_digit() || c == '_') {
        let index = parse_access_index(trimmed)?;
        return Some(PartialAccess::Bit(index));
    }
    None
}

fn parse_access_index(text: &str) -> Option<u8> {
    let cleaned: String = text.chars().filter(|c| *c != '_').collect();
    let value: u64 = cleaned.parse().ok()?;
    u8::try_from(value).ok()
}
