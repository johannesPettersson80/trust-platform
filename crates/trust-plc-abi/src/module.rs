//! What a module's generated code calls: the start of an entry point, the typed views of its areas,
//! the statement hook and the faults (specification 44 §6.5, §8.3, §8.4, §13.2).

mod calls;
mod kernel_calls;
pub mod library;

use core::marker::PhantomData;

pub use calls::{call, call_with_own, lend};

use crate::{
    Area, Cx, Fault, FaultCode, FaultRecord, Plain, RefValue, StrView, WStrView, AREA_CALL,
    AREA_COUNT, INTERFACE_VERSION,
};

/// The generation of every reference a compiled program takes to a variable in an area: 1, until an
/// online change gives an installation a generation of its own (specification 44 §7.3, §12,
/// milestone M3).
pub const GENERATION: u16 = 1;

/// The areas of one entry call. Their views live as long as the call: the kernel keeps the areas
/// in place and writes none of them until the call returns.
pub struct Areas<'s> {
    areas: [Area; AREA_COUNT],
    scope: PhantomData<&'s ()>,
}

impl<'s> Areas<'s> {
    /// The view of area `id` as `T`, the area type the generated code declares for it.
    ///
    /// # Errors
    ///
    /// [`FaultCode::ModuleInternal`] when no area has the id, or the area is shorter than `T` or
    /// not aligned for it, which a kernel that admitted the image never gives (specification 44
    /// §10.2).
    #[allow(unsafe_code)]
    pub fn view<T: Plain>(&self, cx: &mut Cx, id: u8) -> Result<&'s T, Fault> {
        let Some(area) = usize::from(id)
            .checked_sub(1)
            .and_then(|index| self.areas.get(index))
        else {
            return Err(fault(cx, FaultCode::ModuleInternal, i64::from(id), 0, 0));
        };
        let size = core::mem::size_of::<T>();
        let fits = usize::try_from(area.len).is_ok_and(|len| len >= size);
        if !fits || area.base.is_null() || area.base.align_offset(core::mem::align_of::<T>()) != 0 {
            return Err(fault(
                cx,
                FaultCode::ModuleInternal,
                i64::from(id),
                i64::try_from(size).unwrap_or(i64::MAX),
                i64::from(area.len),
            ));
        }
        // SAFETY: the area's `len` bytes from `base` are memory the kernel owns and keeps in place
        // for the whole entry call (`'s` cannot outlive the call: `run` makes it), `T` fits them
        // and `base` is aligned for it, and `T: Plain` makes every bit pattern a value of `T` that
        // changes only through cells, so a shared view is sound while the kernel writes nothing.
        Ok(unsafe { &*area.base.cast::<T>() })
    }

    /// A reference of `kind` to `target` (specification 44 §7.3): for a variable that lies in one
    /// of the areas its area, its offset there and its extent, in this program's generation; for a
    /// variable of a call that runs, [`AREA_CALL`] and the number of its first byte.
    ///
    /// # Errors
    ///
    /// [`FaultCode::ReferenceLifetime`] when `target` is neither.
    pub fn refer<T: Plain>(&self, cx: &mut Cx, target: &T, kind: u8) -> Result<RefValue, Fault> {
        let address = core::ptr::from_ref(target).addr();
        self.refer_bytes(cx, address, core::mem::size_of::<T>(), kind)
    }

    /// A reference of `kind` to the `extent` bytes at `address`, as [`Areas::refer`] takes one.
    fn refer_bytes(
        &self,
        cx: &mut Cx,
        address: usize,
        extent: usize,
        kind: u8,
    ) -> Result<RefValue, Fault> {
        if let Some((area, offset)) = self.place(address, extent) {
            return Ok(RefValue {
                area,
                kind,
                generation: GENERATION,
                offset,
                extent: u32::try_from(extent).unwrap_or(u32::MAX),
                position: 0,
            });
        }
        calls::refer(cx, address, extent, kind)
            .ok_or_else(|| fault(cx, FaultCode::ReferenceLifetime, 0, 0, 0))
    }

    /// The id of the area that holds the `extent` bytes at `address`, and their offset there; `None`
    /// for bytes that lie in no area, such as a call's own variable.
    fn place(&self, address: usize, extent: usize) -> Option<(u8, u32)> {
        self.areas.iter().enumerate().find_map(|(index, area)| {
            let base = area.base.addr();
            let end = base.checked_add(usize::try_from(area.len).ok()?)?;
            let inside = address >= base && address.checked_add(extent)? <= end;
            inside.then(|| {
                (
                    u8::try_from(index + 1).unwrap_or(u8::MAX),
                    u32::try_from(address - base).unwrap_or(u32::MAX),
                )
            })
        })
    }

    /// Gives what a statement wrote into `written` to the variables whose addresses overlap that of
    /// the variable that it is, or is a part of (specification 44 §7.7). The generated code calls it
    /// directly after the store. It cannot fail, and a call's own variable, which has no address,
    /// shares nothing.
    pub fn share<T: ?Sized>(&self, cx: &mut Cx, written: &T) {
        let address = core::ptr::from_ref(written).addr();
        let length = core::mem::size_of_val(written);
        if let Some((area, offset)) = self.place(address, length) {
            share(cx, area, offset, length);
        }
    }

    /// A reference of kind [`RefValue::TEXT_BYTES`] to the bytes of `text`, a `STRING` that lies
    /// where [`Areas::refer`] finds it, from its byte `first`, counted from 0 (specification 44 §7.3;
    /// `docs/IEC_DEVIATIONS.md` DEV-039, DEV-046): it names the whole string, its length and its
    /// bytes, so that a write through it can set the length the bytes give the text
    /// ([`Areas::bytes_written`]).
    ///
    /// # Errors
    ///
    /// [`FaultCode::IndexOutOfBounds`] with `first` and the bounds 0 to the capacity - 1 for a byte
    /// the string does not hold, [`FaultCode::ReferenceLifetime`] as for [`Areas::refer`], and
    /// [`FaultCode::TypeMismatch`] when its bytes do not follow its length there.
    pub fn refer_text_bytes(
        &self,
        cx: &mut Cx,
        text: StrView<'_>,
        first: i64,
    ) -> Result<RefValue, Fault> {
        self.refer_text(cx, text.len, text.data, first, RefValue::TEXT_BYTES)
    }

    /// A reference of kind [`RefValue::TEXT_UNITS`] to the code units of `text`, a `WSTRING` that
    /// lies where [`Areas::refer`] finds it, from its unit `first`, counted from 0 (specification 44 §7.3;
    /// `docs/IEC_DEVIATIONS.md` DEV-046), as [`Areas::refer_text_bytes`] takes one to a string's
    /// bytes: it names the whole string, so that a write through it can set the length the units
    /// give the text ([`Areas::bytes_written`]).
    ///
    /// # Errors
    ///
    /// As [`Areas::refer_text_bytes`], the bounds counting code units.
    pub fn refer_text_units(
        &self,
        cx: &mut Cx,
        text: WStrView<'_>,
        first: i64,
    ) -> Result<RefValue, Fault> {
        self.refer_text(cx, text.len, text.data, first, RefValue::TEXT_UNITS)
    }

    /// A reference of `kind` to a string whose length is `len` and whose elements, its bytes or its
    /// code units, are `data`, from its element `first`.
    fn refer_text<T: Plain>(
        &self,
        cx: &mut Cx,
        len: &core::cell::Cell<u16>,
        data: &[T],
        first: i64,
        kind: u8,
    ) -> Result<RefValue, Fault> {
        let capacity = data.len();
        let position = usize::try_from(first)
            .ok()
            .filter(|first| *first < capacity)
            .and_then(|first| u32::try_from(first).ok());
        let Some(position) = position else {
            let last = i64::try_from(capacity).unwrap_or(i64::MAX) - 1;
            return Err(fault(cx, FaultCode::IndexOutOfBounds, first, 0, last));
        };
        let length = self.refer(cx, len, kind)?;
        let elements = self.refer_elements(cx, data, kind)?;
        // A string's elements follow its length (specification 44 §6.2).
        if elements.area != length.area || Some(elements.offset) != length.offset.checked_add(2) {
            return Err(fault(
                cx,
                FaultCode::TypeMismatch,
                i64::from(length.offset),
                i64::from(elements.offset),
                0,
            ));
        }
        Ok(RefValue {
            position,
            // A capacity is at most 65,535 (specification 44 §7.6).
            extent: u32::try_from(core::mem::size_of_val(data) + 2).unwrap_or(u32::MAX),
            ..length
        })
    }

    /// Sets the length of the string whose elements `reference` names, a reference of kind
    /// [`RefValue::TEXT_BYTES`] or [`RefValue::TEXT_UNITS`], after `count` bytes from its first
    /// element were written through it: the text ends at its first 0 byte or code unit, or at the
    /// capacity, as CODESYS reads a string ([`StrView::bytes_written`], [`WStrView::units_written`];
    /// `docs/IEC_DEVIATIONS.md` DEV-039, DEV-046). Any other reference names no string's elements,
    /// and nothing changes.
    ///
    /// # Errors
    ///
    /// As [`Areas::deref`], for a reference whose string lies outside its area.
    pub fn bytes_written(
        &self,
        cx: &mut Cx,
        reference: &RefValue,
        count: usize,
    ) -> Result<(), Fault> {
        let Some(unit) = text_unit(reference.kind) else {
            return Ok(());
        };
        current(cx, reference)?;
        let unit = usize::from(unit);
        let capacity = usize::try_from(reference.extent.saturating_sub(2)).unwrap_or(0) / unit;
        let len = self.at(cx, reference)?;
        let elements = RefValue {
            offset: reference.offset.saturating_add(2),
            ..*reference
        };
        let first = usize::try_from(reference.position).unwrap_or(usize::MAX);
        let end = first.saturating_add(count.div_ceil(unit));
        if unit == 1 {
            let data = self.elements(cx, &elements, capacity)?;
            StrView { len, data }.bytes_written(first, end);
        } else {
            let data = self.elements(cx, &elements, capacity)?;
            WStrView { len, data }.units_written(first, end);
        }
        Ok(())
    }

    /// The variable `reference` names, viewed as `T` (specification 44 §7.3): the reference is not
    /// `NULL`, it was taken in this program's generation, it spans exactly a `T` (a pointer, of kind
    /// [`RefValue::POINTER`], spans from its target to the end of its object, a `T` at least), and
    /// its area holds it, aligned for `T`; the call that owns a call's variable still runs. A
    /// reference of kind
    /// [`RefValue::TEXT_BYTES`] names a string's bytes from its byte `position`, as a byte or an
    /// array of bytes the string holds, and one of kind [`RefValue::TEXT_UNITS`] a `WSTRING`'s code
    /// units from its unit `position`, as a `WORD`.
    ///
    /// # Errors
    ///
    /// [`FaultCode::NullReference`] for `NULL`, [`FaultCode::ReferenceLifetime`] for a reference of
    /// another generation, outside its area or to a variable of a call that has ended, and
    /// [`FaultCode::TypeMismatch`] for a target that is no `T`.
    pub fn deref<T: Plain>(&self, cx: &mut Cx, reference: &RefValue) -> Result<&'s T, Fault> {
        current(cx, reference)?;
        if let Some(unit) = text_unit(reference.kind) {
            let elements = text_elements::<T>(cx, reference, unit)?;
            return self.at(cx, &elements);
        }
        let size = core::mem::size_of::<T>();
        let extent = usize::try_from(reference.extent).ok();
        // A pointer spans from its target to the end of its object, so it holds a `T` when it
        // spans one at least; a reference of any other kind spans exactly its target.
        let holds = if reference.kind == RefValue::POINTER {
            extent.is_some_and(|extent| extent >= size)
        } else {
            extent == Some(size)
        };
        if !holds {
            return Err(fault(
                cx,
                FaultCode::TypeMismatch,
                i64::from(reference.extent),
                i64::try_from(size).unwrap_or(i64::MAX),
                0,
            ));
        }
        self.at(cx, reference)
    }

    /// A reference of `kind` to `elements`, the elements of an array, as [`Areas::refer`] takes one
    /// to a variable: from the first of them, spanning the bytes of them all.
    ///
    /// # Errors
    ///
    /// As [`Areas::refer`].
    pub fn refer_elements<T: Plain>(
        &self,
        cx: &mut Cx,
        elements: &[T],
        kind: u8,
    ) -> Result<RefValue, Fault> {
        let address = elements.as_ptr().addr();
        self.refer_bytes(cx, address, core::mem::size_of_val(elements), kind)
    }

    /// The array `reference` names, its elements viewed as `T` with the bounds the reference holds
    /// (specification 44 §7.3): the reference is checked as [`Areas::deref`] checks one, its extent
    /// being the bytes of the elements its bounds count.
    ///
    /// # Errors
    ///
    /// As [`Areas::deref`].
    pub fn open<T: Plain, const R: usize>(
        &self,
        cx: &mut Cx,
        reference: &crate::OpenRef<R>,
    ) -> Result<crate::Open<'s, T, R>, Fault> {
        let value = reference.get();
        current(cx, &value)?;
        let bounds = reference.bounds();
        let mut count = 1usize;
        for (lower, upper) in bounds {
            let length = upper
                .checked_sub(lower)
                .and_then(|span| span.checked_add(1))
                .and_then(|length| usize::try_from(length).ok());
            match length.and_then(|length| count.checked_mul(length)) {
                Some(total) => count = total,
                None => return Err(fault(cx, FaultCode::TypeMismatch, lower, upper, 0)),
            }
        }
        let size = core::mem::size_of::<T>().checked_mul(count);
        if size.is_none() || usize::try_from(value.extent).ok() != size {
            return Err(fault(
                cx,
                FaultCode::TypeMismatch,
                i64::from(value.extent),
                size.and_then(|size| i64::try_from(size).ok())
                    .unwrap_or(i64::MAX),
                0,
            ));
        }
        let elements = self.elements::<T>(cx, &value, count)?;
        Ok(crate::Open::new(elements, bounds))
    }

    /// The class of the instance `reference` names (specification 44 §6.4): the class id the
    /// instance holds in its first four bytes, which every instance of a class that implements an
    /// interface or takes part in inheritance holds.
    ///
    /// # Errors
    ///
    /// [`FaultCode::NullReference`] for `NULL`, [`FaultCode::ReferenceLifetime`] as for
    /// [`Areas::deref`], and [`FaultCode::TypeMismatch`] for a reference that names no instance.
    pub fn class_of(&self, cx: &mut Cx, reference: &RefValue) -> Result<u32, Fault> {
        current(cx, reference)?;
        if reference.kind != RefValue::INSTANCE {
            return Err(fault(
                cx,
                FaultCode::TypeMismatch,
                i64::from(reference.kind),
                i64::from(RefValue::INSTANCE),
                0,
            ));
        }
        let class: &core::cell::Cell<u32> = self.at(cx, reference)?;
        Ok(class.get())
    }

    /// The instance `reference` names, viewed as `T`, the type of class `class` (specification 44
    /// §6.4): the instance holds the class id `class`, and its area holds a `T` at the reference's
    /// offset, aligned for it. A reference to an instance spans the type it was taken as, which may
    /// be a base of the instance's own class; the class id, not the extent, says what lies there.
    ///
    /// # Errors
    ///
    /// As [`Areas::class_of`], and [`FaultCode::TypeMismatch`] for an instance of another class.
    pub fn instance<T: Plain>(
        &self,
        cx: &mut Cx,
        reference: &RefValue,
        class: u32,
    ) -> Result<&'s T, Fault> {
        let held = self.class_of(cx, reference)?;
        if held != class {
            return Err(fault(
                cx,
                FaultCode::TypeMismatch,
                i64::from(held),
                i64::from(class),
                0,
            ));
        }
        self.at(cx, reference)
    }

    /// The `count` values of type `T` from the place that `reference` names, which [`current`] has
    /// checked: inside its area or its call's variables, and aligned for `T`.
    #[allow(unsafe_code)]
    fn elements<T: Plain>(
        &self,
        cx: &mut Cx,
        reference: &RefValue,
        count: usize,
    ) -> Result<&'s [T], Fault> {
        let size = core::mem::size_of::<T>().saturating_mul(count);
        let target = self.target::<T>(cx, reference, size)?;
        // SAFETY: `target` is aligned for `T`, and `T: Plain` makes every bit pattern a value of
        // `T` that changes only through cells, as for `view`. The `count` values from it lie
        // inside an area, which the kernel owns and keeps in place for the whole entry call (`'s`
        // cannot outlive it), or inside the variables of a call that runs, or a value that a Rust
        // POU lends to one: those are cells of a `Plain` value on the stack of a function that
        // waits for the code running now. That code uses the view in the statement that reached
        // it, and no function of a module gives a view back to its caller.
        Ok(unsafe { core::slice::from_raw_parts(target.cast::<T>(), count) })
    }

    /// The `T` at the place that `reference` names, as [`Areas::elements`] finds it.
    #[allow(unsafe_code)]
    fn at<T: Plain>(&self, cx: &mut Cx, reference: &RefValue) -> Result<&'s T, Fault> {
        let target = self.target::<T>(cx, reference, core::mem::size_of::<T>())?;
        // SAFETY: as for `elements`, one `T`.
        Ok(unsafe { &*target.cast::<T>() })
    }

    /// The address that `reference` names, by its area and offset or by its number among the calls
    /// that run, with `size` bytes from there inside the area or the call's variables, aligned for
    /// `T`.
    fn target<T>(&self, cx: &mut Cx, reference: &RefValue, size: usize) -> Result<*mut u8, Fault> {
        let target = if reference.area == AREA_CALL {
            calls::target(cx, reference, size)
        } else {
            let area = usize::from(reference.area)
                .checked_sub(1)
                .and_then(|index| self.areas.get(index));
            let offset = usize::try_from(reference.offset).ok();
            area.zip(offset).and_then(|(area, offset)| {
                let len = usize::try_from(area.len).ok()?;
                (!area.base.is_null() && offset.checked_add(size)? <= len)
                    .then(|| area.base.wrapping_add(offset))
            })
        };
        let Some(target) = target else {
            return Err(fault(
                cx,
                FaultCode::ReferenceLifetime,
                i64::from(reference.area),
                i64::from(reference.offset),
                i64::try_from(size).unwrap_or(i64::MAX),
            ));
        };
        if target.align_offset(core::mem::align_of::<T>()) != 0 {
            return Err(fault(
                cx,
                FaultCode::TypeMismatch,
                i64::from(reference.offset),
                0,
                0,
            ));
        }
        Ok(target)
    }
}

/// The bytes of one element of the string that a reference of `kind` names: 1 for a string's bytes
/// ([`RefValue::TEXT_BYTES`]), 2 for a `WSTRING`'s code units ([`RefValue::TEXT_UNITS`]); `None` for
/// a reference that names no string's elements.
fn text_unit(kind: u8) -> Option<u8> {
    match kind {
        RefValue::TEXT_BYTES => Some(1),
        RefValue::TEXT_UNITS => Some(2),
        _ => None,
    }
}

/// The reference to the elements that `reference`, which names a string's elements of `unit` bytes
/// each ([`text_unit`]), names as a `T`: from the string's element `position`, after its length's 2
/// bytes. A `T` is an element or an array of elements (alignment `unit`) that the string holds from
/// there; anything else is `TypeMismatch`, with the bytes from there and the bytes of a `T`.
fn text_elements<T>(cx: &mut Cx, reference: &RefValue, unit: u8) -> Result<RefValue, Fault> {
    let first = reference
        .position
        .saturating_mul(u32::from(unit))
        .saturating_add(2);
    let size = u32::try_from(core::mem::size_of::<T>()).ok();
    let fits = core::mem::align_of::<T>() == usize::from(unit)
        && size
            .and_then(|size| first.checked_add(size))
            .is_some_and(|end| end <= reference.extent);
    match (fits, size, reference.offset.checked_add(first)) {
        (true, Some(extent), Some(offset)) => Ok(RefValue {
            kind: RefValue::VARIABLE,
            position: 0,
            offset,
            extent,
            ..*reference
        }),
        _ => Err(fault(
            cx,
            FaultCode::TypeMismatch,
            i64::from(reference.extent.saturating_sub(first)),
            size.map_or(i64::MAX, i64::from),
            0,
        )),
    }
}

/// Checks that `reference` names something of this program's generation: it is not `NULL`, and it
/// was taken in [`GENERATION`], unless it names a call's own variable, whose number the generation
/// is a part of (specification 44 §7.3).
fn current(cx: &mut Cx, reference: &RefValue) -> Result<(), Fault> {
    if reference.kind == RefValue::NULL {
        return Err(fault(cx, FaultCode::NullReference, 0, 0, 0));
    }
    if reference.area != AREA_CALL && reference.generation != GENERATION {
        return Err(fault(
            cx,
            FaultCode::ReferenceLifetime,
            i64::from(reference.generation),
            i64::from(GENERATION),
            0,
        ));
    }
    Ok(())
}

/// Runs the body of an entry point: checks the kernel's interface version, hands the body the
/// context and the areas, and returns 0 or the code of the fault the body ended with
/// (specification 44 §8.3).
///
/// The context is the kernel's raw pointer, as the entry point receives it: the generated entry is
/// the only caller, and making this function `unsafe` would put `unsafe` into generated code.
#[allow(unsafe_code, clippy::not_unsafe_ptr_arg_deref)]
pub fn run(
    cx: *mut Cx,
    body: impl for<'s> FnOnce(&'s mut Cx, Areas<'s>) -> Result<(), Fault>,
) -> u32 {
    if cx.is_null() {
        return FaultCode::ModuleInternal as u32;
    }
    // SAFETY: the kernel calls an entry point with its own context, valid and used by nothing else
    // until the call returns (specification 44 §8.3).
    let cx = unsafe { &mut *cx };
    if cx.version != INTERFACE_VERSION {
        return fault(
            cx,
            FaultCode::ModuleInternal,
            i64::from(cx.version),
            i64::from(INTERFACE_VERSION),
            0,
        )
        .raw();
    }
    let areas = Areas {
        areas: cx.areas,
        scope: PhantomData,
    };
    match body(cx, areas) {
        Ok(()) => 0,
        Err(fault) => fault.raw(),
    }
}

/// Lends `body` the areas of `cx` for its length (specification 48 RU-29): the SDK reads and writes
/// what a Rust POU's reference names through them, with [`Areas::deref`]'s checks.
///
/// Like [`run`], it trusts that `cx` holds the kernel's areas: only the SDK and the generated code
/// depend on this crate (specification 48 RU-20), and the SDK's context of a Rust POU is a clone of
/// the generated code's, which the kernel gave it.
pub fn with_areas<T>(cx: &mut Cx, body: impl for<'s> FnOnce(&'s mut Cx, Areas<'s>) -> T) -> T {
    let areas = Areas {
        areas: cx.areas,
        scope: PhantomData,
    };
    body(cx, areas)
}

/// Starts statement `id`: records it, counts it against the budget and stops at its breakpoint
/// (specification 44 §8.4, §13.2). Two loads and two branches when no debugger is armed.
///
/// # Errors
///
/// [`FaultCode::InfiniteLoop`] when the budget is used up, or the fault the kernel's stop returns.
#[inline]
pub fn stmt(cx: &mut Cx, id: u32) -> Result<(), Fault> {
    cx.stmt = id;
    if cx.budget == 0 {
        return Err(budget_used(cx));
    }
    cx.budget -= 1;
    if cx.armed != 0 {
        return stop_at(cx, id);
    }
    Ok(())
}

/// Counts one iteration of a loop against the budget, so that an empty loop body is bounded too
/// (specification 44 §8.4).
///
/// # Errors
///
/// [`FaultCode::InfiniteLoop`] when the budget is used up.
#[inline]
pub fn tick(cx: &mut Cx) -> Result<(), Fault> {
    if cx.budget == 0 {
        return Err(budget_used(cx));
    }
    cx.budget -= 1;
    Ok(())
}

#[cold]
#[inline(never)]
fn budget_used(cx: &mut Cx) -> Fault {
    fault(cx, FaultCode::InfiniteLoop, 0, 0, 0)
}

/// Takes one from the call depth before a recursive call (specification 44 §6.4); [`leave`] gives it
/// back when the call returns.
///
/// # Errors
///
/// [`FaultCode::CallDepth`] when no depth is left.
#[inline]
pub fn enter(cx: &mut Cx) -> Result<(), Fault> {
    if cx.depth == 0 {
        return Err(depth_used(cx));
    }
    cx.depth -= 1;
    Ok(())
}

/// Gives back the call depth that [`enter`] took, when the recursive call returns, with a fault too.
#[inline]
pub fn leave(cx: &mut Cx) {
    cx.depth = cx.depth.saturating_add(1);
}

#[cold]
#[inline(never)]
fn depth_used(cx: &mut Cx) -> Fault {
    fault(cx, FaultCode::CallDepth, 0, 0, 0)
}

#[cold]
#[inline(never)]
#[allow(unsafe_code)]
fn stop_at(cx: &mut Cx, id: u32) -> Result<(), Fault> {
    let byte = id / 8;
    if byte >= cx.breakpoint_bytes || cx.breakpoints.is_null() || cx.api.is_null() {
        return Ok(());
    }
    let Ok(index) = usize::try_from(byte) else {
        return Ok(());
    };
    // SAFETY: the kernel keeps `breakpoint_bytes` readable bytes at `breakpoints` for the call, and
    // `index` is below that count.
    let bits = unsafe { cx.breakpoints.add(index).read() };
    if bits & (1 << (id % 8)) == 0 {
        return Ok(());
    }
    // SAFETY: the kernel's function table lives as long as the kernel, which outlives the call.
    let api = unsafe { &*cx.api };
    match Fault::from_raw(kernel_calls::stop(api, cx, id)) {
        None => Ok(()),
        Some(fault) => Err(fault),
    }
}

/// The real the text `text` spells, read by the kernel as the runtime reads it (specification 44
/// §8.2): `text` is trimmed and holds no separators.
///
/// # Errors
///
/// The fault the kernel's reader gives, `TypeMismatch` for a text that spells no real.
#[allow(unsafe_code)]
pub fn read_real(cx: &mut Cx, text: &[u8]) -> Result<f64, Fault> {
    if cx.api.is_null() {
        return Err(fault(cx, FaultCode::ModuleInternal, 0, 0, 0));
    }
    let length = u32::try_from(text.len()).unwrap_or(u32::MAX);
    // SAFETY: the kernel's function table lives as long as the kernel, which outlives the call.
    let api = unsafe { &*cx.api };
    let mut value = 0.0;
    let code = kernel_calls::read_real(api, cx, text.as_ptr(), length, &mut value);
    match FaultCode::from_raw(code) {
        None if code == 0 => Ok(value),
        Some(code) => Err(fault(cx, code, 0, 0, 0)),
        None => Err(fault(cx, FaultCode::ModuleInternal, i64::from(code), 0, 0)),
    }
}

/// Tells the kernel that the module wrote `length` bytes from `offset` of area `area` (specification 44
/// §7.7, §8.2); a context without the kernel's functions has no variables to share them with.
#[allow(unsafe_code)]
fn share(cx: &mut Cx, area: u8, offset: u32, length: usize) {
    if cx.api.is_null() {
        return;
    }
    // SAFETY: the kernel's function table lives as long as the kernel, which outlives the call.
    let api = unsafe { &*cx.api };
    let length = u32::try_from(length).unwrap_or(u32::MAX);
    kernel_calls::share(api, cx, area.into(), offset, length);
}

/// The platform's wall clock, the UTC Unix time in whole milliseconds, which `CURRENT_DT` returns as
/// a `DT` (specification 44 §8.2; specification 07, "Runtime Clock Sources").
///
/// # Errors
///
/// The fault the kernel gives: `Overflow` for a time before the epoch or past `i64::MAX`
/// milliseconds.
#[allow(unsafe_code)]
pub fn wall_clock(cx: &mut Cx) -> Result<i64, Fault> {
    if cx.api.is_null() {
        return Err(fault(cx, FaultCode::ModuleInternal, 0, 0, 0));
    }
    // SAFETY: the kernel's function table lives as long as the kernel, which outlives the call.
    let api = unsafe { &*cx.api };
    let mut millis = 0;
    let code = kernel_calls::wall_clock(api, cx, &mut millis);
    match FaultCode::from_raw(code) {
        None if code == 0 => Ok(millis),
        Some(code) => Err(fault(cx, code, 0, 0, 0)),
        None => Err(fault(cx, FaultCode::ModuleInternal, i64::from(code), 0, 0)),
    }
}

/// The kernel's monotonic clock in nanoseconds, which a debug image reads before each call of a
/// Rust POU (specification 44 §8.2; specification 48 RU-49).
///
/// # Errors
///
/// `ModuleInternal` for a context without the kernel's functions, or the code the kernel gives.
#[allow(unsafe_code)]
pub fn clock(cx: &mut Cx) -> Result<i64, Fault> {
    if cx.api.is_null() {
        return Err(fault(cx, FaultCode::ModuleInternal, 0, 0, 0));
    }
    // SAFETY: the kernel's function table lives as long as the kernel, which outlives the call.
    let api = unsafe { &*cx.api };
    let mut nanos = 0;
    let code = kernel_calls::clock(api, cx, &mut nanos);
    match FaultCode::from_raw(code) {
        None if code == 0 => Ok(nanos),
        Some(code) => Err(fault(cx, code, 0, 0, 0)),
        None => Err(fault(cx, FaultCode::ModuleInternal, i64::from(code), 0, 0)),
    }
}

/// Notes the call of the Rust POU `pou`, its number in the image's Rust POU table, that started
/// at `start` on the kernel's clock and ends now, in the POU's record (specification 44 §8.2;
/// specification 48 RU-49).
///
/// # Errors
///
/// `ModuleInternal`, with the number, for a POU the kernel gives no record of; the errors of
/// [`clock`].
#[allow(unsafe_code)]
pub fn rust_time(cx: &mut Cx, pou: u32, start: i64) -> Result<(), Fault> {
    let end = clock(cx)?;
    if pou >= cx.rust_pous || cx.rust_times.is_null() {
        return Err(fault(cx, FaultCode::ModuleInternal, i64::from(pou), 0, 0));
    }
    let Ok(index) = usize::try_from(pou) else {
        return Err(fault(cx, FaultCode::ModuleInternal, i64::from(pou), 0, 0));
    };
    // SAFETY: the kernel keeps `rust_pous` records at `rust_times` for the program's life and
    // touches none during a call; `index` is below their count.
    let record = unsafe { &mut *cx.rust_times.add(index) };
    record.note(end.saturating_sub(start));
    Ok(())
}

/// Records fault `code` with its numbers as the fault of the call, and returns it to be returned
/// up to the entry point (specification 44 §8.6).
#[cold]
#[inline(never)]
pub fn fault(cx: &mut Cx, code: FaultCode, a: i64, b: i64, c: i64) -> Fault {
    cx.fault = FaultRecord {
        code: code as u32,
        stmt: cx.stmt,
        detail: [a, b, c],
    };
    Fault::new(code)
}

/// Makes the recursive call `call` (specification 44 §6.4): takes one from the call depth before it
/// runs and gives it back when it returns, with a fault too. It is a function of its own that the
/// module never inlines, nor a body that makes such a call, so every turn of a recursion passes
/// through two functions and the link keeps a relocation for each call of the cycle, from which the
/// build finds the cycle's frames (§8.5); a call of a function to itself would keep none.
///
/// # Errors
///
/// [`FaultCode::CallDepth`] when no depth is left, and the fault of `call`.
#[inline(never)]
pub fn recurse<T>(cx: &mut Cx, call: impl FnOnce(&mut Cx) -> Result<T, Fault>) -> Result<T, Fault> {
    enter(cx)?;
    let result = call(cx);
    leave(cx);
    result
}
