//! A diagnosis's questions to the network as futures (specification 49 §8 item 4; specification 34
//! PORT-05). A chip asks its network a question in one poll of its loop and takes the answer in a
//! later one, so a diagnosis's steps cannot wait for a call to return. [`PollProbe`] gives each
//! question as a future that is ready when its answer is in, and [`Blocking`] gives a [`Probe`]
//! whose questions answer before they return the same shape, so that one set of steps, with their
//! words, serves a computer and a chip.

use core::future::{ready, Future};
use core::net::{Ipv4Addr, SocketAddrV4};
use core::pin::pin;
use core::task::{Context, Poll, Waker};

use super::{Failure, Probe, Resolution};

/// What a diagnosis asks the network, as [`Probe`] asks it, each question a future that is ready
/// with its answer: a runtime that cannot wait leaves the future pending until a later poll finds
/// the answer in.
pub trait PollProbe {
    /// Milliseconds on a clock that only goes forward.
    fn now_ms(&mut self) -> u64;

    /// The IPv4 addresses `name` resolves to at `port`, as an attempt resolves it, unless `within_ms`
    /// passes first.
    fn resolve(
        &mut self,
        name: &str,
        port: u16,
        within_ms: u64,
    ) -> impl Future<Output = Resolution>;

    /// The address of this device that it would send from to reach `to`, found without sending
    /// anything on the network; the operating system's code for why none reaches `to`, when it
    /// gives one.
    fn route(&mut self, to: Ipv4Addr) -> impl Future<Output = Result<Ipv4Addr, Option<i32>>>;

    /// A test connection to `to`, closed at once, unless `within_ms` passes first; the failure an
    /// attempt gives for what happened, `timeout` being the block's `Timeout` as the program gave
    /// it (§7).
    fn test(
        &mut self,
        to: SocketAddrV4,
        within_ms: u64,
        timeout: &str,
    ) -> impl Future<Output = Result<(), Failure>>;
}

/// A [`Probe`] that answers each question before it returns, as questions that are already
/// answered when they are asked.
pub(super) struct Blocking<'a, P>(pub(super) &'a mut P);

impl<P: Probe> PollProbe for Blocking<'_, P> {
    fn now_ms(&mut self) -> u64 {
        self.0.now_ms()
    }

    fn resolve(
        &mut self,
        name: &str,
        port: u16,
        within_ms: u64,
    ) -> impl Future<Output = Resolution> {
        ready(self.0.resolve(name, port, within_ms))
    }

    fn route(&mut self, to: Ipv4Addr) -> impl Future<Output = Result<Ipv4Addr, Option<i32>>> {
        ready(self.0.route(to))
    }

    fn test(
        &mut self,
        to: SocketAddrV4,
        within_ms: u64,
        timeout: &str,
    ) -> impl Future<Output = Result<(), Failure>> {
        ready(self.0.test(to, within_ms, timeout))
    }
}

/// Runs `future` to its end. A future that only awaits answered questions is ready at its first
/// poll, so this never waits: the waker that polls it has nothing to wake.
pub(super) fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
    }
}
