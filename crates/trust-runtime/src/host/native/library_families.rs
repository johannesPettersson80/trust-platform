//! The block families of a program (specification 44 NX-23, NX-24; specification 48 RU-93): what the
//! libraries' crates declare, joined with the Structured Text. It finds each kind's type, the instances
//! that a family serves, in their order, and the number of each member that its code names in every
//! type that these instances have. A family without an instance is no part of the program.

use std::collections::HashMap;

use trust_plc_abi as abi;
use trust_plc_decl::family::{Access, Member as Named};
use trust_plc_decl::DataType;
use trust_runtime_core::components::Component;
use trust_runtime_core::native::image::{SYMBOL_CONSTANT, SYMBOL_INPUT, SYMBOL_IN_OUT};
use trust_runtime_core::native::steps::is_step;
use trust_syntax::syntax::SyntaxKind;

use super::emit::{elementary, find_pou};
use super::front::Front;
use super::library_crates::LibraryCrate;
use super::model::Model;
use super::rust_pous::LibraryFamily;
use super::types::{Elem, Kind, Member, Ty, Types};
use super::NativeError;

/// The most steps from a variable to an instance in it (NX-24).
const MOST_STEPS: usize = 32;

/// A block family of which the program has instances.
#[derive(Debug)]
pub(super) struct ProgramFamily<'c> {
    /// The place of its library's crate among those of the build.
    pub(super) krate: usize,
    /// The library's name.
    pub(super) library: &'c str,
    /// What the library's crate declares.
    pub(super) declared: &'c LibraryFamily,
    /// The type of each kind.
    pub(super) kinds: Vec<Ty>,
    /// The system families that its code calls.
    pub(super) needs: Vec<SystemNeed>,
    /// Its instances, in the order in which it serves them.
    pub(super) instances: Vec<Instance>,
    /// The members' numbers in each type that one of its instances has.
    pub(super) numbers: Vec<Numbers>,
}

impl ProgramFamily<'_> {
    /// How many instances of each kind the program has.
    pub(super) fn counts(&self) -> Vec<u32> {
        let mut counts = vec![0; self.kinds.len()];
        for instance in &self.instances {
            counts[instance.kind] += 1;
        }
        counts
    }

    /// The kinds that the program has instances of, a bit for each (specification 48 RU-95).
    pub(super) fn kinds_in_use(&self) -> u64 {
        let instances = self.instances.iter();
        instances.fold(0, |kinds, instance| kinds | 1 << instance.kind)
    }

    /// The refusal of the program for `reason`, which names the family and where its type stands.
    pub(super) fn refusal(&self, reason: &str) -> NativeError {
        NativeError::Compile(about((self.library, self.declared), reason))
    }
}

/// A function block instance that a family serves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Instance {
    /// Its kind's number.
    pub(super) kind: usize,
    /// The path that the debugger names it by, `Main.Clients[2]`.
    pub(super) path: String,
    /// Its own type: its kind's, or one derived from that.
    pub(super) ty: Ty,
    pub(super) area: u8,
    pub(super) offset: u32,
    /// The program instance's own variable, or the global, that holds it, by its name in capitals.
    pub(super) variable: String,
}

/// A system family that a block family's code calls (specification 48 RU-93).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SystemNeed {
    /// The number of the kind that needs it, or none when the family needs it for all its kinds.
    pub(super) kind: Option<usize>,
    pub(super) system: Component,
    /// The lowest version that serves the code.
    pub(super) version: u32,
}

/// The numbers of the members that a family's code names of a kind (NX-25).
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Numbers {
    pub(super) kind: usize,
    /// The type whose members these are, the kind's or one derived from it.
    pub(super) ty: Ty,
    /// The number of each member in the order of the code's constants; none for an optional one that
    /// the type does not have.
    pub(super) members: Vec<Option<u32>>,
}

/// The block families of the crates `libraries` that the program of `front` has instances of, whose
/// model is `model`, in the order in which the kernel runs them, and what the build warns of. A family
/// without an instance keeps RU-93's rules too.
///
/// # Errors
///
/// [`NativeError::Compile`] with every rule of NX-24, NX-34 and RU-93 that a family breaks.
pub(super) fn of_program<'c>(
    libraries: &'c [LibraryCrate],
    front: &Front,
    model: &mut Model<'_>,
) -> Result<(Vec<ProgramFamily<'c>>, Vec<String>), NativeError> {
    let mut findings = Findings::default();
    let of = |(krate, library): (usize, &'c LibraryCrate)| {
        let families = library.families.iter();
        families.map(move |family| (krate, library, family))
    };
    let declared: Vec<_> = libraries.iter().enumerate().flat_map(of).collect();
    check_kinds(&declared, front, &model.types, &mut findings);
    findings.refused()?;
    check_members(&declared, &model.types, &mut findings)?;
    let mut families = Vec::new();
    for (krate, library, declared) in declared {
        let whose = (library.library.as_str(), declared);
        let needs = needs(whose, &mut findings);
        let instances = instances(whose, model, &mut findings);
        if instances.is_empty() {
            continue;
        }
        let mut kinds = Vec::new();
        for kind in &declared.family.kinds {
            let owner = model.types.owner(&kind.block);
            kinds.extend(
                owner
                    .map(|owner| model.types.class_like(owner))
                    .transpose()?,
            );
        }
        families.push(ProgramFamily {
            krate,
            library: whose.0,
            declared,
            kinds,
            needs,
            numbers: numbers(whose, &instances, &model.types, &mut findings),
            instances,
        });
    }
    findings.refused()?;
    Ok((families, findings.warnings))
}

/// What the build finds wrong in the libraries' families.
#[derive(Default)]
struct Findings {
    errors: Vec<String>,
    warnings: Vec<String>,
}

impl Findings {
    fn refused(&mut self) -> Result<(), NativeError> {
        if self.errors.is_empty() {
            return Ok(());
        }
        let errors = std::mem::take(&mut self.errors);
        Err(NativeError::Compile(errors.join("\n")))
    }
}

/// `message` about the family `declared` of `library`, where its type stands.
fn about((library, declared): (&str, &LibraryFamily), message: &str) -> String {
    let LibraryFamily {
        family, file, line, ..
    } = declared;
    let name = &family.name;
    format!("{file}:{line}: the block family {name} of the library {library}: {message}")
}

/// A family that a library declares, with its library's crate and the crate's place among those of the
/// build.
type Declared<'c> = (usize, &'c LibraryCrate, &'c LibraryFamily);

/// Every kind is a function block of its library's own Structured Text, of one family alone, and
/// derives from no other kind (NX-34).
fn check_kinds(served: &[Declared<'_>], front: &Front, types: &Types<'_>, findings: &mut Findings) {
    let mut kinds: Vec<((&str, &LibraryFamily), &str)> = Vec::new();
    let mut libraries = Vec::new();
    for (_, library, declared) in served {
        for kind in &declared.family.kinds {
            kinds.push(((&library.library, declared), &kind.block));
            libraries.push(library);
        }
    }
    for (index, (family, block)) in kinds.iter().enumerate() {
        let owner = types.owner(block).filter(|owner| !owner.is_class());
        let Some(owner) = owner else {
            let message = format!(
                "its kind `{block}` is no function block of the library's Structured Text \
                 (specification 48 RU-93)"
            );
            findings.errors.push(about(*family, &message));
            continue;
        };
        let declaring = find_pou(front, SyntaxKind::FunctionBlock, block, None);
        let declaring = declaring.map(|(source, _)| &*front.sources[source].label);
        if let Some(file) = declaring.filter(|file| !libraries[index].holds(file)) {
            let message = format!(
                "its kind `{block}` is declared in {file}, outside the library's Structured Text in {} \
                 (specification 48 RU-93)",
                libraries[index].sources_label()
            );
            findings.errors.push(about(*family, &message));
        }
        if let Some((other, _)) = kinds[..index]
            .iter()
            .find(|(_, other)| other.eq_ignore_ascii_case(block))
        {
            let message = format!(
                "its kind `{block}` belongs to the block family {} of the library {} already \
                 (specification 48 RU-93)",
                other.1.family.name, other.0
            );
            findings.errors.push(about(*family, &message));
        }
        let mut base = owner.base_name().and_then(|base| types.owner(base));
        while let Some(owner) = base {
            if kinds
                .iter()
                .any(|(_, kind)| kind.eq_ignore_ascii_case(owner.name()))
            {
                let message = format!(
                    "its kind `{block}` derives from `{}`, which is a kind too: a block has one kind \
                     (specification 48 RU-93)",
                    owner.name()
                );
                findings.errors.push(about(*family, &message));
            }
            base = owner.base_name().and_then(|base| types.owner(base));
        }
    }
}

/// Each member that a family's code names of a kind is one of the kind's block, or an optional one that
/// it does not have, and of its type and access (RU-93). The types are worked out apart from the
/// program's, whose type table a family without an instance does not enter.
fn check_members(
    served: &[Declared<'_>],
    types: &Types<'_>,
    findings: &mut Findings,
) -> Result<(), NativeError> {
    let mut types = Types::new(types.registry().clone(), types.defs);
    for (_, library, declared) in served {
        for (kind, named) in declared.family.kinds.iter().zip(&declared.members) {
            let Some(owner) = types.owner(&kind.block) else {
                continue;
            };
            let ty = types.class_like(owner)?;
            for named in named {
                let wrong = match find(&types, ty, &named.name) {
                    Some((_, member)) => misfit(&types, member, &named.access),
                    None if named.optional => None,
                    None => Some("does not exist".to_string()),
                };
                if let Some(wrong) = wrong {
                    let (name, block) = (&named.name, &types.info(ty).name);
                    let message = format!(
                        "the member `{name}` of `{block}` {wrong} (specification 48 RU-93)"
                    );
                    findings
                        .errors
                        .push(about((&library.library, declared), &message));
                }
            }
        }
    }
    Ok(())
}

/// The system families that `family` declares its code to call, each by the name of its component with `_`
/// for each `-` (RU-93).
fn needs(family: (&str, &LibraryFamily), findings: &mut Findings) -> Vec<SystemNeed> {
    let mut needs = Vec::new();
    for need in &family.1.family.needs {
        let named = Component::from_name(&need.system.replace('_', "-"));
        match named.filter(|component| component.is_system_family()) {
            Some(system) => needs.push(SystemNeed {
                kind: need.kind,
                system,
                version: need.version,
            }),
            None => findings
                .errors
                .push(about(family, &no_system_family(&need.system))),
        }
    }
    needs
}

/// The refusal of the need of `system`, which is no system family.
fn no_system_family(system: &str) -> String {
    let known: Vec<String> = Component::ALL
        .into_iter()
        .filter(|component| component.is_system_family())
        .map(|component| component.name().replace('-', "_"))
        .collect();
    format!(
        "it needs `{system}`, which is no system family of the runtime; they are {} (specification 48 \
         RU-93)",
        known.join(", ")
    )
}

/// The instances of `family` in the program of `model`, in their order.
fn instances(
    family: (&str, &LibraryFamily),
    model: &Model<'_>,
    findings: &mut Findings,
) -> Vec<Instance> {
    let declared = &family.1.family;
    let mut search = Search {
        types: &model.types,
        kinds: declared.kinds.iter().map(|kind| &*kind.block).collect(),
        holds: HashMap::new(),
        found: Vec::new(),
        deep: Vec::new(),
    };
    for global in &model.globals {
        let (area, layout) = if global.retained {
            (abi::AREA_RETAIN, &model.area_r)
        } else {
            (abi::AREA_GLOBALS, &model.area_g)
        };
        if let Some(field) = layout.field(&global.name) {
            search.variable(None, &global.name, global.ty, area, field.offset);
        }
    }
    for instance in &model.instances {
        let program = &model.program_types[instance.program];
        let parts = [
            (abi::AREA_INSTANCES, &model.area_p, &program.members),
            (abi::AREA_RETAIN, &model.area_r, &program.retained),
        ];
        for (area, layout, members) in parts {
            let start = layout.field(&instance.name).map_or(0, |field| field.offset);
            for member in members {
                let path = format!("{}.{}", instance.name, member.name);
                let offset = start + member.offset;
                search.variable(Some(&instance.name), &path, member.ty, area, offset);
            }
        }
    }
    let Search {
        mut found, deep, ..
    } = search;
    for path in deep {
        let message = format!(
            "its block {path} lies more than {MOST_STEPS} steps inside its variable, where no runtime \
             serves it (specification 44 NX-24)"
        );
        findings.errors.push(about(family, &message));
    }
    if let Some(most) = declared.max_instances {
        let count = found.len();
        if u32::try_from(count).is_ok_and(|count| count > most) {
            let message = format!(
                "the program has {count} of its blocks, and it serves {most} at most (specification 44 \
                 NX-24)"
            );
            findings.errors.push(about(family, &message));
        }
    }
    found.sort_by(|(one, _), (other, _)| one.cmp(other));
    found.into_iter().map(|(_, instance)| instance).collect()
}

/// Where an instance comes in its family (NX-24): the program instances in the order of their symbols,
/// which their names in capitals give, then the globals; there by area and by offset.
type Order = (bool, String, u8, u32);

/// The search for the instances of a family's kinds.
struct Search<'s, 'a> {
    types: &'s Types<'a>,
    /// The kinds' function blocks, by their names.
    kinds: Vec<&'s str>,
    /// Whether a value of a type has an instance in it, for the types met so far.
    holds: HashMap<Ty, bool>,
    found: Vec<(Order, Instance)>,
    /// The instances that lie too deep.
    deep: Vec<String>,
}

/// The variable that a search goes through.
struct Variable<'v> {
    /// The program instance whose own variable it is; none for a global.
    owner: Option<&'v str>,
    name: &'v str,
    area: u8,
}

impl Search<'_, '_> {
    fn variable(&mut self, owner: Option<&str>, name: &str, ty: Ty, area: u8, offset: u32) {
        let variable = Variable { owner, name, area };
        self.value(&variable, name, ty, offset, 0);
    }

    /// Finds the instances in the value of type `ty` at `offset`, to which `steps` steps lead from
    /// `variable`. An instance inside another of the family is not one of its own.
    fn value(&mut self, variable: &Variable<'_>, path: &str, ty: Ty, offset: u32, steps: usize) {
        if !self.holds(ty) {
            return;
        }
        if let Some(kind) = self.kind(ty) {
            if steps > MOST_STEPS {
                self.deep.push(path.to_string());
                return;
            }
            let owner = variable.owner.map(str::to_ascii_uppercase);
            let order = (
                owner.is_none(),
                owner.unwrap_or_default(),
                variable.area,
                offset,
            );
            let instance = Instance {
                kind,
                path: path.to_string(),
                ty,
                area: variable.area,
                offset,
                variable: variable.name.to_ascii_uppercase(),
            };
            self.found.push((order, instance));
            return;
        }
        let types = self.types;
        if let Kind::Array { elem, dims } = &types.info(ty).kind {
            let size = types.info(*elem).size;
            for position in 0..elements(dims) {
                let path = format!("{path}[{}]", indices(dims, position));
                self.value(variable, &path, *elem, offset + position * size, steps + 1);
            }
        }
        for (_, member) in members(types, ty) {
            let path = format!("{path}.{}", member.name);
            self.value(
                variable,
                &path,
                member.ty,
                offset + member.offset,
                steps + 1,
            );
        }
    }

    /// The number of the kind that a block of type `ty` has: its own, or the one it derives from.
    fn kind(&self, ty: Ty) -> Option<usize> {
        let mut next = Some(ty);
        while let Some(ty) = next {
            let Kind::Fb { def, base, .. } = &self.types.info(ty).kind else {
                return None;
            };
            let kind = self
                .kinds
                .iter()
                .position(|kind| kind.eq_ignore_ascii_case(def));
            if kind.is_some() {
                return kind;
            }
            next = *base;
        }
        None
    }

    fn holds(&mut self, ty: Ty) -> bool {
        if let Some(known) = self.holds.get(&ty) {
            return *known;
        }
        let types = self.types;
        let holds = self.kind(ty).is_some()
            || matches!(types.info(ty).kind, Kind::Array { elem, .. } if self.holds(elem))
            || members(types, ty).any(|(_, member)| self.holds(member.ty));
        self.holds.insert(ty, holds);
        holds
    }
}

/// The members of `ty` that a path or a library's code can name, each with its number (NX-25): none of the
/// compiler's own, such as `__CLASS`.
fn members<'t>(types: &'t Types<'_>, ty: Ty) -> impl Iterator<Item = (u32, &'t Member)> {
    let members = (0_u32..).zip(types.info(ty).members());
    members.filter(|(_, member)| is_step(&member.name))
}

/// The elements of an array of the dimensions `dims`, which its type counts in 32 bits.
fn elements(dims: &[(i64, i64)]) -> u32 {
    let lengths = dims.iter().map(|(lower, upper)| lower.abs_diff(*upper) + 1);
    u32::try_from(lengths.product::<u64>()).unwrap_or(u32::MAX)
}

/// The indices of the element at `position` of an array of the dimensions `dims`, as a path writes
/// them: the last dimension moves fastest.
fn indices(dims: &[(i64, i64)], position: u32) -> String {
    let mut rest = i64::from(position);
    let mut texts = Vec::new();
    for (lower, upper) in dims.iter().rev() {
        let length = upper - lower + 1;
        texts.push((lower + rest % length).to_string());
        rest /= length;
    }
    texts.reverse();
    texts.join(",")
}

/// The numbers of the members that the code of the family names, in each type that `instances` have.
fn numbers(
    family: (&str, &LibraryFamily),
    instances: &[Instance],
    types: &Types<'_>,
    findings: &mut Findings,
) -> Vec<Numbers> {
    let mut numbers: Vec<Numbers> = Vec::new();
    for Instance { kind, ty, .. } in instances {
        if numbers.iter().any(|known| known.ty == *ty) {
            continue;
        }
        let mut number = |named: &Named| {
            let (number, member) = find(types, *ty, &named.name)?;
            let wrong = misfit(types, member, &named.access).filter(|_| named.optional);
            if let Some(wrong) = &wrong {
                let (name, block) = (&named.name, &types.info(*ty).name);
                let message = format!(
                    "the member `{name}` of `{block}` {wrong}: the library's code takes the block as one \
                     without it (specification 48 RU-93)"
                );
                findings.warnings.push(about(family, &message));
            }
            wrong.is_none().then_some(number)
        };
        numbers.push(Numbers {
            kind: *kind,
            ty: *ty,
            members: family.1.members[*kind].iter().map(&mut number).collect(),
        });
    }
    numbers
}

/// The first member of `ty` named `name`, which is its base's, with its number (NX-25).
fn find<'t>(types: &'t Types<'_>, ty: Ty, name: &str) -> Option<(u32, &'t Member)> {
    members(types, ty).find(|(_, member)| member.name.eq_ignore_ascii_case(name))
}

/// Why the code's constant with `access` cannot name `member` (RU-93); none when it can.
fn misfit(types: &Types<'_>, member: &Member, access: &Access) -> Option<String> {
    let is = |flag: u8| member.flags & flag != 0;
    let what = match access {
        Access::Buf if is(SYMBOL_IN_OUT) && holds_open_bytes(types, member.ty) => return None,
        Access::Buf => "is no in-out `ARRAY[*] OF BYTE`, which a `Buf` names",
        Access::In(_) | Access::Out(_) if is(SYMBOL_IN_OUT) => {
            "is an in-out member, which only a `Buf` names"
        }
        Access::Out(_) if is(SYMBOL_INPUT) => "is an input, which only the program writes",
        Access::Out(_) if is(SYMBOL_CONSTANT) => "is a constant, which nothing writes",
        Access::In(value) | Access::Out(value) => {
            if holds_value(types, member.ty, value) {
                return None;
            }
            let info = types.info(member.ty);
            let base = info.scalar().map(Elem::name);
            let base = base.filter(|base| info.name != *base);
            let base = base.map_or_else(String::new, |base| format!(" with values of type {base}"));
            let (name, value) = (&info.name, value.iec());
            return Some(format!(
                "has the type {name}{base}, and the code names the type {value}"
            ));
        }
    };
    Some(what.to_string())
}

fn holds_open_bytes(types: &Types<'_>, ty: Ty) -> bool {
    let Kind::Ref { target, .. } = types.info(ty).kind else {
        return false;
    };
    let Kind::Open { elem, rank: 1 } = types.info(target).kind else {
        return false;
    };
    matches!(types.info(elem).kind, Kind::Elem(Elem::Byte))
}

/// Whether a variable of type `ty` holds a `value` as RU-25 gives its Rust type: an enumeration's and a
/// subrange's is their base type's, and that of several dimensions an array of arrays.
fn holds_value(types: &Types<'_>, ty: Ty, value: &DataType) -> bool {
    match (&types.info(ty).kind, value) {
        (Kind::Array { elem, dims }, value) => holds_array(types, *elem, dims, value),
        (Kind::Str(_) | Kind::WStr(_), DataType::Elementary(value)) => {
            types.info(ty).name == *value.iec()
        }
        (_, DataType::Elementary(value)) => {
            let scalar = types.info(ty).scalar();
            scalar.is_some_and(|elem| elementary(elem) == *value)
        }
        _ => false,
    }
}

fn holds_array(types: &Types<'_>, elem: Ty, dims: &[(i64, i64)], value: &DataType) -> bool {
    let Some(((first, last), inner)) = dims.split_first() else {
        return holds_value(types, elem, value);
    };
    let DataType::Array {
        element,
        lower,
        len,
    } = value
    else {
        return false;
    };
    first == lower
        && last - first + 1 == i64::from(*len)
        && holds_array(types, elem, inner, element)
}

#[cfg(test)]
#[path = "library_families_tests.rs"]
pub(super) mod tests;
