//! The library area (specification 44 NX-23): for each block family its state block, its staging
//! queue (NX-28) and the kernel's records of it.

use alloc::boxed::Box;
use alloc::vec;

use trust_plc_abi::library::NO_INSTANCE;

use crate::error::RuntimeError;
use crate::native::image::{
    FamilyParts, FamilyRecord, Image, InstanceRecord, FAMILY_RECORD_BYTES, LARGEST_RECORD,
};
use crate::native::values::damaged;

/// Each part of the area lies at a multiple of 8, the largest alignment of a family's records.
const ALIGNMENT: usize = 8;

/// Where the first byte of `bytes` that lies at a multiple of 8 is: an allocator puts bytes anywhere.
pub(super) fn first_aligned(bytes: &[u8]) -> usize {
    bytes.as_ptr().align_offset(ALIGNMENT)
}

/// The part of the library area that is one family's, zeroed before the program's first cycle: an
/// allocation of its own, which goes with a call of the family's operation, so that nothing else
/// reaches it until the call has returned (NX-27, NX-33).
pub struct FamilyMemory {
    /// The family's index in `FAMILIES`.
    index: u32,
    record: FamilyRecord,
    /// The state block, the queue and the kernel's records, each at a multiple of 8 from `start`.
    bytes: Box<[u8]>,
    start: usize,
    state_bytes: usize,
    /// Where the queue and the kernel's records begin, after `start`.
    queue: usize,
    kernel: usize,
}

impl FamilyMemory {
    /// The memory of the family `index` of `image`, an admitted one, with each instance's kind, and
    /// none that continues another.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::InvalidBundle`] for a family that the image does not have.
    pub fn new(image: &Image<'_>, index: u32) -> Result<Self, RuntimeError> {
        let unread = |_| damaged("family table");
        let (record, parts) = image.family(index).map_err(unread)?;
        let mut memory = Self::zeroed(index, record, &parts);
        let instances = image.table::<InstanceRecord>().map_err(unread)?;
        let kinds = memory.family().kinds;
        for (number, kind) in (record.first_instance..).zip(kinds) {
            let instance = instances
                .get(number)
                .ok_or_else(|| damaged("instance table"))?;
            *kind = instance.kind.to_ne_bytes();
        }
        memory.start_again();
        Ok(memory)
    }

    /// Puts the memory into its state before the program's first cycle: the family's state is zero,
    /// nothing is staged, and no instance continues another.
    pub(super) fn start_again(&mut self) {
        let mut family = self.family();
        family.state.fill(0);
        family.empty_queue();
        family.continues.fill(NO_INSTANCE.to_ne_bytes());
    }

    /// The memory of the family `index` with the layout `parts`, all zeros.
    fn zeroed(index: u32, record: FamilyRecord, parts: &FamilyParts) -> Self {
        let place = |offset: u32| (offset - parts.state.start) as usize;
        let len = place(parts.kernel.end) + ALIGNMENT - 1;
        let bytes = vec![0; len].into_boxed_slice();
        Self {
            index,
            record,
            start: first_aligned(&bytes),
            bytes,
            state_bytes: place(parts.state.end),
            queue: place(parts.queue.start),
            kernel: place(parts.kernel.start),
        }
    }

    /// Test support only: the memory of a family without an instance, a state or a queue.
    #[cfg(any(test, feature = "test-support"))]
    pub(super) fn without_instances(index: u32) -> Self {
        let parts = FamilyParts {
            state: 0..0,
            queue: 0..0,
            kernel: 0..FAMILY_RECORD_BYTES,
        };
        Self::zeroed(index, FamilyRecord::default(), &parts)
    }

    /// Takes over the state of `running`, this family's memory in the running program, whose records
    /// have the same layout: the shared record, and for each instance the record of the one that it
    /// continues (NX-29).
    pub(super) fn copy_state(&mut self, running: &mut Self) {
        let [shared, each] = [self.record.shared_bytes, self.record.instance_bytes]
            .map(|bytes| bytes.next_multiple_of(self.record.alignment) as usize);
        let (new, old) = (self.family(), running.family());
        new.state[..shared].copy_from_slice(&old.state[..shared]);
        for (number, from) in new.continues.iter().enumerate() {
            let from = u32::from_ne_bytes(*from);
            if from != NO_INSTANCE {
                let [to, from] = [number, from as usize].map(|number| shared + number * each);
                new.state[to..to + each].copy_from_slice(&old.state[from..from + each]);
            }
        }
    }

    /// The family's index in `FAMILIES`.
    pub(super) fn index(&self) -> u32 {
        self.index
    }

    /// The family with its memory.
    pub fn family(&mut self) -> Family<'_> {
        let (state, rest) = self.bytes[self.start..].split_at_mut(self.queue);
        let (queue, kernel) = rest.split_at_mut(self.kernel - self.queue);
        let kernel = kernel.as_chunks_mut().0;
        let (own, instances) = kernel.split_at_mut(FAMILY_RECORD_BYTES as usize / size_of::<u32>());
        let (queued, mark) = own.split_at_mut(1);
        let count = self.record.instances as usize;
        let (kinds, continues) = instances.split_at_mut(count);
        Family {
            index: self.index,
            record: self.record,
            state: &mut state[..self.state_bytes],
            queue: Queue {
                bytes: &mut queue[..self.record.queue_bytes as usize],
                queued: &mut queued[0],
                mark: &mut mark[0],
            },
            previous: None,
            kinds,
            continues: &mut continues[..count],
        }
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
    /// While the family converts it, the running program's state block of the family, with its version
    /// (NX-29).
    pub(super) previous: Option<(&'a [u8], u32)>,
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
    /// How many of them they took before the preparation of an online change (NX-29).
    mark: &'a mut [u8; 4],
}

/// The bytes before each record.
const HEAD: usize = 8;

/// The bits of the length in a record's head, below its form.
const LENGTH_BITS: u32 = LARGEST_RECORD.count_ones();

impl Queue<'_> {
    /// Notes how far the queue is filled, for [`Self::back_to_mark`].
    pub(super) fn mark(&mut self) {
        *self.mark = *self.queued;
    }

    /// Drops what was staged since [`Self::mark`].
    pub(super) fn back_to_mark(&mut self) {
        *self.queued = *self.mark;
    }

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

impl<'a> Family<'a> {
    /// The family for its lifecycle's Convert, which reads `previous`: the running program's state block
    /// of the family, with its version.
    pub(super) fn converting(mut self, previous: (&'a [u8], u32)) -> Self {
        self.previous = Some(previous);
        self
    }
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
