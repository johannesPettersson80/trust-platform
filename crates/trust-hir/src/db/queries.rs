use super::*;
use crate::dialect::Dialect;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

mod collector;
mod database;
mod helpers;
mod located_storage;
mod project_configuration;
mod project_constants;
mod project_layout;
mod project_sharing;
mod project_types;
mod project_units;
mod salsa_backend;
mod siemens;
pub use siemens::check_scl;

pub use project_layout::{ProjectId, ProjectLayout};
pub use salsa_backend::SalsaEventSnapshot;

pub(super) use located_storage::LocatedStorage;
#[cfg(test)]
pub(super) use located_storage::{flat_storage, LocatedArea};
pub(super) use project_units::{unit_of, UnitSelection};

pub(super) use helpers::{
    collect_program_instances, first_ident_token, implements_clause_names, name_from_node,
    normalize_member_name, program_config_instance_and_type, qualified_name_parts,
    qualified_name_string, resolve_access_path_target, type_path_from_type_ref,
    var_block_is_constant, var_qualifier_from_block,
};

/// A file identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileId(pub u32);

/// Input queries - these are the "leaves" that drive all computation.
pub trait SourceDatabase {
    /// Get the source text for a file.
    fn source_text(&self, file_id: FileId) -> Arc<String>;

    /// Set the source text for a file.
    fn set_source_text(&mut self, file_id: FileId, text: String);
}

/// Derived queries for semantic analysis.
pub trait SemanticDatabase: SourceDatabase {
    /// Get the symbol table for a file.
    fn file_symbols(&self, file_id: FileId) -> Arc<SymbolTable>;

    /// Resolve a name at a position.
    fn resolve_name(&self, file_id: FileId, name: &str) -> Option<SymbolId>;

    /// Get the type of the expression with the given expression ID.
    fn type_of(&self, file_id: FileId, expr_id: u32) -> TypeId;

    /// Find the expression ID that contains the given byte offset.
    fn expr_id_at_offset(&self, file_id: FileId, offset: u32) -> Option<u32>;

    /// Find the expression ID that exactly matches the given byte range.
    fn expr_id_for_range(&self, file_id: FileId, start: u32, end: u32) -> Option<u32> {
        let _ = start;
        self.expr_id_at_offset(file_id, end.saturating_sub(1))
    }

    /// Get all diagnostics for a file.
    fn diagnostics(&self, file_id: FileId) -> Arc<Vec<Diagnostic>>;

    /// Collect symbols + typecheck diagnostics in one pass.
    fn analyze(&self, file_id: FileId) -> Arc<FileAnalysis>;
}

/// The main database struct.
pub struct Database {
    sources: FxHashMap<FileId, Arc<String>>,
    salsa_state: Mutex<salsa_backend::SalsaState>,
    source_revision: AtomicU64,
}

/// The owner of a global (control-studio-runtime-protocol annex E2.3; specification 44 §5.7): the one
/// task whose programs are the only ones that write it, through their own bodies or the POUs their
/// calls reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GlobalOwner {
    /// No program writes it.
    Unwritten,
    /// Only the programs this task runs write it, through their own bodies, actions included, or the
    /// POUs their calls reach; the task's name as declared.
    Task(SmolStr),
    /// Only the bodies of programs outside every task write it.
    Background,
    /// The programs of several owners write it, directly or through the POUs they call, or a POU
    /// that no program reaches through a resolved call writes it, such as a method an interface's
    /// call may run: no task owns it.
    Shared,
}

/// A global that a file declares, by its name with its namespaces (`GVL_IO.lrLevel`), and its
/// owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalOwnership {
    /// The global's name, its namespaces first, each part as declared.
    pub name: SmolStr,
    /// Its owner.
    pub owner: GlobalOwner,
}

/// What the analysis of one file learned: its symbols with the project's, its diagnostics, the type
/// of each expression and the symbol each name resolved to, by text range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileAnalysis {
    /// The file's symbols, merged with the project's.
    pub symbols: Arc<SymbolTable>,
    /// The file's diagnostics.
    pub diagnostics: Arc<Vec<Diagnostic>>,
    /// The type of each expression, by its text range.
    pub expression_types: Arc<FxHashMap<(u32, u32), TypeId>>,
    /// The symbol each name, member and call of the file resolved to, by text range; for a call,
    /// the POU whose parameters it binds.
    pub resolved_symbols: Arc<FxHashMap<(u32, u32), SymbolId>>,
    /// The argument expressions that the file's calls bind to an output or in-out parameter, by
    /// text range: the calls write them (`crate::access`).
    pub written_arguments: Arc<FxHashSet<(u32, u32)>>,
    /// The file's declarations as the authoring tools read them.
    pub declaration_catalog: Arc<DeclarationCatalog>,
}

impl Default for Database {
    fn default() -> Self {
        Self {
            sources: FxHashMap::default(),
            salsa_state: Mutex::new(salsa_backend::SalsaState::default()),
            source_revision: AtomicU64::new(1),
        }
    }
}

#[cfg(test)]
impl Database {
    pub(crate) fn new_with_salsa_observability() -> Self {
        Self {
            sources: FxHashMap::default(),
            salsa_state: Mutex::new(salsa_backend::SalsaState::with_event_observability(
                true, false,
            )),
            source_revision: AtomicU64::new(1),
        }
    }
}

impl std::fmt::Debug for Database {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let state = self.salsa_state.lock();
        f.debug_struct("Database")
            .field("sources", &self.sources.len())
            .field("salsa_sources", &state.sources.len())
            .field(
                "source_revision",
                &self.source_revision.load(Ordering::Relaxed),
            )
            .finish()
    }
}

pub(super) struct PendingType {
    pub(super) name: SmolStr,
    pub(super) range: TextRange,
    pub(super) scope_id: ScopeId,
    /// The function block, class or interface whose `EXTENDS` or `IMPLEMENTS` names the type: such
    /// a name is read where its type is declared, not in `scope_id` (specification 04, rule 8 of
    /// "USING Directive").
    pub(super) header_of: Option<SymbolId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum ProjectTypeKind {
    Data,
    FunctionBlock,
    Class,
    Interface,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TypePreludeEntry {
    pub(super) qualified_name: SmolStr,
    pub(super) kind: ProjectTypeKind,
    pub(super) range: TextRange,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct FileTypePrelude {
    pub(super) entries: Vec<TypePreludeEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ProjectTypeCatalogEntry {
    pub(super) file_id: FileId,
    pub(super) kind: ProjectTypeKind,
    pub(super) range: TextRange,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ProjectTypeDuplicate {
    pub(super) qualified_name: SmolStr,
    pub(super) primary: ProjectTypeCatalogEntry,
    pub(super) duplicate: ProjectTypeCatalogEntry,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ProjectTypeCatalog {
    pub(super) entries: std::collections::BTreeMap<SmolStr, ProjectTypeCatalogEntry>,
    pub(super) duplicates: Vec<ProjectTypeDuplicate>,
}

pub(super) trait ProjectTypeProvider {
    fn catalog_entry(&self, qualified_name: &str) -> Option<ProjectTypeCatalogEntry>;
    fn load_type_declaration(
        &self,
        qualified_name: &str,
        entry: &ProjectTypeCatalogEntry,
    ) -> Option<SyntaxNode>;
}

#[derive(Clone)]
pub(super) struct ParamSignature {
    pub(super) name: SmolStr,
    pub(super) direction: ParamDirection,
    pub(super) type_id: TypeId,
}

#[derive(Clone)]
pub(super) struct MethodSignature {
    pub(super) name: SmolStr,
    pub(super) return_type: Option<TypeId>,
    pub(super) parameters: Vec<ParamSignature>,
    pub(super) visibility: Visibility,
    pub(super) range: TextRange,
}

#[derive(Clone)]
pub(super) struct PropertySignature {
    pub(super) name: SmolStr,
    pub(super) prop_type: TypeId,
    pub(super) has_get: bool,
    pub(super) has_set: bool,
    pub(super) visibility: Visibility,
    pub(super) range: TextRange,
}

pub(super) struct InterfaceMembers {
    pub(super) methods: FxHashMap<SmolStr, MethodSignature>,
    pub(super) properties: FxHashMap<SmolStr, PropertySignature>,
}

pub(super) struct InterfaceCheckContext<'a> {
    pub(super) owner_name: &'a str,
    pub(super) interface_name: &'a str,
    pub(super) interface_range: TextRange,
    pub(super) allow_missing: bool,
}
