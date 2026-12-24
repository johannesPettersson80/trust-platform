//! Variables whose addresses overlap (specification 44 §7.7, NX-35). Each has storage of its own, and
//! in the bits that two of them have in common they hold one value: after a write of one of them
//! those bits go into the others. That is done in the variables alone: no process image and no value
//! at a hierarchical address changes here. It allocates nothing once the program is admitted, and
//! it cannot fail.
//!
//! The module lies outside [`super::program`], whose code the ESP32-C6 keeps in RAM, because only a
//! program that has such variables runs it.

use alloc::vec::Vec;
use core::ops::Range;

use trust_plc_abi::kernel::{self as abi_kernel, CallSink};
use trust_plc_abi::Cx;

use super::change::{carry, reserve, CarriedValueEvent};
use super::image::{Image, BIND_TIME_MILLIS};
use super::memory::ProgramMemory;
use super::program::{slot, Binding, Memory, ModuleCode, NativeProgram};
use super::retain::Kept;
use crate::error::RuntimeError;
use crate::io_address::IoAddress;
use crate::value::Value;

/// The most bytes that a bound variable takes, at its address and in its area.
const MOST_BYTES: u32 = 8;

/// Where a program's variables lie: in its memory between two calls, or in the areas of a call's
/// context while the module waits in a function of the kernel.
pub(super) trait Storage {
    /// Reads `out.len()` bytes of area `area` from `offset`; `false` outside the area.
    fn read(&self, area: u8, offset: usize, out: &mut [u8]) -> bool;

    /// Writes `data` into area `area` at `offset`; `false` outside the area.
    fn write(&mut self, area: u8, offset: usize, data: &[u8]) -> bool;
}

impl Storage for [Memory; 7] {
    fn read(&self, area: u8, offset: usize, out: &mut [u8]) -> bool {
        slot(area).is_some_and(|index| self[index].read(offset, out))
    }

    fn write(&mut self, area: u8, offset: usize, data: &[u8]) -> bool {
        slot(area).is_some_and(|index| self[index].write(offset, data))
    }
}

/// The areas are cells, so that a write needs no more than a shared reference to the context.
impl Storage for &Cx {
    fn read(&self, area: u8, offset: usize, out: &mut [u8]) -> bool {
        abi_kernel::read_area(self, area, offset, out)
    }

    fn write(&mut self, area: u8, offset: usize, data: &[u8]) -> bool {
        abi_kernel::write_area(self, area, offset, data)
    }
}

impl Binding {
    /// The bits that the variable takes of each byte of its address: one for a `BOOL`, else all.
    fn mask(&self) -> u8 {
        if self.width == 0 {
            1 << self.bit
        } else {
            u8::MAX
        }
    }

    /// Where its address lies: the image, whether it is a hierarchical one, and the first byte.
    fn address(&self) -> (u8, bool, u32) {
        (self.image, self.hierarchical, self.byte)
    }

    /// The bytes that it takes at its address.
    fn address_bytes(&self) -> u32 {
        match self.codec {
            BIND_TIME_MILLIS => 4,
            _ => self.width.clamp(1, MOST_BYTES),
        }
    }

    /// Where the variable lies: its area and its offset there.
    fn place(&self) -> (u8, u32) {
        (self.area, self.offset)
    }

    /// The end of the variable in its area.
    fn end(&self) -> u32 {
        let bytes = match self.codec {
            BIND_TIME_MILLIS => 8,
            _ => self.address_bytes(),
        };
        self.offset.saturating_add(bytes)
    }

    /// Whether `self` and `other` bind two places to addresses that have a bit in common.
    fn overlaps(&self, other: &Self) -> bool {
        let reaches =
            |one: &Self, two: &Self| one.byte < two.byte.saturating_add(two.address_bytes());
        (self.image, self.hierarchical) == (other.image, other.hierarchical)
            && reaches(self, other)
            && reaches(other, self)
            && self.mask() & other.mask() != 0
            && self.place() != other.place()
    }

    /// The bytes that the variable gives its address once it has taken the bits `mask` of each of
    /// `bytes`, which lie from byte `start` of the image on; `None` when it holds them already. Its
    /// other bits stay, those of a value that its address cannot hold as zeros.
    pub(super) fn with_bits(
        &self,
        storage: &dyn Storage,
        start: u32,
        bytes: &[u8],
        mask: u8,
    ) -> Option<[u8; 8]> {
        let held = self.encoded(storage, 0, None).ok().map(|(held, _)| held);
        let mut taken = held.unwrap_or_default();
        let mask = mask & self.mask();
        for (at, byte) in (self.byte..).zip(taken.iter_mut().take(self.image_bytes())) {
            let given = at
                .checked_sub(start)
                .and_then(|index| bytes.get(index as usize));
            if let Some(given) = given {
                *byte = (*byte & !mask) | (given & mask);
            }
        }
        (held != Some(taken)).then_some(taken)
    }

    /// Puts the bits `mask` of each of `bytes`, which lie from byte `start` of the image on, into the
    /// variable ([`Self::with_bits`]). A variable that holds them already is not written, so that a
    /// `TIME` keeps its part of a millisecond.
    pub(super) fn take_bits(&self, storage: &mut dyn Storage, start: u32, bytes: &[u8], mask: u8) {
        if let Some(taken) = self.with_bits(storage, start, bytes, mask) {
            let (value, length) = self.taken(taken);
            storage.write(self.area, self.offset as usize, &value[..length]);
        }
    }
}

/// The bindings of a program whose addresses overlap another's, by their numbers among the
/// program's bindings; empty for a program without such variables.
#[derive(Default)]
pub(super) struct SharedAddresses {
    /// In the order of the variables' places.
    by_place: Vec<u32>,
    /// In the order of the addresses.
    by_address: Vec<u32>,
}

impl SharedAddresses {
    /// Those of `bindings`.
    pub(super) fn of(bindings: &[Binding]) -> Self {
        let binding = |number: u32| &bindings[number as usize];
        let mut by_address: Vec<u32> = (0..).zip(bindings).map(|(number, _)| number).collect();
        sort(&mut by_address, &|number| binding(number).address());
        let mut shares = alloc::vec![false; by_address.len()];
        for (at, &first) in by_address.iter().enumerate() {
            let first = binding(first);
            let (image, hierarchical, byte) = first.address();
            let end = (
                image,
                hierarchical,
                byte.saturating_add(first.address_bytes()),
            );
            for (to, &second) in by_address.iter().enumerate().skip(at + 1) {
                let second = binding(second);
                if second.address() >= end {
                    break;
                }
                if first.overlaps(second) {
                    shares[at] = true;
                    shares[to] = true;
                }
            }
        }
        let mut shares = shares.into_iter();
        by_address.retain(|_| shares.next().unwrap_or(false));
        by_address.shrink_to_fit();
        let mut by_place = by_address.clone();
        sort(&mut by_place, &|number| {
            let (area, offset) = binding(number).place();
            (area, false, offset)
        });
        Self {
            by_place,
            by_address,
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.by_place.is_empty()
    }
}

/// Puts `numbers` in the order of `key`. Both orders have this one function, since each kind of key
/// takes a copy of the standard library's sort, 2.7 KB of a chip's flash.
fn sort(numbers: &mut [u32], key: &dyn Fn(u32) -> (u8, bool, u32)) {
    numbers.sort_unstable_by_key(|&number| key(number));
}

/// How much a value counts among the ones that variables with overlapping addresses start with
/// (specification 11, "Directly represented variables at restart"): the greatest counts.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    /// The default value of a variable that is declared without an initial value.
    Default,
    /// A declared initial value.
    Initial,
    /// A value that the restart keeps, or that an online change carries.
    Kept,
}

/// A program's bindings with those of them whose addresses overlap.
#[derive(Clone, Copy)]
pub(super) struct Overlaps<'p> {
    pub(super) bindings: &'p [Binding],
    pub(super) shared: &'p SharedAddresses,
}

impl<'p> Overlaps<'p> {
    fn binding(self, number: u32) -> &'p Binding {
        &self.bindings[number as usize]
    }

    /// The bindings of the list, each with its number, whose variables lie, in whole or in part, among
    /// the bytes `bytes` of area `area`, in the order of their places.
    fn lying_at(
        self,
        area: u8,
        bytes: Range<u32>,
    ) -> impl Iterator<Item = (u32, &'p Binding)> + 'p {
        let numbers = self.shared.by_place.as_slice();
        let start = (area, bytes.start.saturating_sub(MOST_BYTES - 1));
        let first = numbers.partition_point(|&number| self.binding(number).place() < start);
        numbers[first..]
            .iter()
            .map(move |&number| (number, self.binding(number)))
            .take_while(move |(_, binding)| binding.place() < (area, bytes.end))
            .filter(move |(_, binding)| binding.end() > bytes.start)
    }

    /// The bindings whose addresses overlap that of `binding`, each with its number.
    fn overlapping(self, binding: &'p Binding) -> impl Iterator<Item = (u32, &'p Binding)> + 'p {
        let numbers = self.shared.by_address.as_slice();
        let (image, hierarchical, byte) = binding.address();
        let start = (image, hierarchical, byte.saturating_sub(MOST_BYTES - 1));
        let end = (
            image,
            hierarchical,
            byte.saturating_add(binding.address_bytes()),
        );
        let first = numbers.partition_point(|&number| self.binding(number).address() < start);
        numbers[first..]
            .iter()
            .map(move |&number| (number, self.binding(number)))
            .take_while(move |(_, other)| other.address() < end)
            .filter(move |(_, other)| other.overlaps(binding))
    }

    /// Puts the bits of the variable of `binding` into every variable that has them too, but for those
    /// that `later` names, whose own values still count. A value that its address cannot hold has no
    /// bits there.
    fn give(
        self,
        storage: &mut dyn Storage,
        binding: &'p Binding,
        later: &dyn Fn(u32, &Binding) -> bool,
    ) {
        let Ok((bytes, length)) = binding.encoded(storage, 0, None) else {
            return;
        };
        for (number, other) in self.overlapping(binding) {
            if !later(number, other) {
                other.take_bits(storage, binding.byte, &bytes[..length], binding.mask());
            }
        }
    }

    /// Gives the variable of `binding` the bits that the variables at its address hold, which agree
    /// among themselves: after it took back what its address holds, which an image may have from
    /// before they were written.
    pub(super) fn take_back(self, storage: &mut dyn Storage, binding: &'p Binding) {
        for (_, other) in self.overlapping(binding) {
            if let Ok((bytes, length)) = other.encoded(storage, 0, None) {
                binding.take_bits(storage, other.byte, &bytes[..length], other.mask());
            }
        }
    }

    /// Gives what was written into the `length` bytes from `offset` of area `area` to the variables
    /// whose addresses overlap those of the variables there, which count in the order of their
    /// places, each with its whole value.
    pub(super) fn written(self, storage: &mut dyn Storage, area: u8, offset: u32, length: u32) {
        let end = offset.saturating_add(length);
        for (_, binding) in self.lying_at(area, offset..end) {
            self.give(storage, binding, &|_, other| {
                other.place() > binding.place() && other.place() < (area, end)
            });
        }
    }

    /// Settles the values of the variables that `rank` ranks: the greatest rank counts, and within one
    /// the variable declared last.
    fn settle(self, storage: &mut dyn Storage, rank: &dyn Fn(u32, &Binding) -> Option<Rank>) {
        if self.shared.is_empty() {
            return;
        }
        for turn in [Rank::Default, Rank::Initial, Rank::Kept] {
            for (number, binding) in (0..).zip(self.bindings) {
                if self.overlapping(binding).next().is_none() || rank(number, binding) != Some(turn)
                {
                    continue;
                }
                self.give(storage, binding, &|other_number, other| {
                    rank(other_number, other)
                        .is_some_and(|rank| (rank, other_number) > (turn, number))
                });
            }
        }
    }
}

/// The sink of a call that no debugger holds: it shares what the call writes.
impl CallSink for Overlaps<'_> {
    fn stop(&mut self, _cx: &mut Cx, _stmt: u32) -> u32 {
        0
    }

    fn share(&mut self, mut cx: &Cx, area: u8, offset: u32, length: u32) {
        self.written(&mut cx, area, offset, length);
    }
}

/// The rank of a value that a start gives `binding` when nothing keeps it.
fn starting(binding: &Binding) -> Rank {
    if binding.initial {
        Rank::Initial
    } else {
        Rank::Default
    }
}

impl<C: ModuleCode> NativeProgram<'_, C> {
    /// Gives what a tool, a service or a link wrote into the `length` bytes from `offset` of area
    /// `area` to the variables whose addresses overlap those of the variables there.
    pub(super) fn share(&mut self, area: u8, offset: usize, length: usize) {
        if self.shared.is_empty() {
            return;
        }
        let offset = u32::try_from(offset).unwrap_or(u32::MAX);
        let length = u32::try_from(length).unwrap_or(u32::MAX);
        let overlaps = Overlaps {
            bindings: &self.bindings,
            shared: &self.shared,
        };
        overlaps.written(&mut self.areas, area, offset, length);
    }

    /// The bits that the variables at the address of binding `index` hold go into its variable, which
    /// has taken the value of its image again.
    pub(super) fn take_back(&mut self, index: usize) {
        let overlaps = Overlaps {
            bindings: &self.bindings,
            shared: &self.shared,
        };
        overlaps.take_back(&mut self.areas, &self.bindings[index]);
    }

    /// Settles the values that a start has given the variables: the starting memory, and the kept
    /// values at the places `kept`, each an area, an offset and a length.
    pub(super) fn settle_start(&mut self, kept: &[(u8, usize, usize)]) {
        let overlaps = Overlaps {
            bindings: &self.bindings,
            shared: &self.shared,
        };
        overlaps.settle(&mut self.areas, &|_, binding| {
            Some(if is_kept(kept, binding) {
                Rank::Kept
            } else {
                starting(binding)
            })
        });
    }

    /// Settles the values that the restart keeps once those of the `noinit` variables, `returned`,
    /// lie in their places again, after the start entry ran: they count over what it wrote, and among
    /// them and the ones at the places `kept` the variable declared last.
    pub(super) fn settle_returned(&mut self, returned: &[Kept], kept: &[(u8, usize, usize)]) {
        if returned.is_empty() {
            return;
        }
        let overlaps = Overlaps {
            bindings: &self.bindings,
            shared: &self.shared,
        };
        overlaps.settle(&mut self.areas, &|_, binding| {
            let returns = returned.iter().any(|variable| {
                holds(
                    (variable.area, variable.offset, variable.bytes.len()),
                    binding,
                )
            });
            (returns || is_kept(kept, binding)).then_some(Rank::Kept)
        });
    }

    /// Carries the values of `old` into the program, as [`carry`] does, and settles them: they count
    /// over the program's own, and among them the variable declared last.
    ///
    /// # Errors
    ///
    /// The error of [`carry`], and [`RuntimeError::Overflow`] without the memory to note which
    /// variables take a value.
    pub(super) fn carry_from(
        &mut self,
        old: &dyn ProgramMemory,
    ) -> Result<Vec<CarriedValueEvent>, RuntimeError> {
        let count = if self.shared.is_empty() {
            0
        } else {
            self.bindings.len()
        };
        let mut carried = Vec::new();
        reserve(&mut carried, count)?;
        carried.resize(count, false);
        let mut taking = Carried {
            program: self,
            carried,
        };
        let events = carry(old, &mut taking)?;
        let carried = taking.carried;
        let overlaps = Overlaps {
            bindings: &self.bindings,
            shared: &self.shared,
        };
        overlaps.settle(&mut self.areas, &|number, _| {
            carried
                .get(number as usize)
                .is_some_and(|carried| *carried)
                .then_some(Rank::Kept)
        });
        Ok(events)
    }
}

/// Whether the variable of `binding` lies in the `length` bytes from `offset` of area `area`.
fn holds((area, offset, length): (u8, usize, usize), binding: &Binding) -> bool {
    binding.area == area
        && (offset..offset.saturating_add(length)).contains(&(binding.offset as usize))
}

/// Whether the variable of `binding` lies in one of the places `kept`, which are in memory order.
fn is_kept(kept: &[(u8, usize, usize)], binding: &Binding) -> bool {
    let after = kept.partition_point(|&(area, offset, _)| {
        (area, offset) <= (binding.area, binding.offset as usize)
    });
    after
        .checked_sub(1)
        .is_some_and(|index| holds(kept[index], binding))
}

/// A program that an online change carries values into: none of them goes on to the variables at its
/// address before the last one lies in its place, and those that take one are noted.
struct Carried<'c, 'i, C> {
    program: &'c mut NativeProgram<'i, C>,
    /// Whether the variable of each binding takes a carried value; empty for a program whose addresses
    /// do not overlap.
    carried: Vec<bool>,
}

impl<C: ModuleCode> ProgramMemory for Carried<'_, '_, C> {
    fn image(&self) -> Image<'_> {
        self.program.image()
    }

    fn read_area(&self, id: u8, offset: usize, out: &mut [u8]) -> bool {
        self.program.read(id, offset, out)
    }

    fn write_area(&mut self, id: u8, offset: usize, data: &[u8]) -> bool {
        if !self.program.write(id, offset, data) {
            return false;
        }
        let start = u32::try_from(offset).unwrap_or(u32::MAX);
        let length = u32::try_from(data.len()).unwrap_or(u32::MAX);
        let overlaps = Overlaps {
            bindings: &self.program.bindings,
            shared: &self.program.shared,
        };
        for (number, _) in overlaps.lying_at(id, start..start.saturating_add(length)) {
            if let Some(carried) = self.carried.get_mut(number as usize) {
                *carried = true;
            }
        }
        true
    }

    /// A change carries variables, never an address.
    fn write_image(&mut self, _address: &IoAddress, _value: Value) -> Result<(), RuntimeError> {
        Err(RuntimeError::InvalidExecutionState)
    }
}

#[cfg(test)]
mod tests;
