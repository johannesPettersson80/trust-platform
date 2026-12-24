//! What an entry of library code works with (specification 44 §8.11, NX-25; specification 48 §4.5):
//! the kernel's call, its pointers turned into borrows that end with the call. The SDK gives them on
//! to the library's code, which therefore holds no `unsafe` (specification 52 RC-22).

use core::marker::PhantomData;
use core::mem::{align_of, size_of, MaybeUninit};
use core::ops::Deref;
use core::ptr::NonNull;

use super::kernel_calls;
use crate::library::{result, Buffer, LibApi, LibCx, NO_INSTANCE};
use crate::{Fault, FaultCode, FaultRecord, Plain, State, INTERFACE_VERSION};

/// An instance of the family that a call is for. Only the call gives it ([`Facts::instances`]), so
/// that it always names one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Id(u32);

impl Id {
    /// Its number in the order of specification 44 NX-24, for as long as the program runs. A record
    /// can keep it, and [`Facts::instance`] gives the instance back.
    #[must_use]
    pub const fn number(self) -> u32 {
        self.0
    }
}

/// The records of a family (specification 44 NX-23): the one that its instances share, and one for
/// each instance.
pub struct Records<'c, S, I> {
    /// The state block: aligned for both types and as long as the shared record and `count` records
    /// of instances.
    block: NonNull<u8>,
    /// The instances, at least 1.
    count: u32,
    lent: PhantomData<(&'c S, &'c I)>,
}

impl<'c, S: State, I: State> Records<'c, S, I> {
    /// The alignment of the block: the larger of the two types'.
    const ALIGN: usize = if align_of::<S>() > align_of::<I>() {
        align_of::<S>()
    } else {
        align_of::<I>()
    };
    /// Where the first instance's record lies: the shared record's bytes, rounded up.
    const FIRST: usize = size_of::<S>().next_multiple_of(Self::ALIGN);
    /// The bytes from one instance's record to the next one's, rounded up as well.
    const STEP: usize = size_of::<I>().next_multiple_of(Self::ALIGN);

    /// The records in `block`, the state block of a program of any number of instances; `None` when
    /// its length or its place is not one of a block of these types.
    #[must_use]
    pub fn of(block: &'c [u8]) -> Option<Self> {
        let records = block.len().checked_sub(Self::FIRST)?;
        // Records without bytes all lie in one place, so one instance stands for them all.
        let count = records.checked_div(Self::STEP).unwrap_or(1);
        let block = NonNull::from(block).cast();
        let aligned = block.cast::<S>().is_aligned() && block.cast::<I>().is_aligned();
        if count == 0 || records != count * Self::STEP || !aligned {
            return None;
        }
        Some(Self {
            block,
            count: u32::try_from(count).ok()?,
            lent: PhantomData,
        })
    }

    /// The record that the instances share.
    #[must_use]
    #[inline]
    #[allow(unsafe_code)]
    pub fn shared(&self) -> &S {
        // SAFETY: `of` found the block aligned for `S` and long enough for it, its bytes stay
        // borrowed for `'c`, and any bytes are a value of a `State` type.
        unsafe { self.block.cast().as_ref() }
    }

    /// The record of an instance.
    #[must_use]
    #[inline]
    #[allow(unsafe_code)]
    pub fn record(&self, id: Id) -> &I {
        // SAFETY: `place` gives the place of an instance's record in the block; the rest as in
        // `shared`.
        unsafe { self.place(id).as_ref() }
    }

    /// Where the record of an instance lies: always in the block, whatever call gave the instance.
    #[inline]
    #[allow(unsafe_code)]
    fn place(&self, id: Id) -> NonNull<I> {
        let number = id.0.min(self.count - 1) as usize;
        // SAFETY: `of` found `count` records of `STEP` bytes from `FIRST` on in the block, so that
        // the place of any of them lies inside it.
        unsafe { self.block.add(Self::FIRST + number * Self::STEP) }.cast()
    }
}

/// The records of the running program, which Convert reads (specification 44 NX-29). Its instances
/// have numbers of their own, so that no [`Id`] of the call names one:
///
/// ```compile_fail,E0308
/// use trust_plc_abi::module::library::{Id, Previous};
/// fn sent(previous: &Previous<'_, (), u32>, id: Id) -> Option<u32> {
///     previous.record(id).copied()
/// }
/// ```
pub struct Previous<'c, S, I>(Records<'c, S, I>);

impl<'c, S: State, I: State> Previous<'c, S, I> {
    /// The records in `block`, as [`Records::of`] finds them.
    #[must_use]
    pub fn of(block: &'c [u8]) -> Option<Self> {
        Records::of(block).map(Self)
    }

    /// The record that its instances shared.
    #[must_use]
    pub fn shared(&self) -> &S {
        self.0.shared()
    }

    /// The record of its instance `number`, which [`Kernel::continues`] gives, or none for a number
    /// that no instance has; records without bytes are all the same one.
    #[must_use]
    pub fn record(&self, number: u32) -> Option<&I> {
        let one = size_of::<I>() == 0;
        (one || number < self.0.count).then(|| self.0.record(Id(number)))
    }
}

/// The records of a family for a call that may write them. It lends one record at a time to write,
/// and none beside it.
///
/// ```compile_fail,E0499
/// use trust_plc_abi::module::library::{Id, RecordsMut};
/// fn swap(records: &mut RecordsMut<'_, (), [u32; 4]>, a: Id, b: Id) {
///     let (first, second) = (records.record_mut(a), records.record_mut(b));
///     core::mem::swap(first, second);
/// }
/// ```
///
/// ```compile_fail,E0502
/// use trust_plc_abi::module::library::{Id, RecordsMut};
/// fn copy(records: &mut RecordsMut<'_, u32, u32>, a: Id, b: Id) {
///     let shared = records.shared();
///     *records.record_mut(a) = 1;
///     *records.record_mut(b) = *shared;
/// }
/// ```
pub struct RecordsMut<'c, S, I> {
    records: Records<'c, S, I>,
    lent: PhantomData<(&'c mut S, &'c mut I)>,
}

impl<'c, S: State, I: State> RecordsMut<'c, S, I> {
    /// The records in `block`, as [`Records::of`] finds them.
    #[must_use]
    pub fn of(block: &'c mut [u8]) -> Option<Self> {
        let count = Records::<S, I>::of(block)?.count;
        // The records are written through this pointer, so it comes from the mutable borrow.
        let block = NonNull::from(block).cast();
        Some(Self {
            records: Records {
                block,
                count,
                lent: PhantomData,
            },
            lent: PhantomData,
        })
    }

    /// The records for a call that may only read them.
    #[must_use]
    pub fn to_read(self) -> Records<'c, S, I> {
        self.records
    }

    /// The record that the instances share, to write.
    #[must_use]
    #[inline]
    #[allow(unsafe_code)]
    pub fn shared_mut(&mut self) -> &mut S {
        // SAFETY: as in `Records::shared`; `of` borrowed the block mutably for `'c`, and the borrow
        // of `self` keeps every other record from being lent beside this one.
        unsafe { self.records.block.cast().as_mut() }
    }

    /// The record of an instance, to write.
    #[must_use]
    #[inline]
    #[allow(unsafe_code)]
    pub fn record_mut(&mut self, id: Id) -> &mut I {
        // SAFETY: as in `Records::record` and `shared_mut`.
        unsafe { self.records.place(id).as_mut() }
    }
}

impl<'c, S, I> Deref for RecordsMut<'c, S, I> {
    type Target = Records<'c, S, I>;

    fn deref(&self) -> &Records<'c, S, I> {
        &self.records
    }
}

/// What the kernel says about a call (specification 44 NX-25).
#[derive(Clone, Copy, Debug)]
pub struct Facts<'c> {
    /// Why the kernel calls: the exchange's bits, the operation's reasons or the lifecycle's
    /// transition ([`crate::library`]).
    pub call: u32,
    /// The kind of each instance, by the instance's number.
    kinds: &'c [u32],
    /// The lifecycle's Retire: the instance it retires; none otherwise.
    pub retired: Option<Id>,
    /// The runtime's monotonic clock of real time when the call began, in nanoseconds.
    pub now_ns: i64,
    /// The exchange: the logical time of its cycle, in nanoseconds; 0 otherwise.
    pub logical_ns: i64,
    /// Convert: the running program's state block of the family; empty otherwise.
    pub previous: &'c [u8],
    /// Convert: that block's version; 0 otherwise.
    pub previous_version: u32,
}

impl Facts<'_> {
    /// The family's instances, in their order (specification 44 NX-24).
    pub fn instances(&self) -> impl ExactSizeIterator<Item = Id> + Clone + use<> {
        (0..length(self.kinds.len())).map(Id)
    }

    /// The instance `number`, or none for a number that no instance has.
    #[must_use]
    pub fn instance(&self, number: u32) -> Option<Id> {
        (number < length(self.kinds.len())).then_some(Id(number))
    }

    /// The number of an instance's kind, from 0.
    #[must_use]
    #[inline]
    pub fn kind(&self, id: Id) -> u32 {
        self.kinds.get(id.0 as usize).copied().unwrap_or(u32::MAX)
    }
}

/// Why the variable that an in-out member's reference names is no buffer (specification 44 NX-26). A
/// block shows it as its result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BufferError {
    /// The reference is `NULL`.
    Null,
    /// The reference names no variable.
    NoVariable,
    /// The reference carries another generation than this program's references.
    OtherGeneration,
    /// The variable lies in an area whose variables keep no value between the scans, as a
    /// `VAR_TEMP` does.
    NotKept,
    /// The variable's extent does not lie inside its area.
    OutsideArea,
}

/// The kernel for one call of library code: its functions (specification 44 NX-25) and what the call
/// leaves for it.
///
/// The kernel checks every call. One that only faulty library code makes does nothing and gives an
/// error, and the kernel ends the entry's call with the fault of the first of them, whatever the
/// entry returns (specification 44 NX-32).
pub struct Kernel<'c> {
    cx: &'c mut LibCx,
    api: &'c LibApi,
}

impl Kernel<'_> {
    /// What `load` makes of a member, whose area type is `A`.
    ///
    /// # Errors
    ///
    /// Misuse: a member that the instance does not have, or that is no `A`.
    #[allow(unsafe_code)]
    pub fn read<A: Plain, T>(
        &mut self,
        id: Id,
        member: u32,
        load: impl FnOnce(&A) -> T,
    ) -> Result<T, Fault> {
        let mut area = MaybeUninit::<A>::uninit();
        // SAFETY: the pointer is to the area, which takes the zeros in its place, the bytes between
        // its fields too: the kernel is lent bytes that all hold a value.
        unsafe { area.as_mut_ptr().write_bytes(0, 1) };
        let answer = kernel_calls::read_member(
            self.api,
            self.cx,
            id.0,
            member,
            area.as_mut_ptr().cast(),
            length(size_of::<A>()),
        );
        done(answer)?;
        // SAFETY: the area holds the zeros it started with or the bytes that the kernel wrote, and
        // every bit pattern is a value of a `Plain` type.
        Ok(load(unsafe { area.assume_init_ref() }))
    }

    /// Writes a member, whose area type is `A`, with what `store` puts into an area of zeros. Bytes
    /// that belong to no field stay 0, so that a value written again changes nothing.
    ///
    /// # Errors
    ///
    /// Misuse: a member that the instance does not have, that is no `A`, or that library code does not
    /// write.
    #[allow(unsafe_code)]
    pub fn write<A: Plain>(
        &mut self,
        id: Id,
        member: u32,
        store: impl FnOnce(&A),
    ) -> Result<(), Fault> {
        let mut area = MaybeUninit::<A>::uninit();
        // SAFETY: the pointer is to the area, which takes the zeros in its place, the bytes between
        // its fields too, and zeros are a value of a `Plain` type.
        store(unsafe {
            area.as_mut_ptr().write_bytes(0, 1);
            area.assume_init_ref()
        });
        done(kernel_calls::write_member(
            self.api,
            self.cx,
            id.0,
            member,
            area.as_ptr().cast(),
            length(size_of::<A>()),
        ))
    }

    /// The buffer that an in-out member names, or why its reference names none.
    ///
    /// # Errors
    ///
    /// Misuse: a member that the instance does not have, or that is no in-out array of bytes.
    pub fn buffer(&mut self, id: Id, member: u32) -> Result<Result<Buffer, BufferError>, Fault> {
        let mut buffer = Buffer::default();
        let answer = kernel_calls::buffer(self.api, self.cx, id.0, member, &mut buffer);
        let error = match answer {
            result::DONE => return Ok(Ok(buffer)),
            result::BUFFER_NULL => BufferError::Null,
            result::BUFFER_NO_VARIABLE => BufferError::NoVariable,
            result::BUFFER_GENERATION => BufferError::OtherGeneration,
            result::BUFFER_NOT_KEPT => BufferError::NotKept,
            result::BUFFER_OUTSIDE => BufferError::OutsideArea,
            _ => return Err(misused()),
        };
        Ok(Err(error))
    }

    /// Reads the bytes of `buffer` from `offset` on into `out`.
    ///
    /// # Errors
    ///
    /// Misuse: a buffer of another call, or bytes past its end.
    pub fn buffer_read(
        &mut self,
        buffer: &Buffer,
        offset: u32,
        out: &mut [u8],
    ) -> Result<(), Fault> {
        let len = length(out.len());
        done(kernel_calls::read_buffer(
            self.api, self.cx, buffer, offset, out, len,
        ))
    }

    /// Writes `bytes` into `buffer` from `offset` on.
    ///
    /// # Errors
    ///
    /// Misuse: a buffer of another call, or bytes past its end.
    pub fn buffer_write(
        &mut self,
        buffer: &Buffer,
        offset: u32,
        bytes: &[u8],
    ) -> Result<(), Fault> {
        let len = length(bytes.len());
        done(kernel_calls::write_buffer(
            self.api, self.cx, buffer, offset, bytes, len,
        ))
    }

    /// Stages a record of an instance, or of the family for `None`, in one of the forms of
    /// [`crate::library::form`].
    ///
    /// # Errors
    ///
    /// Misuse: a form that the call may not stage, or a record that its form or the queue does not
    /// take.
    pub fn stage(&mut self, id: Option<Id>, form: u32, record: &[u8]) -> Result<(), Fault> {
        let instance = id.map_or(NO_INSTANCE, Id::number);
        let len = length(record.len());
        done(kernel_calls::stage(
            self.api, self.cx, instance, form, record, len,
        ))
    }

    /// The number of the running program's instance that an instance continues after an online
    /// change, or none.
    ///
    /// # Errors
    ///
    /// Misuse: a call that may not ask for it.
    pub fn continues(&mut self, id: Id) -> Result<Option<u32>, Fault> {
        let mut number = 0;
        match kernel_calls::continues(self.api, self.cx, id.0, &mut number) {
            result::DONE => Ok(Some(number)),
            result::NONE => Ok(None),
            _ => Err(misused()),
        }
    }

    /// The operation: it runs again at `time_ns` of the runtime's monotonic clock, or earlier for
    /// another reason. Of the times that one call names, the earliest holds.
    pub fn run_at(&mut self, time_ns: i64) {
        self.cx.deadline_ns = self.cx.deadline_ns.min(time_ns);
    }

    /// The operation: it has work left that it can do at once.
    pub fn more(&mut self) {
        self.cx.more = 1;
    }

    /// The exchange: it gave the operation work.
    pub fn wake(&mut self) {
        self.cx.wake = 1;
    }

    /// The fault `code` for the call to end with, as its record describes it to the user: the
    /// instance that it concerns, if it concerns one, and three numbers of detail. A call has one
    /// record, which holds the last fault made.
    #[cold]
    #[must_use = "the call ends with the fault that it makes"]
    pub fn fault(&mut self, code: FaultCode, id: Option<Id>, detail: [i64; 3]) -> Fault {
        let instance = id.map_or(NO_INSTANCE, Id::number);
        self.cx.fault = fault_record(code as u32, instance, detail);
        Fault::new(code)
    }
}

/// A call of library code: what the kernel says about it, the family's records, and the kernel.
/// They are apart, so that a call of the kernel can take the bytes of a record without a copy.
pub struct Call<'c, S, I> {
    /// What the kernel says about the call.
    pub facts: Facts<'c>,
    /// The family's records.
    pub records: RecordsMut<'c, S, I>,
    /// The kernel.
    pub kernel: Kernel<'c>,
}

/// An empty state block, aligned as every state block is.
#[repr(align(8))]
struct Empty([u8; 0]);

/// Runs the body of an entry of library code: checks the kernel's interface version and that the
/// state block is one of these records, hands the body the call, and returns 0 or the code of the
/// fault that the body ended with (specification 44 NX-25, NX-32).
///
/// The context is the kernel's raw pointer, as the entry receives it: the generated entry is the only
/// caller, and making this function `unsafe` would put `unsafe` into generated code. Nothing of the
/// call can be kept past it:
///
/// ```compile_fail,E0521
/// # use trust_plc_abi::library::LibCx;
/// fn entry(cx: *mut LibCx) {
///     let mut kept = None;
///     trust_plc_abi::module::library::run::<u32, u32>(cx, |call| {
///         kept = Some(call.records);
///         Ok(())
///     });
/// }
/// ```
#[allow(unsafe_code, clippy::not_unsafe_ptr_arg_deref)]
pub fn run<S: State, I: State>(
    cx: *mut LibCx,
    body: impl for<'c> FnOnce(Call<'c, S, I>) -> Result<(), Fault>,
) -> u32 {
    if cx.is_null() {
        return FaultCode::ModuleInternal as u32;
    }
    // SAFETY: the kernel calls an entry with its own context, valid and used by nothing else until
    // the entry returns.
    let cx = unsafe { &mut *cx };
    let internal = |cx: &mut LibCx, detail| {
        cx.fault = fault_record(FaultCode::ModuleInternal as u32, NO_INSTANCE, detail);
        FaultCode::ModuleInternal as u32
    };
    if cx.version != INTERFACE_VERSION {
        let detail = [i64::from(cx.version), i64::from(INTERFACE_VERSION), 0];
        return internal(cx, detail);
    }
    let (state, kinds, previous) = (cx.state, cx.kinds, cx.previous);
    // SAFETY: the kernel gives a call of library code its family's state block, the kinds of its
    // instances and, for Convert, the state block of the running program, each with its length, and
    // writes none of them until the call returns; the state block it lends to nothing else.
    let (state, kinds, previous, api): (_, _, &[u8], _) = unsafe {
        (
            core::slice::from_raw_parts_mut(state.base, state.len as usize),
            core::slice::from_raw_parts(kinds, cx.instances as usize),
            // An empty block may lie nowhere, which a slice may not.
            match previous.len {
                0 => &Empty([]).0,
                len => core::slice::from_raw_parts(previous.base, len as usize),
            },
            &*cx.api,
        )
    };
    let records = RecordsMut::of(state)
        .filter(|records| size_of::<I>() == 0 || records.count == cx.instances);
    let Some(records) = records else {
        let detail = [i64::from(cx.state.len), i64::from(cx.instances), 0];
        return internal(cx, detail);
    };
    let facts = Facts {
        call: cx.call,
        kinds,
        retired: (cx.instance < cx.instances).then_some(Id(cx.instance)),
        now_ns: cx.now_ns,
        logical_ns: cx.logical_ns,
        previous,
        previous_version: cx.previous_version,
    };
    let ended = body(Call {
        facts,
        records,
        kernel: Kernel { cx, api },
    });
    let Err(fault) = ended else {
        return 0;
    };
    // The record of another fault, or none, does not describe the one that ended the call.
    if cx.fault.code != fault.raw() {
        cx.fault = fault_record(fault.raw(), NO_INSTANCE, [0; 3]);
    }
    fault.raw()
}

/// The record of a fault of library code, which names an instance in the place of a statement.
fn fault_record(code: u32, instance: u32, detail: [i64; 3]) -> FaultRecord {
    FaultRecord {
        code,
        stmt: instance,
        detail,
    }
}

/// The length `len` as the kernel's functions take it. A longer one is no member's and passes every
/// buffer and queue.
fn length(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

/// Whether the kernel did what it was called for.
fn done(answer: u32) -> Result<(), Fault> {
    if answer == result::DONE {
        Ok(())
    } else {
        Err(misused())
    }
}

/// The error of a call that only faulty library code makes. The kernel, which has noted the call,
/// reports it with its function and argument (specification 44 NX-32).
#[cold]
fn misused() -> Fault {
    Fault::new(FaultCode::ModuleInternal)
}

#[cfg(test)]
#[path = "library_tests.rs"]
mod tests;
