//! The values of a family's records, which the kernel keeps as bytes (specification 48 RU-94).

use crate::library::Handle;

/// A value of a family's records: an integer, a real, a [`Handle`], an array of values, or a
/// structure that derives it.
///
/// # Safety
///
/// Every bit pattern of the type's size is a value of it, it has no padding, it needs an alignment of
/// 8 at most, and it holds no cell, reference or pointer.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot lie in a record of library code",
    label = "a record holds integers, `f32`, `f64`, `Handle`, arrays of these, and `#[repr(C)]` \
             structures with `#[derive(State)]` (specification 48 RU-94)"
)]
#[allow(unsafe_code)]
pub unsafe trait State: Copy + 'static {
    /// The bytes of the value as a record holds them, such as those of a record to stage.
    #[must_use]
    fn as_bytes(&self) -> &[u8] {
        let bytes = core::ptr::from_ref(self).cast();
        // SAFETY: the value has no padding, so that each of its bytes is initialized, and no cell, so
        // that none changes while the slice borrows it.
        unsafe { core::slice::from_raw_parts(bytes, size_of::<Self>()) }
    }
}

macro_rules! state {
    ($($ty:ty),*) => {$(
        // SAFETY: an integer and a real have a value for every bit pattern, no padding and an
        // alignment of 8 at most on every target; a handle is a `u32`, and `()` has no bytes.
        #[allow(unsafe_code)]
        unsafe impl State for $ty {}
    )*};
}
state!(u8, i8, u16, i16, u32, i32, u64, i64, f32, f64, Handle, ());

/// What `#[derive(State)]` writes for the structure `$record` with the fields `$field`, whose padding
/// `$padding` tells its author about.
#[doc(hidden)]
#[macro_export]
macro_rules! __state {
    ($record:ident, $padding:literal $(, $field:ty)*) => {
        const _: () = {
            // By this crate's paths: a macro or a crate of the library's own could bear a name.
            const fn size<T: $crate::State>() -> usize {
                $crate::__core::mem::size_of::<T>()
            }
            $crate::__core::assert!(
                $crate::__core::mem::size_of::<$record>() == 0 $(+ size::<$field>())*,
                $padding
            );
        };
        // SAFETY: the derive writes this for a `#[repr(C)]` structure, which holds its fields in
        // their order and padding. Each field is a `State`, and by its size it has no padding.
        unsafe impl $crate::State for $record {}
    };
}

// SAFETY: an array is its elements one after the other, without a gap.
#[allow(unsafe_code)]
unsafe impl<T: State, const N: usize> State for [T; N] {}
