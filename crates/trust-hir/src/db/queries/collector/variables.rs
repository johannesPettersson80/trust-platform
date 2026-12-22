use super::*;
use crate::attributes::{declares_attribute, list_declares_attribute};
use crate::db::diagnostics::is_expression_kind;
use crate::db::queries::collector::const_utils::{
    parse_int_literal, scope_chain_for_node, ConstEvalError,
};
use crate::semantic::LEGACY_UNKNOWN_TYPE_ID;
use crate::type_check::exact_int_literal_value;

impl SymbolCollector<'_> {
    pub(super) fn extract_var_decl_info(
        &mut self,
        node: &SyntaxNode,
    ) -> (Vec<(SmolStr, TextRange)>, TypeId, Option<SmolStr>) {
        let mut names = Vec::new();
        let mut type_id = TypeId::UNKNOWN;

        for child in node.children() {
            match child.kind() {
                SyntaxKind::Name => {
                    if let Some((name, range)) = name_from_node(&child) {
                        names.push((name, range));
                    }
                }
                SyntaxKind::TypeRef => {
                    type_id = self.resolve_type_from_ref(&child);
                }
                _ => {}
            }
        }

        let direct_address = var_decl_direct_address(node);

        (names, type_id, direct_address)
    }

    pub(super) fn collect_var_block(&mut self, node: &SyntaxNode) {
        let qualifier = var_qualifier_from_block(node);
        let is_constant = var_block_is_constant(node);
        // Under the CODESYS profile a function block's members are public by default, but its
        // in-out, temporary and external members stay restricted: they only mean something inside
        // the block (docs/IEC_DEVIATIONS.md DEV-028).
        let codesys_block = self.table.dialect().is_codesys()
            && self
                .current_parent()
                .and_then(|parent_id| self.table.get(parent_id))
                .is_some_and(|parent| matches!(parent.kind, SymbolKind::FunctionBlock));
        let visibility = match qualifier {
            VarQualifier::Input | VarQualifier::Output => Visibility::Public,
            VarQualifier::InOut | VarQualifier::Temp | VarQualifier::External if codesys_block => {
                Visibility::Protected
            }
            _ => self.visibility_for_var_block(node),
        };
        // A namespace's `VAR_GLOBAL` list with `{attribute 'qualified_only'}`, before the list or
        // before the namespace that holds it (specification 04, "Rules"): its globals are named
        // with the namespace.
        let qualified_only =
            qualifier == VarQualifier::Global && list_declares_attribute(node, "qualified_only");
        // The `VAR` locals of a POU with `{attribute 'hide_all_locals'}` (specification 14 §6.1.2).
        let hidden_locals = qualifier == VarQualifier::Local
            && self
                .current_parent()
                .and_then(|parent| self.table.get(parent))
                .is_some_and(|parent| parent.modifiers.hides_locals);
        let use_global_scope = qualifier == VarQualifier::Global && self.in_configuration_scope();
        let previous_scope = self.table.current_scope();
        if use_global_scope {
            self.table.set_current_scope(ScopeId::GLOBAL);
        }
        for child in node.children() {
            if child.kind() == SyntaxKind::VarDecl {
                let mut modifiers = SymbolModifiers {
                    qualified_only,
                    ..SymbolModifiers::default()
                };
                // `{attribute 'hide'}` above the declaration (specification 14 §6.1.2).
                modifiers.hidden = hidden_locals || declares_attribute(&child, "hide");
                self.collect_var_decl(&child, qualifier, is_constant, visibility, modifiers);
            }
        }
        if use_global_scope {
            self.table.set_current_scope(previous_scope);
        }
    }

    pub(super) fn collect_var_decl(
        &mut self,
        node: &SyntaxNode,
        qualifier: VarQualifier,
        is_constant: bool,
        visibility: Visibility,
        modifiers: SymbolModifiers,
    ) {
        let mut names = Vec::new();
        let mut type_ref = None;
        for child in node.children() {
            match child.kind() {
                SyntaxKind::Name => names.push(child),
                SyntaxKind::TypeRef => {
                    type_ref = Some(child);
                    break;
                }
                _ => {}
            }
        }

        let type_id = if let Some(type_ref) = type_ref.as_ref() {
            self.resolve_type_from_ref(type_ref)
        } else {
            TypeId::UNKNOWN
        };

        if let Some(expr) = node.children().find(|n| is_expression_kind(n.kind())) {
            self.check_string_initializer(type_id, &expr);
            self.check_subrange_initializer(type_id, &expr);
            self.check_aggregate_initializer_fields(type_id, &expr);
            if matches!(
                self.table
                    .type_by_id(self.table.resolve_alias_type(type_id)),
                Some(Type::Array { .. })
            ) {
                self.check_required_default_expression(type_id, &expr);
            }
        }

        let direct_address = var_decl_direct_address(node);
        let edge_qualifier = var_decl_edge_qualifiers(node)
            .first()
            .map(|(qualifier, _)| *qualifier);

        for name_node in names {
            if let Some((name, range)) = name_from_node(&name_node) {
                if qualifier == VarQualifier::InOut
                    && matches!(
                        self.table
                            .type_by_id(self.table.resolve_alias_type(type_id)),
                        Some(Type::Reference { .. })
                    )
                {
                    self.diagnostics.error(
                        DiagnosticCode::InvalidOperation,
                        range,
                        "REF_TO is not valid in VAR_IN_OUT",
                    );
                }
                if is_constant
                    && matches!(
                        self.table
                            .type_by_id(self.table.resolve_alias_type(type_id)),
                        Some(Type::FunctionBlock { .. })
                    )
                {
                    self.diagnostics.error(
                        DiagnosticCode::InvalidOperation,
                        range,
                        "function block instances shall not be declared in CONSTANT sections",
                    );
                }

                let kind = match qualifier {
                    VarQualifier::Input => SymbolKind::Parameter {
                        direction: ParamDirection::In,
                    },
                    VarQualifier::Output => SymbolKind::Parameter {
                        direction: ParamDirection::Out,
                    },
                    VarQualifier::InOut => SymbolKind::Parameter {
                        direction: ParamDirection::InOut,
                    },
                    VarQualifier::Temp => SymbolKind::Variable { qualifier },
                    _ if is_constant => SymbolKind::Constant,
                    _ => SymbolKind::Variable { qualifier },
                };
                let mut symbol = Symbol::new(SymbolId::UNKNOWN, name, kind, type_id, range);
                symbol.is_constant = is_constant;
                symbol.declared_qualifier = Some(qualifier);
                symbol.direct_address = direct_address.clone();
                symbol.edge_qualifier = edge_qualifier;
                symbol.parent = self.current_parent();
                symbol.visibility = visibility;
                symbol.modifiers = modifiers;
                self.declare_symbol(symbol);
            }
        }
    }

    pub(super) fn check_string_initializer(&mut self, type_id: TypeId, expr: &SyntaxNode) {
        let Some(literal) = string_literal_info(expr) else {
            return;
        };
        let resolved = self.table.resolve_alias_type(type_id);
        match self.table.type_by_id(resolved) {
            Some(Type::String {
                max_len: Some(max_len),
            }) if !literal.is_wide && literal.units > *max_len => {
                let type_name = self
                    .table
                    .type_name(resolved)
                    .unwrap_or_else(|| "STRING".into());
                self.diagnostics.error(
                    DiagnosticCode::OutOfRange,
                    expr.text_range(),
                    format!(
                        "STRING literal length {} exceeds {} capacity",
                        literal.units, type_name
                    ),
                );
            }
            Some(Type::WString {
                max_len: Some(max_len),
            }) if literal.is_wide && literal.units > *max_len => {
                let type_name = self
                    .table
                    .type_name(resolved)
                    .unwrap_or_else(|| "WSTRING".into());
                self.diagnostics.error(
                    DiagnosticCode::OutOfRange,
                    expr.text_range(),
                    format!(
                        "WSTRING literal length {} exceeds {} capacity",
                        literal.units, type_name
                    ),
                );
            }
            _ => {}
        }
    }

    fn check_subrange_initializer(&mut self, type_id: TypeId, expr: &SyntaxNode) {
        let resolved = self.table.resolve_alias_type(type_id);
        let Some(Type::Subrange { lower, upper, .. }) = self.table.type_by_id(resolved) else {
            return;
        };
        let (lower, upper) = (i128::from(*lower), i128::from(*upper));
        let value = match exact_int_literal_value(expr) {
            Some(value) => value,
            None => {
                let scopes = scope_chain_for_node(expr);
                let mut guard = FxHashSet::default();
                let Ok(value) = self.try_eval_int_expr(expr, &scopes, &mut guard, false) else {
                    return;
                };
                i128::from(value)
            }
        };
        if value < lower || value > upper {
            self.diagnostics.error(
                DiagnosticCode::OutOfRange,
                expr.text_range(),
                format!("integer default {value} is outside target type range {lower}..{upper}"),
            );
        }
    }

    pub(super) fn check_aggregate_initializer_fields(
        &mut self,
        type_id: TypeId,
        expr: &SyntaxNode,
    ) {
        let resolved = self.table.resolve_alias_type(type_id);
        if expr.kind() == SyntaxKind::CallExpr {
            if matches!(self.table.type_by_id(resolved), Some(Type::Class { .. })) {
                self.diagnostics.error(
                    DiagnosticCode::InvalidOperation,
                    expr.text_range(),
                    "class types do not support aggregate initialization; use NEW T(...) for class instantiation",
                );
            }
            return;
        }
        if expr.kind() != SyntaxKind::InitializerList {
            return;
        }

        enum AggregateTarget {
            Members(Vec<(SmolStr, TypeId)>),
            FunctionBlock(TypeId),
        }

        let target = match self.table.type_by_id(resolved) {
            Some(Type::Struct { fields, .. }) => AggregateTarget::Members(
                fields
                    .iter()
                    .map(|field| (field.name.clone(), field.type_id))
                    .collect::<Vec<_>>(),
            ),
            Some(Type::Union { variants, .. }) => AggregateTarget::Members(
                variants
                    .iter()
                    .map(|variant| (variant.name.clone(), variant.type_id))
                    .collect::<Vec<_>>(),
            ),
            Some(Type::FunctionBlock { .. }) => {
                if self.deferred_initializers.is_some() && !self.declares_hierarchy(resolved) {
                    if let Some(deferred) = self.deferred_initializers.as_mut() {
                        deferred.push(DeferredInitializer {
                            type_id: resolved,
                            list: expr.clone(),
                        });
                    }
                    return;
                }
                AggregateTarget::FunctionBlock(resolved)
            }
            Some(Type::Unknown) | None => return,
            _ => {
                self.diagnostics.error(
                    DiagnosticCode::TypeMismatch,
                    expr.text_range(),
                    "aggregate initializer requires a STRUCT, UNION, or function block type",
                );
                return;
            }
        };

        let mut seen = FxHashSet::default();
        let mut children = expr.children().peekable();
        while let Some(child) = children.next() {
            if child.kind() != SyntaxKind::Name {
                continue;
            }
            let Some((field_name, range)) = name_from_node(&child) else {
                continue;
            };
            let normalized = SmolStr::new(field_name.to_ascii_uppercase());
            let member_type = match &target {
                AggregateTarget::Members(members) => {
                    let member_type = members
                        .iter()
                        .find(|(name, _)| name.eq_ignore_ascii_case(field_name.as_str()))
                        .map(|(_, member_type)| *member_type);
                    if member_type.is_none() {
                        self.diagnostics.error(
                            DiagnosticCode::UndefinedField,
                            range,
                            format!("unknown aggregate field '{field_name}'"),
                        );
                    }
                    member_type
                }
                AggregateTarget::FunctionBlock(type_id) => {
                    self.function_block_initializer_member_type(*type_id, &field_name, range)
                }
            };
            if member_type.is_none() {
                continue;
            }
            if !seen.insert(normalized) {
                self.diagnostics.error(
                    DiagnosticCode::DuplicateField,
                    range,
                    format!("duplicate aggregate field '{field_name}'"),
                );
            }

            let Some(value_node) = children.find(|candidate| is_expression_kind(candidate.kind()))
            else {
                continue;
            };
            if let Some(member_type) = member_type {
                self.check_aggregate_initializer_fields(member_type, &value_node);
            }
        }
    }

    pub(super) fn check_required_default_expression(&mut self, type_id: TypeId, expr: &SyntaxNode) {
        if type_id == TypeId::UNKNOWN {
            return;
        }
        let resolved = self.table.resolve_alias_type(type_id);
        match expr.kind() {
            SyntaxKind::InitializerList => {
                self.check_required_aggregate_default(resolved, expr);
            }
            SyntaxKind::ArrayInitializer => {
                let Some(Type::Array {
                    element,
                    dimensions,
                }) = self.table.type_by_id(resolved)
                else {
                    return;
                };
                let element = *element;
                let capacity = array_initializer_capacity(dimensions);
                for child in expr
                    .children()
                    .filter(|child| is_expression_kind(child.kind()))
                {
                    self.check_array_default_element(element, &child);
                }
                if let (Some(capacity), Some(initialized)) =
                    (capacity, self.array_initializer_element_count(expr))
                {
                    if initialized < capacity {
                        self.diagnostics.warning(
                            DiagnosticCode::ArrayInitializerCardinality,
                            expr.text_range(),
                            format!(
                                "array initializer supplies {initialized} of {capacity} elements; {missing} missing elements use their default values",
                                missing = capacity - initialized
                            ),
                        );
                    } else if initialized > capacity {
                        self.diagnostics.warning(
                            DiagnosticCode::ArrayInitializerCardinality,
                            expr.text_range(),
                            format!(
                                "array initializer supplies {initialized} elements for capacity {capacity}; {excess} excess elements are ignored",
                                excess = initialized - capacity
                            ),
                        );
                    }
                }
            }
            SyntaxKind::CallExpr if self.is_array_repeat_expr(expr) => {
                let Some(Type::Array { element, .. }) = self.table.type_by_id(resolved) else {
                    self.check_required_scalar_default(resolved, expr);
                    return;
                };
                self.check_array_default_element(*element, expr);
            }
            _ if matches!(self.table.type_by_id(resolved), Some(Type::Array { .. })) => {
                self.diagnostics.error(
                    DiagnosticCode::TypeMismatch,
                    expr.text_range(),
                    "array default initializer requires an array initializer or repetition expression",
                );
            }
            _ => self.check_required_scalar_default(resolved, expr),
        }
    }

    fn check_required_aggregate_default(&mut self, type_id: TypeId, expr: &SyntaxNode) {
        let members = match self.table.type_by_id(type_id) {
            Some(Type::Struct { fields, .. }) => fields
                .iter()
                .map(|field| (field.name.clone(), field.type_id))
                .collect::<Vec<_>>(),
            Some(Type::Union { variants, .. }) => variants
                .iter()
                .map(|variant| (variant.name.clone(), variant.type_id))
                .collect::<Vec<_>>(),
            _ => return,
        };

        let mut children = expr.children().peekable();
        while let Some(child) = children.next() {
            if child.kind() != SyntaxKind::Name {
                continue;
            }
            let Some((field_name, _)) = name_from_node(&child) else {
                continue;
            };
            let Some((_, member_type)) = members
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(field_name.as_str()))
            else {
                continue;
            };
            let Some(value_node) = children.find(|candidate| is_expression_kind(candidate.kind()))
            else {
                continue;
            };
            self.check_required_default_expression(*member_type, &value_node);
        }
    }

    fn check_array_default_element(&mut self, element_type: TypeId, expr: &SyntaxNode) {
        if self.is_array_repeat_expr(expr) {
            let Some(count_expr) = expr.children().next() else {
                return;
            };
            let scopes = scope_chain_for_node(&count_expr);
            match self.try_eval_optional_int_expr_in_scope(&count_expr, &scopes) {
                Ok(Some(count)) if count < 0 => {
                    self.diagnostics.error(
                        DiagnosticCode::OutOfRange,
                        count_expr.text_range(),
                        "array repetition count must be non-negative",
                    );
                }
                Ok(Some(_)) => {}
                Ok(None) => {
                    self.diagnostics.error(
                        DiagnosticCode::InvalidOperation,
                        count_expr.text_range(),
                        "array repetition count must be a constant integer expression",
                    );
                }
                Err(ConstEvalError::UndefinedName(name))
                    if self
                        .table
                        .resolve(name.as_str(), self.table.current_scope())
                        .is_some() =>
                {
                    self.diagnostics.error(
                        DiagnosticCode::InvalidOperation,
                        count_expr.text_range(),
                        "array repetition count must not depend on a mutable value",
                    );
                }
                Err(err) => self.report_default_const_eval_error(err, count_expr.text_range()),
            }
            if let Some(args) = expr
                .children()
                .find(|node| node.kind() == SyntaxKind::ArgList)
            {
                for arg in args
                    .children()
                    .filter(|node| node.kind() == SyntaxKind::Arg)
                {
                    for value in arg
                        .children()
                        .filter(|node| is_expression_kind(node.kind()))
                    {
                        self.check_array_default_element(element_type, &value);
                    }
                }
            }
            return;
        }
        self.check_required_default_expression(element_type, expr);
    }

    fn is_array_repeat_expr(&self, expr: &SyntaxNode) -> bool {
        if expr.kind() != SyntaxKind::CallExpr {
            return false;
        }
        expr.children()
            .next()
            .is_some_and(|child| match child.kind() {
                SyntaxKind::Literal
                | SyntaxKind::UnaryExpr
                | SyntaxKind::BinaryExpr
                | SyntaxKind::ParenExpr => true,
                SyntaxKind::NameRef => first_ident_token(&child)
                    .and_then(|token| self.table.resolve(token.text(), self.table.current_scope()))
                    .and_then(|symbol_id| self.table.get(symbol_id))
                    .is_none_or(|symbol| {
                        !matches!(
                            symbol.kind,
                            SymbolKind::Function { .. }
                                | SymbolKind::FunctionBlock
                                | SymbolKind::Method { .. }
                                | SymbolKind::Type
                        )
                    }),
                _ => false,
            })
    }

    fn array_initializer_element_count(&mut self, expr: &SyntaxNode) -> Option<u64> {
        if self.is_array_repeat_expr(expr) {
            let count_expr = expr.children().next()?;
            let scopes = scope_chain_for_node(&count_expr);
            let count = self
                .try_eval_optional_int_expr_in_scope(&count_expr, &scopes)
                .ok()
                .flatten()?;
            let count = u64::try_from(count).ok()?;
            let repeated = expr
                .children()
                .find(|child| child.kind() == SyntaxKind::ArgList)?
                .children()
                .filter(|child| child.kind() == SyntaxKind::Arg)
                .try_fold(0u64, |total, arg| {
                    let value = arg
                        .children()
                        .find(|child| is_expression_kind(child.kind()))?;
                    total.checked_add(self.array_initializer_element_count(&value)?)
                })?;
            return count.checked_mul(repeated);
        }

        if expr.kind() == SyntaxKind::ArrayInitializer {
            return expr
                .children()
                .filter(|child| is_expression_kind(child.kind()))
                .try_fold(0u64, |total, child| {
                    total.checked_add(self.array_initializer_element_count(&child)?)
                });
        }

        Some(1)
    }

    fn check_required_scalar_default(&mut self, type_id: TypeId, expr: &SyntaxNode) {
        let Some(target) = self.table.type_by_id(type_id) else {
            return;
        };
        match target {
            Type::Bool
                if self.literal_is_integer(expr) && !self.literal_is_boolean_integer(expr) =>
            {
                self.diagnostics.error(
                    DiagnosticCode::TypeMismatch,
                    expr.text_range(),
                    "BOOL default initializer requires a Boolean value",
                );
            }
            Type::Reference { .. } if !self.literal_is_null(expr) => {
                self.diagnostics.error(
                    DiagnosticCode::InvalidOperation,
                    expr.text_range(),
                    "reference type/member defaults must be NULL",
                );
            }
            ty if ty.is_integer() => {
                if let Some(value) = exact_int_literal_value(expr) {
                    self.check_integer_default_range(type_id, value, expr);
                    return;
                }
                let scopes = scope_chain_for_node(expr);
                let mut guard = FxHashSet::default();
                match self.try_eval_int_expr(expr, &scopes, &mut guard, false) {
                    Ok(value) => {
                        self.check_integer_default_range(type_id, i128::from(value), expr);
                    }
                    Err(ConstEvalError::TypedBits) => {}
                    Err(err) => self.report_default_const_eval_error(err, expr.text_range()),
                }
            }
            _ => {}
        }
    }

    fn literal_is_integer(&self, expr: &SyntaxNode) -> bool {
        expr.kind() == SyntaxKind::Literal
            && expr
                .descendants_with_tokens()
                .filter_map(|element| element.into_token())
                .any(|token| token.kind() == SyntaxKind::IntLiteral)
    }

    /// IEC 61131-3 Ed.3 6.3.2 and Table 5 features 7 and 9: the integer literals 0 and 1,
    /// untyped or with the `BOOL#` prefix, represent Boolean data.
    fn literal_is_boolean_integer(&self, expr: &SyntaxNode) -> bool {
        if expr.kind() != SyntaxKind::Literal {
            return false;
        }
        let mut value = None;
        let mut negative = false;
        for token in expr
            .descendants_with_tokens()
            .filter_map(|element| element.into_token())
        {
            match token.kind() {
                SyntaxKind::TypedLiteralPrefix
                    if !token
                        .text()
                        .trim_end_matches('#')
                        .eq_ignore_ascii_case("BOOL") =>
                {
                    return false;
                }
                SyntaxKind::Minus => negative = true,
                SyntaxKind::IntLiteral => value = parse_int_literal(token.text()),
                _ => {}
            }
        }
        let value = if negative {
            value.map(|value| -value)
        } else {
            value
        };
        matches!(value, Some(0 | 1))
    }

    fn literal_is_null(&self, expr: &SyntaxNode) -> bool {
        expr.kind() == SyntaxKind::Literal
            && expr
                .descendants_with_tokens()
                .filter_map(|element| element.into_token())
                .any(|token| token.kind() == SyntaxKind::KwNull)
    }

    fn check_integer_default_range(&mut self, type_id: TypeId, value: i128, expr: &SyntaxNode) {
        let Some((lower, upper)) = self.integer_type_bounds(type_id) else {
            return;
        };
        if value < lower || value > upper {
            self.diagnostics.error(
                DiagnosticCode::OutOfRange,
                expr.text_range(),
                format!("integer default {value} is outside target type range {lower}..{upper}"),
            );
        }
    }

    fn integer_type_bounds(&self, type_id: TypeId) -> Option<(i128, i128)> {
        let resolved = self.table.resolve_alias_type(type_id);
        match self.table.type_by_id(resolved)? {
            Type::Subrange { lower, upper, .. } => Some((i128::from(*lower), i128::from(*upper))),
            Type::SInt => Some((i128::from(i8::MIN), i128::from(i8::MAX))),
            Type::Int => Some((i128::from(i16::MIN), i128::from(i16::MAX))),
            Type::DInt => Some((i128::from(i32::MIN), i128::from(i32::MAX))),
            Type::LInt => Some((i128::from(i64::MIN), i128::from(i64::MAX))),
            Type::USInt => Some((0, i128::from(u8::MAX))),
            Type::UInt => Some((0, i128::from(u16::MAX))),
            Type::UDInt => Some((0, i128::from(u32::MAX))),
            Type::ULInt => Some((0, i128::from(u64::MAX))),
            _ => None,
        }
    }

    pub(super) fn report_default_const_eval_error(
        &mut self,
        err: ConstEvalError,
        range: TextRange,
    ) {
        match err {
            ConstEvalError::CyclicDependency(name) => self.diagnostics.error(
                DiagnosticCode::CyclicDependency,
                range,
                format!("cyclic constant/default reference involving '{name}'"),
            ),
            ConstEvalError::DivideByZero => self.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                range,
                "default constant expression divides by zero",
            ),
            ConstEvalError::IntegerOverflow => self.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                range,
                "default constant expression overflows",
            ),
            ConstEvalError::NegativeExponent => self.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                range,
                "integer exponent must be non-negative",
            ),
            ConstEvalError::UndefinedName(name) => self.diagnostics.error(
                DiagnosticCode::UndefinedVariable,
                range,
                format!("undefined constant '{name}'"),
            ),
            ConstEvalError::AmbiguousName(name) => self.diagnostics.error(
                DiagnosticCode::CannotResolve,
                range,
                format!("ambiguous constant or enum value '{name}'"),
            ),
            ConstEvalError::ConstantPart(refusal) => {
                self.diagnostics
                    .error(DiagnosticCode::InvalidOperation, range, refusal);
            }
            ConstEvalError::NotConstant | ConstEvalError::TypedBits => self.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                range,
                "type/member default initializer must be a constant expression",
            ),
        }
    }

    /// Whether this file's table declares a function block and every base it extends; a block of
    /// another file is only a carrier type here, without members.
    fn declares_hierarchy(&self, type_id: TypeId) -> bool {
        let Some(Type::FunctionBlock { name }) = self.table.type_by_id(type_id) else {
            return false;
        };
        let Some(mut owner) = self.table.resolve_global_or_qualified_name(name.as_str()) else {
            return false;
        };
        let mut seen = FxHashSet::default();
        while seen.insert(owner) {
            let Some(base) = self.table.extends_name(owner) else {
                return true;
            };
            let Some(next) = self
                .table
                .resolve_oop_reference_for_owner(owner, base.as_str())
            else {
                return false;
            };
            owner = next;
        }
        // A cycle of EXTENDS is reported by the inheritance checks.
        true
    }

    fn function_block_initializer_member_type(
        &mut self,
        type_id: TypeId,
        field_name: &SmolStr,
        range: TextRange,
    ) -> Option<TypeId> {
        let Some(symbol_id) = self
            .table
            .resolve_member_symbol_in_type(type_id, field_name.as_str())
        else {
            self.diagnostics.error(
                DiagnosticCode::UndefinedField,
                range,
                format!("unknown aggregate field '{field_name}'"),
            );
            return None;
        };
        let symbol = self.table.get(symbol_id)?;
        let kind = symbol.kind.clone();
        let symbol_type_id = symbol.type_id;
        let visibility = symbol.visibility;
        match kind {
            SymbolKind::Parameter {
                direction: ParamDirection::In | ParamDirection::Out,
            } => Some(symbol_type_id),
            SymbolKind::Parameter {
                direction: ParamDirection::InOut,
            } => {
                self.diagnostics.error(
                    DiagnosticCode::InvalidOperation,
                    range,
                    "VAR_IN_OUT members cannot be initialized through aggregate syntax",
                );
                None
            }
            SymbolKind::Variable {
                qualifier: VarQualifier::Temp | VarQualifier::External | VarQualifier::InOut,
            } => {
                self.diagnostics.error(
                    DiagnosticCode::InvalidOperation,
                    range,
                    "temporary and external members cannot be initialized through aggregate syntax",
                );
                None
            }
            SymbolKind::Variable { .. } if visibility == Visibility::Public => Some(symbol_type_id),
            SymbolKind::Variable { .. } => {
                self.diagnostics.error(
                    DiagnosticCode::InvalidOperation,
                    range,
                    "private members cannot be initialized through aggregate syntax",
                );
                None
            }
            _ => {
                self.diagnostics.error(
                    DiagnosticCode::InvalidOperation,
                    range,
                    "member cannot be initialized through aggregate syntax",
                );
                None
            }
        }
    }

    pub(super) fn collect_var_access_block(&mut self, node: &SyntaxNode) {
        let use_global_scope = self.in_configuration_scope();
        let previous_scope = self.table.current_scope();
        if use_global_scope {
            self.table.set_current_scope(ScopeId::GLOBAL);
        }
        for access_decl in node
            .children()
            .filter(|n| n.kind() == SyntaxKind::AccessDecl)
        {
            let Some((name, range)) = access_decl
                .children()
                .find(|n| n.kind() == SyntaxKind::Name)
                .and_then(|n| name_from_node(&n))
            else {
                continue;
            };
            let type_id = access_decl
                .children()
                .find(|n| n.kind() == SyntaxKind::TypeRef)
                .map(|n| self.resolve_type_from_ref(&n))
                .unwrap_or(LEGACY_UNKNOWN_TYPE_ID);

            let mode = access_decl_mode(&access_decl);
            let kind = match mode {
                AccessMode::ReadOnly => SymbolKind::Constant,
                AccessMode::ReadWrite => SymbolKind::Variable {
                    qualifier: VarQualifier::Access,
                },
            };

            let mut symbol = Symbol::new(SymbolId::UNKNOWN, name, kind, type_id, range);
            symbol.parent = self.current_parent();
            self.declare_symbol(symbol);
        }
        if use_global_scope {
            self.table.set_current_scope(previous_scope);
        }
    }

    pub(super) fn collect_var_config_block(&mut self, node: &SyntaxNode) {
        if !self.in_configuration_scope() {
            self.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                node.text_range(),
                "VAR_CONFIG is only valid inside CONFIGURATION or RESOURCE declarations",
            );
        }

        for config_init in node
            .children()
            .filter(|n| n.kind() == SyntaxKind::ConfigInit)
        {
            if config_init
                .children()
                .all(|n| n.kind() != SyntaxKind::AccessPath)
            {
                self.diagnostics.error(
                    DiagnosticCode::InvalidOperation,
                    config_init.text_range(),
                    "VAR_CONFIG entry requires a target access path",
                );
            }

            if config_init
                .children()
                .all(|n| n.kind() != SyntaxKind::TypeRef)
            {
                self.diagnostics.error(
                    DiagnosticCode::InvalidOperation,
                    config_init.text_range(),
                    "VAR_CONFIG entry requires a declared type",
                );
            }
        }
    }

    fn in_configuration_scope(&self) -> bool {
        self.table
            .get_scope(self.table.current_scope())
            .is_some_and(|scope| {
                matches!(scope.kind, ScopeKind::Configuration | ScopeKind::Resource)
            })
    }
}

fn array_initializer_capacity(dimensions: &[(i64, i64)]) -> Option<u64> {
    dimensions
        .iter()
        .try_fold(1u64, |capacity, (lower, upper)| {
            let length = i128::from(*upper)
                .checked_sub(i128::from(*lower))?
                .checked_add(1)?;
            let length = u64::try_from(length).ok()?;
            capacity.checked_mul(length)
        })
}
