//! A place known by its address and the two functions that reach it (specification 48 RU-29), so
//! that places of different types stand in variables of one type, as a Rust POU's in-outs do.
//!
//! It takes the stead of a trait object, whose table of functions is a constant with addresses,
//! which no program image holds (specification 44 §5.3): with one, a program built only when the
//! compiler could resolve every call through the table, so not with its in-outs in a list. The
//! functions of an [`AnyPlace`] are values of the code that makes it.

use core::marker::PhantomData;
use core::mem::MaybeUninit;
use core::ptr::NonNull;

/// The last parameter of each function that reaches a variable and is called through a pointer:
/// three bytes without a value, which cost nothing.
///
/// The build counts a call through a pointer as a call of every function of its types whose address
/// the module takes (specification 44 §8.5). This parameter gives these functions types that a
/// project's own function has only by design, so a read of a variable does not count as a call of
/// the project's function that makes it.
pub type Reach = MaybeUninit<[u8; 3]>;

/// The value of [`Reach`]: none.
pub const REACH: Reach = MaybeUninit::uninit();

/// How a value of type `T` is read from a place of type `P` and written into it.
pub trait Access<P, T> {
    /// The value that `place` holds.
    fn load(place: &P) -> T;
    /// Writes `value` into `place`.
    fn store(place: &P, value: &T);
}

/// The place of a value of type `T`, borrowed for `'a`.
pub struct AnyPlace<'a, T> {
    place: NonNull<()>,
    load: unsafe fn(NonNull<()>, Reach) -> T,
    store: unsafe fn(NonNull<()>, &T, Reach),
    borrowed: PhantomData<&'a ()>,
}

impl<'a, T> AnyPlace<'a, T> {
    /// The place `place`, which `A` reads and writes.
    #[inline]
    #[must_use]
    pub fn new<P, A: Access<P, T>>(place: &'a P) -> Self {
        Self {
            place: NonNull::from(place).cast(),
            load: load_from::<P, T, A>,
            store: store_into::<P, T, A>,
            borrowed: PhantomData,
        }
    }

    /// The value that the place holds.
    #[inline]
    #[must_use]
    #[allow(unsafe_code)]
    pub fn load(&self) -> T {
        // SAFETY: `new` made the function for the type of the place at this address, which stays
        // borrowed for `'a`.
        unsafe { (self.load)(self.place, REACH) }
    }

    /// Writes `value` into the place.
    #[inline]
    #[allow(unsafe_code)]
    pub fn store(&self, value: &T) {
        // SAFETY: as in `load`.
        unsafe { (self.store)(self.place, value, REACH) }
    }
}

/// The value of the place at `place`.
///
/// # Safety
///
/// A `P` lies at `place`, borrowed for the call.
#[allow(unsafe_code)]
unsafe fn load_from<P, T, A: Access<P, T>>(place: NonNull<()>, _: Reach) -> T {
    // SAFETY: the caller's promise.
    A::load(unsafe { place.cast::<P>().as_ref() })
}

/// Writes `value` into the place at `place`.
///
/// # Safety
///
/// As [`load_from`].
#[allow(unsafe_code)]
unsafe fn store_into<P, T, A: Access<P, T>>(place: NonNull<()>, value: &T, _: Reach) {
    // SAFETY: the caller's promise.
    A::store(unsafe { place.cast::<P>().as_ref() }, value);
}

#[cfg(test)]
#[path = "any_place_tests.rs"]
mod tests;
