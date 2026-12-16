//! A diagnosis of a socket block in the resource loop (specification 49 §8 item 4; specification 34
//! PORT-05, "A diagnosis of a socket block").
//!
//! The request is read, checked and audited in its pass. That pass begins the diagnosis in the
//! program's socket blocks (`DeviceBlocks::begin_diagnosis`), which asks the network one question at
//! a time, and the loop holds the reply: it is the one reply in flight, so the loop reads no further
//! request, from any link, until the steps end (specification 34 PORT-05). Each pass of the loop,
//! and each pass of a debugger's hold on a scan, takes the steps one pass further
//! ([`Shell::step_diagnosis`]), which does a bounded amount of work and never waits for the
//! network, so that no scan waits for a diagnosis. The reply is written when the steps end: the
//! report, or the refusal of a block that the program no longer has.

use alloc::string::String;
use core::cell::RefCell;

use smol_str::SmolStr;
use trust_runtime_core::ports::{ControlLink, MonotonicClock, RunnerWait};

use super::host::ProgramView;
use super::shell::Shell;
use super::stepping::LentProgram;
use super::{ResourceCycle, Runner, RunnerPlatform};
use crate::protocol::ControlResponse;
use crate::sockets::blocks::Diagnosed;
use crate::sockets::diagnose::{no_block, report_json};

/// The diagnosis that the loop holds the reply of.
#[derive(Default)]
pub(super) struct DiagnosisState(RefCell<Parts>);

/// The parts of the state, behind its one cell.
#[derive(Default)]
struct Parts {
    /// The link of a diagnosis that the request being answered began; the loop takes this once it
    /// has answered.
    began: Option<String>,
    /// The diagnosis whose reply the loop holds.
    held: Option<Held>,
}

/// The reply a diagnosis is owed.
struct Held {
    /// The request number, which the reply carries.
    id: u64,
    /// The record of the audit of the request, which the reply carries too.
    audit_id: Option<SmolStr>,
    /// The link that the request named, which the refusal of a block that is gone gives.
    link: String,
}

impl DiagnosisState {
    /// Runs `operation` on the parts, or `None` when they are in use.
    fn with<R>(&self, operation: impl FnOnce(&mut Parts) -> R) -> Option<R> {
        let mut parts = self.0.try_borrow_mut().ok()?;
        Some(operation(&mut parts))
    }

    /// Notes that the request being answered began the diagnosis of `link`.
    pub(super) fn set_began(&self, link: &str) {
        let _ = self.with(|parts| parts.began = Some(String::from(link)));
    }

    /// Takes the link of the diagnosis that the request just answered began, once.
    pub(super) fn take_began(&self) -> Option<String> {
        self.with(|parts| parts.began.take()).flatten()
    }

    /// Holds the reply to request `id`, whose audit record is `audit_id`, until the diagnosis of
    /// `link` ends.
    pub(super) fn hold(&self, id: u64, audit_id: Option<SmolStr>, link: String) {
        let _ = self.with(|parts| parts.held = Some(Held { id, audit_id, link }));
    }

    /// Whether a diagnosis runs, so that its reply is the one in flight and the loop reads no
    /// request.
    pub(super) fn reply_pending(&self) -> bool {
        self.with(|parts| parts.held.is_some()).unwrap_or(false)
    }

    /// Ends the diagnosis and gives its reply's number, audit record and link.
    fn finish(&self) -> Option<Held> {
        self.with(|parts| parts.held.take()).flatten()
    }
}

impl<L, W, P, C> Shell<L, W, P, C>
where
    L: ControlLink,
    W: RunnerWait,
    P: RunnerPlatform,
    C: MonotonicClock,
{
    /// Takes the diagnosis that waits one pass further, and writes its reply when its steps end
    /// (specification 34 PORT-05). Does nothing while no diagnosis runs. `program` is what the
    /// reply is written beside, as for every reply the loop finishes after its request's pass.
    pub(super) fn step_diagnosis(&self, program: &dyn ProgramView) {
        if !self.diagnosis.reply_pending() {
            return;
        }
        let instant = self.clock.now().since_origin();
        let now_ms = u64::try_from(instant.as_millis()).unwrap_or(u64::MAX);
        // Blocks that the program no longer has end the diagnosis, as a block that is gone does.
        let ended = self
            .with_platform(|platform| platform.live_values().poll_block_diagnosis(now_ms))
            .flatten();
        let Some(ended) = ended else {
            return;
        };
        let Some(Held { id, audit_id, link }) = self.diagnosis.finish() else {
            return;
        };
        let response = match ended {
            Diagnosed::Report(report) => ControlResponse::ok(id, report_json(&report)),
            Diagnosed::NoBlock => no_block(id, &link),
        };
        self.deliver(response.with_audit_id(audit_id), program);
    }
}

impl<L, W, Y, P, C> Runner<L, W, Y, P, C>
where
    L: ControlLink,
    W: RunnerWait,
    Y: ResourceCycle,
    P: RunnerPlatform,
    C: MonotonicClock + Clone,
{
    /// Takes the diagnosis that waits one pass further, between the scans, lending the program as a
    /// served request does.
    pub(super) fn step_diagnosis(&mut self) {
        if !self.shell.diagnosis.reply_pending() {
            return;
        }
        let completed = self.completed_scan();
        let program = LentProgram::new(&mut self.cycle, &self.last_step, &self.clock, completed);
        self.shell.step_diagnosis(&program);
    }
}
