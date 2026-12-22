//! The calls that run and their own variables (specification 44 §7.3, "References to a call's own
//! variables"): the record a call links into [`Cx::frame`], the numbers of its variables' bytes,
//! and the search for a variable by its address, when a reference is taken, and by its number, when
//! one is used.

use core::ptr;

use crate::{Cx, Fault, Frame, Plain, RefValue, AREA_CALL};

/// The numbers that share a generation, which the variables of one call never cross: a reference
/// holds the lower 48 bits of the count, the upper 16 of them as its generation and the lower 32 as
/// its offset.
const SPAN: u64 = 1 << 32;

/// Memory on the task's stack whose bytes have numbers, one each, in a row.
///
/// The numbers are kept as a reference holds them, so that a chip compares 32-bit values, and the
/// record has the alignment of the [`Frame`] it begins with on every target.
#[repr(C)]
#[derive(Clone, Copy)]
struct Numbered {
    base: *const u8,
    bytes: u32,
    /// The lower 32 bits of the first byte's number.
    offset: u32,
    /// The upper 16 bits of every number of this memory; `None` for memory without numbers, which
    /// no search finds.
    generation: Option<u16>,
}

impl Numbered {
    /// The memory of `value`, with the next numbers of `cx`: one for each byte and one for the end,
    /// which is the number of a variable of no bytes that lies there. They share a generation, so
    /// that an offset counted on from one of them stays the number of the byte it reaches (`p[i]`).
    fn take<V: Plain>(cx: &mut Cx, value: &V) -> Self {
        let bytes = u32::try_from(size_of::<V>()).unwrap_or(u32::MAX);
        let numbers = u64::from(bytes) + 1;
        let mut first = cx.next_number;
        if first % SPAN + numbers > SPAN {
            first = (first / SPAN + 1).wrapping_mul(SPAN);
        }
        cx.next_number = first.wrapping_add(numbers);
        // A reference holds the lower 48 bits of the count.
        let [o0, o1, o2, o3, g0, g1, ..] = first.to_le_bytes();
        Self {
            base: ptr::from_ref(value).cast(),
            bytes,
            offset: u32::from_le_bytes([o0, o1, o2, o3]),
            generation: Some(u16::from_le_bytes([g0, g1])),
        }
    }

    /// The memory at `base`, which nothing refers into.
    const fn without_numbers(base: *const u8) -> Self {
        Self {
            base,
            bytes: 0,
            offset: 0,
            generation: None,
        }
    }

    /// The number of the byte at `address`, as a reference's generation and offset, when this
    /// memory has numbers and holds the `extent` bytes from there.
    fn number(self, address: usize, extent: usize) -> Option<(u16, u32)> {
        let generation = self.generation?;
        let skipped = u32::try_from(address.checked_sub(self.base.addr())?).ok()?;
        self.holds(skipped, extent)
            .then(|| (generation, self.offset + skipped))
    }

    /// The address of the byte that has the number of `generation` and `offset`, when this memory
    /// holds the `size` bytes from there.
    fn address(self, generation: u16, offset: u32, size: usize) -> Option<*mut u8> {
        if self.generation != Some(generation) {
            return None;
        }
        let skipped = offset.checked_sub(self.offset)?;
        self.holds(skipped, size)
            .then(|| self.base.cast_mut().wrapping_add(skipped as usize))
    }

    fn holds(self, skipped: u32, extent: usize) -> bool {
        u32::try_from(extent)
            .ok()
            .and_then(|extent| skipped.checked_add(extent))
            .is_some_and(|end| end <= self.bytes)
    }
}

/// The record of a running call: the [`Frame`] that a kernel reads at a stop of a debug image
/// (specification 44 §8.2, §13.2), and after it what this module alone reads.
#[repr(C)]
#[derive(Clone, Copy)]
struct Call {
    frame: Frame,
    /// The call's own variables, which `frame.locals` names too.
    own: Numbered,
    /// What a Rust POU lends the call it makes ([`lend`]), the last value first; null without any.
    lent: *const Lent,
}

/// A value on a Rust POU's stack that the Structured Text it calls takes by reference.
struct Lent {
    value: Numbered,
    next: *const Lent,
}

impl Call {
    /// What a value is lent on where no call has a record, in a release image.
    const NONE: Self = Self {
        frame: Frame {
            caller: ptr::null(),
            pou: 0,
            call_stmt: 0,
            locals: ptr::null(),
            instance: ptr::null(),
        },
        own: Numbered::without_numbers(ptr::null()),
        lent: ptr::null(),
    };

    /// The record of a call that `cx`'s statement makes of `pou` on `instance`, with its own
    /// variables in `own`.
    fn new(cx: &Cx, pou: u32, instance: *const u8, own: Numbered) -> Self {
        Self {
            frame: Frame {
                caller: cx.frame,
                pou,
                call_stmt: cx.stmt,
                locals: own.base,
                instance,
            },
            own,
            lent: ptr::null(),
        }
    }

    /// Runs `body` with this record as the innermost of the calls that run.
    fn linked<T>(&self, cx: &mut Cx, body: impl FnOnce(&mut Cx) -> T) -> T {
        let outer = cx.frame;
        cx.frame = ptr::from_ref(self).cast();
        let result = body(cx);
        cx.frame = outer;
        result
    }

    /// Runs `body` as the call this is the record of. The statement that made the call is the
    /// running one again once it returns.
    fn run<T>(
        &self,
        cx: &mut Cx,
        body: impl FnOnce(&mut Cx) -> Result<T, Fault>,
    ) -> Result<T, Fault> {
        let result = self.linked(cx, body);
        cx.stmt = self.frame.call_stmt;
        result
    }

    /// The call's own variables, then what is lent to the calls it makes.
    #[allow(unsafe_code)]
    fn memory(&self) -> impl Iterator<Item = Numbered> {
        let mut lent = self.lent;
        core::iter::once(self.own).chain(core::iter::from_fn(move || {
            // SAFETY: `lent` is null or a `Lent` on the stack of a `lend` that has not returned:
            // `lend` alone writes one into a record, and links that record only while it runs, so a
            // record that a chain reaches holds no `Lent` of a `lend` that has returned.
            let value = unsafe { lent.as_ref() }?;
            lent = value.next;
            Some(value.value)
        }))
    }
}

/// Runs `body`, the body of the POU `pou` on `instance`, null for a function, with its frame
/// variables at `locals`, null for a POU without any (specification 44 §13.2): the kernel finds the
/// call's record in [`Cx::frame`] until the call returns, with a fault too. Nothing refers to its
/// variables: a call that something refers into is [`call_with_own`].
///
/// # Errors
///
/// The fault of `body`.
#[inline]
pub fn call<T>(
    cx: &mut Cx,
    pou: u32,
    instance: *const u8,
    locals: *const u8,
    body: impl FnOnce(&mut Cx) -> Result<T, Fault>,
) -> Result<T, Fault> {
    Call::new(cx, pou, instance, Numbered::without_numbers(locals)).run(cx, body)
}

/// Runs `body` as [`call`] does, for a call whose own variables `own` something refers to
/// (specification 44 §7.3): each byte of them takes a number, counted by [`Cx::next_number`], and
/// until the call returns a reference to one of them is taken, and reaches it, by that number.
///
/// # Errors
///
/// The fault of `body`.
#[inline]
pub fn call_with_own<V: Plain, T>(
    cx: &mut Cx,
    pou: u32,
    instance: *const u8,
    own: &V,
    body: impl FnOnce(&mut Cx) -> Result<T, Fault>,
) -> Result<T, Fault> {
    let own = Numbered::take(cx, own);
    Call::new(cx, pou, instance, own).run(cx, body)
}

/// Runs `call`, a call of Structured Text by a Rust POU that takes `value`, which lies on the Rust
/// POU's stack, by reference (specification 44 §7.3; specification 48 RU-29, RU-39): the value's
/// bytes have numbers until the call returns, as a call's own variables have.
///
/// The record it links stands for the innermost call's and holds the same [`Frame`], so a debugger
/// sees the calls that run and no other.
#[inline]
pub fn lend<V: Plain, T>(cx: &mut Cx, value: &V, call: impl FnOnce(&mut Cx) -> T) -> T {
    let innermost = running(cx).next().copied().unwrap_or(Call::NONE);
    let lent = Lent {
        value: Numbered::take(cx, value),
        next: innermost.lent,
    };
    let record = Call {
        lent: ptr::from_ref(&lent),
        ..innermost
    };
    record.linked(cx, call)
}

/// The records of the calls that run, the innermost first.
#[allow(unsafe_code)]
fn running(cx: &Cx) -> impl Iterator<Item = &Call> {
    let mut next = cx.frame.cast::<Call>();
    core::iter::from_fn(move || {
        // SAFETY: `next` is null or a `Call` on the stack of a `call`, a `call_with_own` or a
        // `lend` that has not returned. In a module `Call::linked` alone writes `Cx::frame`, with a
        // pointer to the whole of a record that outlives the body it runs, and it puts the outer
        // pointer back before it returns; a record's `caller` is the pointer that was there when
        // its call began. The kernel starts every entry with null, and a clone of the context, as a
        // Rust POU's call gets (specification 48 RU-11), lives within the call it was made in.
        let call = unsafe { next.as_ref() }?;
        next = call.frame.caller.cast();
        Some(call)
    })
}

/// A reference of `kind` to the `extent` bytes at `address`, when a call that runs owns them or a
/// Rust POU lends them to one.
pub(super) fn refer(cx: &Cx, address: usize, extent: usize, kind: u8) -> Option<RefValue> {
    let (generation, offset) = running(cx)
        .flat_map(Call::memory)
        .find_map(|memory| memory.number(address, extent))?;
    Some(RefValue {
        area: AREA_CALL,
        kind,
        generation,
        offset,
        extent: u32::try_from(extent).unwrap_or(u32::MAX),
        position: 0,
    })
}

/// The address `reference` names, one that [`refer`] gave or that counts on from one, with `size`
/// bytes there; `None` once the call that owns them has ended. Every record is looked at: a caller
/// has higher numbers than the call it makes when the count started again between them.
pub(super) fn target(cx: &Cx, reference: &RefValue, size: usize) -> Option<*mut u8> {
    running(cx)
        .flat_map(Call::memory)
        .find_map(|memory| memory.address(reference.generation, reference.offset, size))
}
