//! What each call of a block family may use (specification 48 RU-95): the context of each of
//! [`Family`]'s methods, and the entries that the generated module gives the kernel.

use core::marker::PhantomData;

use trust_plc_abi::library::{exchange, form, reason, Handle};
use trust_plc_abi::module::library::{BufferError, Facts, Id, Kernel, Previous};
use trust_plc_abi::{library, Plain, State};

use super::members::{Buf, In, MemberPlace, Members, Named, Optional, Out, NO_MEMBER};
#[cfg(doc)]
use super::Family;
use crate::{Fault, FaultCode, Placed};

/// Declares the context of one method, with what every context gives.
macro_rules! context {
    ($(#[$doc:meta])* $name:ident { $($field:ident: $ty:ty),* }) => {
        $(#[$doc])*
        pub struct $name<'c, F> {
            facts: Facts<'c>,
            kernel: Kernel<'c>,
            $($field: $ty,)*
            family: PhantomData<fn() -> F>,
        }

        impl<'c, F> $name<'c, F> {
            fn new(facts: Facts<'c>, kernel: Kernel<'c> $(, $field: $ty)*) -> Self {
                Self {
                    facts,
                    kernel,
                    $($field,)*
                    family: PhantomData,
                }
            }

            /// The family's instances, whatever their kinds, in the order in which the exchange
            /// serves them (specification 44 NX-24).
            pub fn instances(&self) -> impl ExactSizeIterator<Item = Id> + Clone + use<F> {
                self.facts.instances()
            }

            /// The instance that has the number `number`, such as one that a record kept; none for a
            /// number that no instance has.
            #[must_use]
            pub fn instance(&self, number: u32) -> Option<Id> {
                self.facts.instance(number)
            }

            /// An instance's kind as its bit, which the family's constant for the kind holds.
            #[must_use]
            #[inline]
            pub fn kind(&self, id: Id) -> u64 {
                1_u64.checked_shl(self.facts.kind(id)).unwrap_or(0)
            }

            /// The runtime's monotonic clock of real time when the call began, in nanoseconds.
            #[must_use]
            pub fn now_ns(&self) -> i64 {
                self.facts.now_ns
            }

            /// The fault `code` for the method to return, with the instance that it concerns, or
            /// none, and three numbers of detail for the user (specification 44 NX-32). A call has
            /// one record for these, so a method returns the fault that it made last.
            #[must_use = "the method returns the fault that it makes"]
            pub fn fault(&mut self, code: FaultCode, id: Option<Id>, detail: [i64; 3]) -> Fault {
                self.kernel.fault(code, id, detail)
            }
        }
    };
}

context!(
    /// The context of [`Family::exchange`]: the family's blocks, their buffers and the records that the
    /// tools see.
    ///
    /// The kernel checks every call of these functions. One that only faulty library code makes, such as
    /// one with a member of another kind, does nothing and gives an error, and the kernel ends the
    /// exchange with that fault whatever the method returns (specification 44 NX-25).
    Exchange { members: Members }
);
context!(
    /// The context of [`Family::renumber`].
    Renumber {}
);
context!(
    /// The context of [`Family::operation`].
    Operation {}
);
context!(
    /// The context of [`Family::stop`].
    Stop {}
);
context!(
    /// The context of [`Family::retire`].
    Retire { retired: Id }
);
context!(
    /// The context of [`Converts::convert`](super::Converts::convert).
    Convert {}
);

/// The variable that the program connected to a buffer of a block, for the exchange that asked for it
/// ([`Exchange::buffer`]). No record can keep it: in the next cycle the program may have connected
/// another variable, which the block asks for again.
///
/// ```compile_fail,E0277
/// use trust_plc::family::prelude::*;
///
/// #[derive(Clone, Copy, State)]
/// #[repr(C)]
/// pub struct Kept {
///     buffer: Buffer,
/// }
/// # fn main() {}
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Buffer(library::Buffer);

impl Buffer {
    /// The bytes of the variable.
    #[must_use]
    #[allow(clippy::len_without_is_empty)]
    pub const fn len(&self) -> u32 {
        self.0.len
    }
}

impl<F> Exchange<'_, F> {
    /// Whether this is the first exchange since the program started.
    #[must_use]
    pub fn first_since_start(&self) -> bool {
        self.facts.call & exchange::FIRST_SINCE_START != 0
    }

    /// Whether this is the first exchange since an online change.
    #[must_use]
    pub fn first_since_change(&self) -> bool {
        self.facts.call & exchange::FIRST_SINCE_CHANGE != 0
    }

    /// The logical time of the cycle, in nanoseconds, which the program's `TIME()` counts too.
    #[must_use]
    pub fn logical_ns(&self) -> i64 {
        self.facts.logical_ns
    }

    /// The value of a member.
    ///
    /// # Errors
    ///
    /// Misuse: a member of another kind than the instance's.
    #[inline]
    pub fn read<T>(&mut self, id: Id, member: impl Into<In<F, T>>) -> Result<T, Fault>
    where
        T: Placed<Area: Plain>,
    {
        let number = self.number(id, member.into().place);
        self.kernel.read(id, number, T::load)
    }

    /// Writes a member. A value that the member holds already changes nothing.
    ///
    /// # Errors
    ///
    /// Misuse: a member of another kind than the instance's.
    #[inline]
    pub fn write<T>(&mut self, id: Id, member: Out<F, T>, value: T) -> Result<(), Fault>
    where
        T: Placed<Area: Plain> + Copy,
    {
        let number = self.number(id, member.place);
        self.kernel.write(id, number, |area| value.store(area))
    }

    /// The optional member as the instance has it, or none when its type does not have it.
    #[must_use]
    pub fn member<M: Named>(&self, id: Id, member: Optional<M>) -> Option<M> {
        (self.number(id, member.place) != NO_MEMBER).then(|| M::__at(member.place))
    }

    /// The variable that the program connected to a buffer of the block, for this call, or why it is
    /// none, which the block shows as its result.
    ///
    /// # Errors
    ///
    /// Misuse: a member of another kind than the instance's.
    pub fn buffer(&mut self, id: Id, member: Buf<F>) -> Result<Result<Buffer, BufferError>, Fault> {
        let number = self.number(id, member.place);
        Ok(self.kernel.buffer(id, number)?.map(Buffer))
    }

    /// Reads the bytes of `buffer` from `offset` on into `out`.
    ///
    /// # Errors
    ///
    /// Misuse: bytes past its end.
    pub fn buffer_read(
        &mut self,
        buffer: &Buffer,
        offset: u32,
        out: &mut [u8],
    ) -> Result<(), Fault> {
        self.kernel.buffer_read(&buffer.0, offset, out)
    }

    /// Writes `bytes` into `buffer` from `offset` on.
    ///
    /// # Errors
    ///
    /// Misuse: bytes past its end.
    pub fn buffer_write(
        &mut self,
        buffer: &Buffer,
        offset: u32,
        bytes: &[u8],
    ) -> Result<(), Fault> {
        self.kernel.buffer_write(&buffer.0, offset, bytes)
    }

    /// Asks the kernel to call [`Family::operation`] right after this exchange point, for the work
    /// that the exchange left in the records.
    pub fn wake(&mut self) {
        self.kernel.wake();
    }

    /// The number that a member has in the instance's own type.
    #[inline]
    fn number(&self, id: Id, member: MemberPlace) -> u32 {
        self.members.number(id, self.facts.kind(id), member)
    }
}

/// What a record that a family stages is (specification 44 NX-28).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Form {
    /// The state of a block's link, as Live Values and `ctl` show it.
    LinkState = form::LINK_STATE,
    /// An event for the event store.
    Event = form::EVENT,
    /// A link that is no more.
    LinkRemoval = form::LINK_REMOVAL,
}

macro_rules! stages {
    ($($name:ident),*) => {$(
        impl<F> $name<'_, F> {
            /// Stages a record of an instance, or of the family for `None`, which the kernel
            /// publishes in the order of these calls once every family has had its call.
            ///
            /// # Errors
            ///
            /// Misuse: a record that the bounds of `#[stages]` leave no room for.
            pub fn stage(&mut self, id: Option<Id>, form: Form, record: &[u8]) -> Result<(), Fault> {
                self.kernel.stage(id, form as u32, record)
            }
        }
    )*};
}
stages!(Exchange, Stop, Retire);

macro_rules! continues {
    ($($name:ident),*) => {$(
        impl<F> $name<'_, F> {
            /// The number of the running program's instance that an online change continued in the
            /// instance, or none for an instance that started anew.
            ///
            /// # Errors
            ///
            /// The kernel's, when a call before it was misuse.
            pub fn continues(&mut self, id: Id) -> Result<Option<u32>, Fault> {
                self.kernel.continues(id)
            }
        }
    )*};
}
continues!(Exchange, Renumber, Convert);

impl<F> Renumber<'_, F> {
    /// Has the kernel close a handle of the family's own when the new program takes over.
    ///
    /// # Errors
    ///
    /// Misuse: a handle that the bounds of `#[stages]` leave no room for.
    pub fn close(&mut self, handle: Handle) -> Result<(), Fault> {
        self.kernel
            .stage(None, form::CLOSE_HANDLE, handle.as_bytes())
    }
}

/// Why the kernel calls an operation (specification 44 NX-27).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Reason {
    /// A handle of the family became ready.
    Ready = reason::READY,
    /// The time that the last call gave [`Operation::run_at`] has come.
    Time = reason::DEADLINE,
    /// The exchange called [`Exchange::wake`].
    Wake = reason::WAKE,
    /// The first call since the program started, or since an online change gave the operation its
    /// instances.
    First = reason::FIRST,
    /// The policy that a handle of the family was opened under changed.
    Policy = reason::POLICY,
    /// The last call left work with [`Operation::more`].
    More = reason::MORE,
}

impl<F> Operation<'_, F> {
    /// Whether `reason` is one of the reasons for this call.
    #[must_use]
    pub fn called_for(&self, reason: Reason) -> bool {
        self.facts.call & reason as u32 != 0
    }

    /// Asks for the next call at `time_ns` of the clock of [`now_ns`](Self::now_ns), or earlier when
    /// another reason comes. Of the times that one call names, for several instances, the earliest
    /// holds.
    pub fn run_at(&mut self, time_ns: i64) {
        self.kernel.run_at(time_ns);
    }

    /// Asks for the next call as soon as the kernel can give it: there is work left that needs no
    /// other reason.
    pub fn more(&mut self) {
        self.kernel.more();
    }
}

impl<F> Retire<'_, F> {
    /// The instance that the online change removes.
    #[must_use]
    pub fn retired(&self) -> Id {
        self.retired
    }
}

impl<'c, F> Convert<'c, F> {
    /// The version of the running program's records, which `#[trust_family]` named in its library.
    #[must_use]
    pub fn previous_version(&self) -> u32 {
        self.facts.previous_version
    }

    /// The running program's records, which had the types `S`, shared, and `I`, of an instance, in
    /// its version.
    ///
    /// # Errors
    ///
    /// `ModuleInternal`, with the version and the bytes of the records, which are not of these types.
    pub fn previous<S: State, I: State>(&mut self) -> Result<Previous<'c, S, I>, Fault> {
        let bytes = self.facts.previous;
        Previous::of(bytes).ok_or_else(|| {
            let len = i64::try_from(bytes.len()).unwrap_or(i64::MAX);
            let detail = [i64::from(self.facts.previous_version), len, 0];
            self.fault(FaultCode::ModuleInternal, None, detail)
        })
    }
}

/// What `#[trust_family]` gives a family that declares `converts_from`.
#[diagnostic::on_unimplemented(
    message = "nothing calls the `convert` of `{Self}`: its `#[trust_family]` declares no version that it \
               reads, `converts_from = ...`"
)]
pub trait ConvertsFrom {}

/// The entries of a family's library code, which the generated module gives the kernel with the
/// program's `KINDS`.
pub mod entries {
    use trust_plc_abi::library::{exchange::RENUMBER, lifecycle, LibCx};
    use trust_plc_abi::module::library::{run, Call};

    use super::{Convert, Exchange, FaultCode, Members, Operation, Renumber, Retire, Stop};
    use crate::family::{Converts, Family};
    use crate::Fault;

    /// The family's exchange, and its renumbering when an online change asks for that.
    pub fn exchange<F: Family, const KINDS: u64>(cx: *mut LibCx, members: Members) -> u32 {
        run(cx, |call: Call<'_, F::Shared, F::Instance>| {
            let (facts, mut records, kernel) = (call.facts, call.records, call.kernel);
            if facts.call & RENUMBER == 0 {
                F::exchange::<KINDS>(&mut records, &mut Exchange::new(facts, kernel, members))
            } else {
                F::renumber::<KINDS>(&mut records, &mut Renumber::new(facts, kernel))
            }
        })
    }

    /// The bytes of the family's shared record and of its record of one instance, and the alignment of
    /// both, which the build writes into the image (specification 48 RU-94).
    #[must_use]
    pub const fn records<F: Family>() -> [u64; 3] {
        let (shared, instance) = (align_of::<F::Shared>(), align_of::<F::Instance>());
        [
            size_of::<F::Shared>() as u64,
            size_of::<F::Instance>() as u64,
            if shared > instance { shared } else { instance } as u64,
        ]
    }

    /// The family's operation.
    pub fn operation<F: Family, const KINDS: u64>(cx: *mut LibCx) -> u32 {
        run(cx, |mut call: Call<'_, F::Shared, F::Instance>| {
            let mut cx = Operation::new(call.facts, call.kernel);
            F::operation::<KINDS>(&mut call.records, &mut cx)
        })
    }

    /// The family's lifecycle: Stop and Retire.
    pub fn lifecycle<F: Family, const KINDS: u64>(cx: *mut LibCx) -> u32 {
        run(cx, stop_or_retire::<F, KINDS>)
    }

    /// The lifecycle of a family that declares `converts_from`: Convert too.
    pub fn converting_lifecycle<F: Converts, const KINDS: u64>(cx: *mut LibCx) -> u32 {
        run(cx, |mut call: Call<'_, F::Shared, F::Instance>| {
            if call.facts.call == lifecycle::CONVERT {
                let mut cx = Convert::new(call.facts, call.kernel);
                F::convert::<KINDS>(&mut call.records, &mut cx)
            } else {
                stop_or_retire::<F, KINDS>(call)
            }
        })
    }

    fn stop_or_retire<F: Family, const KINDS: u64>(
        call: Call<'_, F::Shared, F::Instance>,
    ) -> Result<(), Fault> {
        let (facts, records, mut kernel) = (call.facts, call.records, call.kernel);
        match (facts.call, facts.retired) {
            (lifecycle::STOP, _) => {
                F::stop::<KINDS>(&records.to_read(), &mut Stop::new(facts, kernel))
            }
            (lifecycle::RETIRE, Some(retired)) => {
                F::retire::<KINDS>(&records.to_read(), &mut Retire::new(facts, kernel, retired))
            }
            (transition, _) => {
                let detail = [i64::from(transition), 0, 0];
                Err(kernel.fault(FaultCode::ModuleInternal, None, detail))
            }
        }
    }
}

#[cfg(test)]
mod tests;
