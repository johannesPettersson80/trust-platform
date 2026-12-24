//! Which variables at an incomplete address (`AT %Q*`, IEC 61131-3 §6.5.5.4) the project's `VAR_CONFIG`
//! entries complete (specification 03 §5, "Incomplete Address Specification"). An entry's path leads from
//! a program instance to a variable that any file declares, and that file need not name the configuration
//! nor the program: so there is one answer for the whole project.

use super::helpers::*;
use super::salsa_backend::{
    cancellation_checkpoint, merged_project_symbols_query, parse_green, ProjectInputs,
};
use super::*;

/// The project's variables at an incomplete address, each by the file that declares it.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct IncompleteAddresses {
    /// Those that a program, a global variable or an instance in one of these has: an entry must complete
    /// them. A block that nobody uses, a library's for example, needs none.
    in_an_instance: FxHashSet<(FileId, SymbolId)>,
    /// Those that an entry gives a complete address.
    completed: FxHashSet<(FileId, SymbolId)>,
}

/// The variables of the file `file_id`, whose symbols are `symbols`, that an entry must complete and none
/// does, in the order of their declarations.
pub(super) fn unmapped_addresses(
    db: &dyn salsa::Database,
    project: ProjectInputs,
    file_id: FileId,
    symbols: &SymbolTable,
) -> Vec<SymbolId> {
    let own = symbols.iter().filter(|symbol| symbol.origin.is_none());
    let mut incomplete = own.filter(|symbol| awaits_an_address(symbol)).peekable();
    if incomplete.peek().is_none() {
        return Vec::new();
    }
    let addresses = incomplete_addresses_query(db, project);
    incomplete
        .map(|symbol| symbol.id)
        .filter(|id| {
            let key = (file_id, *id);
            addresses.in_an_instance.contains(&key) && !addresses.completed.contains(&key)
        })
        .collect()
}

#[salsa::tracked(returns(ref))]
fn incomplete_addresses_query(
    db: &dyn salsa::Database,
    project: ProjectInputs,
) -> IncompleteAddresses {
    let mut addresses = IncompleteAddresses::default();
    for (file_id, input) in project.files(db).iter().copied() {
        cancellation_checkpoint(db);
        let symbols = merged_project_symbols_query(db, project, file_id);
        let root = SyntaxNode::new_root(parse_green(db, input).clone());
        addresses.add(file_id, symbols, &root);
    }
    addresses
}

impl IncompleteAddresses {
    /// Adds what the file `file_id` says, whose source is `root`: its programs, its global variables and
    /// its entries. `symbols` holds the declarations that the file names, directly or through theirs, and
    /// so every type on the path of an entry.
    fn add(&mut self, file_id: FileId, symbols: &SymbolTable, root: &SyntaxNode) {
        let declared = |symbol: &Symbol| match symbol.origin {
            Some(origin) => (origin.file_id, origin.symbol_id),
            None => (file_id, symbol.id),
        };
        let held = instance_variables(symbols).into_iter();
        let held = held.filter(|symbol| awaits_an_address(symbol));
        self.in_an_instance.extend(held.map(declared));

        let programs = collect_program_instances(symbols, root);
        let entries = root
            .descendants()
            .filter(|node| node.kind() == SyntaxKind::ConfigInit);
        for entry in entries {
            let complete = config_init_direct_address(&entry)
                .is_some_and(|address| !direct_address_has_wildcard(&address));
            let path = entry
                .children()
                .find(|node| node.kind() == SyntaxKind::AccessPath);
            if let Some(path) = path.filter(|_| complete) {
                let targets = entry_targets(symbols, &programs, &path).into_iter();
                let targets = targets.filter_map(|target| symbols.get(target));
                self.completed.extend(targets.map(declared));
            }
        }
    }
}

/// Whether `symbol` lies at an incomplete address and an entry can name it: the other sections have their
/// own report (`SymbolCollector::check_address_sections`).
fn awaits_an_address(symbol: &Symbol) -> bool {
    let address = symbol.direct_address.as_deref();
    address.is_some_and(direct_address_has_wildcard)
        && !matches!(
            symbol.declared_qualifier,
            Some(
                VarQualifier::Input
                    | VarQualifier::InOut
                    | VarQualifier::Temp
                    | VarQualifier::External
            )
        )
}

/// The variables that the entry with the path `path` names: one, or one in each of the programs whose
/// instances share the name that the path begins with, which has its own report.
fn entry_targets(
    symbols: &SymbolTable,
    programs: &ProgramInstanceMap,
    path: &SyntaxNode,
) -> Vec<SymbolId> {
    let Some(parsed) = parse_access_path(path) else {
        return Vec::new();
    };
    let targets: Vec<AccessTarget> = match lookup_program_instance(programs, &parsed.root) {
        Some(program) => program
            .candidates()
            .iter()
            .filter_map(|program| {
                resolve_access_path_target_from_symbol(symbols, *program, &parsed.segments)
            })
            .collect(),
        None => resolve_access_path_target(symbols, programs, path)
            .into_iter()
            .collect(),
    };
    targets.iter().map(|target| target.symbol_id).collect()
}

/// The global variables and the programs' variables of the file whose symbols are `symbols`, and those of
/// every function block and class of which these hold an instance, inherited ones among them. A
/// `VAR_IN_OUT` and a `VAR_EXTERNAL` hold none: they name a variable that is declared elsewhere.
fn instance_variables(symbols: &SymbolTable) -> Vec<&Symbol> {
    let mut variables = Vec::new();
    let mut owners = Vec::new();
    let mut members: FxHashMap<SymbolId, Vec<&Symbol>> = FxHashMap::default();
    for symbol in symbols.iter() {
        let own = symbol.origin.is_none();
        match symbol.declared_qualifier {
            Some(VarQualifier::Global) if own => variables.push(symbol),
            Some(_) => {
                if let Some(owner) = symbol.parent {
                    members.entry(owner).or_default().push(symbol);
                }
            }
            None if own && matches!(symbol.kind, SymbolKind::Program) => owners.push(symbol.id),
            None => {}
        }
    }
    let mut types = FxHashSet::default();
    for global in &variables {
        note_instances(symbols, global.type_id, &mut types, &mut owners);
    }
    let mut seen = FxHashSet::default();
    while let Some(owner) = owners.pop() {
        if !seen.insert(owner) {
            continue;
        }
        owners.extend(symbols.base_symbols(owner));
        for member in members.remove(&owner).unwrap_or_default() {
            if !matches!(
                member.declared_qualifier,
                Some(VarQualifier::InOut | VarQualifier::External)
            ) {
                note_instances(symbols, member.type_id, &mut types, &mut owners);
            }
            variables.push(member);
        }
    }
    variables
}

/// Adds to `owners` the function blocks and the classes of which a variable of type `type_id` holds an
/// instance; `types` are the types looked at before.
fn note_instances(
    symbols: &SymbolTable,
    type_id: TypeId,
    types: &mut FxHashSet<TypeId>,
    owners: &mut Vec<SymbolId>,
) {
    let resolved = symbols.resolve_alias_type(type_id);
    if !types.insert(resolved) {
        return;
    }
    match symbols.type_by_id(resolved) {
        Some(Type::FunctionBlock { name } | Type::Class { name }) => {
            owners.extend(symbols.resolve_global_or_qualified_name(name));
        }
        Some(Type::Array { element, .. }) => note_instances(symbols, *element, types, owners),
        Some(Type::Struct { fields, .. }) => {
            for field in fields {
                note_instances(symbols, field.type_id, types, owners);
            }
        }
        Some(Type::Union { variants, .. }) => {
            for variant in variants {
                note_instances(symbols, variant.type_id, types, owners);
            }
        }
        _ => {}
    }
}
