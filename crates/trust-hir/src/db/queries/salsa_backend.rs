use super::collector::{ConstantExpressions, SymbolCollector};
use super::diagnostics::{
    add_unused_symbol_warnings, check_abstract_instantiations, check_class_semantics,
    check_configuration_semantics, check_cyclomatic_complexity, check_dut_extends_semantics,
    check_empty_named_actuals, check_extends_implements_semantics,
    check_global_external_links_with_project, check_interface_conformance, check_nondeterminism,
    check_overlapping_located_storage, check_property_accessors, check_rust_pous,
    check_shared_global_task_hazards, check_test_attributes, check_unreachable_statements,
    check_using_directives, collect_used_symbols, compute_host_clock_sources, expression_by_id,
    expression_context, resolve_pending_types_with_table, shared_global_owners, type_check_file,
    used_external_globals, CallFacts, ExpressionIndex, HostClockSources,
};
use super::project_configuration::project_config_roots;
use super::project_constants::{project_constant_expressions, project_declared_expressions};
use super::project_types::{
    build_project_type_catalog, collect_file_type_prelude, find_project_type_declaration,
};
use super::project_units::{
    build_unit_index, file_units, select_all_units, select_units, written_names, FileUnits,
    UnitIndex, UnitSelection,
};
use super::symbol_import::SymbolImporter;
use super::GlobalOwnership;
use super::*;
use crate::semantic::LEGACY_UNKNOWN_TYPE_ID;
use rowan::GreenNode;
use rustc_hash::{FxHashMap, FxHashSet};
use salsa::Setter;
use std::sync::atomic::{AtomicU64, Ordering};

#[salsa::db]
#[derive(Clone)]
pub(super) struct SalsaDatabase {
    storage: salsa::Storage<Self>,
    event_stats: Arc<SalsaEventStats>,
}

#[salsa::db]
impl salsa::Database for SalsaDatabase {}

impl Default for SalsaDatabase {
    fn default() -> Self {
        let log_events = std::env::var_os("TRUST_HIR_SALSA_EVENT_LOG").is_some();
        let collect_events =
            log_events || std::env::var_os("TRUST_HIR_SALSA_EVENT_METRICS").is_some();
        Self::with_event_observability(collect_events, log_events)
    }
}

impl SalsaDatabase {
    pub(super) fn with_event_observability(collect_events: bool, log_events: bool) -> Self {
        let event_stats = Arc::new(SalsaEventStats::default());
        let mut builder = salsa::Storage::builder();
        if collect_events || log_events {
            let callback_stats = Arc::clone(&event_stats);
            builder = builder.event_callback(Box::new(move |event| {
                record_salsa_event(&callback_stats, &event, collect_events, log_events);
            }));
        }
        let storage = builder.build();
        Self {
            storage,
            event_stats,
        }
    }

    pub(super) fn event_snapshot(&self) -> SalsaEventSnapshot {
        self.event_stats.snapshot()
    }

    pub(super) fn reset_event_stats(&self) {
        self.event_stats.reset();
    }
}

#[derive(Default, Clone)]
pub(super) struct SalsaState {
    pub(super) db: SalsaDatabase,
    pub(super) sources: FxHashMap<FileId, SourceInput>,
    /// The inputs of each project with a file of its own (`project_layout`).
    pub(super) projects: FxHashMap<ProjectId, ProjectInputs>,
    /// Which project each file belongs to (`Database::set_project_layout`).
    pub(super) layout: ProjectLayout,
    pub(super) synced_revision: u64,
    /// The language rules of the project (`Database::set_dialect`).
    pub(super) dialect: Dialect,
    #[cfg(test)]
    pub(super) project_sync_count: u64,
}

impl SalsaState {
    #[cfg(test)]
    pub(super) fn with_event_observability(collect_events: bool, log_events: bool) -> Self {
        Self {
            db: SalsaDatabase::with_event_observability(collect_events, log_events),
            sources: FxHashMap::default(),
            projects: FxHashMap::default(),
            layout: ProjectLayout::default(),
            synced_revision: 0,
            dialect: Dialect::Iec,
            project_sync_count: 0,
        }
    }
}

#[derive(Debug, Default)]
struct SalsaEventStats {
    total: AtomicU64,
    cache_hits: AtomicU64,
    recomputes: AtomicU64,
    invalidations: AtomicU64,
    cancellation_checks: AtomicU64,
    cancellation_flags: AtomicU64,
    wait_blocks: AtomicU64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
/// Aggregated Salsa runtime events for local observability.
pub struct SalsaEventSnapshot {
    /// Total number of observed Salsa events.
    pub total: u64,
    /// Number of memoized values validated without recomputation.
    pub cache_hits: u64,
    /// Number of query executions that recomputed values.
    pub recomputes: u64,
    /// Number of invalidation/discard events.
    pub invalidations: u64,
    /// Number of cooperative cancellation checks reached.
    pub cancellation_checks: u64,
    /// Number of cancellation-flag events triggered.
    pub cancellation_flags: u64,
    /// Number of events where a worker blocked on another worker.
    pub wait_blocks: u64,
}

impl SalsaEventStats {
    fn snapshot(&self) -> SalsaEventSnapshot {
        SalsaEventSnapshot {
            total: self.total.load(Ordering::Relaxed),
            cache_hits: self.cache_hits.load(Ordering::Relaxed),
            recomputes: self.recomputes.load(Ordering::Relaxed),
            invalidations: self.invalidations.load(Ordering::Relaxed),
            cancellation_checks: self.cancellation_checks.load(Ordering::Relaxed),
            cancellation_flags: self.cancellation_flags.load(Ordering::Relaxed),
            wait_blocks: self.wait_blocks.load(Ordering::Relaxed),
        }
    }

    fn reset(&self) {
        self.total.store(0, Ordering::Relaxed);
        self.cache_hits.store(0, Ordering::Relaxed);
        self.recomputes.store(0, Ordering::Relaxed);
        self.invalidations.store(0, Ordering::Relaxed);
        self.cancellation_checks.store(0, Ordering::Relaxed);
        self.cancellation_flags.store(0, Ordering::Relaxed);
        self.wait_blocks.store(0, Ordering::Relaxed);
    }
}

fn record_salsa_event(
    stats: &SalsaEventStats,
    event: &salsa::Event,
    collect_events: bool,
    log_events: bool,
) {
    if collect_events {
        stats.total.fetch_add(1, Ordering::Relaxed);
        match &event.kind {
            salsa::EventKind::DidValidateMemoizedValue { .. } => {
                stats.cache_hits.fetch_add(1, Ordering::Relaxed);
            }
            salsa::EventKind::WillExecute { .. } => {
                stats.recomputes.fetch_add(1, Ordering::Relaxed);
            }
            salsa::EventKind::WillDiscardStaleOutput { .. }
            | salsa::EventKind::DidDiscard { .. }
            | salsa::EventKind::DidDiscardAccumulated { .. } => {
                stats.invalidations.fetch_add(1, Ordering::Relaxed);
            }
            salsa::EventKind::WillCheckCancellation => {
                stats.cancellation_checks.fetch_add(1, Ordering::Relaxed);
            }
            salsa::EventKind::DidSetCancellationFlag => {
                stats.cancellation_flags.fetch_add(1, Ordering::Relaxed);
            }
            salsa::EventKind::WillBlockOn { .. } => {
                stats.wait_blocks.fetch_add(1, Ordering::Relaxed);
            }
            _ => {}
        }
    }

    if log_events {
        tracing::debug!(target: "trust_hir::salsa_event", ?event, "salsa event");
    }
}

pub(super) fn sync_project_inputs(state: &mut SalsaState) {
    #[cfg(test)]
    {
        state.project_sync_count = state.project_sync_count.saturating_add(1);
    }
    let files: Vec<(FileId, SourceInput)> = state
        .sources
        .iter()
        .map(|(file_id, source)| (*file_id, *source))
        .collect();
    let visible = state.layout.visible_files(&files);
    state
        .projects
        .retain(|project, _| visible.contains_key(project));
    for (&project, files) in &visible {
        match state.projects.get(&project).copied() {
            Some(inputs) => {
                if inputs.files(&state.db) != files {
                    inputs.set_files(&mut state.db).to(files.clone());
                }
            }
            None => {
                let inputs =
                    ProjectInputs::new(&state.db, files.clone(), state.dialect, Vec::new());
                state.projects.insert(project, inputs);
            }
        }
    }
    super::project_sharing::share_library_tables(state, &visible);
}

/// The inputs of the project that `file_id` belongs to, which its analysis reads (specification
/// 14 §10.2).
pub(super) fn project_of(state: &SalsaState, file_id: FileId) -> Option<ProjectInputs> {
    state
        .projects
        .get(&state.layout.project_of(file_id))
        .copied()
}

#[salsa::input]
pub(super) struct SourceInput {
    #[returns(ref)]
    pub(super) text: String,
}

#[salsa::input]
pub(super) struct ProjectInputs {
    #[returns(ref)]
    pub(super) files: Vec<(FileId, SourceInput)>,
    /// The language rules the project is analyzed under.
    pub(super) dialect: Dialect,
    /// The library files whose symbol table comes from their own project (`project_sharing`).
    #[returns(ref)]
    pub(super) shared: Vec<(FileId, ProjectInputs)>,
}

#[salsa::tracked(returns(ref))]
pub(super) fn parse_green(db: &dyn salsa::Database, input: SourceInput) -> GreenNode {
    let parsed = parse(input.text(db));
    parsed.syntax().green().to_owned()
}

#[salsa::tracked(returns(ref))]
pub(super) fn expression_index_query(
    db: &dyn salsa::Database,
    input: SourceInput,
) -> Arc<ExpressionIndex> {
    let root = SyntaxNode::new_root(parse_green(db, input).clone());
    Arc::new(ExpressionIndex::from_root(&root))
}

#[salsa::tracked(returns(copy))]
pub(super) fn project_has_task_configs_query(
    db: &dyn salsa::Database,
    project: ProjectInputs,
) -> bool {
    for (_, input) in project.files(db).iter().copied() {
        cancellation_checkpoint(db);
        let root = SyntaxNode::new_root(parse_green(db, input).clone());
        if root
            .descendants()
            .any(|node| node.kind() == SyntaxKind::TaskConfig)
        {
            return true;
        }
    }
    false
}

#[salsa::tracked(returns(ref))]
pub(super) fn file_type_prelude_query(
    db: &dyn salsa::Database,
    input: SourceInput,
) -> Arc<FileTypePrelude> {
    let green = parse_green(db, input).clone();
    let root = SyntaxNode::new_root(green);
    Arc::new(collect_file_type_prelude(&root))
}

#[salsa::tracked(returns(ref))]
pub(super) fn project_type_catalog_query(
    db: &dyn salsa::Database,
    project: ProjectInputs,
) -> Arc<ProjectTypeCatalog> {
    let mut files = Vec::new();
    for (file_id, input) in project.files(db).iter().copied() {
        cancellation_checkpoint(db);
        files.push((file_id, file_type_prelude_query(db, input).as_ref().clone()));
    }
    Arc::new(build_project_type_catalog(&files))
}

#[salsa::tracked(returns(ref))]
pub(super) fn file_symbols_query(
    db: &dyn salsa::Database,
    project: ProjectInputs,
    file_id: FileId,
) -> Arc<SymbolTable> {
    cancellation_checkpoint(db);
    let files = project.files(db);
    let Some(input) = files
        .iter()
        .find_map(|(candidate_id, input)| (*candidate_id == file_id).then_some(*input))
    else {
        return Arc::new(SymbolTable::default());
    };

    let green = parse_green(db, input).clone();
    let root = SyntaxNode::new_root(green);
    let catalog = project_type_catalog_query(db, project);
    let provider = SalsaProjectTypeProvider {
        db,
        project_files: files.as_ref(),
        catalog: catalog.as_ref(),
    };
    let (symbols, _) = SymbolCollector::with_project_types(&provider)
        .with_dialect(*project.dialect(db))
        .collect(&root);
    Arc::new(symbols)
}

/// The plain variables' initializers that a declaration size reads in a project under the CODESYS
/// profile, in any of its files (docs/IEC_DEVIATIONS.md DEV-033); none under the IEC rules.
fn declared_size_expressions(
    db: &dyn salsa::Database,
    project: ProjectInputs,
    files: &[(FileId, SourceInput)],
) -> ConstantExpressions {
    if project
        .dialect(db)
        .rules()
        .declarations
        .variable_size_expressions
    {
        project_declared_expressions(db, files)
    } else {
        ConstantExpressions::default()
    }
}

#[salsa::tracked(returns(ref))]
pub(super) fn project_symbol_tables_query(
    db: &dyn salsa::Database,
    project: ProjectInputs,
) -> Arc<FxHashMap<FileId, Arc<SymbolTable>>> {
    let files = project.files(db);
    let _trace = crate::timing::CompilerStage::new("hir.project_symbols", files.len());
    let catalog = project_type_catalog_query(db, project);
    let provider = SalsaProjectTypeProvider {
        db,
        project_files: files.as_ref(),
        catalog: catalog.as_ref(),
    };
    let constants = project_constant_expressions(db, files);
    let declared = declared_size_expressions(db, project, files);
    let shared: FxHashMap<FileId, ProjectInputs> = project.shared(db).iter().copied().collect();
    let mut project_tables: FxHashMap<FileId, Arc<SymbolTable>> = FxHashMap::default();
    for (file_id, input) in files.iter().copied() {
        cancellation_checkpoint(db);
        let owner = shared.get(&file_id).copied();
        if let Some(table) =
            owner.and_then(|owner| project_symbol_tables_query(db, owner).get(&file_id))
        {
            project_tables.insert(file_id, Arc::clone(table));
            continue;
        }
        let root = SyntaxNode::new_root(parse_green(db, input).clone());
        let (symbols, _) = SymbolCollector::with_project_types(&provider)
            .with_dialect(*project.dialect(db))
            .collect_with_project_constants(&root, &constants, &declared);
        project_tables.insert(file_id, Arc::new(symbols));
    }
    Arc::new(project_tables)
}

#[salsa::tracked(returns(ref))]
pub(super) fn merged_project_symbols_query(
    db: &dyn salsa::Database,
    project: ProjectInputs,
    file_id: FileId,
) -> Arc<SymbolTable> {
    cancellation_checkpoint(db);
    let project_tables = project_symbol_tables_query(db, project);
    let mut symbols = project_tables
        .get(&file_id)
        .map(|table| (**table).clone())
        .unwrap_or_default();
    let selection = unit_selection_query(db, project, file_id);
    merge_project_symbols(file_id, &mut symbols, project_tables.as_ref(), selection);
    Arc::new(symbols)
}

/// The units each file declares, for the unit index (`project_units`).
#[salsa::tracked(returns(ref))]
pub(super) fn file_units_query(
    db: &dyn salsa::Database,
    project: ProjectInputs,
    file_id: FileId,
) -> Arc<FileUnits> {
    cancellation_checkpoint(db);
    let tables = project_symbol_tables_query(db, project);
    let (Some(table), Some(input)) = (tables.get(&file_id), source_input(db, project, file_id))
    else {
        return Arc::default();
    };
    let root = SyntaxNode::new_root(parse_green(db, input).clone());
    Arc::new(file_units(table, &root))
}

/// Every unit of the project by the names that select it.
#[salsa::tracked(returns(ref))]
pub(super) fn project_unit_index_query(
    db: &dyn salsa::Database,
    project: ProjectInputs,
) -> Arc<UnitIndex> {
    let mut files = Vec::new();
    for (file_id, _) in project.files(db).iter().copied() {
        cancellation_checkpoint(db);
        files.push((file_id, file_units_query(db, project, file_id).clone()));
    }
    Arc::new(build_unit_index(&files))
}

/// The other files' units that the analysis of `file_id` imports: those it names, directly or
/// through their declarations (specification 14 §10.2).
#[salsa::tracked(returns(ref))]
pub(super) fn unit_selection_query(
    db: &dyn salsa::Database,
    project: ProjectInputs,
    file_id: FileId,
) -> Arc<UnitSelection> {
    cancellation_checkpoint(db);
    let Some(input) = source_input(db, project, file_id) else {
        return Arc::default();
    };
    let index = project_unit_index_query(db, project);
    let root = SyntaxNode::new_root(parse_green(db, input).clone());
    Arc::new(select_units(file_id, written_names(&root), index))
}

/// The file's own symbols with every unit of the other files, not memoized: what completion, the
/// learner's suggestions and rename's conflict check read, which must see every name a position
/// can reach, whether the file names it yet or not (specification 14 §6.1, §10.2).
pub(super) fn merged_with_every_unit(
    db: &dyn salsa::Database,
    project: ProjectInputs,
    file_id: FileId,
) -> Arc<SymbolTable> {
    cancellation_checkpoint(db);
    let project_tables = project_symbol_tables_query(db, project);
    let Some(table) = project_tables.get(&file_id) else {
        return Arc::default();
    };
    let mut symbols = (**table).clone();
    let selection = select_all_units(file_id, project_unit_index_query(db, project));
    merge_project_symbols(file_id, &mut symbols, project_tables.as_ref(), &selection);
    Arc::new(symbols)
}

fn source_input(
    db: &dyn salsa::Database,
    project: ProjectInputs,
    file_id: FileId,
) -> Option<SourceInput> {
    project
        .files(db)
        .iter()
        .find_map(|(candidate_id, input)| (*candidate_id == file_id).then_some(*input))
}

#[salsa::tracked(returns(ref))]
pub(super) fn project_used_symbols_query(
    db: &dyn salsa::Database,
    project: ProjectInputs,
) -> Arc<FxHashSet<(FileId, SymbolId)>> {
    cancellation_checkpoint(db);
    let mut used = FxHashSet::default();
    for (file_id, input) in project.files(db).iter().copied() {
        cancellation_checkpoint(db);
        let root = SyntaxNode::new_root(parse_green(db, input).clone());
        let symbols = merged_project_symbols_query(db, project, file_id);
        let used_ids = collect_used_symbols(symbols.as_ref(), &root);
        for global in used_external_globals(symbols.as_ref(), file_id, &used_ids) {
            used.insert((global.file_id, global.symbol_id));
        }
        for symbol_id in used_ids {
            let Some(symbol) = symbols.get(symbol_id) else {
                continue;
            };
            let key = if let Some(origin) = symbol.origin {
                (origin.file_id, origin.symbol_id)
            } else {
                (file_id, symbol_id)
            };
            used.insert(key);
        }
    }
    Arc::new(used)
}

/// What checking one file gives before the rules that read other files' checks: its merged and
/// checked symbols, its diagnostics so far in their order, and the type check's maps. W012 reads
/// the written arguments of the files whose programs run in tasks from here, so it needs no other
/// file's analysis and adds no cycle (specification 28 §6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CheckedFile {
    symbols: Arc<SymbolTable>,
    diagnostics: Vec<Diagnostic>,
    expression_types: Arc<FxHashMap<(u32, u32), TypeId>>,
    resolved_symbols: Arc<FxHashMap<(u32, u32), SymbolId>>,
    written_arguments: Arc<FxHashSet<(u32, u32)>>,
}

#[salsa::tracked(returns(ref))]
pub(super) fn checked_file_query(
    db: &dyn salsa::Database,
    project: ProjectInputs,
    file_id: FileId,
) -> Option<Arc<CheckedFile>> {
    cancellation_checkpoint(db);
    let ProjectState {
        target_input,
        project_tables,
        ..
    } = collect_project_state(db, project, file_id)?;

    let root = SyntaxNode::new_root(parse_green(db, target_input).clone());
    let catalog = project_type_catalog_query(db, project);
    let project_files = project.files(db);
    let provider = SalsaProjectTypeProvider {
        db,
        project_files: project_files.as_ref(),
        catalog: catalog.as_ref(),
    };
    let config_roots = project_config_roots(db, project_files);
    let constants = project_constant_expressions(db, project_files);
    let declared = declared_size_expressions(db, project, project_files);
    let (mut symbols, mut diagnostics, pending_types, deferred_initializers) =
        SymbolCollector::with_project_types(&provider)
            .with_dialect(*project.dialect(db))
            .with_other_tables(&project_tables, file_id)
            .collect_for_project_with_constants(&root, &constants, &declared);
    // The merge is a deterministic function of the local table and the other files'
    // tables. When this file's table equals the one merged_project_symbols_query started
    // from (the usual case: the two collection paths agree), its result is this merge's
    // result too, and it has been computed already for project_used_symbols_query.
    if project_tables
        .get(&file_id)
        .is_some_and(|table| **table == symbols)
    {
        symbols = (**merged_project_symbols_query(db, project, file_id)).clone();
    } else {
        let selection = unit_selection_query(db, project, file_id);
        merge_project_symbols(file_id, &mut symbols, project_tables.as_ref(), selection);
    }
    let config_inits = super::collector::config_inits_of(&config_roots);
    let (checked_symbols, access_config_diagnostics) =
        SymbolCollector::validate_project_after_merge(
            symbols,
            &root,
            &config_inits,
            deferred_initializers,
        );
    symbols = checked_symbols;
    diagnostics.extend(access_config_diagnostics);

    if !catalog.duplicates.is_empty() {
        let mut builder = DiagnosticBuilder::new();
        for duplicate in catalog.duplicates.iter().filter(|duplicate| {
            duplicate.primary.file_id == file_id || duplicate.duplicate.file_id == file_id
        }) {
            let target = if duplicate.duplicate.file_id == file_id {
                &duplicate.duplicate
            } else {
                &duplicate.primary
            };
            let other = if duplicate.duplicate.file_id == file_id {
                &duplicate.primary
            } else {
                &duplicate.duplicate
            };
            builder.add(
                Diagnostic::error(
                    DiagnosticCode::DuplicateDeclaration,
                    target.range,
                    format!(
                        "duplicate type declaration of '{}'",
                        duplicate.qualified_name
                    ),
                )
                .with_related(other.range, "previously declared here"),
            );
        }
        diagnostics.extend(builder.finish());
    }

    let mut builder = DiagnosticBuilder::new();
    resolve_pending_types_with_table(&symbols, pending_types, &mut builder);
    check_global_external_links_with_project(&mut symbols, &root, &mut builder, file_id);
    diagnostics.extend(builder.finish());
    diagnostics.extend(crate::openot_authoring::collect_openot_attribute_diagnostics(&root));
    if crate::openot_authoring::parse_attribute_map_from_node(&root).contains_oot() {
        let openot_declaration_catalog = symbols.declaration_catalog(file_id);
        diagnostics.extend(
            crate::openot_authoring::collect_openot_semantic_diagnostics(
                &root,
                &symbols,
                &openot_declaration_catalog,
                file_id,
            ),
        );
    }

    let mut builder = DiagnosticBuilder::new();
    check_class_semantics(&symbols, &root, &mut builder);
    check_abstract_instantiations(&symbols, &root, &mut builder);
    check_extends_implements_semantics(&symbols, &root, &mut builder);
    check_dut_extends_semantics(&symbols, &root, &mut builder);
    check_interface_conformance(&symbols, &root, &mut builder);
    check_property_accessors(&symbols, &mut builder);
    diagnostics.extend(builder.finish());

    let mut builder = DiagnosticBuilder::new();
    check_using_directives(&symbols, &mut builder);
    check_empty_named_actuals(&symbols, &root, &mut builder);
    diagnostics.extend(builder.finish());

    let mut builder = DiagnosticBuilder::new();
    check_configuration_semantics(&symbols, &root, &mut builder);
    check_test_attributes(&root, &mut builder);
    check_rust_pous(&root, &mut builder);
    diagnostics.extend(builder.finish());

    let mut builder = DiagnosticBuilder::new();
    let expression_types = type_check_file(&mut symbols, &root, &mut builder);
    crate::type_check::check_fb_init_arguments(&mut symbols, &root, &mut builder);
    diagnostics.extend(builder.finish());

    Some(Arc::new(CheckedFile {
        symbols: Arc::new(symbols),
        diagnostics,
        expression_types: Arc::new(expression_types.types),
        resolved_symbols: Arc::new(expression_types.symbols),
        written_arguments: Arc::new(expression_types.written_arguments),
    }))
}

#[salsa::tracked(returns(ref))]
pub(super) fn analyze_query(
    db: &dyn salsa::Database,
    project: ProjectInputs,
    file_id: FileId,
) -> Arc<FileAnalysis> {
    let _trace = crate::timing::CompilerStage::new("hir.analyze_file", 1);
    crate::timing::event("file_id", file_id.0 as usize);
    cancellation_checkpoint(db);
    let Some(checked) = checked_file_query(db, project, file_id).clone() else {
        return empty_analysis();
    };
    let Some(ProjectState {
        target_input,
        project_source_inputs,
        ..
    }) = collect_project_state(db, project, file_id)
    else {
        return empty_analysis();
    };
    let root = SyntaxNode::new_root(parse_green(db, target_input).clone());
    let symbols = checked.symbols.as_ref();
    let mut diagnostics = checked.diagnostics.clone();

    let project_used = project_used_symbols_query(db, project);
    let mut builder = DiagnosticBuilder::new();
    check_unreachable_statements(&root, &mut builder);
    check_cyclomatic_complexity(&root, &mut builder);
    let clock_sources = host_clock_sources_query(db, project);
    check_nondeterminism(
        symbols,
        &root,
        file_id,
        &checked.resolved_symbols,
        clock_sources.as_ref(),
        &mut builder,
    );
    if has_owned_global_variables(symbols, file_id) && project_has_task_configs_query(db, project) {
        let project_roots = project_roots_from_inputs(db, &project_source_inputs);
        let written_arguments = |file: FileId| {
            checked_file_query(db, project, file)
                .as_ref()
                .map_or_else(Default::default, |checked| {
                    Arc::clone(&checked.written_arguments)
                })
        };
        let call_facts = |file: FileId| call_facts_of(db, project, file);
        check_shared_global_task_hazards(
            symbols,
            &project_roots,
            file_id,
            &written_arguments,
            &call_facts,
            &mut builder,
        );
    }
    if !super::located_storage::source_located_storage(db, target_input)
        .declarations
        .is_empty()
    {
        let (located, several_resources) =
            super::located_storage::project_located_storage(db, project.files(db));
        check_overlapping_located_storage(file_id, &located, several_resources, &mut builder);
    }
    add_unused_symbol_warnings(symbols, file_id, project_used.as_ref(), &mut builder);
    diagnostics.extend(builder.finish());
    crate::diagnostics::range_to_the_code(&root, &mut diagnostics);

    let declaration_catalog = symbols.declaration_catalog(file_id);
    Arc::new(FileAnalysis {
        symbols: Arc::clone(&checked.symbols),
        diagnostics: Arc::new(diagnostics),
        expression_types: Arc::clone(&checked.expression_types),
        resolved_symbols: Arc::clone(&checked.resolved_symbols),
        written_arguments: Arc::clone(&checked.written_arguments),
        declaration_catalog: Arc::new(declaration_catalog),
    })
}

/// The owner of each global that `file_id` declares (control-studio-runtime-protocol annex E2.3):
/// asked for by the build and the setup tools, never by a file's diagnostics, so that an edit pays
/// for it only when they ask.
#[salsa::tracked(returns(ref))]
pub(super) fn global_owners_query(
    db: &dyn salsa::Database,
    project: ProjectInputs,
    file_id: FileId,
) -> Arc<Vec<GlobalOwnership>> {
    cancellation_checkpoint(db);
    let Some(checked) = checked_file_query(db, project, file_id).clone() else {
        return Arc::default();
    };
    let symbols = checked.symbols.as_ref();
    if !has_owned_global_variables(symbols, file_id) {
        return Arc::default();
    }
    let Some(ProjectState {
        project_source_inputs,
        ..
    }) = collect_project_state(db, project, file_id)
    else {
        return Arc::default();
    };
    let project_roots = project_roots_from_inputs(db, &project_source_inputs);
    let written_arguments = |file: FileId| {
        checked_file_query(db, project, file)
            .as_ref()
            .map_or_else(Default::default, |checked| {
                Arc::clone(&checked.written_arguments)
            })
    };
    let call_facts = |file: FileId| call_facts_of(db, project, file);
    Arc::new(shared_global_owners(
        symbols,
        &project_roots,
        file_id,
        &written_arguments,
        &call_facts,
    ))
}

/// What the type check of `file` resolved that the shared-global analysis follows: its symbol
/// table and the POU each call runs (`shared_globals::reach`).
fn call_facts_of(
    db: &dyn salsa::Database,
    project: ProjectInputs,
    file: FileId,
) -> Option<CallFacts> {
    checked_file_query(db, project, file)
        .as_ref()
        .map(|checked| CallFacts {
            symbols: Arc::clone(&checked.symbols),
            resolved: Arc::clone(&checked.resolved_symbols),
        })
}

/// The project's host-clock sources, keyed canonically per POU (specification
/// 28 section 5). Built from the parsed bodies against each file's merged
/// symbol table — the same per-file inputs the unused-symbol rule reads — so
/// body-call resolution sees the whole project and this query adds no cycle.
#[salsa::tracked(returns(ref))]
pub(super) fn host_clock_sources_query(
    db: &dyn salsa::Database,
    project: ProjectInputs,
) -> Arc<HostClockSources> {
    cancellation_checkpoint(db);
    let project_files = project.files(db);
    let mut files: Vec<(FileId, &SymbolTable, SyntaxNode)> = Vec::new();
    for (file_id, input) in project_files.iter().copied() {
        let table = merged_project_symbols_query(db, project, file_id);
        let root = SyntaxNode::new_root(parse_green(db, input).clone());
        files.push((file_id, table.as_ref(), root));
    }
    Arc::new(compute_host_clock_sources(&files))
}

#[salsa::tracked(returns(ref))]
pub(super) fn diagnostics_query(
    db: &dyn salsa::Database,
    project: ProjectInputs,
    file_id: FileId,
) -> Arc<Vec<Diagnostic>> {
    analyze_query(db, project, file_id).diagnostics.clone()
}

#[salsa::tracked(returns(copy))]
pub(super) fn type_of_query(
    db: &dyn salsa::Database,
    project: ProjectInputs,
    file_id: FileId,
    expr_id: u32,
) -> TypeId {
    cancellation_checkpoint(db);
    let Some(ProjectState { target_input, .. }) = collect_project_state(db, project, file_id)
    else {
        return LEGACY_UNKNOWN_TYPE_ID;
    };

    let expression_index = expression_index_query(db, target_input);
    if let Some(range) = expression_index.range_key_for_id(expr_id) {
        let analysis = analyze_query(db, project, file_id);
        if let Some(type_id) = analysis.expression_types.get(&range) {
            return *type_id;
        }
    }

    let root = SyntaxNode::new_root(parse_green(db, target_input).clone());
    let Some(expr_node) = expression_by_id(&root, expr_id) else {
        return LEGACY_UNKNOWN_TYPE_ID;
    };

    let mut symbols = merged_project_symbols_query(db, project, file_id)
        .as_ref()
        .clone();
    let context = expression_context(&symbols, &expr_node);

    let mut diagnostics = DiagnosticBuilder::new();
    let mut checker = TypeChecker::new(&mut symbols, &mut diagnostics, context.scope_id);
    checker.set_return_type(context.return_type);
    checker.set_receiver_types(context.this_type, context.super_type);
    checker.expr().check_expression(&expr_node)
}

fn empty_analysis() -> Arc<FileAnalysis> {
    Arc::new(FileAnalysis {
        symbols: Arc::new(SymbolTable::default()),
        diagnostics: Arc::new(Vec::new()),
        expression_types: Arc::new(FxHashMap::default()),
        resolved_symbols: Arc::new(FxHashMap::default()),
        written_arguments: Arc::new(FxHashSet::default()),
        declaration_catalog: Arc::new(DeclarationCatalog::default()),
    })
}

#[inline]
fn cancellation_checkpoint(db: &dyn salsa::Database) {
    db.unwind_if_revision_cancelled();
}

struct ProjectState {
    target_input: SourceInput,
    project_source_inputs: FxHashMap<FileId, SourceInput>,
    project_tables: Arc<FxHashMap<FileId, Arc<SymbolTable>>>,
}

struct SalsaProjectTypeProvider<'a> {
    db: &'a dyn salsa::Database,
    project_files: &'a [(FileId, SourceInput)],
    catalog: &'a ProjectTypeCatalog,
}

impl ProjectTypeProvider for SalsaProjectTypeProvider<'_> {
    fn catalog_entry(&self, qualified_name: &str) -> Option<ProjectTypeCatalogEntry> {
        // Keys are normalized at catalog build (ASCII uppercase), matching
        // the symbol table's case-insensitive name handling.
        self.catalog
            .entries
            .get(qualified_name.to_ascii_uppercase().as_str())
            .cloned()
    }

    fn load_type_declaration(
        &self,
        qualified_name: &str,
        entry: &ProjectTypeCatalogEntry,
    ) -> Option<SyntaxNode> {
        let input = self
            .project_files
            .iter()
            .find_map(|(file_id, input)| (*file_id == entry.file_id).then_some(*input))?;
        let root = SyntaxNode::new_root(parse_green(self.db, input).clone());
        find_project_type_declaration(&root, qualified_name, entry.kind, entry.range)
    }
}

fn collect_project_state(
    db: &dyn salsa::Database,
    project: ProjectInputs,
    file_id: FileId,
) -> Option<ProjectState> {
    let files = project.files(db);
    let target_input = files
        .iter()
        .find_map(|(candidate_id, input)| (*candidate_id == file_id).then_some(*input))?;

    let mut project_source_inputs: FxHashMap<FileId, SourceInput> = FxHashMap::default();
    for (candidate_id, input) in files.iter().copied() {
        cancellation_checkpoint(db);
        project_source_inputs.insert(candidate_id, input);
    }
    let project_tables = project_symbol_tables_query(db, project).clone();

    Some(ProjectState {
        target_input,
        project_source_inputs,
        project_tables,
    })
}

// This warning is emitted only at the declaring global's origin. Imported-only
// files cannot report it, so do not repeat whole-project task/access discovery there.
fn has_owned_global_variables(symbols: &SymbolTable, file_id: FileId) -> bool {
    symbols.iter().any(|symbol| {
        symbol.origin.is_none_or(|origin| origin.file_id == file_id)
            && matches!(
                symbol.kind,
                SymbolKind::Variable {
                    qualifier: VarQualifier::Global
                }
            )
    })
}

fn project_roots_from_inputs(
    db: &dyn salsa::Database,
    source_inputs: &FxHashMap<FileId, SourceInput>,
) -> Vec<(FileId, SyntaxNode)> {
    let mut ordered: Vec<(FileId, SourceInput)> = source_inputs
        .iter()
        .map(|(id, input)| (*id, *input))
        .collect();
    ordered.sort_by_key(|(id, _)| id.0);

    let mut roots = Vec::with_capacity(ordered.len());
    for (file_id, input) in ordered {
        cancellation_checkpoint(db);
        let root = SyntaxNode::new_root(parse_green(db, input).clone());
        roots.push((file_id, root));
    }
    roots
}

fn ordered_table_entries(
    tables: &FxHashMap<FileId, Arc<SymbolTable>>,
) -> Vec<(FileId, &Arc<SymbolTable>)> {
    let mut entries: Vec<(FileId, &Arc<SymbolTable>)> =
        tables.iter().map(|(id, table)| (*id, table)).collect();
    entries.sort_by_key(|(id, _)| id.0);
    entries
}

fn merge_project_symbols(
    file_id: FileId,
    symbols: &mut SymbolTable,
    tables: &FxHashMap<FileId, Arc<SymbolTable>>,
    selection: &UnitSelection,
) {
    let _trace = crate::timing::CompilerStage::new("hir.merge_project_symbols", tables.len());
    let ordered_tables = ordered_table_entries(tables);
    let mut importer = SymbolImporter::new(symbols, tables).with_selection(selection);
    for (other_id, table) in ordered_tables.iter().copied() {
        if other_id == file_id {
            continue;
        }
        importer.import_table(other_id, table);
    }
}
