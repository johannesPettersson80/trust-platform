//! The names in the header of a function block, class or interface, after `EXTENDS` and
//! `IMPLEMENTS` (specification 04, rule 8 of "USING Directive"; checklist G436). Each is looked up
//! where the type is declared: in each scope from the one that holds the type outward, never among
//! the type's own members, so that a member named like the base does not hide it. A type imported
//! from another file keeps the `USING` directives of its own file, scope by scope, since the
//! importing file's directives say nothing about how the type's header reads.

use super::*;

impl SymbolTable {
    /// Records, for `owner` imported from another file, the namespaces that each scope around its
    /// header uses there, from its own scope outward (`header_using_levels` of its own table). Its
    /// header then reads no `USING` directive of this table's file, even where it has none.
    pub(crate) fn set_imported_header_usings(
        &mut self,
        owner: SymbolId,
        levels: Vec<Vec<Vec<SmolStr>>>,
    ) {
        self.imported_header_usings.insert(owner, levels);
    }

    /// The namespaces that each scope around the header of `owner` uses, from its own scope
    /// outward: an imported type's as its own file has them, another's as this table has them.
    pub(crate) fn header_using_levels(&self, owner: SymbolId) -> Vec<Vec<Vec<SmolStr>>> {
        if let Some(levels) = self.imported_header_usings.get(&owner) {
            return levels.clone();
        }
        let mut levels = Vec::new();
        let mut scope_id = self.scope_for_owner(owner);
        while let Some(scope) = scope_id.and_then(|id| self.get_scope(id)) {
            levels.push(
                scope
                    .using_directives
                    .iter()
                    .map(|using| using.path.clone())
                    .collect(),
            );
            scope_id = scope.parent;
        }
        levels
    }

    /// Resolves the unqualified `name` in the header of `owner`: in each scope from the one that
    /// holds `owner` outward, the scope's own symbols, then the namespaces it uses, as
    /// [`SymbolTable::resolve`] does. The scope of `owner` itself lends only the namespaces it
    /// uses, not its members. `None` when nothing or more than one namespace's symbol matches.
    pub(crate) fn resolve_header_name(&self, owner: SymbolId, name: &str) -> Option<SymbolId> {
        let imported = self.imported_header_usings.get(&owner);
        let mut scope_id = self.scope_for_owner(owner);
        let mut depth = 0;
        while let Some(scope) = scope_id.and_then(|id| self.get_scope(id)) {
            if depth > 0
                && let Some(symbol_id) = scope.lookup_local(name)
            {
                return Some(symbol_id);
            }
            let resolution = match imported {
                Some(levels) => self.resolve_through_usings(
                    levels.get(depth).into_iter().flatten().map(Vec::as_slice),
                    name,
                ),
                None => self.resolve_using_in_scope(scope, name),
            };
            match resolution {
                UsingResolution::Single(symbol_id) => return Some(symbol_id),
                UsingResolution::Ambiguous => return None,
                UsingResolution::None => {}
            }
            scope_id = scope.parent;
            depth += 1;
        }
        None
    }
}
