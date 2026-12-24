//! In-outs and references of Rust POUs (specification 48 RU-29).
//!
//! A function's in-out is the caller's variable itself, [`InOut`], borrowed for the call. A
//! function block's in-out keeps the reference of its last call, and a `REF_TO` variable or input
//! holds one: a [`Ref`], which names a variable in the program's areas and reads and writes it with
//! the checks Structured Text's dereference makes (specification 44 §6.5, §7.3). Both read and
//! write the variable through its [`Place`], at once.

use trust_plc_abi::{module, Access, AnyPlace, FaultCode, Plain, Reach, RefValue, REACH};

use crate::places::PlaceOf;
use crate::{Cx, Fault, Place};

/// A function's or a method's in-out of type `T`: the caller's variable itself, for the length of
/// the call (IEC §6.6.1.2.2). A write is made at once, as Structured Text's is; a structure's
/// writes every field.
///
/// A unit test gives one a variable of its own, a [`Cell`](core::cell::Cell) of any type:
/// `InOut::new(&Cell::new(2.5))` for an `LREAL`.
pub struct InOut<'a, T> {
    place: AnyPlace<'a, T>,
}

/// Reads and writes a place by its [`Place`].
struct ByPlace;

impl<P: Place<T>, T> Access<P, T> for ByPlace {
    fn load(place: &P) -> T {
        place.load()
    }

    fn store(place: &P, value: &T) {
        place.store(value);
    }
}

impl<'a, T> InOut<'a, T> {
    /// The in-out of the variable that lies in `place`.
    #[must_use]
    pub fn new<P: Place<T>>(place: &'a P) -> Self {
        Self {
            place: AnyPlace::new::<P, ByPlace>(place),
        }
    }

    /// The variable's value.
    #[must_use]
    pub fn get(&self) -> T {
        self.place.load()
    }

    /// Writes `value` into the variable; a string is cut to the variable's capacity (specification
    /// 02 §6).
    pub fn set(&self, value: T)
    where
        T: Copy,
    {
        self.place.store(&value);
    }
}

/// A reference to a variable of type `T` (`REF_TO`, specification 44 §7.3), or `NULL`: a function
/// block's in-out (`#[in_out]`), the reference of its last call, or a `REF_TO` variable or input.
/// It is copied and compared as Structured Text's references are. A reference to an instance of a
/// Structured Text function block or class of the project is a `Ref<st::TON>`, whose
/// [`get`](Ref::get) gives the block's binding, which names the instance (specification 48 RU-39).
pub struct Ref<T> {
    value: RefValue,
    /// `None` for `NULL`, so that the constant [`NULL`](Self::NULL) holds no addresses, which no
    /// program image may (specification 44 §5.3).
    reach: Option<Dereference<T>>,
}

/// How a reference reaches its variable: the dereference of the type the variable lies as, which
/// the generated code names when it reads the reference (specification 44 §6.5).
struct Dereference<T> {
    load: fn(&mut trust_plc_abi::Cx, &RefValue, Reach) -> Result<T, Fault>,
    store: fn(&mut trust_plc_abi::Cx, &RefValue, &T, Reach) -> Result<(), Fault>,
}

impl<T> Clone for Dereference<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Dereference<T> {}

impl<T> Clone for Ref<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Ref<T> {}

/// A reference's default names no variable, `NULL` (specification 48 RU-29): a block's `new()`
/// gives it a variable of a reference type, and a binding's input or output of one (RU-39).
impl<T> crate::Declared for Ref<T> {
    const DEFAULT: Self = Self::NULL;
}

impl<T> Default for Ref<T> {
    fn default() -> Self {
        Self::NULL
    }
}

impl<T> PartialEq for Ref<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T> Eq for Ref<T> {}

impl<T> core::fmt::Debug for Ref<T> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.debug_tuple("Ref").field(&self.value).finish()
    }
}

impl<T> Ref<T> {
    /// `NULL`, the reference to nothing, which a reference starts at.
    pub const NULL: Self = Self {
        value: RefValue::NULL_REF,
        reach: None,
    };

    /// Whether it is `NULL`.
    #[must_use]
    pub fn is_null(&self) -> bool {
        self.value.kind == RefValue::NULL
    }

    /// The value of the variable it names; a structure's every field. For a reference to a
    /// Structured Text function block or class instance, the block's binding, which names the
    /// instance, with its inputs and outputs as they are (specification 48 RU-39).
    ///
    /// # Errors
    ///
    /// The faults of Structured Text's dereference (specification 44 §6.5): `NullReference` for
    /// `NULL`, `ReferenceLifetime` for a reference of another generation or outside its area, and
    /// `TypeMismatch` for a variable that is no `T`.
    pub fn get(&self, cx: &mut Cx) -> Result<T, Fault> {
        match self.reach {
            Some(reach) => (reach.load)(cx.raw(), &self.value, REACH),
            None => Err(null(cx)),
        }
    }

    /// Writes `value` into the variable it names, a structure's every field, at once; a string is
    /// cut to the variable's capacity (specification 02 §6). A function block or class instance is
    /// no value, so a reference to one has no `set` (specification 48 RU-39).
    ///
    /// # Errors
    ///
    /// The faults of [`get`](Ref::get); nothing is written then.
    pub fn set(&self, cx: &mut Cx, value: T) -> Result<(), Fault>
    where
        T: Copy + crate::Value,
    {
        match self.reach {
            Some(reach) => (reach.store)(cx.raw(), &self.value, &value, REACH),
            None => Err(null(cx)),
        }
    }
}

/// The reference the generated code's `value` holds, to a variable that lies as `A`.
#[must_use]
#[inline]
pub fn reference<T, A: Plain + Place<T>>(value: RefValue) -> Ref<T> {
    Ref {
        value,
        reach: Some(Dereference {
            load: load_at::<T, A>,
            store: store_at::<T, A>,
        }),
    }
}

/// The reference the generated code's `value` holds, to a variable that lies as `A`, which `P`
/// reads and writes: a structure of the project's crate (specification 48 RU-29).
#[must_use]
#[inline]
pub fn reference_via<T, A: Plain, P: PlaceOf<A, T>>(value: RefValue) -> Ref<T> {
    Ref {
        value,
        reach: Some(Dereference {
            load: load_via::<T, A, P>,
            store: store_via::<T, A, P>,
        }),
    }
}

/// The reference the generated code's `value` holds, to an instance of a Structured Text function
/// block or class whose binding `at` makes from it (specification 48 RU-39). A block is no value,
/// so nothing is written through it.
#[must_use]
#[inline]
pub fn reference_to<T>(
    value: RefValue,
    at: fn(&mut trust_plc_abi::Cx, &RefValue, Reach) -> Result<T, Fault>,
) -> Ref<T> {
    Ref {
        value,
        reach: Some(Dereference {
            load: at,
            store: no_store::<T>,
        }),
    }
}

/// The generated code's form of `reference`.
#[must_use]
#[inline]
pub fn reference_value<T>(reference: Ref<T>) -> RefValue {
    reference.value
}

/// Reads the variable `value` names, which lies as `A`, with the dereference's checks.
fn load_at<T, A: Plain + Place<T>>(
    raw: &mut trust_plc_abi::Cx,
    value: &RefValue,
    _: Reach,
) -> Result<T, Fault> {
    module::with_areas(raw, |raw, areas| {
        areas.deref::<A>(raw, value).map(<A as Place<T>>::load)
    })
}

/// Writes `item` into the variable `value` names, which lies as `A`, with the dereference's checks;
/// the variables whose addresses overlap its own hold it at once (specification 44 §7.7).
fn store_at<T, A: Plain + Place<T>>(
    raw: &mut trust_plc_abi::Cx,
    value: &RefValue,
    item: &T,
    _: Reach,
) -> Result<(), Fault> {
    module::with_areas(raw, |raw, areas| {
        let place = areas.deref::<A>(raw, value)?;
        <A as Place<T>>::store(place, item);
        areas.share(raw, place);
        Ok(())
    })
}

/// Reads the variable `value` names, which lies as `A`, through `P`, with the dereference's checks.
fn load_via<T, A: Plain, P: PlaceOf<A, T>>(
    raw: &mut trust_plc_abi::Cx,
    value: &RefValue,
    _: Reach,
) -> Result<T, Fault> {
    module::with_areas(raw, |raw, areas| areas.deref::<A>(raw, value).map(P::load))
}

/// Writes `item` into the variable `value` names, which lies as `A`, through `P`, as [`store_at`]
/// writes one.
fn store_via<T, A: Plain, P: PlaceOf<A, T>>(
    raw: &mut trust_plc_abi::Cx,
    value: &RefValue,
    item: &T,
    _: Reach,
) -> Result<(), Fault> {
    module::with_areas(raw, |raw, areas| {
        let place = areas.deref::<A>(raw, value)?;
        P::store(place, item);
        areas.share(raw, place);
        Ok(())
    })
}

/// The write through a reference to a block, which [`Ref::set`] never makes: a block is no
/// [`Value`](crate::Value).
fn no_store<T>(
    raw: &mut trust_plc_abi::Cx,
    value: &RefValue,
    _: &T,
    _: Reach,
) -> Result<(), Fault> {
    Err(module::fault(
        raw,
        FaultCode::TypeMismatch,
        i64::from(value.kind),
        0,
        0,
    ))
}

/// The fault that Structured Text's dereference of `NULL` records.
fn null(cx: &mut Cx) -> Fault {
    module::fault(cx.raw(), FaultCode::NullReference, 0, 0, 0)
}

#[cfg(test)]
#[path = "refs_tests.rs"]
mod tests;
