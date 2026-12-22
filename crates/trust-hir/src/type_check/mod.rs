//! Expression type inference for IEC 61131-3 Structured Text.
//!
//! This module provides type checking and inference for expressions and statements.

use rustc_hash::{FxHashMap, FxHashSet};
use smol_str::SmolStr;
use text_size::TextRange;

use crate::diagnostics::{DiagnosticBuilder, DiagnosticCode};
use crate::semantic::{SemanticOutcome, LEGACY_UNKNOWN_TYPE_ID};
use crate::symbols::{
    ParamDirection, ScopeId, ScopeKind, SymbolId, SymbolKind, SymbolTable, UsingResolution,
    VarQualifier, Visibility,
};
use crate::types::{ReferenceSpelling, Type, TypeId};
use trust_syntax::syntax::{SyntaxKind, SyntaxNode};

mod abstract_copies;
mod bit_literals;
mod bit_operators;
mod calls;
mod compatibility;
mod const_eval;
mod expr;
mod fb_init_args;
mod helpers;
mod integer_bits;
mod literal_range;
mod literals;
mod ops;
mod property_access;
mod reference_copies;
mod reference_inputs;
mod standard;
mod stmt;
mod symbol_resolve;
mod validation;

pub(crate) use fb_init_args::check_fb_init_arguments;
pub(crate) use integer_bits::constant_bits;
pub(crate) use literal_range::untyped_literal_out_of_range_message;
pub(crate) use literals::{exact_int_literal_value, integer_type_range_fits, string_literal_info};
pub use ops::{BinaryOp, UnaryOp};
pub(crate) use property_access::{property_accessor_declaration, PropertyAccessor};
pub(crate) use standard::{is_conversion_function_name, is_standard_function_name};

fn non_value_role(kind: &SymbolKind) -> Option<&'static str> {
    match kind {
        SymbolKind::Type | SymbolKind::Class | SymbolKind::Interface => Some("type"),
        SymbolKind::FunctionBlock => Some("function block type"),
        SymbolKind::Function { .. } => Some("function"),
        SymbolKind::Method { .. } => Some("method"),
        SymbolKind::Namespace => Some("namespace"),
        SymbolKind::Program => Some("program"),
        SymbolKind::Configuration => Some("configuration"),
        SymbolKind::Resource => Some("resource"),
        SymbolKind::Task => Some("task"),
        SymbolKind::ProgramInstance => Some("program instance"),
        SymbolKind::Action => Some("action"),
        SymbolKind::Variable { .. }
        | SymbolKind::Constant
        | SymbolKind::EnumValue { .. }
        | SymbolKind::Parameter { .. }
        | SymbolKind::Property { .. } => None,
    }
}

/// Type checker for expressions and statements.
pub struct TypeChecker<'a> {
    symbols: &'a mut SymbolTable,
    diagnostics: &'a mut DiagnosticBuilder,
    current_scope: ScopeId,
    /// The expected return type of the current function (None for procedures/programs).
    current_function_return: Option<TypeId>,
    current_pou_symbol: Option<SymbolId>,
    /// The property whose `SET` is checked: inside it, the property's name is the setter's input,
    /// not a read of the property (specification 04, "truST PROPERTY access extension").
    current_property_set: Option<SymbolId>,
    saw_return_value: bool,
    return_value_definitely_assigned: bool,
    this_type: Option<TypeId>,
    super_type: Option<TypeId>,
    loop_stack: Vec<LoopContext>,
    /// How many `__TRY` constructs the checked statement lies in (specification 06 §15).
    try_depth: u32,
    /// For each `__FINALLY` clause the checked statement lies in, the loops around it.
    finally_loops: Vec<usize>,
    label_scopes: Vec<LabelScope>,
    expression_types: FxHashMap<(u32, u32), TypeId>,
    resolved_symbols: FxHashMap<(u32, u32), SymbolId>,
    written_arguments: FxHashSet<(u32, u32)>,
    /// The calls whose bit string type their untyped literal inputs leave open, by range
    /// (`bit_literals`).
    open_bit_calls: FxHashMap<(u32, u32), bit_literals::OpenBitCall>,
}

pub(crate) struct ExprChecker<'a, 'b> {
    checker: &'b mut TypeChecker<'a>,
}

pub(crate) struct StmtChecker<'a, 'b> {
    checker: &'b mut TypeChecker<'a>,
}

pub(crate) struct CallChecker<'a, 'b> {
    checker: &'b mut TypeChecker<'a>,
}

pub(crate) struct StandardChecker<'a, 'b> {
    checker: &'b mut TypeChecker<'a>,
}

pub(crate) struct ResolveChecker<'a, 'b> {
    checker: &'b mut TypeChecker<'a>,
}

pub(crate) struct ResolveCheckerRef<'a, 'b> {
    checker: &'b TypeChecker<'a>,
}

impl<'a> TypeChecker<'a> {
    pub(crate) fn expr(&mut self) -> ExprChecker<'a, '_> {
        ExprChecker { checker: self }
    }

    pub(crate) fn stmt(&mut self) -> StmtChecker<'a, '_> {
        StmtChecker { checker: self }
    }

    pub(crate) fn calls(&mut self) -> CallChecker<'a, '_> {
        CallChecker { checker: self }
    }

    pub(crate) fn standard(&mut self) -> StandardChecker<'a, '_> {
        StandardChecker { checker: self }
    }

    pub(crate) fn resolve(&mut self) -> ResolveChecker<'a, '_> {
        ResolveChecker { checker: self }
    }

    pub(crate) fn resolve_ref(&self) -> ResolveCheckerRef<'a, '_> {
        ResolveCheckerRef { checker: self }
    }

    /// Infers the type of an expression.
    pub fn check_expression(&mut self, node: &SyntaxNode) -> TypeId {
        self.expr().check_expression(node)
    }

    /// Checks a statement for type errors.
    pub fn check_statement(&mut self, node: &SyntaxNode) {
        self.stmt().check_statement(node);
    }

    /// Emits missing return diagnostics after statement checks.
    pub fn finish_return_checks(&mut self, node: &SyntaxNode) {
        self.stmt().finish_return_checks(node);
    }

    pub(crate) fn take_expression_types(&mut self) -> FxHashMap<(u32, u32), TypeId> {
        std::mem::take(&mut self.expression_types)
    }

    pub(crate) fn take_resolved_symbols(&mut self) -> FxHashMap<(u32, u32), SymbolId> {
        std::mem::take(&mut self.resolved_symbols)
    }

    pub(crate) fn take_written_arguments(&mut self) -> FxHashSet<(u32, u32)> {
        std::mem::take(&mut self.written_arguments)
    }

    /// Records an argument expression that a call binds to an output or in-out parameter: the
    /// call writes it (specification 28 §6, `crate::access`).
    fn record_written_argument(&mut self, node: &SyntaxNode) {
        let range = node.text_range();
        self.written_arguments
            .insert((u32::from(range.start()), u32::from(range.end())));
    }

    /// Records the symbol `node` resolved to: a name, a member, a call's callee or, for a call
    /// node, the POU whose parameters the call binds. The compiled-program generator reads these
    /// instead of resolving names again (specification 44 §3).
    fn record_resolved_symbol(&mut self, node: &SyntaxNode, symbol: SymbolId) {
        let range = node.text_range();
        self.resolved_symbols
            .insert((u32::from(range.start()), u32::from(range.end())), symbol);
    }

    fn record_expression_type(&mut self, node: &SyntaxNode, type_id: TypeId) -> TypeId {
        let range = node.text_range();
        self.expression_types
            .insert((u32::from(range.start()), u32::from(range.end())), type_id);
        type_id
    }

    /// The type that this check recorded for the expression `node`.
    fn recorded_type(&self, node: &SyntaxNode) -> Option<TypeId> {
        let range = node.text_range();
        self.expression_types
            .get(&(u32::from(range.start()), u32::from(range.end())))
            .copied()
    }

    fn legacy_type_from_outcome(&self, outcome: SemanticOutcome<TypeId>) -> TypeId {
        match outcome {
            SemanticOutcome::Resolved(type_id) => type_id,
            SemanticOutcome::Unknown { .. }
            | SemanticOutcome::Ambiguous { .. }
            | SemanticOutcome::WrongKind { .. }
            | SemanticOutcome::SuppressedCascade { .. }
            | SemanticOutcome::InvariantViolation { .. } => LEGACY_UNKNOWN_TYPE_ID,
        }
    }

    fn unknown_type_outcome(&self, range: TextRange) -> SemanticOutcome<TypeId> {
        SemanticOutcome::Unknown {
            name: None,
            range: Some(range),
        }
    }

    fn suppressed_type_outcome(
        &self,
        primary: DiagnosticCode,
        range: TextRange,
    ) -> SemanticOutcome<TypeId> {
        SemanticOutcome::SuppressedCascade {
            primary,
            range: Some(range),
        }
    }

    fn diagnostic_type_outcome(
        &mut self,
        code: DiagnosticCode,
        range: TextRange,
        message: impl Into<String>,
    ) -> SemanticOutcome<TypeId> {
        self.diagnostics.error(code, range, message);
        self.suppressed_type_outcome(code, range)
    }

    fn legacy_suppressed_type(&self, primary: DiagnosticCode, range: TextRange) -> TypeId {
        self.legacy_type_from_outcome(self.suppressed_type_outcome(primary, range))
    }

    fn legacy_diagnostic_type(
        &mut self,
        code: DiagnosticCode,
        range: TextRange,
        message: impl Into<String>,
    ) -> TypeId {
        let outcome = self.diagnostic_type_outcome(code, range, message);
        self.legacy_type_from_outcome(outcome)
    }
}

#[derive(Debug, Clone)]
struct LoopContext {
    restricted: FxHashSet<SymbolId>,
}

#[derive(Debug, Clone)]
struct LabelScope {
    labels: FxHashSet<SmolStr>,
    pending_jumps: Vec<(SmolStr, SmolStr, TextRange)>,
}

#[derive(Debug, Default)]
struct CaseLabelTracker {
    ints: FxHashMap<i64, TextRange>,
    ranges: Vec<(i64, i64)>,
}

impl CaseLabelTracker {
    fn covers(&self, value: i64) -> bool {
        if self.ints.contains_key(&value) {
            return true;
        }
        self.ranges
            .iter()
            .any(|(lower, upper)| value >= *lower && value <= *upper)
    }
}

fn is_expression_kind(kind: SyntaxKind) -> bool {
    kind.is_initializer_expression_node()
}

fn is_statement_kind(kind: SyntaxKind) -> bool {
    kind.is_statement_node()
}

fn first_expression_child(node: &SyntaxNode) -> Option<SyntaxNode> {
    node.children()
        .find(|child| is_expression_kind(child.kind()))
}

/// Whether `node`, inside any parentheses, is an `ADR(...)` call. `ADR` is a keyword, so the call
/// is always the address-of operator: no user POU can take its name.
fn is_explicit_adr(node: &SyntaxNode) -> bool {
    let mut node = node.clone();
    while node.kind() == SyntaxKind::ParenExpr {
        match node.children().next() {
            Some(inner) => node = inner,
            None => return false,
        }
    }
    node.kind() == SyntaxKind::AddrExpr
}

/// Whether `node` is `THIS` or `SUPER`, or CODESYS's `THIS^` or `SUPER^`, which name the same
/// (specification 04).
fn is_this_or_super(node: &SyntaxNode) -> bool {
    let node = match node.kind() {
        SyntaxKind::DerefExpr => match node.children().next() {
            Some(inner) => inner,
            None => return false,
        },
        _ => node.clone(),
    };
    matches!(node.kind(), SyntaxKind::ThisExpr | SyntaxKind::SuperExpr)
}

/// Whether `node` is `SUPER` or CODESYS's `SUPER^`, which names the same (specification 04).
fn is_super(node: &SyntaxNode) -> bool {
    match node.kind() {
        SyntaxKind::SuperExpr => true,
        SyntaxKind::DerefExpr => node
            .children()
            .next()
            .is_some_and(|inner| inner.kind() == SyntaxKind::SuperExpr),
        _ => false,
    }
}

fn last_expression_child(node: &SyntaxNode) -> Option<SyntaxNode> {
    node.children()
        .filter(|child| is_expression_kind(child.kind()))
        .last()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_binary_op_from_node() {
        // Basic test that BinaryOp enum is defined correctly
        assert!(BinaryOp::Add.is_arithmetic());
        assert!(BinaryOp::Eq.is_comparison());
        assert!(BinaryOp::And.is_logical());
    }
}
