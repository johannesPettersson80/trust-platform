//! Variables whose addresses overlap (specification 44 §7.7; specification 03 §5): every expected
//! value is worked out by hand from the little-endian bits of an address (specification 11 §6.4).

use alloc::vec::Vec;

use super::{Overlaps, SharedAddresses, Storage};
use crate::native::image::{BIND_RAW, BIND_TIME_MILLIS};
use crate::native::program::{Binding, Memory};

/// The area that the variables of these tests lie in: the globals.
const GLOBALS: u8 = 4;
const INPUTS: u8 = 1;
const MARKERS: u8 = 3;

/// A variable of `width` bytes, 0 for a `BOOL`, at `offset` of the globals and at bit `bit` of byte
/// `byte` of the image `image`.
fn at(offset: u32, image: u8, width: u32, byte: u32, bit: u8) -> Binding {
    Binding {
        image,
        width,
        byte,
        bit,
        area: GLOBALS,
        offset,
        codec: BIND_RAW,
        initial: false,
        hierarchical: false,
        declared: None,
        float: 0,
    }
}

/// A `TIME` at `offset` of the globals and at the marker double word `byte`.
fn time(offset: u32, byte: u32) -> Binding {
    Binding {
        codec: BIND_TIME_MILLIS,
        ..at(offset, MARKERS, 4, byte, 0)
    }
}

/// The globals of a program with the bindings `bindings`.
struct Program {
    bindings: Vec<Binding>,
    shared: SharedAddresses,
    areas: [Memory; 7],
}

impl Program {
    fn new(bindings: &[Binding]) -> Self {
        Self {
            bindings: bindings.to_vec(),
            shared: SharedAddresses::of(bindings),
            areas: [64; 7].map(Memory::new),
        }
    }

    fn overlaps(&self) -> Overlaps<'_> {
        Overlaps {
            bindings: &self.bindings,
            shared: &self.shared,
        }
    }

    /// Puts `data` at `offset` and shares nothing.
    fn put(&mut self, offset: usize, data: &[u8]) {
        assert!(self.areas.write(GLOBALS, offset, data));
    }

    /// Writes `data` at `offset` as a statement does.
    fn write(&mut self, offset: usize, data: &[u8]) {
        self.put(offset, data);
        let length = u32::try_from(data.len()).unwrap();
        let overlaps = Overlaps {
            bindings: &self.bindings,
            shared: &self.shared,
        };
        overlaps.written(
            &mut self.areas,
            GLOBALS,
            u32::try_from(offset).unwrap(),
            length,
        );
    }

    fn read<const N: usize>(&self, offset: usize) -> [u8; N] {
        let mut out = [0; N];
        assert!(self.areas.read(GLOBALS, offset, &mut out));
        out
    }

    /// The numbers of the bindings that the kernel lists.
    fn listed(&self) -> Vec<u32> {
        let mut listed = self.shared.by_address.clone();
        listed.sort_unstable();
        listed
    }
}

/// `%MW0`, `%MX0.3` and `%MB1`: the word 16#1209 has the bits 0 and 3 set and 16#12 in its second
/// byte; clearing bit 3 leaves 16#1201, and the byte 16#34 makes the word 16#3401. Catches a write
/// that reaches the others at the end of the scan only, one that takes a whole byte for a bit, and a
/// word whose other bits are lost.
#[test]
fn a_written_variable_gives_its_bits_to_the_others_at_its_address() {
    let mut program = Program::new(&[
        at(0, MARKERS, 2, 0, 0),
        at(2, MARKERS, 0, 0, 3),
        at(3, MARKERS, 1, 1, 0),
    ]);
    program.write(0, &0x1209u16.to_le_bytes());
    assert_eq!((program.read(2), program.read(3)), ([1], [0x12]));
    program.write(2, &[0]);
    assert_eq!(u16::from_le_bytes(program.read(0)), 0x1201);
    program.write(3, &[0x34]);
    assert_eq!(u16::from_le_bytes(program.read(0)), 0x3401);
    assert_eq!(program.read(2), [0]);
}

/// Only variables that have a bit in common are listed: not the next byte's, not another bit of the
/// byte, not the same address of another image, not the same place bound twice. Catches a list by
/// bytes, one that mixes the images up, and a program without such variables that pays for them.
#[test]
fn the_kernel_lists_the_bindings_that_have_a_bit_in_common() {
    let apart = [
        at(0, MARKERS, 2, 0, 0),
        at(2, MARKERS, 2, 2, 0),
        at(4, INPUTS, 2, 0, 0),
        at(6, MARKERS, 0, 4, 1),
        at(7, MARKERS, 0, 4, 2),
        at(0, MARKERS, 2, 0, 0),
    ];
    let program = Program::new(&apart);
    assert!(program.shared.is_empty());
    let mut together = apart.to_vec();
    // `%ML3` has a byte of `%MW2` and the byte that both bits lie in, none of `%MW0`.
    together.push(at(8, MARKERS, 8, 3, 0));
    assert_eq!(Program::new(&together).listed(), [1, 3, 4, 6]);
}

/// A `REAL` at `%MD2` lies in the bytes 2 to 5 of the `LWORD` at `%ML0`: 1.5 is 16#3FC0_0000, so the
/// long word 16#1122_0000_0000_3344 becomes 16#1122_3FC0_0000_3344. Catches a shift by the wrong
/// variable's start.
#[test]
fn variables_of_different_starts_share_the_bytes_that_both_have() {
    let mut program = Program::new(&[at(0, MARKERS, 8, 0, 0), at(8, MARKERS, 4, 2, 0)]);
    program.write(0, &0x1122_0000_0000_3344u64.to_le_bytes());
    program.write(8, &1.5f32.to_le_bytes());
    assert_eq!(u64::from_le_bytes(program.read(0)), 0x1122_3FC0_0000_3344);
    program.write(0, &0u64.to_le_bytes());
    assert_eq!(program.read(8), [0; 4]);
}

/// A `TIME` at `%MD4` beside a `WORD` at `%MW4`: T#1500MS is 16#05DC milliseconds in the word. The word
/// written with the same bits leaves the `TIME` its quarter of a millisecond; 16#0001 makes it 1 ms.
/// Catches a `TIME` shared in nanoseconds, and one cut to whole milliseconds by a write that changes
/// nothing.
#[test]
fn a_time_shares_the_milliseconds_of_its_address() {
    let mut program = Program::new(&[time(0, 4), at(8, MARKERS, 2, 4, 0)]);
    program.write(0, &1_500_250_000i64.to_le_bytes());
    assert_eq!(u16::from_le_bytes(program.read(8)), 0x05DC);
    program.write(8, &0x05DCu16.to_le_bytes());
    assert_eq!(i64::from_le_bytes(program.read(0)), 1_500_250_000);
    program.write(8, &1u16.to_le_bytes());
    assert_eq!(i64::from_le_bytes(program.read(0)), 1_000_000);
}

/// A negative `TIME` has no bits at its address: the word beside it keeps 16#0007. When the word is
/// written then, the `TIME` takes its bits over zeros: 9 ms. Catches a value cut to 32 bits, and a
/// variable that stays without a value at its address once the others have one.
#[test]
fn a_value_that_its_address_cannot_hold_gives_the_others_nothing() {
    let mut program = Program::new(&[time(0, 4), at(8, MARKERS, 2, 4, 0)]);
    program.write(8, &7u16.to_le_bytes());
    program.write(0, &(-1_000_000i64).to_le_bytes());
    assert_eq!(u16::from_le_bytes(program.read(8)), 7);
    assert_eq!(i64::from_le_bytes(program.read(0)), -1_000_000);
    program.write(8, &9u16.to_le_bytes());
    assert_eq!(i64::from_le_bytes(program.read(0)), 9_000_000);
}

/// A write of one byte of a word, as a pointer makes it, shares the word; a write beside it shares
/// nothing. Catches a lookup by the start of the variable alone.
#[test]
fn a_write_of_a_part_shares_the_whole_variable() {
    let mut program = Program::new(&[
        at(4, MARKERS, 2, 0, 0),
        at(6, MARKERS, 1, 1, 0),
        at(8, MARKERS, 1, 0, 0),
    ]);
    program.write(5, &[0x56]);
    assert_eq!((program.read(6), program.read(8)), ([0x56], [0]));
    program.put(4, &[0x11]);
    program.write(7, &[1]);
    assert_eq!(program.read(8), [0]);
}

/// One write of two variables that overlap, as a copy of a structure makes it: the one at the later
/// place counts, and a third at both addresses takes its value. The word's second byte, which only the
/// word and the double word have, stays. Catches an order by address and a first one that overwrites
/// the second before its turn.
#[test]
fn of_two_variables_written_together_the_later_one_counts() {
    let mut program = Program::new(&[
        at(8, MARKERS, 4, 0, 0),
        at(0, MARKERS, 2, 0, 0),
        at(2, MARKERS, 1, 0, 0),
    ]);
    program.write(0, &[0x01, 0xAA, 0x02]);
    assert_eq!(program.read(0), [0x02, 0xAA]);
    assert_eq!(program.read(2), [0x02]);
    assert_eq!(program.read(8), [0x02, 0xAA, 0, 0]);
}

/// Two variables at one hierarchical address, whose slot starts at byte 8 of the kernel's own memory,
/// share it, and the marker at byte 8 of the process image has nothing to do with them.
#[test]
fn a_hierarchical_address_is_no_byte_of_a_process_image() {
    let slot = |offset| Binding {
        hierarchical: true,
        ..at(offset, MARKERS, 2, 8, 0)
    };
    let mut program = Program::new(&[slot(0), at(2, MARKERS, 2, 8, 0), slot(4)]);
    assert_eq!(program.listed(), [0, 2]);
    program.write(4, &0x0102u16.to_le_bytes());
    assert_eq!((program.read(0), program.read(2)), ([0x02, 0x01], [0u8; 2]));
}

/// What the variables start with (specification 11, "Directly represented variables at restart"):
/// the default of a variable without an initial value, a declared one and a kept one, in that order,
/// and within one the last declared. The words lie at one address; `kept` names the places whose
/// values a restart kept. Catches the last declared one that counts whatever it holds, and a default
/// that clears an initial value.
#[test]
fn a_kept_value_counts_over_an_initial_one_and_that_over_a_default() {
    let word = |offset, initial| Binding {
        initial,
        ..at(offset, MARKERS, 2, 0, 0)
    };
    let bindings = [word(0, true), word(2, true), word(4, false), word(6, false)];
    let start = |kept: &[(u8, usize, usize)]| {
        let mut program = Program::new(&bindings);
        for (offset, value) in [(0, 11u16), (2, 22), (4, 0), (6, 0)] {
            program.put(offset, &value.to_le_bytes());
        }
        for &(_, offset, _) in kept {
            program.put(offset, &(100 + offset as u16).to_le_bytes());
        }
        let shared = SharedAddresses::of(&bindings);
        let overlaps = Overlaps {
            bindings: &bindings,
            shared: &shared,
        };
        overlaps.settle(&mut program.areas, &|_, binding| {
            Some(if super::is_kept(kept, binding) {
                super::Rank::Kept
            } else {
                super::starting(binding)
            })
        });
        [0, 2, 4, 6].map(|offset| u16::from_le_bytes(program.read(offset)))
    };
    assert_eq!(start(&[]), [22; 4]);
    assert_eq!(start(&[(GLOBALS, 4, 2)]), [104; 4]);
    assert_eq!(start(&[(GLOBALS, 0, 2), (GLOBALS, 4, 2)]), [104; 4]);
    assert_eq!(start(&[(GLOBALS, 0, 2)]), [100; 4]);
}

/// The bits that several starting values have for themselves all count: bit 3 of the byte is the
/// `BOOL`'s, declared last, and the rest is the byte's own initial value. 16#F7 with the bit set is
/// 16#FF. Catches a settling that lets one value overwrite another before its turn.
#[test]
fn a_starting_value_keeps_its_bits_that_a_later_one_does_not_have() {
    let bindings = [
        Binding {
            initial: true,
            ..at(0, MARKERS, 1, 0, 0)
        },
        Binding {
            initial: true,
            ..at(1, MARKERS, 0, 0, 3)
        },
    ];
    let mut program = Program::new(&bindings);
    program.put(0, &[0xF7]);
    program.put(1, &[1]);
    let shared = SharedAddresses::of(&bindings);
    let overlaps = Overlaps {
        bindings: &bindings,
        shared: &shared,
    };
    overlaps.settle(&mut program.areas, &|_, binding| {
        Some(super::starting(binding))
    });
    assert_eq!((program.read(0), program.read(1)), ([0xFF], [1]));
    assert!(!program.overlaps().shared.is_empty());
}
