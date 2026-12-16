//! The network of a device that serves none (specification 49 §10 item 2): a block that is switched
//! on there fails with `NoNetwork`, and says so in its link's events.

use alloc::boxed::Box;
use alloc::string::ToString;
use alloc::vec::Vec;

use trust_runtime_core::sockets::cause::Failure;
use trust_runtime_core::sockets::client::{BlockKind, Carried, Event};
use trust_runtime_core::sockets::diagnose::Resolution;
use trust_runtime_core::sockets::link::{Happened, Last, Timing};
use trust_runtime_core::sockets::SocketAllowList;

use super::{Answer, BlockConnection, BlockNetwork, Question};

/// The network of a device without one, such as the STM32U5A9 (specification 34 Appendix H). A
/// diagnosis of a block finds no name that resolves, no route and no test connection that opens
/// here, and says so with the reason a block gives.
#[derive(Debug, Default)]
pub struct NoNetwork {
    /// The answer to the question of a diagnosis, until it is taken.
    answer: Option<Answer>,
}

impl BlockNetwork for NoNetwork {
    fn connection(&mut self, _kind: BlockKind, _timing: Timing) -> Box<dyn BlockConnection> {
        Box::new(Unserved::default())
    }

    fn set_allow(&mut self, _allow: &SocketAllowList) {}

    fn utc_us(&self) -> u64 {
        0
    }

    fn set_scan(&mut self, _scan: u64) {}

    fn ask(&mut self, question: Question) {
        let failure = Failure::no_network();
        self.answer = Some(match question {
            Question::Resolve { .. } => {
                Answer::Resolved(Resolution::Failed(failure.text().to_string()))
            }
            Question::Route(_) => Answer::Routed(Err(None)),
            Question::Test { .. } => Answer::Tested(Err(failure)),
        });
    }

    fn answer(&mut self) -> Option<Answer> {
        self.answer.take()
    }
}

/// A connection that no network carries: each order fails at once.
#[derive(Default)]
struct Unserved {
    happened: Vec<Happened>,
}

impl Unserved {
    fn fail(&mut self) {
        self.happened
            .push(Happened::Event(Event::Failed(Failure::no_network()), 0));
    }
}

impl BlockConnection for Unserved {
    fn connect(&mut self, _host: &str, _port: u16, _timing: Timing) {
        self.fail();
    }

    fn listen(&mut self, _local_host: &str, _port: u16, _timing: Timing) {
        self.fail();
    }

    fn open(&mut self, _local_host: &str, _port: u16, _timing: Timing) -> Result<(), Failure> {
        Err(Failure::no_network())
    }

    fn set_timing(&mut self, _timing: Timing) {}

    fn close(&mut self) -> Last {
        Last {
            happened: core::mem::take(&mut self.happened),
            carried: Carried::default(),
        }
    }

    fn send(&mut self, _id: u32, _bytes: Vec<u8>) {}

    fn carried(&self) -> Carried {
        Carried::default()
    }

    fn take_happened(&mut self) -> Vec<Happened> {
        core::mem::take(&mut self.happened)
    }

    fn receive(&mut self, _limit: usize, _deliver: &mut dyn FnMut(&[u8]) -> bool) -> usize {
        0
    }
}
