//! Library code in Rust (specification 48 §4.5): the code of a library's function blocks that runs
//! beside the program, such as the sockets of Comm's TCP and UDP blocks.
//!
//! Blocks that one engine serves form a family, a type that implements [`Family`]. The kernel calls
//! it at the program's exchange point in every cycle, where it reads and writes its blocks, and
//! between the cycles for its work, such as that of a network (specification 44 §8.11). Each method
//! gets the family's records, which keep its state between the calls, and a context with what that
//! call may use.

pub(crate) mod calls;
pub(crate) mod members;

pub use calls::{Buffer, Convert, Exchange, Form, Operation, Reason, Renumber, Retire, Stop};
pub use members::{Buf, In, Named, Optional, Out};
pub use trust_plc_abi::library::Handle;
pub use trust_plc_abi::module::library::{BufferError, Id, Previous};
pub use trust_plc_abi::State;

use trust_plc_abi::module::library;

use crate::Fault;

/// The records of the family `F` for a call that only reads them (specification 48 RU-94).
pub type Records<'c, F> = library::Records<'c, <F as Family>::Shared, <F as Family>::Instance>;

/// The records of the family `F` for a call that may write them: one at a time.
pub type RecordsMut<'c, F> =
    library::RecordsMut<'c, <F as Family>::Shared, <F as Family>::Instance>;

/// A block family: the code that serves the function blocks of a library that one engine runs
/// (specification 48 RU-93).
///
/// `KINDS` has a bit for each kind that the program has an instance of, so that code under a test of
/// a kind's bit is linked only when the program needs it. An error ends the call with its fault,
/// which is the program's (specification 44 NX-32).
pub trait Family: Sized {
    /// The record that the instances share, such as the servers of one port; `()` for none.
    type Shared: State;
    /// The record of each instance.
    type Instance: State;

    /// The exchange with the blocks in every cycle, before the program's tasks: reads their inputs
    /// and writes the results of the family's operation.
    ///
    /// # Errors
    ///
    /// A fault, which ends the cycle before the tasks run.
    fn exchange<const KINDS: u64>(
        records: &mut RecordsMut<'_, Self>,
        cx: &mut Exchange<'_, Self>,
    ) -> Result<(), Fault>;

    /// An online change gave the instances of the new program their records: rebuilds what the shared
    /// record holds about them, in their new order, and closes the handles that none of them needs.
    ///
    /// # Errors
    ///
    /// A fault, which refuses the change.
    fn renumber<const KINDS: u64>(
        records: &mut RecordsMut<'_, Self>,
        cx: &mut Renumber<'_, Self>,
    ) -> Result<(), Fault>;

    /// The family's work beside the program's cycles, a bounded piece of it for each call.
    ///
    /// # Errors
    ///
    /// A fault, which ends the program's next cycle before its tasks run.
    fn operation<const KINDS: u64>(
        records: &mut RecordsMut<'_, Self>,
        cx: &mut Operation<'_, Self>,
    ) -> Result<(), Fault>;

    /// The program stops, restarts or loses the family in an online change: ends what the library
    /// ends for its blocks then.
    ///
    /// # Errors
    ///
    /// A fault, which the kernel records; an online change is refused.
    fn stop<const KINDS: u64>(
        records: &Records<'_, Self>,
        cx: &mut Stop<'_, Self>,
    ) -> Result<(), Fault>;

    /// An online change removes [`Retire::retired`]: ends what the library ends for it.
    ///
    /// # Errors
    ///
    /// A fault, which refuses the change.
    fn retire<const KINDS: u64>(
        records: &Records<'_, Self>,
        cx: &mut Retire<'_, Self>,
    ) -> Result<(), Fault>;
}

/// The code of a family that declares `converts_from`, and of no other: an online change from a
/// version of the library whose records differ calls it (specification 48 RU-93).
#[diagnostic::on_unimplemented(
    message = "`{Self}` declares `converts_from`: implement `trust_plc::family::Converts` for it",
    label = "its `convert` is missing"
)]
pub trait Converts: Family + calls::ConvertsFrom {
    /// Makes this version's records from those of [`Convert::previous`].
    ///
    /// # Errors
    ///
    /// A fault, which refuses the change.
    fn convert<const KINDS: u64>(
        records: &mut RecordsMut<'_, Self>,
        cx: &mut Convert<'_, Self>,
    ) -> Result<(), Fault>;
}

/// The bytes that a staged record of `len` bytes takes in its family's queue (specification 44
/// NX-28), which the bounds of `#[stages]` count (specification 48 RU-96): its length rounded up to
/// 8, and 8 more.
#[must_use]
pub const fn queued(len: u32) -> u64 {
    // `u64::from` is no const function.
    (len as u64).next_multiple_of(8) + 8
}

/// What a library's file with a block family imports with `use trust_plc::family::prelude::*;`.
pub mod prelude {
    pub use super::{
        queued, Buf, Buffer, BufferError, Convert, Converts, Exchange, Family, Form, Handle, Id,
        In, Operation, Optional, Out, Previous, Reason, Records, RecordsMut, Renumber, Retire,
        State, Stop,
    };
    pub use crate::{
        Byte, Char, Date, Dt, Dword, Fault, FaultCode, LDate, LTime, LTod, Ldt, Lword, Str, Time,
        Tod, WChar, WStr, Word,
    };
}
