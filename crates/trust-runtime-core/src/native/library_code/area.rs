//! The library area (specification 44 NX-23): for each block family its state block, its staging
//! queue (NX-28) and the kernel's records of it.

use alloc::boxed::Box;
use alloc::vec;
use core::ops::Range;

use trust_plc_abi::library::NO_INSTANCE;

use crate::error::RuntimeError;
use crate::native::image::{
    FamilyRecord, Image, InstanceRecord, FAMILY_RECORD_BYTES, LARGEST_RECORD,
};
use crate::native::values::damaged;

/// Each part of the area lies at a multiple of 8, the largest alignment of a family's records.
const ALIGNMENT: usize = 8;

/// Where the first byte of `bytes` that lies at a multiple of 8 is: an allocator puts bytes anywhere.
pub(super) fn first_aligned(bytes: &[u8]) -> usize {
    bytes.as_ptr().align_offset(ALIGNMENT)
}

/// The memory of a program's library code: one allocation, zeroed before the program's first cycle.
#[derive(Default)]
pub struct LibraryArea {
    /// The area, after the bytes that bring it to a multiple of 8.
    bytes: Box<[u8]>,
    start: usize,
}

impl LibraryArea {
    /// The area of the library code of `image`, an admitted one, with each instance's kind, and none
    /// that continues another.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::InvalidBundle`] for tables that do not read.
    pub fn new(image: &Image<'_>) -> Result<Self, RuntimeError> {
        let unread = |_| damaged("family table");
        let len = usize::try_from(image.library_area().map_err(unread)?)
            .map_err(|_| RuntimeError::Overflow)?;
        let bytes = vec![0; len + ALIGNMENT - 1].into_boxed_slice();
        let start = first_aligned(&bytes);
        let mut area = Self { bytes, start };
        if len == 0 {
            return Ok(area);
        }
        let families = image.table::<FamilyRecord>().map_err(unread)?.len();
        let instances = image.table::<InstanceRecord>().map_err(unread)?;
        for index in 0..families {
            let Family {
                record,
                kinds,
                continues,
                ..
            } = area.family(image, index)?;
            for (number, kind) in (record.first_instance..).zip(kinds) {
                let instance = instances
                    .get(number)
                    .ok_or_else(|| damaged("instance table"))?;
                *kind = instance.kind.to_ne_bytes();
            }
            continues.fill(NO_INSTANCE.to_ne_bytes());
        }
        Ok(area)
    }

    /// The family `index` of `image`, the program's image, with its memory.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::InvalidBundle`] for a family that the image does not have.
    pub fn family(&mut self, image: &Image<'_>, index: u32) -> Result<Family<'_>, RuntimeError> {
        let (record, parts) = image.family(index).map_err(|_| damaged("family table"))?;
        let place = |part: Range<u32>| part.start as usize..part.end as usize;
        let [state, queue, kernel] = self.bytes[self.start..]
            .get_disjoint_mut([place(parts.state), place(parts.queue), place(parts.kernel)])
            .map_err(|_| damaged("family table"))?;
        let (own, instances) = kernel.split_at_mut(FAMILY_RECORD_BYTES as usize);
        let (kinds, continues) = instances.split_at_mut(instances.len() / 2);
        let queued = own
            .first_chunk_mut()
            .ok_or_else(|| damaged("family table"))?;
        Ok(Family {
            index,
            record,
            state,
            queue: Queue {
                bytes: queue,
                queued,
            },
            kinds: kinds.as_chunks_mut().0,
            continues: continues.as_chunks_mut().0,
        })
    }
}

/// One family of a program's library code, with its memory.
pub struct Family<'a> {
    /// Its index in `FAMILIES`.
    pub(super) index: u32,
    pub(super) record: FamilyRecord,
    /// Its state block.
    pub(super) state: &'a mut [u8],
    pub(super) queue: Queue<'a>,
    /// Each instance's kind, a `u32` by its number.
    pub(super) kinds: &'a mut [[u8; 4]],
    /// For each instance the number of the running program's instance that it continues after an
    /// online change (NX-29), a `u32`, or [`NO_INSTANCE`].
    pub(super) continues: &'a mut [[u8; 4]],
}

/// A family's staging queue (NX-28): its records in the order they were staged, each after 8 bytes
/// that give its instance, its form and its length.
pub(super) struct Queue<'a> {
    bytes: &'a mut [u8],
    /// How many of the bytes the records take, a `u32`.
    queued: &'a mut [u8; 4],
}

/// The bytes before each record.
const HEAD: usize = 8;

/// The bits of the length in a record's head, below its form.
const LENGTH_BITS: u32 = LARGEST_RECORD.count_ones();

impl Queue<'_> {
    /// Stages `record` of `instance`, or [`NO_INSTANCE`] for the family, in `form`; false, and
    /// nothing staged, when it does not fit.
    pub(super) fn stage(&mut self, instance: u32, form: u32, record: &[u8]) -> bool {
        let start = u32::from_ne_bytes(*self.queued) as usize;
        let taken = record.len().checked_next_multiple_of(ALIGNMENT);
        let end = taken.and_then(|taken| start.checked_add(HEAD)?.checked_add(taken));
        let length = u32::try_from(record.len())
            .ok()
            .filter(|&length| length <= LARGEST_RECORD);
        let (Some(end), Some(length)) = (end, length) else {
            return false;
        };
        let (Some(room), Ok(queued)) = (self.bytes.get_mut(start..end), u32::try_from(end)) else {
            return false;
        };
        room[..4].copy_from_slice(&instance.to_ne_bytes());
        room[4..HEAD].copy_from_slice(&(form << LENGTH_BITS | length).to_ne_bytes());
        room[HEAD..HEAD + record.len()].copy_from_slice(record);
        *self.queued = queued.to_ne_bytes();
        true
    }
}

/// A record that a family staged (NX-28).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Staged<'a> {
    /// The instance's number in its family; `None` for the family.
    pub instance: Option<u32>,
    /// Its form.
    pub form: u32,
    /// Its bytes.
    pub record: &'a [u8],
}

impl Family<'_> {
    /// Empties the family's staging queue, whose records are published.
    pub(super) fn empty_queue(&mut self) {
        *self.queue.queued = [0; 4];
    }

    /// The records in the family's staging queue, in the order they were staged.
    pub fn staged(&self) -> impl Iterator<Item = Staged<'_>> {
        let queued = u32::from_ne_bytes(*self.queue.queued) as usize;
        let mut rest = self.queue.bytes.get(..queued).unwrap_or_default();
        core::iter::from_fn(move || {
            let (&[instance, head], _) = rest.as_chunks::<4>().0.split_first_chunk()?;
            let head = u32::from_ne_bytes(head);
            let length = (head & LARGEST_RECORD) as usize;
            let record = rest.get(HEAD..HEAD + length)?;
            rest = &rest[HEAD + length.next_multiple_of(ALIGNMENT)..];
            Some(Staged {
                instance: Some(u32::from_ne_bytes(instance))
                    .filter(|&number| number != NO_INSTANCE),
                form: head >> LENGTH_BITS,
                record,
            })
        })
    }
}
