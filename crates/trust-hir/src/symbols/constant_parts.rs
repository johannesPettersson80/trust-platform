//! A part of a constant whose type holds members, read where a value is needed at compile time.
//!
//! A constant of a structure, a union, or an array of either has no value at compile time, so
//! neither it nor its members are operands of a constant expression where the build needs a value
//! before the program runs: an array's bounds, a subrange's limits, a string's length, a `CASE`
//! label, and an elementary variable's or constant's initial value (specification 03 §3;
//! `docs/IEC_DECISIONS.md`, 2026-12-13). Every place that refuses such a part says so in the same
//! words.

use rustc_hash::FxHashSet;
use smol_str::SmolStr;
use trust_syntax::syntax::{SyntaxKind, SyntaxNode};

use super::{ScopeId, Symbol, SymbolKind, SymbolTable};
use crate::types::{Type, TypeId};

/// Why `path`, read where a value is needed at compile time, is refused when it reads a member of
/// a constant whose type holds members: `Limits.Count`, `Steps[1].Count`, or `Cell.Limits.Count`
/// for a structure constant `Limits` of the namespace `Cell`. `constant_with_members` gets the
/// names along the path, at least one, and tells how many of them name such a constant, where they
/// do. `None` for every other expression, which the caller judges as before, and for a path
/// without names, such as the bit `(WORD#1).0` of a literal (specification 02, Table 17), which
/// names no constant.
pub(crate) fn constant_part_refusal_by(
    path: &SyntaxNode,
    constant_with_members: impl FnOnce(&[SmolStr]) -> Option<usize>,
) -> Option<String> {
    if path.kind() != SyntaxKind::FieldExpr {
        return None;
    }
    let names: Vec<SmolStr> = path
        .descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .filter(|token| token.kind() == SyntaxKind::Ident)
        .map(|token| SmolStr::new(token.text()))
        .collect();
    if names.is_empty() {
        return None;
    }
    let taken = constant_with_members(&names)?;
    Some(format!(
        "'{}' is part of the constant '{}', which has no value at compile time: use an elementary constant here",
        path.text().to_string().trim(),
        names[..taken].join(".")
    ))
}

impl SymbolTable {
    /// [`constant_part_refusal_by`] for `path`, read from `scope`, of a constant that this table
    /// holds.
    pub(crate) fn constant_part_refusal(
        &self,
        path: &SyntaxNode,
        scope: ScopeId,
    ) -> Option<String> {
        constant_part_refusal_by(path, |names| {
            self.path_root(names, scope)
                .and_then(|(taken, symbol)| self.is_constant_with_members(symbol).then_some(taken))
        })
    }

    /// The symbol with which the path of `names`, read from `scope`, starts, after any namespaces
    /// that qualify it, and how many of `names` name it; `None` where no shorter prefix than the
    /// whole path names a symbol of this table.
    pub(crate) fn path_root(&self, names: &[SmolStr], scope: ScopeId) -> Option<(usize, &Symbol)> {
        (1..names.len()).find_map(|taken| {
            let symbol_id = if taken == 1 {
                self.resolve(names[0].as_str(), scope)
            } else {
                self.resolve_qualified(&names[..taken])
            }?;
            let symbol = self.get(symbol_id)?;
            (!matches!(symbol.kind, SymbolKind::Namespace)).then_some((taken, symbol))
        })
    }

    /// Whether `symbol` is a constant whose type holds members.
    pub(crate) fn is_constant_with_members(&self, symbol: &Symbol) -> bool {
        (symbol.is_constant || matches!(symbol.kind, SymbolKind::Constant))
            && self.holds_members(symbol.type_id)
    }

    /// Whether a value of `type_id` holds members: a structure, a union, or an array of either.
    /// The walk through the elements ends at a type that it has seen: an array whose element type
    /// is itself, which its declaration refuses as a type that contains itself, holds none
    /// (specification 26 §7).
    fn holds_members(&self, type_id: TypeId) -> bool {
        let mut seen = FxHashSet::default();
        let mut current = self.resolve_alias_type(type_id);
        while seen.insert(current) {
            match self.type_by_id(current) {
                Some(Type::Struct { .. } | Type::Union { .. }) => return true,
                Some(Type::Array { element, .. }) => current = self.resolve_alias_type(*element),
                _ => return false,
            }
        }
        false
    }
}
