use super::defs::*;
use super::helpers::*;
use rustc_hash::{FxHashMap, FxHashSet};
use smol_str::SmolStr;
use text_size::TextRange;

use crate::db::FileId;
use crate::dialect::Dialect;
use crate::semantic::{
    DeclarationCatalog, DeclarationKind, DeclarationRecord, DeclarationReferenceKind,
    DeclarationReferenceRecord, QualifiedName, SemanticOutcome, SemanticRole, SourceIdentity,
};
use crate::types::{
    ArrayDimensionExt, InitializerCatalog, InitializerId, InitializerRecord, StructField, Type,
    TypeId, UnionVariant,
};

/// Result of resolving an unqualified enum value name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnumValueResolution {
    /// No enum value matched the requested name.
    NotFound,
    /// Exactly one enum value matched the requested name.
    Resolved(i64),
    /// More than one enum value matched; callers must diagnose ambiguity.
    Ambiguous,
}

/// Result of resolving a name that must be unique across the analyzed symbol table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UniqueSymbolResolution {
    /// No symbol matched.
    NotFound,
    /// Exactly one symbol matched.
    Single(SymbolId),
    /// Multiple symbols matched.
    Ambiguous,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OopReference {
    name: SmolStr,
    range: Option<TextRange>,
}

impl OopReference {
    fn new(name: SmolStr, range: Option<TextRange>) -> Self {
        Self { name, range }
    }
}

/// The symbol table containing all symbols and scopes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolTable {
    /// All symbols, indexed by ID: IDs are handed out densely from 0 and symbols are
    /// never removed, so `symbols[id]` is the symbol with that ID (and iteration is in
    /// ID order).
    symbols: Vec<Symbol>,
    /// All scopes.
    scopes: Vec<Scope>,
    /// Current scope ID during collection.
    current_scope: ScopeId,
    /// Global name lookup.
    global_names: FxHashMap<SmolStr, SymbolId>,
    /// Local source symbol lookup by declaration range/name.
    symbols_by_name_range: FxHashMap<(u32, u32, SmolStr), SymbolId>,
    /// Scope lookup by owning symbol.
    scope_by_owner: FxHashMap<SymbolId, ScopeId>,
    /// Type name lookup.
    type_names: FxHashMap<SmolStr, TypeId>,
    /// Canonical case-preserving display name for each registered type.
    type_display_names: FxHashMap<TypeId, SmolStr>,
    /// Type definitions by ID.
    types: FxHashMap<TypeId, Type>,
    /// Enumerated declarations with an explicit integer base and open unnamed values.
    named_value_types: FxHashSet<TypeId>,
    /// IEC `STRUCT OVERLAP` types whose fields share backing storage.
    overlapping_struct_types: FxHashSet<TypeId>,
    /// The pack modes of structures declared with `{attribute 'pack_mode'}`.
    struct_packs: FxHashMap<TypeId, u8>,
    /// Enumerations declared `{attribute 'to_string'}` (specification 07 §2.7).
    named_text_types: FxHashSet<TypeId>,
    /// Extends relationships retained as semantic reference records, the bases in their written
    /// order: one for a function block, class or structure, one or more for an interface
    /// (specification 04, "Interface Inheritance").
    extends: FxHashMap<SymbolId, Vec<OopReference>>,
    /// Implements relationships retained as semantic reference records.
    implements: FxHashMap<SymbolId, Vec<OopReference>>,
    /// For a function block, class or interface imported from another file: the namespaces that
    /// each scope around its header uses there, from its own scope outward
    /// (`table_header_names.rs`).
    imported_header_usings: FxHashMap<SymbolId, Vec<Vec<Vec<SmolStr>>>>,
    /// Constant values by (scope, name).
    const_values: FxHashMap<(Option<SmolStr>, SmolStr), i64>,
    /// Source-backed initializer records for declaration defaults.
    initializer_catalog: InitializerCatalog,
    /// Project import declarations skipped because another symbol already owns the name.
    import_collisions: Vec<ImportCollision>,
    /// Next symbol ID to assign.
    next_id: u32,
    /// Next type ID to assign.
    next_type_id: u32,
    /// The language rules the table's project is analyzed under.
    dialect: Dialect,
}

impl Default for SymbolTable {
    fn default() -> Self {
        Self::new()
    }
}

impl SymbolTable {
    /// Creates a new empty symbol table.
    #[must_use]
    pub fn new() -> Self {
        let mut table = Self {
            symbols: Vec::new(),
            scopes: Vec::new(),
            current_scope: ScopeId::GLOBAL,
            global_names: FxHashMap::default(),
            symbols_by_name_range: FxHashMap::default(),
            scope_by_owner: FxHashMap::default(),
            type_names: FxHashMap::default(),
            type_display_names: FxHashMap::default(),
            types: FxHashMap::default(),
            named_value_types: FxHashSet::default(),
            overlapping_struct_types: FxHashSet::default(),
            struct_packs: FxHashMap::default(),
            named_text_types: FxHashSet::default(),
            extends: FxHashMap::default(),
            implements: FxHashMap::default(),
            imported_header_usings: FxHashMap::default(),
            const_values: FxHashMap::default(),
            initializer_catalog: InitializerCatalog::default(),
            import_collisions: Vec::new(),
            next_id: 0,
            next_type_id: TypeId::USER_TYPES_START,
            dialect: Dialect::Iec,
        };
        // Create global scope
        table
            .scopes
            .push(Scope::new(ScopeId::GLOBAL, ScopeKind::Global, None, None));
        table.register_builtin_types();
        table.register_builtin_function_blocks();
        table.register_builtin_system_types();
        table
    }

    /// Returns the current scope ID.
    #[must_use]
    pub fn current_scope(&self) -> ScopeId {
        self.current_scope
    }

    /// Sets the current scope ID.
    pub fn set_current_scope(&mut self, scope_id: ScopeId) {
        self.current_scope = scope_id;
    }

    /// Creates a new child scope and makes it current.
    pub fn push_scope(&mut self, kind: ScopeKind, owner: Option<SymbolId>) -> ScopeId {
        let id = ScopeId(self.scopes.len() as u32);
        let parent = Some(self.current_scope);
        self.scopes.push(Scope::new(id, kind, parent, owner));
        if let Some(owner) = owner {
            self.scope_by_owner.insert(owner, id);
        }
        self.current_scope = id;
        id
    }

    /// Pops the current scope and returns to the parent.
    pub fn pop_scope(&mut self) {
        if let Some(scope) = self.scopes.get(self.current_scope.0 as usize)
            && let Some(parent) = scope.parent
        {
            self.current_scope = parent;
        }
    }

    /// Gets a scope by ID.
    #[must_use]
    pub fn get_scope(&self, id: ScopeId) -> Option<&Scope> {
        self.scopes.get(id.0 as usize)
    }

    /// Returns all scopes in the symbol table.
    pub fn scopes(&self) -> &[Scope] {
        &self.scopes
    }

    /// Adds a USING directive to the current scope.
    pub fn add_using_directive(&mut self, path: Vec<SmolStr>, range: TextRange) {
        if let Some(scope) = self.scopes.get_mut(self.current_scope.0 as usize) {
            scope.using_directives.push(UsingDirective { path, range });
        }
    }

    /// Returns the total number of scopes.
    #[must_use]
    pub fn scope_count(&self) -> usize {
        self.scopes.len()
    }

    /// Finds the scope owned by the given symbol.
    #[must_use]
    pub fn scope_for_owner(&self, owner: SymbolId) -> Option<ScopeId> {
        self.scope_by_owner.get(&owner).copied()
    }

    pub(crate) fn ensure_scope_for_owner(
        &mut self,
        owner: SymbolId,
        kind: ScopeKind,
    ) -> Option<ScopeId> {
        if let Some(scope_id) = self.scope_for_owner(owner) {
            return Some(scope_id);
        }
        let parent = self.get(owner)?.parent;
        let parent_scope = parent
            .and_then(|parent| self.scope_for_owner(parent))
            .unwrap_or(ScopeId::GLOBAL);
        let id = ScopeId(self.scopes.len() as u32);
        self.scopes
            .push(Scope::new(id, kind, Some(parent_scope), Some(owner)));
        self.scope_by_owner.insert(owner, id);
        Some(id)
    }

    /// Resolves a name through the scope chain, starting from the given scope.
    #[must_use]
    pub fn resolve(&self, name: &str, from_scope: ScopeId) -> Option<SymbolId> {
        let mut scope_id = Some(from_scope);
        while let Some(sid) = scope_id {
            if let Some(scope) = self.scopes.get(sid.0 as usize) {
                if let Some(symbol_id) = scope.lookup_local(name) {
                    return Some(symbol_id);
                }
                match self.resolve_using_in_scope(scope, name) {
                    UsingResolution::Single(id) => return Some(id),
                    UsingResolution::Ambiguous => return None,
                    UsingResolution::None => {}
                }
                scope_id = scope.parent;
            } else {
                break;
            }
        }
        None
    }

    /// Resolves a name from the current scope.
    #[must_use]
    pub fn resolve_current(&self, name: &str) -> Option<SymbolId> {
        self.resolve(name, self.current_scope)
    }

    /// Resolves a name via USING directives in the given scope.
    pub fn resolve_using_in_scope(&self, scope: &Scope, name: &str) -> UsingResolution {
        self.resolve_through_usings(
            scope
                .using_directives
                .iter()
                .map(|using| using.path.as_slice()),
            name,
        )
    }

    /// Resolves `name` as a direct member of one of the namespaces `paths`.
    fn resolve_through_usings<'p>(
        &self,
        paths: impl IntoIterator<Item = &'p [SmolStr]>,
        name: &str,
    ) -> UsingResolution {
        let mut matches = FxHashSet::default();
        let mut first = None;

        for path in paths {
            let mut parts = path.to_vec();
            parts.push(SmolStr::new(name));
            let Some(symbol_id) = self.resolve_qualified(&parts) else {
                continue;
            };
            if let Some(symbol) = self.get(symbol_id)
                && matches!(symbol.kind, SymbolKind::Namespace)
            {
                continue;
            }
            if matches.insert(symbol_id) {
                first.get_or_insert(symbol_id);
            }
        }

        match (matches.len(), first) {
            (0, _) => UsingResolution::None,
            (1, Some(id)) => UsingResolution::Single(id),
            (1, None) => UsingResolution::None,
            _ => UsingResolution::Ambiguous,
        }
    }

    /// Adds a symbol to the table and the current scope.
    pub fn add_symbol(&mut self, mut symbol: Symbol) -> SymbolId {
        let id = SymbolId(self.next_id);
        self.next_id += 1;
        symbol.id = id;

        let name = symbol.name.clone();
        self.index_source_symbol_by_name_range(&symbol);

        // Add to global lookup if it's in the global scope
        if self.current_scope == ScopeId::GLOBAL {
            self.global_names.entry(normalize_name(&name)).or_insert(id);
        }

        // Add to current scope
        if let Some(scope) = self.scopes.get_mut(self.current_scope.0 as usize) {
            scope.define(name, id);
        }

        debug_assert_eq!(id.0 as usize, self.symbols.len());
        self.symbols.push(symbol);
        id
    }

    /// Adds a symbol to the table without adding to any scope (for internal use).
    pub fn add_symbol_raw(&mut self, mut symbol: Symbol) -> SymbolId {
        let id = SymbolId(self.next_id);
        self.next_id += 1;
        symbol.id = id;
        self.index_source_symbol_by_name_range(&symbol);

        // Add to global lookup if it's a top-level symbol, but don't override
        // existing definitions (keeps local/primary symbols stable).
        if symbol.parent.is_none() {
            let key = normalize_name(&symbol.name);
            self.global_names.entry(key).or_insert(id);
        }

        debug_assert_eq!(id.0 as usize, self.symbols.len());
        self.symbols.push(symbol);
        id
    }

    fn index_source_symbol_by_name_range(&mut self, symbol: &Symbol) {
        if symbol.origin.is_some() {
            return;
        }
        let key = symbol_name_range_key(symbol.name.as_str(), symbol.range);
        self.symbols_by_name_range.insert(key, symbol.id);
    }

    /// Defines an existing symbol ID in a scope.
    pub fn define_in_scope(
        &mut self,
        scope_id: ScopeId,
        name: SmolStr,
        id: SymbolId,
    ) -> Option<SymbolId> {
        let scope = self.scopes.get_mut(scope_id.0 as usize)?;
        scope.define(name, id)
    }

    /// Records a project-import name collision that must become a diagnostic.
    pub fn record_import_collision(
        &mut self,
        name: SmolStr,
        existing: (TextRange, Option<FileId>),
        duplicate: (TextRange, Option<FileId>),
    ) {
        self.import_collisions.push(ImportCollision {
            name,
            existing_range: existing.0,
            duplicate_range: duplicate.0,
            existing_file: existing.1,
            duplicate_file: duplicate.1,
        });
    }

    /// Returns project-import name collisions collected while merging symbol tables.
    #[must_use]
    pub fn import_collisions(&self) -> &[ImportCollision] {
        &self.import_collisions
    }

    /// Gets a symbol by ID.
    #[must_use]
    pub fn get(&self, id: SymbolId) -> Option<&Symbol> {
        self.symbols.get(id.0 as usize)
    }

    /// Gets a mutable reference to a symbol by ID.
    pub fn get_mut(&mut self, id: SymbolId) -> Option<&mut Symbol> {
        self.symbols.get_mut(id.0 as usize)
    }

    /// Looks up a symbol by name in the global scope.
    #[must_use]
    pub fn lookup(&self, name: &str) -> Option<SymbolId> {
        self.global_names.get(&normalize_name(name)).copied()
    }

    /// Resolves a qualified name via namespace symbols.
    #[must_use]
    pub fn resolve_qualified(&self, parts: &[SmolStr]) -> Option<SymbolId> {
        if parts.is_empty() {
            return None;
        }
        let mut current = self.lookup(parts[0].as_str())?;
        for part in parts.iter().skip(1) {
            let symbol = self.get(current)?;
            if !matches!(symbol.kind, SymbolKind::Namespace) {
                return None;
            }
            let mut next = None;
            for sym in self.symbols.iter() {
                if sym.parent == Some(current) && sym.name.eq_ignore_ascii_case(part.as_str()) {
                    next = Some(sym.id);
                    break;
                }
            }
            current = next?;
        }
        Some(current)
    }

    /// Whether a declaration nearer than the global names hides `head`, the first name of a dotted
    /// name seen from `scope`: a local, a parameter or a member of the POU named like a namespace or
    /// a program. Local names shadow global names (specification 09 §1.3), so the dotted name is
    /// then a member access on that declaration. A nested namespace found first hides nothing.
    #[must_use]
    pub fn hides_global_head(&self, head: &str, scope: ScopeId) -> bool {
        let Some(nearest) = self.resolve(head, scope) else {
            return false;
        };
        Some(nearest) != self.lookup(head)
            && !self
                .get(nearest)
                .is_some_and(|symbol| matches!(symbol.kind, SymbolKind::Namespace))
    }

    /// The language rules the table's project is analyzed under.
    #[must_use]
    pub fn dialect(&self) -> Dialect {
        self.dialect
    }

    /// Sets the language rules the table's project is analyzed under.
    pub fn set_dialect(&mut self, dialect: Dialect) {
        self.dialect = dialect;
    }

    /// Resolves `name` among the direct children of `owner` (CODESYS
    /// program-singleton member access and POU-qualified actions).
    #[must_use]
    pub fn resolve_child_symbol(&self, owner: SymbolId, name: &str) -> Option<SymbolId> {
        self.symbols
            .iter()
            .find(|sym| sym.parent == Some(owner) && sym.name.eq_ignore_ascii_case(name))
            .map(|sym| sym.id)
    }

    /// Looks up a symbol by name in a specific scope.
    #[must_use]
    pub fn lookup_in_scope(&self, scope_id: ScopeId, name: &str) -> Option<SymbolId> {
        self.scopes
            .get(scope_id.0 as usize)
            .and_then(|scope| scope.lookup_local(name))
    }

    /// Looks up a symbol by name across all symbols.
    #[must_use]
    #[cfg(test)]
    pub(crate) fn lookup_any(&self, name: &str) -> Option<SymbolId> {
        let normalized = normalize_name(name);
        if let Some(id) = self.global_names.get(&normalized) {
            return Some(*id);
        }
        self.symbols
            .iter()
            .find(|sym| sym.name.as_str().eq_ignore_ascii_case(name))
            .map(|sym| sym.id)
    }

    /// Resolves a name only when it has one table-wide match.
    #[must_use]
    pub(crate) fn resolve_unique_symbol_name(&self, name: &str) -> UniqueSymbolResolution {
        let mut matched = None;
        for symbol in self
            .symbols
            .iter()
            .filter(|symbol| symbol.name.as_str().eq_ignore_ascii_case(name))
        {
            if matched.is_some_and(|existing| existing != symbol.id) {
                return UniqueSymbolResolution::Ambiguous;
            }
            matched = Some(symbol.id);
        }
        matched.map_or(
            UniqueSymbolResolution::NotFound,
            UniqueSymbolResolution::Single,
        )
    }

    /// Looks up a local source symbol by declaration name and range.
    #[must_use]
    pub fn lookup_by_name_range(&self, name: &str, range: TextRange) -> Option<SymbolId> {
        self.symbols_by_name_range
            .get(&symbol_name_range_key(name, range))
            .copied()
    }

    /// Resolves a name, supporting namespace-qualified identifiers.
    #[must_use]
    pub fn resolve_global_or_qualified_name(&self, name: &str) -> Option<SymbolId> {
        if name.contains('.') {
            let parts = split_qualified_name(name);
            return self.resolve_qualified(&parts);
        }
        self.lookup(name)
    }

    pub(super) fn register_builtin(&mut self, id: TypeId, name: &str, ty: Type) {
        self.type_names.insert(normalize_name(name), id);
        self.type_display_names.insert(id, SmolStr::new(name));
        self.types.insert(id, ty);
    }

    /// Registers a type by name and returns its ID.
    pub fn register_type(&mut self, name: impl Into<SmolStr>, ty: Type) -> TypeId {
        let name = name.into();
        let normalized = normalize_name(name.as_str());
        if let Some(existing) = self.type_names.get(&normalized).copied() {
            let should_replace = self.types.get(&existing).is_none_or(is_placeholder_alias);
            if should_replace {
                self.types.insert(existing, ty);
            }
            return existing;
        }
        let id = TypeId(self.next_type_id);
        self.next_type_id += 1;
        self.type_names.insert(normalized, id);
        self.type_display_names.insert(id, name);
        self.types.insert(id, ty);
        id
    }

    /// Registers a source-backed initializer record and returns a table-local ID.
    pub fn register_initializer(&mut self, record: InitializerRecord) -> InitializerId {
        self.initializer_catalog.insert(record)
    }

    /// Copies an initializer record from another symbol table and returns a fresh local ID.
    pub fn import_initializer_from(
        &mut self,
        source: &SymbolTable,
        id: InitializerId,
    ) -> Option<InitializerId> {
        source
            .initializer(id)
            .cloned()
            .map(|record| self.register_initializer(record))
    }

    /// Associates a TYPE-level default initializer with a type.
    pub fn set_type_default_initializer(&mut self, type_id: TypeId, id: InitializerId) {
        self.initializer_catalog.set_type_default(type_id, id);
    }

    /// Returns a TYPE-level default initializer for a type.
    #[must_use]
    pub fn type_default_initializer(&self, type_id: TypeId) -> Option<InitializerId> {
        self.initializer_catalog.type_default(type_id)
    }

    /// Returns the HIR initializer catalog.
    #[must_use]
    pub fn initializer_catalog(&self) -> &InitializerCatalog {
        &self.initializer_catalog
    }

    /// Returns a HIR initializer record.
    #[must_use]
    pub fn initializer(&self, id: InitializerId) -> Option<&InitializerRecord> {
        self.initializer_catalog.get(id)
    }

    /// Registers a struct type with fields.
    pub fn register_struct_type(
        &mut self,
        name: impl Into<SmolStr>,
        fields: Vec<StructField>,
    ) -> TypeId {
        let name = name.into();
        self.register_type(name.clone(), Type::Struct { name, fields })
    }

    /// Registers a union type with variants.
    pub fn register_union_type(
        &mut self,
        name: impl Into<SmolStr>,
        variants: Vec<UnionVariant>,
    ) -> TypeId {
        let name = name.into();
        self.register_type(name.clone(), Type::Union { name, variants })
    }

    /// Registers an enum type with values.
    pub fn register_enum_type(
        &mut self,
        name: impl Into<SmolStr>,
        base: TypeId,
        values: Vec<(SmolStr, i64)>,
    ) -> TypeId {
        let name = name.into();
        self.register_type(name.clone(), Type::Enum { name, base, values })
    }

    /// Registers a named integer value type with an explicit base.
    pub fn register_named_value_type(
        &mut self,
        name: impl Into<SmolStr>,
        base: TypeId,
        values: Vec<(SmolStr, i64)>,
    ) -> TypeId {
        let type_id = self.register_enum_type(name, base, values);
        self.named_value_types.insert(type_id);
        type_id
    }

    /// Returns whether the type is an explicit-base named integer value type.
    #[must_use]
    pub fn is_named_value_type(&self, type_id: TypeId) -> bool {
        self.named_value_types
            .contains(&self.resolve_alias_type(type_id))
    }

    /// Marks an enumeration as declared `{attribute 'to_string'}` (specification 07 §2.7).
    pub fn mark_named_text_type(&mut self, type_id: TypeId) {
        self.named_text_types.insert(type_id);
    }

    /// Returns whether a type resolves to an enumeration declared `{attribute 'to_string'}`.
    #[must_use]
    pub fn is_named_text_type(&self, type_id: TypeId) -> bool {
        self.named_text_types
            .contains(&self.resolve_alias_type(type_id))
    }

    /// Marks a structured type as an IEC `STRUCT OVERLAP` declaration.
    pub fn register_overlapping_struct_type(&mut self, type_id: TypeId) {
        self.overlapping_struct_types.insert(type_id);
    }

    /// Returns whether a type resolves to an IEC `STRUCT OVERLAP` declaration.
    #[must_use]
    pub fn is_overlapping_struct_type(&self, type_id: TypeId) -> bool {
        self.overlapping_struct_types
            .contains(&self.resolve_alias_type(type_id))
    }

    /// Records the pack mode of a structure declared with `{attribute 'pack_mode'}`
    /// (specification 02 §3.5.2).
    pub fn register_struct_pack(&mut self, type_id: TypeId, mode: u8) {
        self.struct_packs.insert(type_id, mode);
    }

    /// The pack mode of the structure a type resolves to, when it is declared with
    /// `{attribute 'pack_mode'}`.
    #[must_use]
    pub fn struct_pack(&self, type_id: TypeId) -> Option<u8> {
        self.struct_packs
            .get(&self.resolve_alias_type(type_id))
            .copied()
    }

    /// Registers an array type.
    pub fn register_array_type(&mut self, element: TypeId, dimensions: Vec<(i64, i64)>) -> TypeId {
        // Generate a unique name for the array type
        let elem_name = self.type_name(element).unwrap_or_else(|| SmolStr::new("?"));
        let dims_str: Vec<String> = dimensions
            .iter()
            .map(ArrayDimensionExt::display_bounds)
            .collect();
        let name = format!("ARRAY[{}] OF {}", dims_str.join(", "), elem_name);
        self.register_type(
            name,
            Type::Array {
                element,
                dimensions,
            },
        )
    }

    /// Registers a pointer type.
    pub fn register_pointer_type(&mut self, target: TypeId) -> TypeId {
        let target_name = self.type_name(target).unwrap_or_else(|| SmolStr::new("?"));
        let name = format!("POINTER TO {}", target_name);
        self.register_type(name, Type::Pointer { target })
    }

    /// Registers a subrange type.
    pub fn register_subrange_type(&mut self, base: TypeId, lower: i64, upper: i64) -> TypeId {
        let base_name = self.type_name(base).unwrap_or_else(|| SmolStr::new("?"));
        let name = format!("{}({}..{})", base_name, lower, upper);
        self.register_type(name, Type::Subrange { base, lower, upper })
    }

    /// Gets the name of a type by ID.
    #[must_use]
    pub fn type_name(&self, id: TypeId) -> Option<SmolStr> {
        // Check built-in types first
        if let Some(name) = id.builtin_name() {
            return Some(SmolStr::new(name));
        }
        self.type_display_names.get(&id).cloned()
    }

    /// Looks up a type ID by name.
    #[must_use]
    pub fn lookup_registered_type_name(&self, name: &str) -> Option<TypeId> {
        self.type_names.get(&normalize_name(name)).copied()
    }

    /// Removes a type from public name lookup while retaining its internal
    /// recovery record for diagnostics emitted during the current analysis.
    pub(crate) fn unpublish_type(&mut self, id: TypeId) {
        self.type_names.retain(|_, registered| *registered != id);
    }

    /// Gets a type by ID.
    #[must_use]
    pub fn type_by_id(&self, id: TypeId) -> Option<&Type> {
        self.types.get(&id)
    }

    /// Resolves an enum value by name (case-insensitive) and returns its numeric value.
    #[must_use]
    pub fn enum_value_by_name(&self, name: &str) -> Option<i64> {
        match self.resolve_enum_value_by_name(name) {
            EnumValueResolution::Resolved(value) => Some(value),
            EnumValueResolution::NotFound | EnumValueResolution::Ambiguous => None,
        }
    }

    /// Resolves an enum value by name and reports ambiguous unqualified matches.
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

    /// Whether an enumeration value name is ambiguous where it is used: two or more enumerated
    /// types that the use can see define a value of that name. The use sees the types of the
    /// global scope, of the namespaces enclosing it and of the namespaces a USING directive on
    /// its way imports; a type of another namespace does not count (IEC 61131-3 Ed.3 §6.4.4.2
    /// for the type prefix, §6.9 for namespaces).
    #[must_use]
    pub fn enum_value_ambiguous_from(&self, scope: ScopeId, name: &str) -> bool {
        // The namespaces the use sees; `None` stands for the global scope.
        let mut visible: FxHashSet<Option<SymbolId>> = FxHashSet::default();
        visible.insert(None);
        let mut current = Some(scope);
        while let Some(scope_id) = current {
            let Some(scope) = self.get_scope(scope_id) else {
                break;
            };
            if let Some(owner) = scope.owner.filter(|owner| {
                self.get(*owner)
                    .is_some_and(|symbol| matches!(symbol.kind, SymbolKind::Namespace))
            }) {
                visible.insert(Some(owner));
            }
            for using in &scope.using_directives {
                if let Some(namespace) = self.resolve_qualified(&using.path) {
                    visible.insert(Some(namespace));
                }
            }
            current = scope.parent;
        }
        let mut types = FxHashSet::default();
        for symbol in self.symbols.iter() {
            if matches!(symbol.kind, SymbolKind::EnumValue { .. })
                && symbol.name.eq_ignore_ascii_case(name)
                && visible.contains(&self.enclosing_namespace(symbol))
            {
                types.insert(symbol.type_id);
            }
        }
        types.len() > 1
    }

    /// The namespace a symbol is declared in, or `None` for the global scope.
    fn enclosing_namespace(&self, symbol: &Symbol) -> Option<SymbolId> {
        let mut parent = symbol.parent;
        while let Some(id) = parent {
            let owner = self.get(id)?;
            if matches!(owner.kind, SymbolKind::Namespace) {
                return Some(id);
            }
            parent = owner.parent;
        }
        None
    }

    /// The modifiers of the `TYPE` symbol that declares the type `type_id`, an alias resolved: an
    /// enumeration's `{attribute 'qualified_only'}` and `{attribute 'strict'}` among them
    /// (specification 02 §3.1). The defaults for a type that no `TYPE` symbol declares.
    #[must_use]
    pub fn type_modifiers(&self, type_id: TypeId) -> SymbolModifiers {
        let type_id = self.resolve_alias_type(type_id);
        self.symbols
            .iter()
            .find(|symbol| matches!(symbol.kind, SymbolKind::Type) && symbol.type_id == type_id)
            .map(|symbol| symbol.modifiers)
            .unwrap_or_default()
    }

    /// The symbol of the value `member` of the enumerated type `enum_type`, so that a qualified
    /// `EnumType.Member` names the same value as the bare member (IEC 61131-3 Ed.3 §6.4.4.2).
    #[must_use]
    pub fn enum_member_symbol(&self, enum_type: TypeId, member: &str) -> Option<SymbolId> {
        let enum_type = self.resolve_alias_type(enum_type);
        self.symbols
            .iter()
            .find(|symbol| {
                matches!(symbol.kind, SymbolKind::EnumValue { .. })
                    && symbol.name.eq_ignore_ascii_case(member)
                    && self.resolve_alias_type(symbol.type_id) == enum_type
            })
            .map(|symbol| symbol.id)
    }

    /// Resolves `EnumType.Member` (CODESYS qualified access) to the enum's
    /// type id. The base resolves through the scope chain, then the global
    /// map, then — for namespace-nested types reached from outside their
    /// namespace — a unique suffix match on the registered type names
    /// (`App.eChar` matches bare `eChar`). A variable or non-enum type with
    /// the same name shadows the member.
    pub fn qualified_enum_member_type(
        &self,
        type_name: &str,
        member: &str,
        scope: ScopeId,
    ) -> Option<TypeId> {
        let enum_member_type = |type_id: TypeId| -> Option<TypeId> {
            let resolved = self.resolve_alias_type(type_id);
            match self.type_by_id(resolved) {
                Some(Type::Enum { values, .. })
                    if values
                        .iter()
                        .any(|(value_name, _)| value_name.eq_ignore_ascii_case(member)) =>
                {
                    Some(resolved)
                }
                _ => None,
            }
        };

        if let Some(symbol_id) = self
            .resolve(type_name, scope)
            .or_else(|| self.resolve_global_or_qualified_name(type_name))
        {
            let symbol = self.get(symbol_id)?;
            if !matches!(symbol.kind, SymbolKind::Type) {
                // A variable or other value with the same spelling shadows
                // the qualified member (scope-resolution order).
                return None;
            }
            return enum_member_type(symbol.type_id);
        }

        // A type registered under the exact name, as the system type `__SYSTEM.ExceptionCode` is,
        // which no symbol names.
        if let Some(found) = self
            .type_names
            .get(&normalize_name(type_name))
            .copied()
            .and_then(enum_member_type)
        {
            return Some(found);
        }
        let suffix = format!(".{}", normalize_name(type_name));
        let candidates: Vec<TypeId> = self
            .type_names
            .iter()
            .filter(|(key, _)| key.ends_with(&suffix))
            .map(|(_, type_id)| *type_id)
            .collect();
        if candidates.len() != 1 {
            return None;
        }
        enum_member_type(candidates[0])
    }

    /// Returns the type symbol when `type_parts` resolve — through the given
    /// scope chain first, then globally — to an enum type declaring a value
    /// named `member` (CODESYS `EnumType.Member` qualified access).
    pub fn enum_type_member_symbol(
        &self,
        type_parts: &[SmolStr],
        member: &str,
        scope: ScopeId,
    ) -> Option<SymbolId> {
        let type_name = type_parts.last()?;
        let symbol_id = if type_parts.len() == 1 {
            self.resolve(type_name.as_str(), scope)
        } else {
            self.resolve_qualified(type_parts)
        };
        let symbol_id = symbol_id.or_else(|| self.lookup(type_name.as_str()))?;
        let symbol = self.get(symbol_id)?;
        let resolved = self.resolve_alias_type(symbol.type_id);
        match self.type_by_id(resolved) {
            Some(Type::Enum { values, .. })
                if values
                    .iter()
                    .any(|(value_name, _)| value_name.eq_ignore_ascii_case(member)) =>
            {
                Some(symbol_id)
            }
            _ => None,
        }
    }

    /// Sets the table's constant values.
    pub fn set_const_values(&mut self, values: FxHashMap<(Option<SmolStr>, SmolStr), i64>) {
        self.const_values = values
            .into_iter()
            .map(|((scope, name), value)| (const_key(&scope, name.as_str()), value))
            .collect();
    }

    /// Returns a constant value for a given scope/name.
    #[must_use]
    pub fn const_value(&self, scope: &Option<SmolStr>, name: &str) -> Option<i64> {
        let key = const_key(scope, name);
        self.const_values.get(&key).copied()
    }

    /// The value of the integer constant `symbol`, a global one or one of a namespace.
    pub(crate) fn const_symbol_value(&self, symbol: SymbolId) -> Option<i64> {
        let name = self.qualified_name_for_symbol(symbol)?;
        let (name, namespaces) = name.parts().split_last()?;
        let scope = (!namespaces.is_empty()).then(|| SmolStr::new(namespaces.join(".")));
        self.const_value(&scope, name)
    }

    /// Returns an iterator over all symbols, in ID order.
    pub fn iter(&self) -> impl Iterator<Item = &Symbol> {
        self.symbols.iter()
    }

    /// Iterates over all symbols in ID order.
    pub fn iter_in_id_order(&self) -> impl Iterator<Item = &Symbol> {
        self.symbols.iter()
    }

    /// Returns the number of symbols.
    #[must_use]
    pub fn len(&self) -> usize {
        self.symbols.len()
    }

    /// Returns true if the table is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.symbols.is_empty()
    }

    /// Records the bases that a symbol names after EXTENDS, in their written order.
    pub(crate) fn set_extends(&mut self, owner: SymbolId, bases: Vec<SmolStr>) {
        if bases.is_empty() {
            return;
        }
        self.extends.insert(
            owner,
            bases
                .into_iter()
                .map(|name| OopReference::new(name, None))
                .collect(),
        );
    }

    /// Records implemented interfaces for a symbol.
    pub(crate) fn set_implements(&mut self, owner: SymbolId, interfaces: Vec<SmolStr>) {
        self.implements.insert(
            owner,
            interfaces
                .into_iter()
                .map(|name| OopReference::new(name, None))
                .collect(),
        );
    }

    /// Returns the base type name for a symbol, if any: the one base of a function block, class
    /// or structure, or an interface's first.
    #[must_use]
    pub(crate) fn extends_name(&self, owner: SymbolId) -> Option<&SmolStr> {
        self.extends
            .get(&owner)?
            .first()
            .map(|reference| &reference.name)
    }

    /// The names of every base that a symbol extends, in their written order: an interface may
    /// extend several (specification 04, "Interface Inheritance").
    #[must_use]
    pub(crate) fn extends_names(&self, owner: SymbolId) -> Vec<&SmolStr> {
        self.extends
            .get(&owner)
            .map(|references| references.iter().map(|reference| &reference.name).collect())
            .unwrap_or_default()
    }

    /// The function blocks, classes and interfaces that a symbol's bases resolve to, in their
    /// written order; a base that does not resolve to one is left out.
    #[must_use]
    pub fn base_symbols(&self, owner: SymbolId) -> Vec<SymbolId> {
        self.extends_names(owner)
            .into_iter()
            .filter_map(|name| self.resolve_oop_reference_for_owner(owner, name.as_str()))
            .collect()
    }

    /// Returns implemented interface names for a symbol, if any.
    #[must_use]
    pub(crate) fn implements_names(&self, owner: SymbolId) -> Option<Vec<&SmolStr>> {
        self.implements.get(&owner).map(|references| {
            references
                .iter()
                .map(|reference| &reference.name)
                .collect::<Vec<_>>()
        })
    }

    /// Returns the retained EXTENDS reference record for a symbol: the one base of a function
    /// block, class or structure, or an interface's first.
    #[must_use]
    pub fn extends_reference(&self, owner: SymbolId) -> Option<DeclarationReferenceRecord> {
        let reference = self.extends.get(&owner)?.first()?;
        Some(self.oop_reference_record(owner, DeclarationReferenceKind::Extends, reference))
    }

    /// The retained EXTENDS reference records of every base of a symbol, in their written order.
    #[must_use]
    pub fn extends_references(&self, owner: SymbolId) -> Vec<DeclarationReferenceRecord> {
        self.extends
            .get(&owner)
            .map(|references| {
                references
                    .iter()
                    .map(|reference| {
                        self.oop_reference_record(
                            owner,
                            DeclarationReferenceKind::Extends,
                            reference,
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The interface methods that the method `method_id` implements (IEC 61131-3 Ed.3 §6.6.6): the
    /// method of the same name in each interface that its function block or class implements,
    /// directly or through the blocks it extends, and in every interface those extend. A call through
    /// an interface variable resolves to such a method, so it is a call that `method_id` may receive
    /// (specification 14 §6.3.2).
    #[must_use]
    pub fn implemented_interface_methods(&self, method_id: SymbolId) -> Vec<SymbolId> {
        let Some(method) = self.get(method_id) else {
            return Vec::new();
        };
        if !matches!(method.kind, SymbolKind::Method { .. }) {
            return Vec::new();
        }
        let resolved = |record: DeclarationReferenceRecord| match record.outcome() {
            SemanticOutcome::Resolved(id) => Some(*id),
            _ => None,
        };
        let mut interfaces = Vec::new();
        let mut owners = FxHashSet::default();
        let mut owner = method.parent;
        while let Some(owner_id) = owner.filter(|id| owners.insert(*id)) {
            interfaces.extend(
                self.implements_references(owner_id)
                    .into_iter()
                    .filter_map(resolved),
            );
            owner = self.extends_reference(owner_id).and_then(resolved);
        }
        let mut found = Vec::new();
        let mut seen = FxHashSet::default();
        while let Some(interface) = interfaces.pop() {
            if !seen.insert(interface) {
                continue;
            }
            found.extend(
                self.symbols
                    .iter()
                    .filter(|symbol| {
                        symbol.parent == Some(interface)
                            && matches!(symbol.kind, SymbolKind::Method { .. })
                            && symbol.name.eq_ignore_ascii_case(&method.name)
                    })
                    .map(|symbol| symbol.id),
            );
            interfaces.extend(
                self.extends_references(interface)
                    .into_iter()
                    .filter_map(resolved),
            );
        }
        found
    }

    /// Returns retained IMPLEMENTS reference records for a symbol.
    #[must_use]
    pub fn implements_references(&self, owner: SymbolId) -> Vec<DeclarationReferenceRecord> {
        self.implements
            .get(&owner)
            .map(|references| {
                references
                    .iter()
                    .map(|reference| {
                        self.oop_reference_record(
                            owner,
                            DeclarationReferenceKind::Implements,
                            reference,
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Builds a HIR-owned declaration catalog for this analyzed symbol table.
    #[must_use]
    pub fn declaration_catalog(&self, file_id: FileId) -> DeclarationCatalog {
        let mut entries = Vec::new();
        let mut source_symbols: Vec<&Symbol> = self
            .symbols
            .iter()
            .filter(|symbol| !symbol.range.is_empty())
            .collect();
        source_symbols.sort_by_key(|symbol| symbol.id.0);

        for symbol in source_symbols {
            let Some(qualified_name) = self.qualified_name_for_symbol(symbol.id) else {
                continue;
            };
            let source_file = symbol
                .origin
                .map(|origin| origin.file_id)
                .unwrap_or(file_id);
            entries.push(DeclarationRecord::new(
                symbol.id,
                qualified_name,
                SourceIdentity::new(source_file, symbol.range),
                symbol.type_id,
                declaration_kind_for_symbol(&symbol.kind),
                semantic_role_for_symbol(&symbol.kind),
                symbol.parent,
                self.containing_scope_for_symbol(symbol),
                self.scope_for_owner(symbol.id),
                symbol.origin.is_some(),
            ));
        }

        let mut references = Vec::new();
        let mut reference_owners: Vec<SymbolId> = self
            .extends
            .keys()
            .chain(self.implements.keys())
            .copied()
            .collect();
        reference_owners.sort_by_key(|owner| owner.0);
        reference_owners.dedup();
        for owner in reference_owners {
            if self.get(owner).is_none_or(|symbol| symbol.range.is_empty()) {
                continue;
            }
            references.extend(self.extends_references(owner));
            references.extend(self.implements_references(owner));
        }

        DeclarationCatalog::new(entries, references)
    }

    /// Resolves a name after the `EXTENDS` or `IMPLEMENTS` of `owner`: a qualified one as written,
    /// a simple one where `owner` is declared (`resolve_header_name`, `table_header_names.rs`).
    #[must_use]
    pub fn resolve_oop_reference_for_owner(&self, owner: SymbolId, name: &str) -> Option<SymbolId> {
        let parts = split_qualified_name(name);
        let symbol_id = if parts.len() > 1 {
            self.resolve_qualified(&parts)
        } else {
            self.resolve_header_name(owner, name)
        }?;
        self.get(symbol_id)
            .filter(|symbol| {
                matches!(
                    symbol.kind,
                    SymbolKind::FunctionBlock | SymbolKind::Class | SymbolKind::Interface
                )
            })
            .map(|_| symbol_id)
    }

    /// Resolves alias types to their underlying target.
    #[must_use]
    pub fn resolve_alias_type(&self, type_id: TypeId) -> TypeId {
        match self.resolve_alias_type_outcome(type_id) {
            SemanticOutcome::Resolved(type_id) => type_id,
            SemanticOutcome::InvariantViolation { .. } => type_id,
            _ => type_id,
        }
    }

    pub(crate) fn resolve_alias_type_outcome(&self, type_id: TypeId) -> SemanticOutcome<TypeId> {
        let mut current = type_id;
        let mut visited = FxHashSet::default();
        while visited.insert(current) {
            let Some(Type::Alias { target, .. }) = self.types.get(&current) else {
                return SemanticOutcome::Resolved(current);
            };
            if *target == current {
                return SemanticOutcome::InvariantViolation {
                    message: SmolStr::new(format!(
                        "cyclic alias type involving TypeId({})",
                        current.0
                    )),
                    range: None,
                };
            }
            current = *target;
        }
        SemanticOutcome::InvariantViolation {
            message: SmolStr::new(format!("cyclic alias type involving TypeId({})", current.0)),
            range: None,
        }
    }

    /// Resolves a member symbol in an inheritance hierarchy: the symbol's own, else its bases'
    /// depth first, in their written order (an interface may extend several).
    #[must_use]
    pub fn resolve_member_symbol_in_hierarchy(
        &self,
        root_id: SymbolId,
        member_name: &str,
    ) -> Option<SymbolId> {
        let mut visited = FxHashSet::default();
        let mut pending = vec![root_id];

        while let Some(symbol_id) = pending.pop() {
            if !visited.insert(symbol_id) {
                continue;
            }

            for sym in self.symbols.iter() {
                if sym.parent == Some(symbol_id) && sym.name.eq_ignore_ascii_case(member_name) {
                    return Some(sym.id);
                }
            }

            pending.extend(self.base_symbols(symbol_id).into_iter().rev());
        }

        None
    }

    /// Resolves a member symbol for function blocks or interfaces by type.
    #[must_use]
    pub fn resolve_member_symbol_in_type(
        &self,
        type_id: TypeId,
        member_name: &str,
    ) -> Option<SymbolId> {
        let base = self.resolve_alias_type(type_id);
        match self.types.get(&base)? {
            Type::FunctionBlock { name } | Type::Class { name } | Type::Interface { name } => {
                let owner = self.resolve_global_or_qualified_name(name.as_str())?;
                self.resolve_member_symbol_in_hierarchy(owner, member_name)
            }
            _ => None,
        }
    }

    fn resolve_oop_reference_outcome_for_owner(
        &self,
        owner: SymbolId,
        name: &str,
        range: Option<TextRange>,
    ) -> SemanticOutcome<SymbolId> {
        let qualified_name = qualified_name_from_raw(name);
        let parts = split_qualified_name(name);
        let symbol_id = if parts.len() > 1 {
            self.resolve_qualified(&parts)
        } else {
            if self.scope_for_owner(owner).is_none() {
                return SemanticOutcome::InvariantViolation {
                    message: SmolStr::new(format!(
                        "missing owner scope while resolving declaration reference '{}'",
                        name
                    )),
                    range,
                };
            }
            self.resolve_header_name(owner, name)
        };

        let Some(symbol_id) = symbol_id else {
            return SemanticOutcome::Unknown {
                name: Some(qualified_name),
                range,
            };
        };

        let Some(symbol) = self.get(symbol_id) else {
            return SemanticOutcome::InvariantViolation {
                message: SmolStr::new(format!(
                    "resolved declaration reference '{}' to missing SymbolId({})",
                    name, symbol_id.0
                )),
                range,
            };
        };

        if matches!(
            symbol.kind,
            SymbolKind::FunctionBlock | SymbolKind::Class | SymbolKind::Interface
        ) {
            SemanticOutcome::Resolved(symbol_id)
        } else {
            SemanticOutcome::WrongKind {
                symbol_id,
                expected: SemanticRole::Type,
                actual: semantic_role_for_symbol(&symbol.kind),
                range,
            }
        }
    }

    fn oop_reference_record(
        &self,
        owner: SymbolId,
        kind: DeclarationReferenceKind,
        reference: &OopReference,
    ) -> DeclarationReferenceRecord {
        DeclarationReferenceRecord::new(
            owner,
            kind,
            qualified_name_from_raw(reference.name.as_str()),
            reference.range,
            self.resolve_oop_reference_outcome_for_owner(
                owner,
                reference.name.as_str(),
                reference.range,
            ),
        )
    }

    fn qualified_name_for_symbol(&self, symbol_id: SymbolId) -> Option<QualifiedName> {
        let mut parts = Vec::new();
        let mut visited = FxHashSet::default();
        let mut current = Some(symbol_id);
        while let Some(id) = current {
            if !visited.insert(id) {
                return None;
            }
            let symbol = self.get(id)?;
            parts.push(symbol.name.clone());
            current = symbol.parent;
        }
        parts.reverse();
        QualifiedName::new(parts)
    }

    fn containing_scope_for_symbol(&self, symbol: &Symbol) -> Option<ScopeId> {
        let mut parent = symbol.parent;
        while let Some(parent_id) = parent {
            if let Some(scope_id) = self.scope_for_owner(parent_id) {
                return Some(scope_id);
            }
            parent = self
                .get(parent_id)
                .and_then(|parent_symbol| parent_symbol.parent);
        }
        Some(ScopeId::GLOBAL)
    }
}

fn symbol_name_range_key(name: &str, range: TextRange) -> (u32, u32, SmolStr) {
    (
        u32::from(range.start()),
        u32::from(range.end()),
        normalize_name(name),
    )
}

fn qualified_name_from_raw(name: &str) -> QualifiedName {
    QualifiedName::from_dotted(name).unwrap_or_else(|| {
        QualifiedName::new(vec![SmolStr::new(name)]).expect("fallback name is non-empty")
    })
}

fn declaration_kind_for_symbol(kind: &SymbolKind) -> DeclarationKind {
    match kind {
        SymbolKind::Program => DeclarationKind::Program,
        SymbolKind::Configuration => DeclarationKind::Configuration,
        SymbolKind::Resource => DeclarationKind::Resource,
        SymbolKind::Task => DeclarationKind::Task,
        SymbolKind::ProgramInstance => DeclarationKind::ProgramInstance,
        SymbolKind::Namespace => DeclarationKind::Namespace,
        SymbolKind::Function { .. } => DeclarationKind::Function,
        SymbolKind::FunctionBlock => DeclarationKind::FunctionBlock,
        SymbolKind::Class => DeclarationKind::Class,
        SymbolKind::Method { .. } => DeclarationKind::Method,
        SymbolKind::Property { .. } => DeclarationKind::Property,
        SymbolKind::Interface => DeclarationKind::Interface,
        SymbolKind::Variable { .. } => DeclarationKind::Variable,
        SymbolKind::Constant => DeclarationKind::Constant,
        SymbolKind::Type => DeclarationKind::Type,
        SymbolKind::EnumValue { .. } => DeclarationKind::EnumValue,
        SymbolKind::Parameter { .. } => DeclarationKind::Parameter,
        SymbolKind::Action => DeclarationKind::Action,
    }
}

fn semantic_role_for_symbol(kind: &SymbolKind) -> SemanticRole {
    match kind {
        SymbolKind::Variable { .. }
        | SymbolKind::Constant
        | SymbolKind::EnumValue { .. }
        | SymbolKind::Parameter { .. }
        | SymbolKind::ProgramInstance
        | SymbolKind::Property { .. } => SemanticRole::Value,
        SymbolKind::Type
        | SymbolKind::FunctionBlock
        | SymbolKind::Class
        | SymbolKind::Interface => SemanticRole::Type,
        SymbolKind::Function { .. } | SymbolKind::Method { .. } => SemanticRole::Callable,
        SymbolKind::Action => SemanticRole::Callable,
        SymbolKind::Namespace => SemanticRole::Namespace,
        SymbolKind::Program
        | SymbolKind::Configuration
        | SymbolKind::Resource
        | SymbolKind::Task => SemanticRole::ScopeOwner,
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::semantic::SemanticOutcome;
    use crate::types::Type;
    use crate::TypeId;
    use smol_str::SmolStr;
    use text_size::TextRange;

    #[test]
    fn test_symbol_table() {
        let mut table = SymbolTable::new();

        let sym = Symbol::new(
            SymbolId::UNKNOWN,
            "TestProgram",
            SymbolKind::Program,
            TypeId::VOID,
            TextRange::empty(0.into()),
        );

        let id = table.add_symbol(sym);

        assert!(table.get(id).is_some());
        assert_eq!(table.lookup("TestProgram"), Some(id));
        assert_eq!(
            table.lookup_by_name_range("testprogram", TextRange::empty(0.into())),
            Some(id)
        );
    }

    #[test]
    fn top_level_symbol_lookup_policy_is_first_writer_for_all_insert_apis() {
        let mut scoped = SymbolTable::new();
        let first = scoped.add_symbol(Symbol::new(
            SymbolId::UNKNOWN,
            "Duplicate",
            SymbolKind::Program,
            TypeId::VOID,
            TextRange::empty(0.into()),
        ));
        let second = scoped.add_symbol(Symbol::new(
            SymbolId::UNKNOWN,
            "Duplicate",
            SymbolKind::Program,
            TypeId::VOID,
            TextRange::empty(0.into()),
        ));
        assert_ne!(first, second);
        assert_eq!(scoped.lookup("Duplicate"), Some(first));

        let mut raw = SymbolTable::new();
        let first = raw.add_symbol_raw(Symbol::new(
            SymbolId::UNKNOWN,
            "Duplicate",
            SymbolKind::Program,
            TypeId::VOID,
            TextRange::empty(0.into()),
        ));
        let second = raw.add_symbol_raw(Symbol::new(
            SymbolId::UNKNOWN,
            "Duplicate",
            SymbolKind::Program,
            TypeId::VOID,
            TextRange::empty(0.into()),
        ));
        assert_ne!(first, second);
        assert_eq!(raw.lookup("Duplicate"), Some(first));
    }

    #[test]
    fn alias_resolution_outcome_reports_cycle_explicitly() {
        let mut table = SymbolTable::new();
        let alias_a = TypeId(TypeId::USER_TYPES_START);
        let alias_b = TypeId(TypeId::USER_TYPES_START + 1);
        table.types.insert(
            alias_a,
            Type::Alias {
                name: SmolStr::new("AliasA"),
                target: alias_b,
            },
        );
        table.types.insert(
            alias_b,
            Type::Alias {
                name: SmolStr::new("AliasB"),
                target: alias_a,
            },
        );

        assert!(matches!(
            table.resolve_alias_type_outcome(alias_a),
            SemanticOutcome::InvariantViolation { .. }
        ));
        assert_eq!(table.resolve_alias_type(alias_a), alias_a);
    }
}

#[cfg(test)]
#[path = "table_contract_tests.rs"]
mod contract_tests;

#[path = "table_header_names.rs"]
mod header_names;

include!("declaration_types.rs");
