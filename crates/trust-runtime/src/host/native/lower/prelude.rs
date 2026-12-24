/// The program library's and the interface's Rust names every generated crate uses.
pub(in crate::native) const PRELUDE_IMPORTS: &str = "use core::cell::Cell;
use trust_plc_abi::{self as abi, plain_struct, Cx, Fault, Plain, Str, WStr};
use trust_plc_abi::module::{fault, recurse, run, stmt as st, tick, Areas};
use trust_plc_lib as lib;
";

/// The items every generated crate's code uses, public so that layer 3 takes them from layer 1
/// when the project's crate calls Structured Text (specification 48 §9.2).
pub(in crate::native) const PRELUDE_ITEMS: &str = "
pub type R<T> = Result<T, Fault>;

/// A value copied into a place of its type: a scalar, a string, an array, a structure.
pub trait Assign {
    fn assign(&self, source: &Self);
}

impl<T: Copy> Assign for Cell<T> {
    #[inline]
    fn assign(&self, source: &Self) {
        self.set(source.get());
    }
}

impl<const N: usize> Assign for Str<N> {
    #[inline]
    fn assign(&self, source: &Self) {
        lib::assign(self.view(), source.view());
    }
}

impl<const N: usize> Assign for WStr<N> {
    #[inline]
    fn assign(&self, source: &Self) {
        lib::assign_wide(self.view(), source.view());
    }
}

impl<T: Assign, const N: usize> Assign for [T; N] {
    #[inline]
    fn assign(&self, source: &Self) {
        for (target, value) in self.iter().zip(source.iter()) {
            target.assign(value);
        }
    }
}

impl<const N: usize> Assign for abi::OpenRef<N> {
    #[inline]
    fn assign(&self, source: &Self) {
        self.copy_from(source);
    }
}

/// Cells of the type of `like` that hold zeros.
#[inline]
pub fn blank<T: Plain>(_like: &T) -> T {
    T::ZEROED
}

/// The reference `r` to an instance as a reference to its part of a base type, which lies first in
/// it and spans `extent` bytes, as `REF` takes it (IEC §6.4.4.10.3); `NULL` stays `NULL`.
#[inline]
pub fn as_base(r: abi::RefValue, extent: u32) -> abi::RefValue {
    if r.kind == abi::RefValue::NULL {
        r
    } else {
        abi::RefValue { extent, ..r }
    }
}

/// Whether two references or interface values name the same variable or instance, whatever type
/// each was taken as (an instance of a derived type as its base spans less); two pointers, when
/// they point at the same place, whatever object each reaches (specification 44 §7.3).
#[inline]
pub fn same_target(a: abi::RefValue, b: abi::RefValue) -> bool {
    a.kind == b.kind
        && a.area == b.area
        && (a.kind == abi::RefValue::POINTER || a.position == b.position)
        && a.offset == b.offset
        && a.generation == b.generation
}

/// `named` when it names bytes of a string or code units of a `WSTRING` (`TEXT_BYTES`,
/// `TEXT_UNITS`), so that a reference to an element it names names that string too and a write
/// through it sets the string's length (docs/IEC_DEVIATIONS.md DEV-039, DEV-046); `fresh`, a
/// reference to the element itself, otherwise.
#[inline]
pub fn text_bytes_or(named: abi::RefValue, fresh: abi::RefValue) -> abi::RefValue {
    if named.kind == abi::RefValue::TEXT_BYTES || named.kind == abi::RefValue::TEXT_UNITS {
        named
    } else {
        fresh
    }
}

/// The string that a string `VAR_IN_OUT` of a function or a method names: the caller's string, of
/// any capacity of its family (docs/IEC_DEVIATIONS.md DEV-035), seen through the capacity `limit`
/// that the in-out declares, so that it reads and writes at most that many characters and never
/// more than the caller's string holds (specification 44 §7.3).
#[inline]
pub fn within(view: abi::StrView<'_>, limit: usize) -> abi::StrView<'_> {
    abi::StrView {
        len: view.len,
        data: &view.data[..limit.min(view.data.len())],
    }
}

/// [`within`] for a `WSTRING`.
#[inline]
pub fn within_wide(view: abi::WStrView<'_>, limit: usize) -> abi::WStrView<'_> {
    abi::WStrView {
        len: view.len,
        data: &view.data[..limit.min(view.data.len())],
    }
}

/// The text of a string in-out, which reads and is written as a string's text is (`Str::view`).
pub trait AsView {
    type Text;
    fn view(&self) -> Self::Text;
}

impl<'a> AsView for abi::StrView<'a> {
    type Text = abi::StrView<'a>;
    #[inline]
    fn view(&self) -> abi::StrView<'a> {
        *self
    }
}

impl<'a> AsView for abi::WStrView<'a> {
    type Text = abi::WStrView<'a>;
    #[inline]
    fn view(&self) -> abi::WStrView<'a> {
        *self
    }
}

/// A reference of `kind` to the caller's string that a string in-out names, whose length lies in
/// `len`, as a variable of the type `T` that the in-out declares (specification 44 §7.3): the
/// caller's string when it holds as many characters as `T` (`whole`); a shorter one is no such
/// variable (`TypeMismatch`).
#[inline]
pub fn refer_text<T: Plain>(
    cx: &mut Cx,
    areas: &Areas<'_>,
    len: &Cell<u16>,
    whole: bool,
    kind: u8,
) -> R<abi::RefValue> {
    if !whole {
        return Err(fault(cx, abi::FaultCode::TypeMismatch, 0, 0, 0));
    }
    let start = areas.refer_elements(cx, core::slice::from_ref(len), kind)?;
    Ok(abi::RefValue {
        extent: core::mem::size_of::<T>() as u32,
        ..start
    })
}

/// The members of a `STRUCT OVERLAP` (specification 02 §3.6; specification 44 §6.2): views of the
/// bytes each takes of the structure's backing, read and written in the target's byte order, so
/// that a write through one member is read through every member that shares its bits.
pub mod ov {
    use core::cell::Cell;
    use core::marker::PhantomData;

    /// The bytes of a member of the elementary type `T`.
    pub struct At<'a, T> {
        bytes: &'a [Cell<u8>],
        value: PhantomData<T>,
    }

    impl<'a, T> At<'a, T> {
        #[inline]
        pub fn new(bytes: &'a [Cell<u8>]) -> Self {
            Self {
                bytes,
                value: PhantomData,
            }
        }
    }

    macro_rules! views {
        ($($t:ty),*) => {$(
            impl At<'_, $t> {
                #[inline]
                pub fn get(&self) -> $t {
                    let mut bytes = [0u8; core::mem::size_of::<$t>()];
                    for (byte, cell) in bytes.iter_mut().zip(self.bytes) {
                        *byte = cell.get();
                    }
                    <$t>::from_ne_bytes(bytes)
                }

                #[inline]
                pub fn set(&self, value: $t) {
                    for (cell, byte) in self.bytes.iter().zip(value.to_ne_bytes()) {
                        cell.set(byte);
                    }
                }
            }
        )*};
    }

    views!(u8, i8, u16, i16, u32, i32, u64, i64, f32, f64);

    impl<'a, T> At<'a, T> {
        /// The member of type `T` `offset` bytes into `region`.
        #[inline]
        pub fn in_region(region: Region<'a>, offset: usize) -> Self {
            Self::new(region.bytes(offset, core::mem::size_of::<T>()))
        }

        /// The bytes that the member takes.
        #[inline]
        pub fn bytes(&self) -> &'a [Cell<u8>] {
            self.bytes
        }
    }

    /// The variable of type `T` that lies at `bytes`, all the bytes of a member or an element of a
    /// backing, for a reference to it or an in-out (specification 44 §7.3). The build lets through
    /// only a member whose address the alignment of `T` divides.
    #[inline]
    pub fn variable<'s, T: super::Plain>(
        cx: &mut super::Cx,
        areas: &super::Areas<'s>,
        bytes: &[Cell<u8>],
    ) -> super::R<&'s T> {
        let reference = areas.refer_elements(cx, bytes, super::abi::RefValue::VARIABLE)?;
        areas.deref(cx, &reference)
    }

    /// A `BOOL` member: one bit of a byte, read and written as a stored `BOOL`, 0 or 1.
    pub struct Bit<'a> {
        byte: &'a [Cell<u8>],
        bit: u8,
    }

    impl<'a> Bit<'a> {
        #[inline]
        pub fn new(byte: &'a Cell<u8>, bit: u8) -> Self {
            Self {
                byte: core::slice::from_ref(byte),
                bit,
            }
        }

        /// The bit `bit` of the byte `offset` bytes into `region`.
        #[inline]
        pub fn in_region(region: Region<'a>, offset: usize, bit: u8) -> Self {
            Self {
                byte: region.bytes(offset, 1),
                bit,
            }
        }

        /// The byte that holds the bit.
        #[inline]
        pub fn bytes(&self) -> &'a [Cell<u8>] {
            self.byte
        }

        #[inline]
        pub fn get(&self) -> u8 {
            self.byte.first().map_or(0, |byte| (byte.get() >> self.bit) & 1)
        }

        #[inline]
        pub fn set(&self, value: u8) {
            if let Some(byte) = self.byte.first() {
                let mask = 1u8 << self.bit;
                let old = byte.get();
                byte.set(if value != 0 { old | mask } else { old & !mask });
            }
        }
    }

    /// The bytes of a structure or an array that lies in a backing from `at` on, as the bytes of
    /// its own layout (IEC §6.4.4.7.1): its members and its elements are views of those bytes.
    #[derive(Clone, Copy)]
    pub struct Region<'a> {
        bytes: &'a [Cell<u8>],
        at: usize,
    }

    impl<'a> Region<'a> {
        #[inline]
        pub fn new(bytes: &'a [Cell<u8>], at: usize) -> Self {
            Self { bytes, at }
        }

        /// The region itself: the generated code writes a region's expression as this call.
        #[inline]
        pub fn of(region: Self) -> Self {
            region
        }

        /// The region that starts `offset` bytes further.
        #[inline]
        pub fn sub(self, offset: usize) -> Self {
            Self {
                bytes: self.bytes,
                at: self.at.saturating_add(offset),
            }
        }

        /// The `len` bytes `offset` bytes into the region; none past the backing, which the
        /// layout rules out, so that no access can panic.
        #[inline]
        pub fn bytes(self, offset: usize, len: usize) -> &'a [Cell<u8>] {
            let start = self.at.saturating_add(offset);
            self.bytes
                .get(start..start.saturating_add(len))
                .unwrap_or(&[])
        }

        /// The element `index` of an array of `count` elements of `stride` bytes from `lower` that
        /// lies at the region's start, or the fault of an index outside the array.
        #[inline]
        pub fn element(
            self,
            cx: &mut super::Cx,
            index: i64,
            lower: i64,
            count: usize,
            stride: usize,
        ) -> super::R<Self> {
            match usize::try_from(index.wrapping_sub(lower))
                .ok()
                .filter(|offset| *offset < count)
            {
                Some(offset) => Ok(self.sub(offset.saturating_mul(stride))),
                None => {
                    let upper = lower.saturating_add(i64::try_from(count).unwrap_or(i64::MAX) - 1);
                    Err(super::fault(
                        cx,
                        super::abi::FaultCode::IndexOutOfBounds,
                        index,
                        lower,
                        upper,
                    ))
                }
            }
        }
    }

    /// Copies the bytes `source` into `target`, as far as both reach.
    #[inline]
    pub fn copy(target: &[Cell<u8>], source: &[Cell<u8>]) {
        for (cell, byte) in target.iter().zip(source) {
            cell.set(byte.get());
        }
    }
}
";
