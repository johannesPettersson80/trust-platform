//! A value copied into an abstract class or function block. An abstract type "cannot be
//! instantiated" (IEC 61131-3 Ed.3 §6.6.5.8.2), so a variable of it, an in-out or a dereferenced
//! reference, holds an instance of a type derived from it, and two such instances may be of
//! different types: a copy by the abstract type would copy the part they share into an instance of
//! another type. CODESYS refuses the assignment (C0511, "The concrete function blocks may have
//! different types and therefore cannot be copied"), and so does truST, wherever a value is copied:
//! an assignment, and an argument for an input, which holds a copy of its value (specification 44
//! §6.2). Each refusal comes where the types would otherwise allow the copy, so a value of another
//! type keeps its own error. Specification 04, section 5, rule 8.

use super::*;

impl TypeChecker<'_> {
    /// Refuses an assignment of a value of `source` to `target_node`, of type `target`, that copies
    /// the value into an abstract class or function block, an error (`E202`) at the target; true
    /// when it does.
    pub(super) fn refuse_copy_into_abstract(
        &mut self,
        target_node: &SyntaxNode,
        target: TypeId,
        source: TypeId,
    ) -> bool {
        let copied_into = self.copied_into(target, source);
        let Some((what, name)) = self.abstract_type(copied_into, source) else {
            return false;
        };
        self.diagnostics.error(
            DiagnosticCode::InvalidOperation,
            significant_range(target_node),
            format!(
                "cannot copy a value into ABSTRACT {what} '{name}': the instances may be of \
                 different derived types"
            ),
        );
        true
    }

    /// Refuses an argument of `source` for the input `param` of type `target` when the input is an
    /// abstract class or function block, which would hold a copy of the argument, an error
    /// (`E202`) at `range`; true when it does. An input that is a reference binds its argument.
    pub(super) fn refuse_abstract_input_argument(
        &mut self,
        param: &str,
        target: TypeId,
        source: TypeId,
        range: TextRange,
    ) -> bool {
        let Some((what, name)) = self.abstract_type(target, source) else {
            return false;
        };
        self.diagnostics.error(
            DiagnosticCode::InvalidOperation,
            range,
            format!(
                "cannot copy a value into input '{param}' of ABSTRACT {what} '{name}': the \
                 instances may be of different derived types; declare it VAR_IN_OUT or a \
                 reference instead"
            ),
        );
        true
    }

    /// The type that an assignment of a value of `source` to a target of `target` copies into. A
    /// reference target takes a value that is no reference and not `NULL` into the variable it
    /// references, as only the CODESYS profile allows (DEV-031); a reference or `NULL` rebinds it.
    fn copied_into(&self, target: TypeId, source: TypeId) -> TypeId {
        let target = self.resolve_alias_type(target);
        match self.symbols.type_by_id(target) {
            Some(Type::Reference {
                target: referenced, ..
            })
                if !matches!(
                    self.symbols.type_by_id(self.resolve_alias_type(source)),
                    Some(Type::Reference { .. } | Type::Null)
                ) =>
            {
                *referenced
            }
            _ => target,
        }
    }

    /// The abstract class or function block that `type_id` is, as its kind and name, for a copy of
    /// a value of `source`; none for a source whose type is unknown, which has its error already.
    fn abstract_type(&self, type_id: TypeId, source: TypeId) -> Option<(&'static str, SmolStr)> {
        if self.resolve_alias_type(source) == TypeId::UNKNOWN {
            return None;
        }
        let (what, name) = match self.symbols.type_by_id(self.resolve_alias_type(type_id))? {
            Type::Class { name } => ("class", name),
            Type::FunctionBlock { name } => ("function block", name),
            _ => return None,
        };
        let symbol = self
            .symbols
            .resolve_global_or_qualified_name(name.as_str())
            .and_then(|id| self.symbols.get(id))?;
        symbol
            .modifiers
            .is_abstract
            .then(|| (what, symbol.name.clone()))
    }
}

/// The range of `node` from its first token to its last that is not trivia.
fn significant_range(node: &SyntaxNode) -> TextRange {
    let mut tokens = node
        .descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .filter(|token| !token.kind().is_trivia());
    let Some(first) = tokens.next() else {
        return node.text_range();
    };
    let end = tokens
        .last()
        .map_or(first.text_range().end(), |last| last.text_range().end());
    TextRange::new(first.text_range().start(), end)
}
