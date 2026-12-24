//! The writes that the generated code shares (specification 44 §7.7): those of a variable whose address
//! overlaps another one's, so that the other one holds what was written at once. The generator marks
//! the declarations of such variables, and each place of a body knows whether a write of it can
//! change one (`lower::Place::shares`). A program without them has no mark, and its code is what it
//! would be without this module.

use std::collections::{BTreeMap, BTreeSet};

use trust_runtime_core::memory::IoArea;

use super::model::{Binding, Global, Model, ProgramInstance, ProgramType};
use super::types::{Kind, Member, Ty, Types};
use crate::io::{IoAddress, IoSize};

/// The declarations of the variables whose addresses overlap another one's, each by its name in
/// capitals.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct SharedVariables {
    globals: BTreeSet<String>,
    /// The variables of the program types, each with the number of its type.
    programs: BTreeSet<(usize, String)>,
    /// The variables of function blocks and classes, whichever type declares them. Two types may
    /// have a variable of one name: a write of the one without an address is shared too, and the
    /// kernel finds nothing that lies there.
    members: BTreeSet<String>,
}

impl SharedVariables {
    /// Those of the program whose addresses `bindings` are.
    pub(super) fn of(
        types: &Types<'_>,
        bindings: &[Binding],
        globals: &[Global<'_>],
        instances: &[ProgramInstance],
        program_types: &[ProgramType<'_>],
    ) -> Self {
        let mut shared = Self::default();
        for number in overlapping(bindings) {
            let binding = &bindings[number];
            match binding.part.symbol.as_slice() {
                [name] => {
                    let global = globals
                        .iter()
                        .find(|global| global.name.eq_ignore_ascii_case(name));
                    if let Some(global) = global {
                        match innermost(types, global.ty, binding.leaf) {
                            Some(member) => shared.members.insert(capitals(&member.name)),
                            None => shared.globals.insert(capitals(name)),
                        };
                    }
                }
                [instance, name] => {
                    let program = instances
                        .iter()
                        .find(|known| known.name.eq_ignore_ascii_case(instance))
                        .map(|known| known.program);
                    let variable = program.and_then(|program| {
                        let (member, _) = program_types[program].member(name)?;
                        Some((program, member))
                    });
                    if let Some((program, variable)) = variable {
                        match innermost(types, variable.ty, binding.leaf) {
                            Some(member) => shared.members.insert(capitals(&member.name)),
                            None => shared.programs.insert((program, capitals(name))),
                        };
                    }
                }
                _ => {}
            }
        }
        shared
    }

    /// Whether any variable's address overlaps another one's.
    pub(super) fn any(&self) -> bool {
        !(self.globals.is_empty() && self.programs.is_empty() && self.members.is_empty())
    }
}

impl Model<'_> {
    /// Whether a write of the global `name` of type `ty` is shared.
    pub(super) fn global_shares(&self, name: &str, ty: Ty) -> bool {
        self.types.shared.globals.contains(&capitals(name)) || self.types.holds_shared(ty)
    }

    /// Whether a write of the variable `member` of the program type `program` is shared.
    pub(super) fn program_shares(&self, program: usize, member: &Member) -> bool {
        self.types
            .shared
            .programs
            .contains(&(program, capitals(&member.name)))
            || self.types.holds_shared(member.ty)
    }
}

impl Types<'_> {
    /// Whether a write of the variable `member` of a function block or a class is shared.
    pub(super) fn member_shares(&self, member: &Member) -> bool {
        self.shared.members.contains(&capitals(&member.name)) || self.holds_shared(member.ty)
    }

    /// Whether a write of the variable of type `ty` that a reference, a pointer or a `VAR_IN_OUT`
    /// names is shared: it may name every variable of its type. A value that holds an instance has no
    /// address of its own, but its parts may have one.
    pub(super) fn reference_shares(&self, ty: Ty) -> bool {
        if self.holds_instance(ty) {
            self.holds_shared(ty)
        } else {
            self.shared.any()
        }
    }

    /// Whether a write of the component `member` of a value of the structure type `ty` is shared,
    /// whatever variable the value lies in: the component is declared at an address of its own, or it
    /// holds a variable whose write is shared.
    pub(super) fn component_shares(&self, ty: Ty, member: &Member) -> bool {
        let Kind::Struct { members } = &self.info(ty).kind else {
            return false;
        };
        let index = members.iter().position(|known| known.name == member.name);
        let address = index.and_then(|index| self.member_address(ty, index));
        (address.is_some() && self.shared.any()) || self.holds_shared(member.ty)
    }

    /// Whether a value of type `ty` holds a variable at an address of its own whose write is shared: an
    /// instance's, or a component of a structure.
    pub(super) fn holds_shared(&self, ty: Ty) -> bool {
        if !self.shared.any() {
            return false;
        }
        match &self.info(ty).kind {
            Kind::Fb { members, .. } => members.iter().any(|member| self.member_shares(member)),
            Kind::Struct { members } => members
                .iter()
                .any(|member| self.component_shares(ty, member)),
            Kind::Array { elem, .. } => self.holds_shared(*elem),
            _ => false,
        }
    }
}

fn capitals(name: &str) -> String {
    name.to_ascii_uppercase()
}

/// The variable of the innermost instance that holds the byte `offset` of a value of type `ty`;
/// `None` for a value that holds no instance there, whose own declaration has the address.
fn innermost<'t>(types: &'t Types<'_>, ty: Ty, offset: u32) -> Option<&'t Member> {
    let (mut ty, mut offset, mut found) = (ty, offset, None);
    while types.holds_instance(ty) {
        match &types.info(ty).kind {
            Kind::Array { elem, .. } => {
                offset %= types.info(*elem).size.max(1);
                ty = *elem;
            }
            Kind::Struct { members } | Kind::Fb { members, .. } => {
                let member = members.iter().find(|member| {
                    offset
                        .checked_sub(member.offset)
                        .is_some_and(|within| within < types.info(member.ty).size)
                });
                let Some(member) = member else {
                    break;
                };
                if matches!(types.info(ty).kind, Kind::Fb { .. }) {
                    found = Some(member);
                }
                offset -= member.offset;
                ty = member.ty;
            }
            _ => break,
        }
    }
    found
}

/// The numbers of the bindings whose variable shares a bit of a process image, or a hierarchical
/// address, with another variable.
fn overlapping(bindings: &[Binding]) -> BTreeSet<usize> {
    let mut flat: Vec<(IoArea, u64, u64, usize)> = Vec::new();
    let mut hierarchical: BTreeMap<(IoArea, &[u32]), Vec<usize>> = BTreeMap::new();
    for (number, binding) in bindings.iter().enumerate() {
        let address = &binding.address;
        if address.path.len() > 1 {
            hierarchical
                .entry((address.area, address.path.as_slice()))
                .or_default()
                .push(number);
        } else {
            let start = u64::from(address.byte) * 8 + u64::from(address.bit);
            flat.push((address.area, start, start + bits(address), number));
        }
    }
    let mut found = BTreeSet::new();
    let mut meet = |first: usize, second: usize| {
        if !same_variable(&bindings[first], &bindings[second]) {
            found.extend([first, second]);
        }
    };
    flat.sort_unstable();
    for (at, &(area, _, end, first)) in flat.iter().enumerate() {
        flat[at + 1..]
            .iter()
            .take_while(|&&(other, start, ..)| (other, start) < (area, end))
            .for_each(|&(.., second)| meet(first, second));
    }
    for numbers in hierarchical.values() {
        for (at, &first) in numbers.iter().enumerate() {
            numbers[at + 1..]
                .iter()
                .filter(|&&second| bindings[first].address == bindings[second].address)
                .for_each(|&second| meet(first, second));
        }
    }
    found
}

/// The bits that a flat address names.
fn bits(address: &IoAddress) -> u64 {
    match address.size {
        IoSize::Bit => 1,
        IoSize::Byte => 8,
        IoSize::Word => 16,
        IoSize::DWord => 32,
        IoSize::LWord => 64,
        IoSize::Bytes(bytes) => u64::from(bytes) * 8,
    }
}

/// Whether two bindings are of one variable, such as one that is declared `AT` an address that
/// `VAR_CONFIG` gives it once more.
fn same_variable(a: &Binding, b: &Binding) -> bool {
    a.leaf == b.leaf && a.part.shares_holder(&b.part)
}

#[cfg(test)]
#[path = "shared_tests.rs"]
mod tests;
