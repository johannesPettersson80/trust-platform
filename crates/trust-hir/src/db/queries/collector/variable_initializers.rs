use super::precollect::const_block_is_precollectable;
use super::*;
use crate::db::diagnostics::is_expression_kind;
use crate::db::queries::collector::const_utils::{
    qualified_const_parts, scope_chain_for_node, ConstEvalError,
};
use crate::symbols::{EnumValueResolution, UsingResolution};
use crate::type_check::{
    exact_int_literal_value, integer_type_range_fits, is_conversion_function_name,
    is_standard_function_name, untyped_literal_out_of_range_message, BinaryOp, TypeChecker,
    UnaryOp,
};

impl SymbolCollector<'_> {
    pub(super) fn check_variable_initializer_constant_expressions(&mut self, root: &SyntaxNode) {
        for block in root
            .descendants()
            .filter(|node| node.kind() == SyntaxKind::VarBlock)
        {
            let constancy = if !var_block_is_constant(&block) {
                Constancy::Variable
            } else if const_block_is_precollectable(&block) {
                Constancy::Evaluated
            } else {
                Constancy::NotEvaluated
            };
            for declaration in block
                .children()
                .filter(|node| node.kind() == SyntaxKind::VarDecl)
            {
                let Some(name_node) = declaration
                    .children()
                    .find(|node| node.kind() == SyntaxKind::Name)
                else {
                    continue;
                };
                let Some((name, range)) = name_from_node(&name_node) else {
                    continue;
                };
                let Some(symbol_id) = self.table.lookup_by_name_range(name.as_str(), range) else {
                    continue;
                };
                let Some(symbol) = self.table.get(symbol_id) else {
                    continue;
                };
                let type_id = symbol.type_id;
                let scope = symbol
                    .parent
                    .and_then(|parent| self.table.scope_for_owner(parent))
                    .unwrap_or(ScopeId::GLOBAL);
                let Some(expr) = declaration
                    .children()
                    .find(|node| is_expression_kind(node.kind()))
                else {
                    continue;
                };
                let errors = self.diagnostics.error_count();
                self.check_variable_initializer_constant_expression(
                    type_id, &expr, scope, constancy,
                );
                if self.diagnostics.error_count() == errors {
                    self.check_initializer_bit_operators(&expr, scope);
                }
            }
        }
    }

    fn check_variable_initializer_constant_expression(
        &mut self,
        type_id: TypeId,
        expr: &SyntaxNode,
        scope: ScopeId,
        constancy: Constancy,
    ) {
        let resolved = self.table.resolve_alias_type(type_id);
        let Some(target) = self.table.type_by_id(resolved) else {
            return;
        };
        if matches!(target, Type::Reference { .. }) && is_unqualified_ref_call(expr) {
            self.check_reference_variable_initializer(type_id, expr, scope);
            return;
        }
        if !target.is_integer() {
            match self.initializer_const_violation(expr, scope) {
                // An evaluated constant's initial value is worked out with the other constants,
                // which say once that it reads a part of a constant with members
                // (`evaluate_constants`).
                Some(InitializerConstViolation::ConstantPart(_))
                    if constancy == Constancy::Evaluated => {}
                Some(violation) => self.report_initializer_violation(expr, violation),
                None => {}
            }
            return;
        }

        // An untyped integer literal outside the declared type's base integer range is a range
        // error, as in an assignment. It is a literal, so it is not reported as a non-constant
        // expression. A subrange's own bounds are checked by the initializer bound check below,
        // so only its base type counts here.
        let base_id = match target {
            Type::Subrange { base, .. } => self.table.resolve_alias_type(*base),
            _ => resolved,
        };
        let Some(base_type) = self.table.type_by_id(base_id) else {
            return;
        };
        let type_name = self.table.type_name(base_id).unwrap_or_else(|| "?".into());
        if let Some(message) =
            untyped_literal_out_of_range_message(expr, base_type, type_name.as_str())
        {
            self.diagnostics
                .error(DiagnosticCode::OutOfRange, expr.text_range(), message);
            return;
        }

        match constancy {
            Constancy::Variable => {}
            // The constant evaluation judges an evaluated constant's integer initial value.
            Constancy::Evaluated => return,
            // It does not work out a constant input's, output's, temporary's or static's, which is
            // refused here when it reads a part of a constant with members, as a variable's is.
            Constancy::NotEvaluated => {
                if let Some(violation @ InitializerConstViolation::ConstantPart(_)) =
                    self.initializer_const_violation(expr, scope)
                {
                    self.report_initializer_violation(expr, violation);
                }
                return;
            }
        }

        // A literal whose exact value fits the declared integer type is a valid constant; the
        // lowering then takes the value at that type.
        if let Some(value) = exact_int_literal_value(expr)
            && self.integer_literal_fits_type(type_id, value)
        {
            return;
        }

        // A conversion of constant arguments, which the CODESYS profiles take as a constant
        // (specification 03), is not an integer this check works out: the build converts it by
        // the program's conversion rules (specification 44 §6.7). The structural check of the
        // other types judges it.
        if self.table.dialect().is_codesys() && contains_conversion_call(expr) {
            if let Some(violation) = self.initializer_const_violation(expr, scope) {
                self.report_initializer_violation(expr, violation);
            }
            return;
        }

        let scopes = scope_chain_for_node(expr);
        let mut guard = FxHashSet::default();
        match self.try_eval_int_expr(expr, &scopes, &mut guard, false) {
            Ok(_) | Err(ConstEvalError::TypedBits) => {}
            // The name of a variable, or of a constant whose number this check does not know and the
            // build works out, such as one that a conversion makes.
            Err(ConstEvalError::UndefinedName(name))
                if self.table.resolve(name.as_str(), scope).is_some() =>
            {
                if let Some(violation) = self.initializer_const_violation(expr, scope) {
                    self.report_initializer_violation(expr, violation);
                }
            }
            Err(ConstEvalError::NotConstant) => {
                self.diagnostics.error(
                    DiagnosticCode::InvalidOperation,
                    expr.text_range(),
                    "variable initializer must be a literal or constant expression",
                );
            }
            Err(err) => self.report_default_const_eval_error(err, expr.text_range()),
        }
    }

    /// Reports `violation`, which the initializer `expr` breaks: E202 for a value that is no
    /// constant (specification 03), and the resolution error for a name that does not resolve.
    fn report_initializer_violation(
        &mut self,
        expr: &SyntaxNode,
        violation: InitializerConstViolation,
    ) {
        let message = match violation {
                    InitializerConstViolation::Mutable(name) => format!(
                        "variable initializer must be a literal or constant expression: mutable dependency '{name}'"
                    ),
                    InitializerConstViolation::NonConstant => {
                        "variable initializer must be a literal or constant expression".to_string()
                    }
                    InitializerConstViolation::ConstantPart(refusal) => refusal,
                    InitializerConstViolation::Undefined(name) => {
                        self.diagnostics.error(
                            DiagnosticCode::UndefinedVariable,
                            expr.text_range(),
                            format!("undefined identifier '{name}'"),
                        );
                        return;
                    }
                    InitializerConstViolation::UndefinedCallable(name) => {
                        self.diagnostics.error(
                            DiagnosticCode::UndefinedFunction,
                            expr.text_range(),
                            format!("undefined function '{name}'"),
                        );
                        return;
                    }
                    InitializerConstViolation::Ambiguous(name) => {
                        self.diagnostics.error(
                            DiagnosticCode::CannotResolve,
                            expr.text_range(),
                            format!("ambiguous initializer reference '{name}'"),
                        );
                        return;
                    }
                    InitializerConstViolation::QualifiedOnly { name, type_name } => {
                        self.diagnostics.error(
                            DiagnosticCode::CannotResolve,
                            expr.text_range(),
                            crate::attributes::unqualified_value_message(&name, &type_name),
                        );
                        return;
                    }
                };
        self.diagnostics
            .error(DiagnosticCode::InvalidOperation, expr.text_range(), message);
    }

    /// Whether `value` fits the integer type `type_id`. A subrange is checked against its base
    /// type; its bounds are checked by `check_subrange_initializer`.
    fn integer_literal_fits_type(&self, type_id: TypeId, value: i128) -> bool {
        let resolved = self.table.resolve_alias_type(type_id);
        let base = match self.table.type_by_id(resolved) {
            Some(Type::Subrange { base, .. }) => self.table.resolve_alias_type(*base),
            _ => resolved,
        };
        self.table
            .type_by_id(base)
            .is_some_and(|ty| integer_type_range_fits(ty, value))
    }

    fn check_reference_variable_initializer(
        &mut self,
        type_id: TypeId,
        expr: &SyntaxNode,
        scope: ScopeId,
    ) {
        // IEC 61131-3 Ed.3 section 6.4.4.10.2 permits a reference
        // declaration to initialize from REF(existing storage). Reuse the
        // canonical expression checker so REF lvalue, visibility, lifetime,
        // and target-type rules remain owned by one semantic boundary.
        let current_pou = self.table.get_scope(scope).and_then(|data| data.owner);
        let (actual_type, compatible) = {
            let mut checker = TypeChecker::new(&mut self.table, &mut self.diagnostics, scope);
            checker.set_current_pou(current_pou);
            let actual_type = checker.check_expression(expr);
            let compatible = checker.is_assignable(type_id, actual_type);
            (actual_type, compatible)
        };
        if actual_type != TypeId::UNKNOWN && !compatible {
            self.diagnostics.error(
                DiagnosticCode::IncompatibleAssignment,
                expr.text_range(),
                "reference initializer type is incompatible with the declared reference type",
            );
        }
    }

    /// Checks the bit operators of the CODESYS initial value `expr` as those of a statement, whose
    /// value they give (specification 05 §4.3): operands that have no common type are refused where
    /// they stand. A value that is no constant is refused as such, by the caller or with the
    /// constants.
    fn check_initializer_bit_operators(&mut self, expr: &SyntaxNode, scope: ScopeId) {
        let is_bit_operator = |node: &SyntaxNode| match node.kind() {
            SyntaxKind::UnaryExpr => UnaryOp::from_node(node) == UnaryOp::Not,
            SyntaxKind::BinaryExpr => BinaryOp::from_node(node).is_logical(),
            _ => false,
        };
        if !self.table.dialect().is_codesys()
            || !expr.descendants().any(|node| is_bit_operator(&node))
            || self.initializer_const_violation(expr, scope).is_some()
        {
            return;
        }
        let current_pou = self.table.get_scope(scope).and_then(|data| data.owner);
        let mut checked: Option<TextRange> = None;
        for operator in expr.descendants().filter(is_bit_operator) {
            // An operator inside one that is checked is checked with it.
            if checked.is_some_and(|range| range.contains_range(operator.text_range())) {
                continue;
            }
            checked = Some(operator.text_range());
            let mut checker = TypeChecker::new(&mut self.table, &mut self.diagnostics, scope);
            checker.set_current_pou(current_pou);
            checker.check_expression(&operator);
        }
    }

    fn initializer_const_violation(
        &self,
        expr: &SyntaxNode,
        scope: ScopeId,
    ) -> Option<InitializerConstViolation> {
        match expr.kind() {
            SyntaxKind::Literal | SyntaxKind::SizeOfExpr => None,
            SyntaxKind::NameRef | SyntaxKind::FieldExpr => {
                self.initializer_reference_violation(expr, scope, true)
            }
            SyntaxKind::CallExpr => self.initializer_call_violation(expr, scope),
            SyntaxKind::DerefExpr
            | SyntaxKind::AddrExpr
            | SyntaxKind::ThisExpr
            | SyntaxKind::SuperExpr => Some(InitializerConstViolation::NonConstant),
            _ => {
                let children = expr
                    .children()
                    .filter(|child| is_expression_kind(child.kind()))
                    .collect::<Vec<_>>();
                if children.is_empty() {
                    return Some(InitializerConstViolation::NonConstant);
                }
                children
                    .iter()
                    .find_map(|child| self.initializer_const_violation(child, scope))
            }
        }
    }

    fn initializer_call_violation(
        &self,
        expr: &SyntaxNode,
        scope: ScopeId,
    ) -> Option<InitializerConstViolation> {
        let mut children = expr.children();
        let callee = children.next()?;
        let constructor_or_repetition = match callee.kind() {
            SyntaxKind::Literal
            | SyntaxKind::UnaryExpr
            | SyntaxKind::BinaryExpr
            | SyntaxKind::ParenExpr => self.initializer_const_violation(&callee, scope),
            SyntaxKind::NameRef | SyntaxKind::FieldExpr => {
                let standard = qualified_const_parts(&callee)
                    .filter(|parts| {
                        parts.len() == 1 && is_standard_function_name(parts[0].as_str())
                    })
                    .map(|parts| parts[0].clone());
                if self.initializer_reference_is_type(&callee, scope) {
                    None
                } else if let Some(name) = standard {
                    // Under the CODESYS profiles a type conversion is a constant when its
                    // arguments are (specification 03): the build works it out by the program's
                    // conversion rules (specification 44 §6.7). Every other standard function
                    // is not.
                    (!(self.table.dialect().is_codesys()
                        && is_conversion_function_name(name.as_str())))
                    .then_some(InitializerConstViolation::NonConstant)
                } else {
                    match self.initializer_reference_violation(&callee, scope, true) {
                        Some(InitializerConstViolation::Undefined(name)) => {
                            Some(InitializerConstViolation::UndefinedCallable(name))
                        }
                        violation => violation,
                    }
                }
            }
            _ => Some(InitializerConstViolation::NonConstant),
        };
        constructor_or_repetition.or_else(|| {
            expr.children()
                .find(|child| child.kind() == SyntaxKind::ArgList)
                .into_iter()
                .flat_map(|arguments| arguments.children())
                .filter(|child| child.kind() == SyntaxKind::Arg)
                .flat_map(|argument| argument.children().collect::<Vec<_>>())
                .filter(|child| is_expression_kind(child.kind()))
                .find_map(|child| self.initializer_const_violation(&child, scope))
        })
    }

    fn initializer_reference_is_type(&self, node: &SyntaxNode, scope: ScopeId) -> bool {
        let Some(parts) = qualified_const_parts(node) else {
            return false;
        };
        if parts.len() == 1
            && self
                .table
                .lookup_registered_type_name(parts[0].as_str())
                .is_some()
        {
            return true;
        }
        match self.resolve_initializer_reference(&parts, scope) {
            InitializerReferenceResolution::Found(symbol_id) => {
                self.table.get(symbol_id).is_some_and(|symbol| {
                    matches!(symbol.kind, SymbolKind::Type | SymbolKind::FunctionBlock)
                })
            }
            InitializerReferenceResolution::NotFound
            | InitializerReferenceResolution::Ambiguous => false,
        }
    }

    fn initializer_reference_violation(
        &self,
        node: &SyntaxNode,
        scope: ScopeId,
        report_resolution_failure: bool,
    ) -> Option<InitializerConstViolation> {
        let parts = qualified_const_parts(node)?;
        let name = parts.last()?.clone();
        // CODESYS qualified enum member access (`EnumType.Member`): the
        // referenced value is a constant of the enum type.
        if parts.len() >= 2
            && self
                .table
                .qualified_enum_member_type(
                    &parts[..parts.len() - 1].join("."),
                    name.as_str(),
                    scope,
                )
                .is_some()
        {
            return None;
        }
        let symbol_id = match self.resolve_initializer_reference(&parts, scope) {
            InitializerReferenceResolution::Found(symbol_id) => symbol_id,
            InitializerReferenceResolution::Ambiguous => {
                return report_resolution_failure
                    .then_some(InitializerConstViolation::Ambiguous(name));
            }
            InitializerReferenceResolution::NotFound => {
                if let Some(refusal) = self.table.constant_part_refusal(node, scope) {
                    return Some(InitializerConstViolation::ConstantPart(refusal));
                }
                if parts.len() > 1
                    && let InitializerReferenceResolution::Found(base_id) =
                        self.resolve_initializer_reference(&parts[..1], scope)
                    && self.table.get(base_id).is_some_and(|symbol| {
                        matches!(
                            symbol.kind,
                            SymbolKind::Variable { .. }
                                | SymbolKind::Parameter { .. }
                                | SymbolKind::Property { .. }
                        )
                    })
                {
                    return Some(InitializerConstViolation::Mutable(parts[0].clone()));
                }
                return report_resolution_failure
                    .then_some(InitializerConstViolation::Undefined(name));
            }
        };
        let Some(symbol) = self.table.get(symbol_id) else {
            if node.kind() == SyntaxKind::FieldExpr {
                return node
                    .children()
                    .filter(|child| is_expression_kind(child.kind()))
                    .find_map(|child| self.initializer_const_violation(&child, scope));
            }
            return None;
        };
        if parts.len() == 1
            && matches!(symbol.kind, SymbolKind::EnumValue { .. })
            && matches!(
                self.table.resolve_enum_value_by_name(name.as_str()),
                EnumValueResolution::Ambiguous
            )
        {
            return Some(InitializerConstViolation::Ambiguous(name));
        }
        // A bare value of an enumeration declared `{attribute 'qualified_only'}` (specification 02
        // §3.1).
        if parts.len() == 1
            && matches!(symbol.kind, SymbolKind::EnumValue { .. })
            && let Some(owner) = symbol.parent.and_then(|parent| self.table.get(parent))
            && owner.modifiers.qualified_only
        {
            return Some(InitializerConstViolation::QualifiedOnly {
                name,
                type_name: owner.name.clone(),
            });
        }
        if symbol.is_constant
            || matches!(
                symbol.kind,
                SymbolKind::Constant | SymbolKind::EnumValue { .. }
            )
        {
            None
        } else if matches!(
            symbol.kind,
            SymbolKind::Variable { .. }
                | SymbolKind::Parameter { .. }
                | SymbolKind::Property { .. }
        ) {
            Some(InitializerConstViolation::Mutable(name))
        } else {
            Some(InitializerConstViolation::NonConstant)
        }
    }

    fn resolve_initializer_reference(
        &self,
        parts: &[SmolStr],
        scope: ScopeId,
    ) -> InitializerReferenceResolution {
        if parts.len() > 1 {
            if let Some(symbol_id) = self.table.resolve_qualified(parts) {
                return InitializerReferenceResolution::Found(symbol_id);
            }
            // CODESYS qualified enum member access (`EnumType.Member`,
            // optionally namespace-qualified): the type-qualified form
            // resolves to the enum's value, a legal constant initializer.
            let (type_parts, member) = parts.split_at(parts.len() - 1);
            if let Some(type_symbol) =
                self.table
                    .enum_type_member_symbol(type_parts, member[0].as_str(), scope)
            {
                return InitializerReferenceResolution::Found(type_symbol);
            }
            return InitializerReferenceResolution::NotFound;
        }
        let Some(name) = parts.first() else {
            return InitializerReferenceResolution::NotFound;
        };
        let mut scope_id = Some(scope);
        while let Some(current) = scope_id {
            let Some(scope_data) = self.table.get_scope(current) else {
                break;
            };
            if let Some(symbol_id) = self.table.lookup_in_scope(current, name.as_str()) {
                return InitializerReferenceResolution::Found(symbol_id);
            }
            if matches!(scope_data.kind, ScopeKind::Class | ScopeKind::FunctionBlock)
                && let Some(symbol_id) = scope_data.owner.and_then(|owner| {
                    self.table
                        .resolve_member_symbol_in_hierarchy(owner, name.as_str())
                })
            {
                return InitializerReferenceResolution::Found(symbol_id);
            }
            match self.table.resolve_using_in_scope(scope_data, name.as_str()) {
                UsingResolution::Single(symbol_id) => {
                    return InitializerReferenceResolution::Found(symbol_id);
                }
                UsingResolution::Ambiguous => return InitializerReferenceResolution::Ambiguous,
                UsingResolution::None => scope_id = scope_data.parent,
            }
        }
        InitializerReferenceResolution::NotFound
    }
}

/// Whose check an initial value of a declaration's block has.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Constancy {
    /// A variable's: this check judges it.
    Variable,
    /// A constant's that the constant evaluation works out with the other constants and judges
    /// (`evaluate_constants`): a constant `VAR`, `VAR_GLOBAL` or `VAR_EXTERNAL` block's.
    Evaluated,
    /// A constant's that the constant evaluation does not work out: a constant input's, output's,
    /// in-out's, temporary's or static's (`const_block_is_precollectable`).
    NotEvaluated,
}

enum InitializerConstViolation {
    Mutable(SmolStr),
    NonConstant,
    /// A part of a constant whose type holds members, in the words that say so.
    ConstantPart(String),
    Undefined(SmolStr),
    UndefinedCallable(SmolStr),
    Ambiguous(SmolStr),
    /// A bare value of an enumeration declared `{attribute 'qualified_only'}`.
    QualifiedOnly {
        name: SmolStr,
        type_name: SmolStr,
    },
}

enum InitializerReferenceResolution {
    Found(SymbolId),
    NotFound,
    Ambiguous,
}

/// Whether `expr` calls a type conversion function anywhere: such a call of constant arguments is
/// a constant under the CODESYS profiles (specification 03).
fn contains_conversion_call(expr: &SyntaxNode) -> bool {
    expr.descendants()
        .filter(|node| node.kind() == SyntaxKind::CallExpr)
        .filter_map(|call| call.children().next())
        .filter_map(|callee| qualified_const_parts(&callee))
        .any(|parts| parts.len() == 1 && is_conversion_function_name(parts[0].as_str()))
}

fn is_unqualified_ref_call(expr: &SyntaxNode) -> bool {
    if expr.kind() != SyntaxKind::CallExpr {
        return false;
    }
    expr.children().next().is_some_and(|callee| {
        callee.kind() == SyntaxKind::NameRef
            && callee
                .descendants_with_tokens()
                .filter_map(|element| element.into_token())
                .any(|token| token.kind() == SyntaxKind::KwRef)
    })
}
