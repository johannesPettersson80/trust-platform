//! A flash's rules over plain storage (specification 44 NX-19), the values worked out by hand.

use super::{erase, program, AreaBytes};

/// The bytes of each area of [`Plain`].
const AREA: u32 = 8_192;

/// Two erased areas of [`AREA`] bytes that keep what is written as it is, as a host's storage does,
/// counting the writes; with `failing`, every write fails, as a host's failure does.
struct Plain {
    areas: Vec<Vec<u8>>,
    writes: usize,
    failing: bool,
}

impl Plain {
    fn new() -> Self {
        Self {
            areas: vec![vec![0xff; AREA as usize]; 2],
            writes: 0,
            failing: false,
        }
    }
}

impl AreaBytes for Plain {
    fn read(&mut self, area: u32, offset: u32, bytes: &mut [u8]) -> bool {
        let start = offset as usize;
        match self
            .areas
            .get(area as usize)
            .and_then(|kept| kept.get(start..start + bytes.len()))
        {
            Some(kept) => {
                bytes.copy_from_slice(kept);
                true
            }
            None => false,
        }
    }

    fn write(&mut self, area: u32, offset: u32, bytes: &[u8]) -> bool {
        let start = offset as usize;
        match self
            .areas
            .get_mut(area as usize)
            .and_then(|kept| kept.get_mut(start..start + bytes.len()))
        {
            Some(kept) if !self.failing => {
                kept.copy_from_slice(bytes);
                self.writes += 1;
                true
            }
            _ => false,
        }
    }
}

/// A program writes into erased bytes what it is given, and over written bytes only clears bits:
/// `0x0f` into `0xff` is `0x0f`, and then `0xf0` over `0x0f` is `0x00`. Catches a program that
/// writes the bytes as they are, which a chip's flash cannot do, and one that touches the bytes
/// around its range.
#[test]
fn a_program_only_clears_bits() {
    let mut storage = Plain::new();
    assert!(program(&mut storage, 1, AREA, 8, &[0x0f, 0x3c, 0xff, 0x00]));
    assert_eq!(storage.areas[1][8..12], [0x0f, 0x3c, 0xff, 0x00]);
    assert!(program(&mut storage, 1, AREA, 8, &[0xf0, 0xff, 0x0f, 0xff]));
    assert_eq!(storage.areas[1][8..12], [0x00, 0x3c, 0x0f, 0x00]);
    assert_eq!(
        storage.areas[1][4..8],
        [0xff; 4],
        "the bytes before are untouched"
    );
    assert_eq!(
        storage.areas[1][12..16],
        [0xff; 4],
        "the bytes after are untouched"
    );
    assert!(
        storage.areas[0].iter().all(|byte| *byte == 0xff),
        "the other area is untouched"
    );
}

/// A program longer than one step of the host's writes puts every byte at its place: 600 bytes at
/// 4,000 are three writes of 256, 256 and 88 bytes, across the first sector's end. Catches a step
/// written at the wrong offset and a last step left out.
#[test]
fn a_long_program_puts_every_byte_at_its_place() {
    let mut storage = Plain::new();
    let bytes: Vec<u8> = (0..=u8::MAX).cycle().take(600).collect();
    assert!(program(&mut storage, 0, AREA, 4_000, &bytes));
    assert_eq!(storage.areas[0][4_000..4_600], bytes[..]);
    assert_eq!(storage.writes, 3);
    assert_eq!(storage.areas[0][3_996..4_000], [0xff; 4]);
    assert_eq!(storage.areas[0][4_600..4_604], [0xff; 4]);
}

/// A program that is not whole units of 4 bytes inside the area writes nothing: an offset or a
/// length that is no multiple of 4, a range past the area's end, and one past the last address.
/// Catches a program of the part of a unit, which a chip's flash refuses, and one that writes the
/// part of its range that lies inside the area.
#[test]
fn a_program_that_is_not_whole_units_inside_the_area_writes_nothing() {
    let mut storage = Plain::new();
    assert!(!program(&mut storage, 0, AREA, 2, &[0; 4]));
    assert!(!program(&mut storage, 0, AREA, 4, &[0; 6]));
    assert!(!program(&mut storage, 0, AREA, AREA - 4, &[0; 8]));
    assert!(!program(&mut storage, 0, AREA, u32::MAX - 3, &[0; 8]));
    assert_eq!(storage.writes, 0);
    assert!(storage.areas[0].iter().all(|byte| *byte == 0xff));
}

/// An erase sets whole sectors back to `0xff` and nothing else: the second sector of an area of
/// two, in 16 writes of 256 bytes. Catches an erase that leaves written bytes, one that reaches the
/// sector before, and one whose steps stop short of the sector's end.
#[test]
fn an_erase_sets_whole_sectors_back_to_erased() {
    let mut storage = Plain::new();
    storage.areas[0].fill(0x00);
    assert!(erase(&mut storage, 0, AREA, 4_096, 4_096));
    assert!(storage.areas[0][..4_096].iter().all(|byte| *byte == 0x00));
    assert!(storage.areas[0][4_096..].iter().all(|byte| *byte == 0xff));
    assert_eq!(storage.writes, 16);
}

/// An erase that is not whole sectors of 4,096 bytes inside the area writes nothing. Catches an
/// erase of the part of a sector, which a chip's flash cannot do, and one past the area's end.
#[test]
fn an_erase_that_is_not_whole_sectors_inside_the_area_writes_nothing() {
    let mut storage = Plain::new();
    assert!(!erase(&mut storage, 0, AREA, 2_048, 4_096));
    assert!(!erase(&mut storage, 0, AREA, 0, 2_048));
    assert!(!erase(&mut storage, 0, AREA, 4_096, 8_192));
    assert_eq!(storage.writes, 0);
}

/// A failure of the host fails the program and the erase, so that the store sees it and counts
/// nothing as written: a write that fails, and a read that fails. Catches a failure that is
/// dropped.
#[test]
fn a_failure_of_the_host_fails_the_program_and_the_erase() {
    let mut storage = Plain::new();
    storage.failing = true;
    assert!(!program(&mut storage, 0, AREA, 0, &[0; 4]));
    assert!(!erase(&mut storage, 0, AREA, 0, 4_096));
    let mut storage = Plain::new();
    assert!(
        !program(&mut storage, 5, AREA, 0, &[0; 4]),
        "a read of an area that the host does not have"
    );
}
