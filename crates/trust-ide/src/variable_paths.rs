//! The variables that a path outside the program names, as the runtime names them (specification
//! 25 §12.6, specification 10 §11.1.2): a configuration file names a global by its name, in its
//! namespace where it has one, and a program instance by the name that the configuration gives it,
//! or, in a project without a configuration, by its program's name (specification 10 §11.1.3);
//! below them it names a member by its name and an array's element by its indices within the
//! declared bounds. A program's `VAR_GLOBAL` is a global, which the runtime lifts into the
//! project's global table (specification 10). Names are compared without regard to case
//! (IEC 61131-3 §6.1.2).
//!
//! A path names what the project declares in any of its sources, whether a source names it or not,
//! so it reads the project's every declaration, as completion does.

use std::sync::Arc;

use smol_str::SmolStr;
use trust_hir::db::{FileId, SemanticDatabase};
use trust_hir::symbols::{ParamDirection, SymbolTable, VarQualifier};
use trust_hir::types::relative_address_bit_interval;
use trust_hir::{Database, SourceDatabase, SymbolId, SymbolKind, Type, TypeId};
use trust_syntax::parser::parse;

use crate::goto_def::{definition_of_field, DefinitionResult};
use crate::util::FieldTarget;

mod types;
mod variables;

pub use variables::ProgramVariable;

/// A step of a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathStep<'a> {
    /// A name: of a namespace, a global or a program instance first, then of a member.
    Name(&'a str),
    /// The indices of an array's element.
    Index(&'a [i64]),
}

/// What a step of a path names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    /// A namespace that holds the global that the path names.
    Namespace,
    /// A global variable.
    Global,
    /// A program instance.
    Instance,
    /// A variable that a program instance declares itself.
    ProgramVariable,
    /// A member of a function block's or a class's instance, or a structure's field.
    Member,
    /// An array's element.
    Element,
}

/// What a step of a path names, and where it is declared: an array's element where its array is.
#[derive(Debug, Clone)]
pub struct PathPart {
    /// What the step names.
    pub named: Named,
    /// Its declaration.
    pub declaration: DefinitionResult,
    /// The program, function block or class whose instance the step names, which holds no value
    /// of its own: a program instance's program, or the type of a variable, member or element
    /// that is such an instance. `None` for a value and a namespace.
    pub instance_of: Option<SmolStr>,
    /// Whether the step names a constant, or a member or an element of one, which no write
    /// changes (IEC 61131-3 §6.5.4, `CONSTANT`).
    pub constant: bool,
    /// Where the step's member lies in the backing that it shares with the other members of its
    /// `STRUCT OVERLAP`, at its relative address (specification 02 §3.6). `None` for every other
    /// step: a union's variants do not share their storage (§3.7).
    pub overlaid: Option<Overlaid>,
}

/// Where a member of a `STRUCT OVERLAP` at its relative address lies in the backing of its
/// structure, which the other members share: two members of one structure at the same first bit
/// and of the same type are one value, as the runtime keeps a value by its place and its type
/// (specification 02 §3.6; specification 44 §5.7).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Overlaid {
    /// Its first bit in its structure's backing.
    pub first_bit: u128,
    /// Its type, as the build tells types apart.
    pub storage: Storage,
}

/// The deepest nesting of arrays that [`Storage`] follows, deeper than any type that a program
/// declares.
const STORAGE_DEPTH: u8 = 8;

/// A type as the build tells types apart, which keeps one type for each layout and meaning
/// (trust-runtime's native `Types::intern`; specification 44 §5.8): a type that names another
/// type, `Code` of `TYPE Code : WORD; END_TYPE`, is that type, and an array is its element's type
/// and its bounds. The symbol table already keeps one type for each subrange of a base and bounds,
/// whatever its name, as the build does.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Storage {
    /// An array: its element's type, told apart so too, and its bounds.
    Array(Box<Storage>, Vec<(i64, i64)>),
    /// Every other type: itself.
    Type(TypeId),
}

impl PathPart {
    fn new(named: Named, declaration: DefinitionResult) -> Self {
        Self {
            named,
            declaration,
            instance_of: None,
            constant: false,
            overlaid: None,
        }
    }
}

/// The paths of the variables of the program of the project that a source belongs to.
pub struct ProgramPaths<'db> {
    db: &'db Database,
    /// The source, whose own declarations have no origin elsewhere.
    file_id: FileId,
    /// The project's every declaration, seen from the source.
    symbols: Arc<SymbolTable>,
    /// Each program instance of the project's configuration, with the program that it runs.
    configured: Vec<(SymbolId, SymbolId)>,
    /// Whether the project declares a configuration; without one, each program runs under its
    /// own name.
    has_configuration: bool,
}

impl<'db> ProgramPaths<'db> {
    /// The paths of the program of the project that the source `file_id` belongs to.
    pub fn new(db: &'db Database, file_id: FileId) -> Self {
        let symbols = db.file_symbols_with_every_declaration(file_id);
        let has_configuration = symbols
            .iter()
            .any(|symbol| matches!(symbol.kind, SymbolKind::Configuration));
        let mut paths = Self {
            db,
            file_id,
            symbols,
            configured: Vec::new(),
            has_configuration,
        };
        paths.configured = paths.configured_programs();
        paths
    }

    /// What each step of `steps` names, the first step a namespace, a global or a program
    /// instance; `None` where a step names nothing.
    pub fn resolve(&self, steps: &[PathStep<'_>]) -> Option<Vec<PathPart>> {
        let parts = self.resolve_prefix(steps);
        (!steps.is_empty() && parts.len() == steps.len()).then_some(parts)
    }

    /// What each step of `steps` names, as [`Self::resolve`] finds it, up to the first step that
    /// names nothing: as many parts as steps where the whole path names something, and none where
    /// its first name names nothing.
    pub fn resolve_prefix(&self, steps: &[PathStep<'_>]) -> Vec<PathPart> {
        let mut parts = Vec::new();
        let Some(PathStep::Name(first)) = steps.first() else {
            return parts;
        };
        let Some(mut found) = self.root(first) else {
            return parts;
        };
        for step in &steps[1..] {
            let next = self.step(&found.0, step);
            push_part(&mut parts, self.with_instance(found));
            let Some(next) = next else {
                return parts;
            };
            found = next;
        }
        push_part(&mut parts, self.with_instance(found));
        parts
    }

    /// Whether the first step of `steps` that names nothing, as [`Self::resolve_prefix`] finds
    /// it, names a property of the function block's or the class's instance before it, its own
    /// or inherited. A property holds no value of its own and is no member that a path names
    /// here; the runtime HMI names one that the program keeps as an alias of a variable
    /// (specification 39 §7 item 2, specification 44 §5.8).
    pub fn names_property(&self, steps: &[PathStep<'_>]) -> bool {
        let Some(PathStep::Name(first)) = steps.first() else {
            return false;
        };
        let Some((mut at, _)) = self.root(first) else {
            return false;
        };
        for step in &steps[1..] {
            match self.step(&at, step) {
                Some((next, _)) => at = next,
                None => {
                    let (PathStep::Name(name), Some(owner)) = (*step, at.owner) else {
                        return false;
                    };
                    return self
                        .symbols
                        .resolve_member_symbol_in_hierarchy(owner, name)
                        .and_then(|id| self.symbols.get(id))
                        .is_some_and(|symbol| matches!(symbol.kind, SymbolKind::Property { .. }));
                }
            }
        }
        false
    }

    /// The text of the source that declares the program `name`, letter case ignored; `None`
    /// where the project declares no program of that name.
    pub fn program_source(&self, name: &str) -> Option<Arc<String>> {
        let program = self.symbols.iter().find(|symbol| {
            matches!(symbol.kind, SymbolKind::Program) && symbol.name.eq_ignore_ascii_case(name)
        })?;
        let declared = self.declaration(program.id)?;
        Some(self.db.source_text(declared.file_id))
    }

    /// The names of the program instances: each that the configuration names, or, in a project
    /// without a configuration, each program's own.
    pub fn program_instances(&self) -> Vec<SmolStr> {
        let instances = self
            .configured
            .iter()
            .filter_map(|(instance, _)| self.symbols.get(*instance))
            .map(|symbol| symbol.name.clone());
        let programs = self
            .symbols
            .iter()
            .filter(|symbol| self.runs_under_own_name(symbol.id))
            .map(|symbol| symbol.name.clone());
        instances.chain(programs).collect()
    }

    /// `part`, which leaves the path at `at`, with the program, function block or class whose
    /// instance it names.
    fn with_instance(&self, (at, mut part): (At, PathPart)) -> PathPart {
        if part.named != Named::Namespace {
            part.instance_of = at
                .owner
                .and_then(|owner| self.symbols.get(owner))
                .map(|symbol| symbol.name.clone());
        }
        part
    }

    /// What the first name of a path names: a program instance by the name that the
    /// configuration gives it, a global that no namespace holds, in a project without a
    /// configuration a program by its own name, or a namespace. A namespace's global keeps its
    /// qualified name (specification 10) and is named below its namespace.
    fn root(&self, name: &str) -> Option<(At, PathPart)> {
        let configured = self.configured.iter().find(|(instance, _)| {
            self.symbols
                .get(*instance)
                .is_some_and(|symbol| symbol.name.eq_ignore_ascii_case(name))
        });
        if let Some(&(instance, program)) = configured {
            return self.instance_root(instance, program);
        }
        let found = self
            .symbols
            .iter()
            .filter(|symbol| symbol.name.eq_ignore_ascii_case(name))
            .find(|symbol| match symbol.kind {
                SymbolKind::Program => self.runs_under_own_name(symbol.id),
                SymbolKind::Namespace => symbol.parent.is_none(),
                _ => self.is_global(symbol.id) && !self.in_namespace(symbol.id),
            })?;
        let declaration = self.declaration(found.id)?;
        match found.kind {
            SymbolKind::Program => self.instance_root(found.id, found.id),
            SymbolKind::Namespace => Some(self.namespace(found.id, declaration)),
            _ => Some((
                self.of_type(found.type_id, declaration.clone()),
                PathPart {
                    constant: found.kind == SymbolKind::Constant,
                    ..PathPart::new(Named::Global, declaration)
                },
            )),
        }
    }

    /// The root of a program instance, `instance`, of `program`, whose own variables follow it.
    fn instance_root(&self, instance: SymbolId, program: SymbolId) -> Option<(At, PathPart)> {
        let declaration = self.declaration(instance)?;
        let at = At {
            owner: Some(program),
            ty: None,
            declaration: declaration.clone(),
        };
        Some((at, PathPart::new(Named::Instance, declaration)))
    }

    /// A namespace, `namespace`, whose globals and namespaces follow it.
    fn namespace(&self, namespace: SymbolId, declaration: DefinitionResult) -> (At, PathPart) {
        let at = At {
            owner: Some(namespace),
            ty: None,
            declaration: declaration.clone(),
        };
        (at, PathPart::new(Named::Namespace, declaration))
    }

    /// What `step` names below `at`, and where it leaves the path.
    fn step(&self, at: &At, step: &PathStep<'_>) -> Option<(At, PathPart)> {
        match *step {
            PathStep::Name(name) => match at.owner {
                Some(owner) => self.member(owner, name),
                None => self.field(at.ty?, name),
            },
            PathStep::Index(indices) => {
                let Some(Type::Array {
                    element,
                    dimensions,
                }) = self.symbols.type_by_id(at.ty?)
                else {
                    return None;
                };
                let within = indices.len() == dimensions.len()
                    && indices
                        .iter()
                        .zip(dimensions)
                        .all(|(index, (low, high))| (low..=high).contains(&index));
                if !within {
                    return None;
                }
                let part = PathPart::new(Named::Element, at.declaration.clone());
                Some((self.of_type(*element, at.declaration.clone()), part))
            }
        }
    }

    /// The member `name` of `owner`, its own or inherited (IEC 61131-3 Edition 3, 6.6.5.3): a
    /// variable that an instance of it holds, or a global or a namespace of the namespace `owner`.
    /// A temporary, a `VAR_EXTERNAL` or a `VAR_IN_OUT` names a variable that the instance does not
    /// hold, and names nothing here; nor does a program's `VAR_GLOBAL`, a global named by its own
    /// name.
    fn member(&self, owner: SymbolId, name: &str) -> Option<(At, PathPart)> {
        let owner_kind = &self.symbols.get(owner)?.kind;
        let id = self
            .symbols
            .resolve_member_symbol_in_hierarchy(owner, name)?;
        let symbol = self.symbols.get(id)?;
        let declaration = self.declaration(id)?;
        let named = match owner_kind {
            SymbolKind::Namespace if matches!(symbol.kind, SymbolKind::Namespace) => {
                return Some(self.namespace(id, declaration));
            }
            SymbolKind::Namespace if self.is_global(id) => Named::Global,
            SymbolKind::Namespace => return None,
            SymbolKind::Program if self.is_global(id) => return None,
            SymbolKind::Program if holds_value(&symbol.kind) => Named::ProgramVariable,
            _ if holds_value(&symbol.kind) => Named::Member,
            _ => return None,
        };
        Some((
            self.of_type(symbol.type_id, declaration.clone()),
            PathPart {
                constant: symbol.kind == SymbolKind::Constant,
                ..PathPart::new(named, declaration)
            },
        ))
    }

    /// The member `name` of the structure or union `ty`, declared in its type. The runtime reaches
    /// a union's member as it reaches a structure's (specification 44 §5.7, §13.3).
    fn field(&self, ty: TypeId, name: &str) -> Option<(At, PathPart)> {
        let (member, member_type, overlaid) = match self.symbols.type_by_id(ty)? {
            Type::Struct { fields, .. } => fields
                .iter()
                .find(|field| field.name.eq_ignore_ascii_case(name))
                .map(|field| {
                    let overlaid = self
                        .symbols
                        .is_overlapping_struct_type(ty)
                        .then_some(field.address.as_deref())
                        .flatten()
                        .and_then(|address| relative_address_bit_interval(address, 0))
                        .map(|(first_bit, _)| Overlaid {
                            first_bit,
                            storage: self.storage(field.type_id, 0),
                        });
                    (field.name.clone(), field.type_id, overlaid)
                })?,
            Type::Union { variants, .. } => variants
                .iter()
                .find(|variant| variant.name.eq_ignore_ascii_case(name))
                .map(|variant| (variant.name.clone(), variant.type_id, None))?,
            _ => return None,
        };
        let declaration = definition_of_field(
            self.db,
            &FieldTarget {
                type_id: ty,
                name: member,
                type_name: self.symbols.type_name(ty),
            },
        )?;
        let part = PathPart {
            overlaid,
            ..PathPart::new(Named::Member, declaration.clone())
        };
        Some((self.of_type(member_type, declaration), part))
    }

    /// The type `ty` as the build tells types apart ([`Storage`]). `depth` counts the arrays that
    /// it lies within, which a type that holds itself cannot make endless.
    fn storage(&self, ty: TypeId, depth: u8) -> Storage {
        let ty = self.symbols.resolve_alias_type(ty);
        match self.symbols.type_by_id(ty) {
            Some(Type::Array {
                element,
                dimensions,
            }) if depth < STORAGE_DEPTH => Storage::Array(
                Box::new(self.storage(*element, depth + 1)),
                dimensions.clone(),
            ),
            _ => Storage::Type(ty),
        }
    }

    /// Where a variable of type `ty` declared at `declaration` leaves the path: below an instance
    /// of a function block or a class, its members follow.
    fn of_type(&self, ty: TypeId, declaration: DefinitionResult) -> At {
        let resolved = self.symbols.resolve_alias_type(ty);
        let owner = match self.symbols.type_by_id(resolved) {
            Some(Type::FunctionBlock { name } | Type::Class { name }) => self.named_symbol(name),
            _ => None,
        };
        At {
            owner,
            ty: Some(resolved),
            declaration,
        }
    }

    /// Where `id` is declared: in the source that declares it, at its name.
    fn declaration(&self, id: SymbolId) -> Option<DefinitionResult> {
        let symbol = self.symbols.get(id)?;
        let Some(origin) = symbol.origin else {
            return Some(DefinitionResult {
                file_id: self.file_id,
                range: symbol.range,
            });
        };
        let range = self
            .db
            .file_symbols(origin.file_id)
            .get(origin.symbol_id)
            .map_or(symbol.range, |declared| declared.range);
        Some(DefinitionResult {
            file_id: origin.file_id,
            range,
        })
    }

    /// Whether `id` is a global variable or constant: declared by a configuration, a resource or a
    /// namespace, at the top of a source, or by a program's `VAR_GLOBAL`, which the runtime lifts
    /// into the project's global table (specification 10).
    fn is_global(&self, id: SymbolId) -> bool {
        let Some(symbol) = self.symbols.get(id) else {
            return false;
        };
        let global = matches!(
            symbol.kind,
            SymbolKind::Variable {
                qualifier: VarQualifier::Global
            } | SymbolKind::Constant
        );
        let Some(parent) = symbol.parent else {
            return global;
        };
        global
            && self
                .symbols
                .get(parent)
                .is_some_and(|owner| match owner.kind {
                    SymbolKind::Namespace | SymbolKind::Configuration | SymbolKind::Resource => {
                        true
                    }
                    // A program's `VAR_GLOBAL`, constant or not; not its `VAR CONSTANT`.
                    SymbolKind::Program => {
                        matches!(symbol.kind, SymbolKind::Variable { .. })
                            || symbol.declared_qualifier == Some(VarQualifier::Global)
                    }
                    _ => false,
                })
    }

    /// Whether a namespace declares `id`.
    fn in_namespace(&self, id: SymbolId) -> bool {
        self.symbols
            .get(id)
            .and_then(|symbol| symbol.parent)
            .and_then(|parent| self.symbols.get(parent))
            .is_some_and(|owner| matches!(owner.kind, SymbolKind::Namespace))
    }

    /// Whether `id` is a program that runs under its own name: each program does in a project
    /// without a configuration, and none in a project with one, whose configuration names each
    /// program's instance (specification 10 §11.1.3).
    fn runs_under_own_name(&self, id: SymbolId) -> bool {
        !self.has_configuration
            && self
                .symbols
                .get(id)
                .is_some_and(|symbol| matches!(symbol.kind, SymbolKind::Program))
    }

    /// Each program instance of the project's configuration with the program that it runs, as
    /// `PROGRAM <instance> [WITH <task>] : <program>` names it.
    fn configured_programs(&self) -> Vec<(SymbolId, SymbolId)> {
        self.symbols
            .iter()
            .filter(|symbol| matches!(symbol.kind, SymbolKind::ProgramInstance))
            .filter_map(|instance| {
                let declared = self.declaration(instance.id)?;
                let source = self.db.source_text(declared.file_id);
                let root = parse(&source).syntax();
                let (program, ..) =
                    crate::hover::program_config_details(&root, &source, declared.range);
                let program = self.named_symbol(&program?)?;
                self.symbols
                    .get(program)
                    .is_some_and(|symbol| matches!(symbol.kind, SymbolKind::Program))
                    .then_some((instance.id, program))
            })
            .collect()
    }

    /// The symbol that the name `name` declares, qualified by its namespaces where it is dotted.
    fn named_symbol(&self, name: &str) -> Option<SymbolId> {
        if name.contains('.') {
            let parts: Vec<_> = name.split('.').map(SmolStr::new).collect();
            self.symbols.resolve_qualified(&parts)
        } else {
            self.symbols.lookup(name)
        }
    }
}

/// Where a path has reached: the symbol whose members a name below names, or else the type
/// whose fields or elements it names, and the declaration of what it has named.
struct At {
    /// The namespace, program, function block or class whose member the next name names.
    owner: Option<SymbolId>,
    /// The type of what the path names, for a structure's field or an array's element.
    ty: Option<TypeId>,
    /// The declaration of what the path names.
    declaration: DefinitionResult,
}

/// Adds `part` to `parts`: a member or an element of a constant is a constant too.
fn push_part(parts: &mut Vec<PathPart>, mut part: PathPart) {
    part.constant |= parts.last().is_some_and(|before| before.constant);
    parts.push(part);
}

/// Whether a member of `kind` is a variable that an instance holds.
fn holds_value(kind: &SymbolKind) -> bool {
    match kind {
        SymbolKind::Variable { qualifier } => !matches!(
            qualifier,
            VarQualifier::Temp | VarQualifier::External | VarQualifier::InOut
        ),
        SymbolKind::Parameter { direction } => !matches!(direction, ParamDirection::InOut),
        SymbolKind::Constant => true,
        _ => false,
    }
}
