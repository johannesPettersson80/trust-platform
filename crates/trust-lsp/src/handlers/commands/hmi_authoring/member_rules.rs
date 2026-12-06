//! The binding rules of an instance's members in the editor's declarations (specification 39, §7
//! items 2 and 6), taken from the runtime's code rather than written again: a property names the
//! variable its GET returns when the program's lowering keeps it as an alias of that variable
//! (`trust_runtime::harness::file_property_aliases`), and what the HMI cannot write is answered by
//! the runtime's write rule (`block_member_write_block`) over the edited declarations.

use trust_hir::semantic::SemanticOutcome;
use trust_hir::symbols::{Symbol, SymbolId, SymbolKind, VarQualifier};
use trust_runtime::hmi::binding_checks::{block_member_write_block, Declared, DeclaringBlock};
use trust_runtime::program_model::PropertyAlias;

use super::declarations::Declarations;

/// A function block or class of the edited declarations, as the write rule reads it.
struct Block<'a> {
    declarations: &'a Declarations,
    id: SymbolId,
    name: String,
    base: Option<String>,
}

impl<'a> Block<'a> {
    /// The function block or class named `name`.
    fn of(declarations: &'a Declarations, name: &str) -> Option<Self> {
        let symbol = declarations.symbol(name).filter(|symbol| {
            matches!(symbol.kind, SymbolKind::FunctionBlock | SymbolKind::Class)
        })?;
        Some(Self {
            declarations,
            id: symbol.id,
            name: declarations.name(symbol.id),
            base: declarations
                .base_id(symbol.id)
                .map(|base| declarations.name(base)),
        })
    }

    /// What it declares itself named `member`.
    fn member(&self, member: &str) -> Option<&'a Symbol> {
        self.declarations
            .members_of(self.id)
            .find(|symbol| symbol.name.eq_ignore_ascii_case(member))
    }
}

impl DeclaringBlock for Block<'_> {
    fn name(&self) -> &str {
        &self.name
    }

    /// As the program's lowering keeps a block: its parameters, the variables that an instance
    /// holds (`VAR` and `VAR_STAT`, constants among them), and its methods, a property's GET among
    /// them. A temporary and a `VAR_EXTERNAL` are no member of an instance, nor a property's SET.
    fn declared(&self, member: &str) -> Option<Declared> {
        let symbol = self.member(member)?;
        let in_the_instance = |qualifier: VarQualifier| {
            matches!(qualifier, VarQualifier::Local | VarQualifier::Static)
        };
        match symbol.kind {
            SymbolKind::Parameter { direction } => Some(Declared::Parameter(direction)),
            SymbolKind::Variable { qualifier } if in_the_instance(qualifier) => {
                Some(Declared::Variable {
                    constant: symbol.is_constant,
                })
            }
            SymbolKind::Constant if symbol.declared_qualifier.is_some_and(in_the_instance) => {
                Some(Declared::Variable { constant: true })
            }
            SymbolKind::Property { has_get: true, .. } => Some(Declared::Method(
                self.declarations.property_alias(self.id, member),
            )),
            SymbolKind::Method { .. } => Some(Declared::Method(None)),
            _ => None,
        }
    }

    fn declares_set(&self, property: &str) -> bool {
        self.member(property)
            .is_some_and(|symbol| matches!(symbol.kind, SymbolKind::Property { has_set: true, .. }))
    }

    fn base(&self) -> Option<&str> {
        self.base.as_deref()
    }
}

impl Declarations {
    /// Why the member `member` of an instance of the function block or class `type_name` cannot
    /// be written from outside it, if it cannot, as the runtime answers (§7 item 6).
    pub(in crate::handlers::commands) fn member_write_block(
        &self,
        type_name: &str,
        member: &str,
    ) -> Option<String> {
        block_member_write_block(&|name: &str| Block::of(self, name), type_name, member)
    }

    /// The alias that the property `property` of the function block or class `block` is, as the
    /// program's lowering keeps it (specification 44 §5.8).
    pub(in crate::handlers::commands) fn property_alias(
        &self,
        block: SymbolId,
        property: &str,
    ) -> Option<PropertyAlias> {
        self.property_aliases
            .get(&self.name(block).to_ascii_uppercase())?
            .iter()
            .find(|alias| alias.name.eq_ignore_ascii_case(property))
            .cloned()
    }

    /// The block that the function block or class `block` extends.
    pub(in crate::handlers::commands) fn base_id(&self, block: SymbolId) -> Option<SymbolId> {
        match self.symbols.extends_reference(block)?.outcome() {
            SemanticOutcome::Resolved(base) => Some(*base),
            _ => None,
        }
    }

    /// Whether the first part of `path` that names no variable, the whole path when every part
    /// before it does, names a member that the type of the instance holding it declares or
    /// inherits: a property, a `VAR_EXTERNAL`, a `VAR_IN_OUT`, a temporary or a method is such a
    /// member, which no binding names (§7 item 2), and neither does a path through one.
    pub(in crate::handlers::commands) fn names_a_member(&self, path: &str) -> bool {
        let first_unnamed = path
            .match_indices('.')
            .map(|(dot, _)| &path[..dot])
            .find(|part| self.resolve(part).is_none())
            .unwrap_or(path);
        self.declares_member(first_unnamed)
    }

    /// Whether the last part of `path` is a member that the type of the instance holding it
    /// declares or inherits.
    fn declares_member(&self, path: &str) -> bool {
        let Some((holder, member)) = path.rsplit_once('.') else {
            return false;
        };
        let Some(mut level) = self
            .resolve(holder)
            .and_then(|node| self.symbol(&node.type_name))
            .map(|symbol| symbol.id)
        else {
            return false;
        };
        let mut visited = std::collections::HashSet::new();
        while visited.insert(level) {
            if self
                .members_of(level)
                .any(|symbol| symbol.name.eq_ignore_ascii_case(member))
            {
                return true;
            }
            let Some(base) = self.base_id(level) else {
                return false;
            };
            level = base;
        }
        false
    }

    /// What `owner` declares itself.
    pub(in crate::handlers::commands) fn members_of(
        &self,
        owner: SymbolId,
    ) -> impl Iterator<Item = &Symbol> {
        self.members
            .get(&owner)
            .into_iter()
            .flatten()
            .filter_map(|id| self.symbols.get(*id))
    }
}
