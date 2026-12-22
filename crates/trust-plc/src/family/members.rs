//! The members of a family's blocks that its exchange reads and writes (specification 48 RU-93), and
//! their numbers, which the build finds (specification 44 NX-25).

use core::marker::PhantomData;

use trust_plc_abi::module::library::Id;

/// The number of no member: an optional one that an instance's type does not have, or one of another
/// kind. The kernel answers a call that passes it as misuse.
pub(crate) const NO_MEMBER: u32 = u32::MAX;

/// The numbers of the members that a family's code names, which the build writes into the generated
/// module.
#[derive(Clone, Copy)]
pub struct Members {
    /// Where each instance's numbers begin in `numbers`.
    pub rows: &'static [u32],
    /// For each type that instances have, the numbers of its kind's members in the order in which
    /// the kind's `impl` declares them; `0xFFFF_FFFF` for an optional one that the type lacks.
    pub numbers: &'static [u32],
}

/// The members that a family's code names of the kind with the bit `KIND`, as the compiler read them
/// from the `impl` with `#[members]`. The generated module compares them with those that the build read
/// and gave numbers to, so no constant gets another member's number.
#[diagnostic::on_unimplemented(
    message = "the build read an `impl` with `#[members]` of `{Self}` that the compiler leaves out",
    note = "it stands under no `#[cfg]` (specification 48 RU-93)"
)]
pub trait NamedMembers<const KIND: u64> {
    /// The members as `trust_plc_decl::family::declared` writes them.
    const DECLARED: &'static str;
}

/// Whether two texts are the same, in a constant.
#[must_use]
pub const fn same(one: &str, other: &str) -> bool {
    let (one, other) = (one.as_bytes(), other.as_bytes());
    let mut at = 0;
    while at < one.len() && at < other.len() && one[at] == other[at] {
        at += 1;
    }
    at == one.len() && at == other.len()
}

/// A member as the constant that names it knows it: the kind's number and the member's place among
/// the constants of the kind.
#[derive(Clone, Copy)]
pub struct MemberPlace {
    kind: u32,
    place: u32,
}

impl MemberPlace {
    const fn new(kind: u64, place: u32) -> Self {
        Self {
            kind: kind.trailing_zeros(),
            place,
        }
    }
}

impl Members {
    /// The number that a member has in the type of the instance `id` of the kind `kind`.
    #[inline]
    pub(super) fn number(&self, id: Id, kind: u32, member: MemberPlace) -> u32 {
        let row = self.rows.get(id.number() as usize).copied();
        row.filter(|_| kind == member.kind)
            .and_then(|row| self.numbers.get(row.checked_add(member.place)? as usize))
            .copied()
            .unwrap_or(NO_MEMBER)
    }
}

/// What names a member that an instance has: [`In`], [`Out`] and [`Buf`].
pub trait Named: Copy {
    /// The name of the member at `place`.
    #[doc(hidden)]
    fn __at(place: MemberPlace) -> Self;
}

macro_rules! member {
    ($(#[$doc:meta])* $name:ident<F $(, $value:ident)?>) => {
        $(#[$doc])*
        pub struct $name<F $(, $value)?> {
            pub(super) place: MemberPlace,
            types: PhantomData<fn() -> (F, $($value)?)>,
        }

        impl<F $(, $value)?> $name<F $(, $value)?> {
            /// What `#[members]` makes of the declared name: the member at `place` among those of the
            /// kind whose bit is `kind`.
            #[doc(hidden)]
            #[must_use]
            pub const fn __numbered(kind: u64, place: u32) -> Self {
                Self {
                    place: MemberPlace::new(kind, place),
                    types: PhantomData,
                }
            }
        }

        impl<F $(, $value)?> Clone for $name<F $(, $value)?> {
            fn clone(&self) -> Self {
                *self
            }
        }

        impl<F $(, $value)?> Copy for $name<F $(, $value)?> {}

        impl<F $(, $value)?> Named for $name<F $(, $value)?> {
            fn __at(place: MemberPlace) -> Self {
                Self {
                    place,
                    types: PhantomData,
                }
            }
        }
    };
}

member!(
    /// A member of the family `F`'s blocks that the exchange reads, of the IEC type that the Rust
    /// type `T` stands for (specification 48 RU-25).
    In<F, T>
);
member!(
    /// A member of the family `F`'s blocks that the exchange writes, and may read: an output or an
    /// internal variable, of the IEC type that the Rust type `T` stands for.
    ///
    /// The exchange of another family does not take it:
    ///
    /// ```compile_fail,E0308
    /// # use trust_plc::family::prelude::*;
    /// # struct Sockets;
    /// # struct Clients;
    /// fn connected(cx: &mut Exchange<'_, Sockets>, id: Id, member: Out<Clients, bool>) {
    ///     let _ = cx.write(id, member, true);
    /// }
    /// ```
    Out<F, T>
);
member!(
    /// An in-out member `ARRAY[*] OF BYTE` of the family `F`'s blocks: a buffer of the program that
    /// the exchange reads and writes.
    Buf<F>
);

impl<F, T> From<Out<F, T>> for In<F, T> {
    fn from(member: Out<F, T>) -> Self {
        Self {
            place: member.place,
            types: PhantomData,
        }
    }
}

/// A member that only the types derived from a kind have: [`Exchange::member`](super::Exchange::member)
/// gives it for an instance that has it.
///
/// ```
/// use trust_plc::family::prelude::*;
///
/// struct Sockets;
///
/// fn show(
///     cx: &mut Exchange<'_, Sockets>,
///     id: Id,
///     result: Optional<Out<Sockets, u32>>,
/// ) -> Result<(), Fault> {
///     if let Some(result) = cx.member(id, result) {
///         cx.write(id, result, 7)?;
///     }
///     Ok(())
/// }
/// ```
///
/// Nothing takes it before:
///
/// ```compile_fail,E0308
/// # use trust_plc::family::prelude::*;
/// # struct Sockets;
/// fn show(cx: &mut Exchange<'_, Sockets>, id: Id, result: Optional<Out<Sockets, u32>>) {
///     let _ = cx.write(id, result, 7);
/// }
/// ```
#[derive(Clone, Copy)]
pub struct Optional<M> {
    pub(super) place: MemberPlace,
    member: PhantomData<fn() -> M>,
}

impl<M> Optional<M> {
    /// What `#[members]` makes of the declared name, as [`In::__numbered`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __numbered(kind: u64, place: u32) -> Self {
        Self {
            place: MemberPlace::new(kind, place),
            member: PhantomData,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::same;

    /// Catches a comparison that ends at the first difference in length or in a byte and calls the texts
    /// the same.
    #[test]
    fn only_equal_texts_are_the_same() {
        assert!(same("Port: Buf; ", "Port: Buf; "));
        assert!(same("", ""));
        for (one, other) in [
            ("Port", "Por"),
            ("Por", "Port"),
            ("Port", "Part"),
            ("", "P"),
        ] {
            assert!(!same(one, other), "{one} {other}");
        }
    }
}
