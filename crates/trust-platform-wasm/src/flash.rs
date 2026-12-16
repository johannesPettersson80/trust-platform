//! A flash's rules over the host's storage (specification 44 NX-19). The host keeps the bytes of
//! its eight areas as they are written; the instance programs and erases them as a chip's flash
//! does, so that the shared stores find on every host what a chip gives them: an erased byte reads
//! `0xff`, a program writes whole units of [`PROGRAM_UNIT_BYTES`] and only clears bits, and an
//! erase sets whole units of [`SECTOR_BYTES`] back to `0xff`.

use crate::interface::{PROGRAM_UNIT_BYTES, SECTOR_BYTES};

/// The host's storage: the bytes of its areas, read and written as they are (`read` and `write`).
pub trait AreaBytes {
    /// Fills `bytes` from `offset` of `area`; false for a range outside the area or a failure.
    fn read(&mut self, area: u32, offset: u32, bytes: &mut [u8]) -> bool;

    /// Keeps `bytes` at `offset` of `area`; false for a range outside the area or a failure.
    fn write(&mut self, area: u32, offset: u32, bytes: &[u8]) -> bool;
}

/// The bytes that a program or an erase moves at a time, so that neither needs the heap.
const CHUNK_BYTES: u32 = 256;

/// Programs `bytes` at `offset` of `area`, an area of `area_bytes`, as a flash does: whole units,
/// each bit only cleared. False without a write for a range that is not whole units inside the
/// area, and false for a failure of the host.
pub fn program(
    storage: &mut impl AreaBytes,
    area: u32,
    area_bytes: u32,
    offset: u32,
    bytes: &[u8],
) -> bool {
    if !whole(offset, bytes.len(), PROGRAM_UNIT_BYTES, area_bytes) {
        return false;
    }
    let mut cells = [0_u8; CHUNK_BYTES as usize];
    let mut at = offset;
    for part in bytes.chunks(CHUNK_BYTES as usize) {
        let cells = &mut cells[..part.len()];
        if !storage.read(area, at, cells) {
            return false;
        }
        for (cell, byte) in cells.iter_mut().zip(part) {
            *cell &= *byte;
        }
        if !storage.write(area, at, cells) {
            return false;
        }
        at = at.saturating_add(CHUNK_BYTES);
    }
    true
}

/// Erases `length` bytes at `offset` of `area`, an area of `area_bytes`, as a flash does: whole
/// sectors back to `0xff`. False without a write for a range that is not whole sectors inside the
/// area, and false for a failure of the host.
pub fn erase(
    storage: &mut impl AreaBytes,
    area: u32,
    area_bytes: u32,
    offset: u32,
    length: u32,
) -> bool {
    if !whole(offset, length as usize, SECTOR_BYTES, area_bytes) {
        return false;
    }
    let erased = [0xff_u8; CHUNK_BYTES as usize];
    let end = offset + length;
    let mut at = offset;
    while at < end {
        let step = (end - at).min(CHUNK_BYTES);
        if !storage.write(area, at, &erased[..step as usize]) {
            return false;
        }
        at += step;
    }
    true
}

/// Whether `length` bytes at `offset` are whole units of `unit` inside an area of `area_bytes`.
fn whole(offset: u32, length: usize, unit: u32, area_bytes: u32) -> bool {
    u32::try_from(length).is_ok_and(|length| {
        offset.is_multiple_of(unit)
            && length.is_multiple_of(unit)
            && offset
                .checked_add(length)
                .is_some_and(|end| end <= area_bytes)
    })
}

#[cfg(test)]
mod tests;
