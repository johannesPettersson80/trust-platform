//! The diagnosis of a socket block on a device (specification 49 §8 item 4; specification 34
//! PORT-05, "A diagnosis of a socket block", and Appendix D.2). The steps and their words are the
//! portable core's, written once as a future over a probe
//! ([`diagnose_polled`](trust_runtime_core::sockets::diagnose::diagnose_polled)); a device's probe
//! puts each question of a step into a mailbox, the control loop forwards it to the network in one
//! pass and takes its answer in a later one, so that no scan waits for it.
//!
//! A TCP client's diagnosis takes the block's turn first, as a computer's does: it waits for the
//! attempt that runs, which ends within the block's `Timeout`, and the block starts no attempt
//! until the diagnosis ends. The turn is the block's, so a restart of the program hands it to the
//! block found again.

use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use core::cell::RefCell;
use core::future::Future;
use core::net::{Ipv4Addr, SocketAddrV4};
use core::pin::Pin;
use core::task::{Context, Poll, Waker};

use trust_runtime_core::sockets::cause::Failure;
use trust_runtime_core::sockets::diagnose::{diagnose_polled, PollProbe, Report, Resolution};

use super::{Answer, DeviceBlocks, Question};

/// What starting the diagnosis of a block gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Begun {
    /// The diagnosis runs: [`DeviceBlocks::poll_diagnosis`] takes it further in each pass of the
    /// loop, until it gives the end.
    Started,
    /// No block of the program has that link.
    NoBlock,
    /// Another diagnosis runs, which the loop gives its reply before it reads another request, so
    /// that this is no state of a loop that follows PORT-05.
    Busy,
}

/// How a diagnosis ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Diagnosed {
    /// Its steps ran to their end.
    Report(Report),
    /// The block went before the steps began: the program changed, so that no block has the link.
    NoBlock,
}

/// What the steps and the loop hand each other: the question a step put, and the answer that came.
#[derive(Default)]
struct Mailbox {
    /// The question of a step, which the loop has not yet put to the network.
    asked: Option<Question>,
    /// The answer to it, which the step takes at its next poll.
    answer: Option<Answer>,
    /// The device's clock in milliseconds at this pass, which times the steps.
    now_ms: u64,
}

type Shared = Rc<RefCell<Mailbox>>;

/// A question that goes into the mailbox when it is first polled, and is ready when its answer is
/// in.
struct Ask {
    mailbox: Shared,
    question: Option<Question>,
}

impl Future for Ask {
    type Output = Answer;

    fn poll(mut self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<Answer> {
        let Self { mailbox, question } = &mut *self;
        let mut mailbox = mailbox.borrow_mut();
        if let Some(question) = question.take() {
            mailbox.asked = Some(question);
        }
        match mailbox.answer.take() {
            Some(answer) => Poll::Ready(answer),
            None => Poll::Pending,
        }
    }
}

/// A device's network as a diagnosis's steps ask it.
struct DeviceProbe(Shared);

impl DeviceProbe {
    fn ask(&self, question: Question) -> Ask {
        Ask {
            mailbox: Rc::clone(&self.0),
            question: Some(question),
        }
    }
}

/// The failure of an answer that is not to the question asked, which the network's adapter never
/// gives.
const WRONG_ANSWER: &str = "the network gave an answer to another question";

impl PollProbe for DeviceProbe {
    fn now_ms(&mut self) -> u64 {
        self.0.borrow().now_ms
    }

    fn resolve(
        &mut self,
        name: &str,
        _port: u16,
        within_ms: u64,
    ) -> impl Future<Output = Resolution> {
        let asking = self.ask(Question::Resolve {
            name: name.to_string(),
            within_ms,
        });
        async move {
            match asking.await {
                Answer::Resolved(resolution) => resolution,
                _ => Resolution::Failed(String::from(WRONG_ANSWER)),
            }
        }
    }

    fn route(&mut self, to: Ipv4Addr) -> impl Future<Output = Result<Ipv4Addr, Option<i32>>> {
        let asking = self.ask(Question::Route(to));
        async move {
            match asking.await {
                Answer::Routed(route) => route,
                _ => Err(None),
            }
        }
    }

    fn test(
        &mut self,
        to: SocketAddrV4,
        within_ms: u64,
        timeout: &str,
    ) -> impl Future<Output = Result<(), Failure>> {
        let asking = self.ask(Question::Test {
            to,
            within_ms,
            timeout: timeout.to_string(),
        });
        async move {
            match asking.await {
                Answer::Tested(result) => result,
                _ => Err(Failure::other("test connection", WRONG_ANSWER)),
            }
        }
    }
}

/// The diagnosis of one block that runs.
pub(super) struct Diagnosing {
    /// The link of its block.
    link: String,
    stage: Stage,
}

enum Stage {
    /// It waits for the turn of its block: an attempt of the block runs.
    Turn,
    /// It runs its steps, and the turn is its own.
    Steps {
        future: Pin<Box<dyn Future<Output = Report>>>,
        mailbox: Shared,
    },
}

impl DeviceBlocks {
    /// Begins the diagnosis of the block whose link is `link` (`comm.diagnose`, specification 49 §8
    /// item 4). Its steps run in the passes of the control loop that follow, each of which calls
    /// [`poll_diagnosis`](Self::poll_diagnosis).
    pub fn begin_diagnosis(&mut self, link: &str) -> Begun {
        if self.diagnosis.is_some() {
            return Begun::Busy;
        }
        if self.block(link).is_none() {
            return Begun::NoBlock;
        }
        self.diagnosis = Some(Diagnosing {
            link: link.to_string(),
            stage: Stage::Turn,
        });
        Begun::Started
    }

    /// Whether a diagnosis runs.
    #[must_use]
    pub fn diagnosing(&self) -> bool {
        self.diagnosis.is_some()
    }

    /// Takes the diagnosis one pass further, `now_ms` milliseconds on the device's clock: the
    /// answer that arrived is taken, and the question that the steps put next goes to the network.
    /// The work of a pass is bounded: it ends at the first question that has no answer yet. None
    /// while the steps run, and without a diagnosis.
    pub fn poll_diagnosis(&mut self, now_ms: u64) -> Option<Diagnosed> {
        let mut diagnosing = self.diagnosis.take()?;
        let Some(ended) = self.advance(&mut diagnosing, now_ms) else {
            self.diagnosis = Some(diagnosing);
            return None;
        };
        if let Some(block) = self.block_mut(&diagnosing.link) {
            block.give_turn();
        }
        Some(ended)
    }

    /// Hands the turn of the block of a diagnosis that runs its steps to the block found again
    /// after the program restarted, so that the block makes no attempt before the diagnosis ends.
    pub(super) fn hold_turn_again(&mut self) {
        let Some(Diagnosing {
            link,
            stage: Stage::Steps { .. },
        }) = &self.diagnosis
        else {
            return;
        };
        let link = link.clone();
        if let Some(block) = self.block_mut(&link) {
            let _ = block.take_turn();
        }
    }

    /// One pass of `diagnosing`: it takes the block's turn when no attempt runs and builds its
    /// steps, then polls them until a question has no answer yet.
    fn advance(&mut self, diagnosing: &mut Diagnosing, now_ms: u64) -> Option<Diagnosed> {
        if matches!(diagnosing.stage, Stage::Turn) {
            let (now, utc_us, running) = (self.now_ms, self.network.utc_us(), !self.ended);
            let allow = self.allow.clone();
            let Some(block) = self.block_mut(&diagnosing.link) else {
                return Some(Diagnosed::NoBlock);
            };
            if !block.take_turn() {
                return None;
            }
            // The block as the scans last showed it, and the connection as it is now.
            let view = block.diagnosis_view(now, utc_us, running);
            let mailbox = Shared::default();
            let probe = DeviceProbe(Rc::clone(&mailbox));
            let future = Box::pin(async move {
                let mut probe = probe;
                diagnose_polled(&view, &allow, &mut probe).await
            });
            diagnosing.stage = Stage::Steps { future, mailbox };
        }
        let Stage::Steps { future, mailbox } = &mut diagnosing.stage else {
            return None;
        };
        mailbox.borrow_mut().now_ms = now_ms;
        let mut context = Context::from_waker(Waker::noop());
        loop {
            if let Poll::Ready(report) = future.as_mut().poll(&mut context) {
                return Some(Diagnosed::Report(report));
            }
            let asked = mailbox.borrow_mut().asked.take();
            if let Some(question) = asked {
                self.network.ask(question);
            }
            let answer = self.network.answer()?;
            mailbox.borrow_mut().answer = Some(answer);
        }
    }
}
