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
    /// Where the step's value lies in the backing of the outermost `STRUCT OVERLAP` that holds it,
    /// which the structure's members share (specification 02 §3.6): a member of the structure at
    /// its relative address, and below it a structure's field, a union's variant and an array's
    /// element where the running program holds them, the layout of `SIZEOF` but for a union,
    /// which holds each of its variants one after another (§3.7; specification 44 §5.8). `None`
    /// outside every overlap.
    pub overlaid: Option<Overlaid>,
}

/// Where a value lies in the backing of a `STRUCT OVERLAP`, which the structure's members share:
/// two values in one structure's backing at the same first bit and of the same type are one value,
/// whichever members and elements reach them, as the runtime keeps a value by its place and its
/// type (specification 02 §3.6; specification 44 §5.7).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Overlaid {
    /// Its first bit in the structure's backing.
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
    /// A `BOOL` in a backing that is a member of the `STRUCT OVERLAP`, at a bit address or a byte
    /// address, or a structure's field there, which takes bit `n` of its byte: a type of its own,
    /// apart from an array's `BOOL` element, which fills its byte (trust-runtime's native
    /// `Types::region`; specification 02 §3.6, specification 44 §5.8).
    Bit(u8),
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
    /// configuration gives it, a global outside every namespace, in a project without a
    /// configuration a program by its own name, or a namespace. A namespace's global keeps its
    /// qualified name (specification 10) and is named below its namespace, and so is the global
    /// that a program's `VAR_GLOBAL` declares in a namespace.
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
                _ => self.is_global(symbol.id) && !self.within_namespace(symbol.id),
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
            place: None,
        };
        Some((at, PathPart::new(Named::Instance, declaration)))
    }

    /// A namespace, `namespace`, whose globals and namespaces follow it.
    fn namespace(&self, namespace: SymbolId, declaration: DefinitionResult) -> (At, PathPart) {
        let at = At {
            owner: Some(namespace),
            ty: None,
            declaration: declaration.clone(),
            place: None,
        };
        (at, PathPart::new(Named::Namespace, declaration))
    }

    /// What `step` names below `at`, and where it leaves the path.
    fn step(&self, at: &At, step: &PathStep<'_>) -> Option<(At, PathPart)> {
        match *step {
            PathStep::Name(name) => match at.owner {
                Some(owner) => self.member(owner, name),
                None => self.field(at, name),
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
                // An element in a backing lies there at its position, in row-major order, the
                // bytes that the program holds for its element type from the next: its `SIZEOF`,
                // or more for a union, which holds each variant (specification 02 §3.6, §3.7).
                let place = at.place.and_then(|base| {
                    let stride =
                        u128::from(self.symbols.held_size_in_bytes(*element)?).checked_mul(8)?;
                    base.checked_add(stride.checked_mul(row_major(indices, dimensions)?)?)
                });
                let part = PathPart {
                    overlaid: place.map(|first_bit| Overlaid {
                        first_bit,
                        storage: self.storage(*element, 0),
                    }),
                    ..PathPart::new(Named::Element, at.declaration.clone())
                };
                let next = At {
                    place,
                    ..self.of_type(*element, at.declaration.clone())
                };
                Some((next, part))
            }
        }
    }

    /// The member `name` of `owner`, its own or inherited (IEC 61131-3 Edition 3, 6.6.5.3): a
    /// variable that an instance of it holds, or a global or a namespace of the namespace `owner`,
    /// among its globals those that its programs' `VAR_GLOBAL` lists declare. A temporary, a
    /// `VAR_EXTERNAL` or a `VAR_IN_OUT` names a variable that the instance does not hold, and names
    /// nothing here; nor does a program's `VAR_GLOBAL` below the program, a global named by its
    /// namespaces and its own name.
    fn member(&self, owner: SymbolId, name: &str) -> Option<(At, PathPart)> {
        let owner_kind = &self.symbols.get(owner)?.kind;
        let id = match self.symbols.resolve_member_symbol_in_hierarchy(owner, name) {
            Some(id) => id,
            None if matches!(owner_kind, SymbolKind::Namespace) => {
                self.program_global_of(owner, name)?
            }
            None => return None,
        };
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

    /// The member `name` of the structure or union of the value at `at`, declared in its type. The
    /// runtime reaches a union's member as it reaches a structure's (specification 44 §5.7,
    /// §13.3).
    fn field(&self, at: &At, name: &str) -> Option<(At, PathPart)> {
        let ty = at.ty?;
        let (index, member, member_type, address) = match self.symbols.type_by_id(ty)? {
            Type::Struct { fields, .. } => {
                let index = fields
                    .iter()
                    .position(|field| field.name.eq_ignore_ascii_case(name))?;
                let field = &fields[index];
                (
                    index,
                    field.name.clone(),
                    field.type_id,
                    field.address.clone(),
                )
            }
            Type::Union { variants, .. } => {
                let index = variants
                    .iter()
                    .position(|variant| variant.name.eq_ignore_ascii_case(name))?;
                let variant = &variants[index];
                (index, variant.name.clone(), variant.type_id, None)
            }
            _ => return None,
        };
        // A member of an overlap lies in the backing at its relative address, of the outermost
        // overlap where one holds this one; a structure's field and a union's variant in a
        // backing lie there where the running program holds them (specification 02 §3.6, §3.7).
        let place = if self.symbols.is_overlapping_struct_type(ty) {
            address
                .as_deref()
                .and_then(|address| relative_address_bit_interval(address, 0))
                .and_then(|(first_bit, _)| at.place.unwrap_or(0).checked_add(first_bit))
        } else {
            at.place
                .and_then(|base| base.checked_add(self.symbols.field_bit_offset(ty, index)?))
        };
        // A `BOOL` member, field or variant in a backing takes its bit of its byte, a type of its
        // own; an array's `BOOL` element fills its byte.
        let bit = place.is_some() && self.symbols.resolve_alias_type(member_type) == TypeId::BOOL;
        let place = place.map(|first_bit| (first_bit, bit));
        let declaration = definition_of_field(
            self.db,
            &FieldTarget {
                type_id: ty,
                name: member,
                type_name: self.symbols.type_name(ty),
            },
        )?;
        let part = PathPart {
            overlaid: place.map(|(first_bit, bit)| Overlaid {
                first_bit,
                storage: if bit {
                    // The bit within the byte: a byte holds 8.
                    Storage::Bit(u8::try_from(first_bit % 8).unwrap_or_default())
                } else {
                    self.storage(member_type, 0)
                },
            }),
            ..PathPart::new(Named::Member, declaration.clone())
        };
        let next = At {
            place: place.map(|(first_bit, _)| first_bit),
            ..self.of_type(member_type, declaration)
        };
        Some((next, part))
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
            place: None,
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

    /// Whether a namespace encloses the declaration of `id`, directly or around the program that
    /// declares it: the runtime names a global there by its namespaces and its own name, as
    /// `Cell.Shared` (specification 10).
    fn within_namespace(&self, id: SymbolId) -> bool {
        let mut current = self.symbols.get(id).and_then(|symbol| symbol.parent);
        while let Some(owner) = current.and_then(|parent| self.symbols.get(parent)) {
            if matches!(owner.kind, SymbolKind::Namespace) {
                return true;
            }
            current = owner.parent;
        }
        false
    }

    /// The global `name` that the `VAR_GLOBAL` list of a program of the namespace `namespace`
    /// declares, which the runtime names below the namespace (specification 10).
    fn program_global_of(&self, namespace: SymbolId, name: &str) -> Option<SymbolId> {
        self.symbols
            .iter()
            .filter(|symbol| symbol.name.eq_ignore_ascii_case(name) && self.is_global(symbol.id))
            .find(|symbol| {
                symbol
                    .parent
                    .and_then(|parent| self.symbols.get(parent))
                    .is_some_and(|program| {
                        matches!(program.kind, SymbolKind::Program)
                            && program.parent == Some(namespace)
                    })
            })
            .map(|symbol| symbol.id)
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
    /// Where what the path names lies in the backing of the outermost `STRUCT OVERLAP` that holds
    /// it, its first bit there; `None` outside every overlap.
    place: Option<u128>,
}

/// The position of the element `indices` of an array of `dimensions` among its elements, in
/// row-major order, as the runtime lays them out (specification 44 §5.7).
fn row_major(indices: &[i64], dimensions: &[(i64, i64)]) -> Option<u128> {
    let mut position: u128 = 0;
    for (index, (low, high)) in indices.iter().zip(dimensions) {
        let length = u128::try_from(high.checked_sub(*low)?.checked_add(1)?).ok()?;
        let offset = u128::try_from(index.checked_sub(*low)?).ok()?;
        position = position.checked_mul(length)?.checked_add(offset)?;
    }
    Some(position)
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
