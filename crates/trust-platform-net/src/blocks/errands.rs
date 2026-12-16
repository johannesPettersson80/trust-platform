//! The questions of a diagnosis that the network answers between the scans (specification 49 §8
//! item 4; specification 34 PORT-05, Appendix D.2). A diagnosis asks one question at a time: the
//! addresses a name resolves to, through the lookup the blocks share; the route to an address,
//! which sends nothing; and a test connection, from one socket that all blocks share, with buffers
//! of 64 bytes each way. A pump goes on with the question under way, and the diagnosis takes its
//! answer in a later pass of the control loop, so that no scan waits for it.

use alloc::string::{String, ToString};
use core::net::{Ipv4Addr, SocketAddrV4};

use smoltcp::iface::{SocketHandle, SocketSet};
use smoltcp::socket::tcp;
use smoltcp::wire::Ipv4Cidr;
use trust_runtime_core::sockets::cause::Failure;
use trust_runtime_core::sockets::diagnose::Resolution;
use trust_runtime_services::sockets::blocks::{Answer, Question};

use super::lookup::{Looked, Lookup};
use super::{Pass, FIRST_PORT};

/// How long the test socket takes to close a connection in order before it is reset (§10 item 2).
const CLOSE_US: u64 = 1_000_000;

/// The question under way.
enum Running {
    /// A name's lookup; its time starts at the first pump that takes it.
    Resolving {
        name: String,
        lookup: Lookup,
        within_us: u64,
        deadline_us: Option<u64>,
    },
    /// A test connection to `to`, from `local_port` once the test socket took it.
    Testing {
        to: SocketAddrV4,
        timeout: String,
        within_us: u64,
        deadline_us: Option<u64>,
        local_port: Option<u16>,
    },
}

/// The question of a diagnosis that the network holds, and its answer.
#[derive(Default)]
pub(super) struct Errands {
    running: Option<Running>,
    answer: Option<Answer>,
    /// Since when the test socket closes a connection that it made.
    closing_since: Option<u64>,
}

/// The address of the device that reaches `to`, given its own `address` and whether a `gateway`
/// leads out of its network; a device has no operating system's code to give when none does.
fn route(address: Option<Ipv4Cidr>, gateway: bool, to: Ipv4Addr) -> Result<Ipv4Addr, Option<i32>> {
    let own = address.ok_or(None)?;
    if own.contains_addr(&to) || gateway || to.is_broadcast() {
        Ok(own.address())
    } else {
        Err(None)
    }
}

impl Errands {
    /// Takes `question`, which replaces the one before: a route is answered at once, the others
    /// over the next pumps. `address` and `gateway` are the network's now.
    pub(super) fn ask(&mut self, question: Question, address: Option<Ipv4Cidr>, gateway: bool) {
        self.answer = None;
        self.running = None;
        match question {
            Question::Route(to) => {
                self.answer = Some(Answer::Routed(route(address, gateway, to)));
            }
            Question::Resolve { name, within_ms } => {
                self.running = Some(Running::Resolving {
                    name,
                    lookup: Lookup::default(),
                    within_us: within_ms.saturating_mul(1_000),
                    deadline_us: None,
                });
            }
            Question::Test {
                to,
                within_ms,
                timeout,
            } => {
                self.running = Some(Running::Testing {
                    to,
                    timeout,
                    within_us: within_ms.saturating_mul(1_000),
                    deadline_us: None,
                    local_port: None,
                });
            }
        }
    }

    /// The answer to the question, once it is in; the network then holds none.
    pub(super) fn answer(&mut self) -> Option<Answer> {
        self.answer.take()
    }

    /// When the errands next have work of their own, in microseconds on the chip's clock: the end
    /// of the question under way, or of the close of the test connection.
    pub(super) fn due_us(&self) -> Option<u64> {
        let under_way = match &self.running {
            Some(Running::Resolving { deadline_us, .. } | Running::Testing { deadline_us, .. }) => {
                *deadline_us
            }
            None => None,
        };
        let closing = self
            .closing_since
            .map(|since| since.saturating_add(CLOSE_US));
        [under_way, closing].into_iter().flatten().min()
    }

    /// Whether the test socket is free for a connection: the last one is closed, or reset after
    /// [`CLOSE_US`].
    fn tester_free(&mut self, pass: &mut Pass<'_>) -> bool {
        let socket = pass.sockets.get_mut::<tcp::Socket>(pass.tester);
        if !socket.is_open() {
            self.closing_since = None;
            return true;
        }
        let since = *self.closing_since.get_or_insert(pass.now_us);
        if pass.now_us.saturating_sub(since) >= CLOSE_US {
            socket.abort();
            self.closing_since = None;
            return true;
        }
        false
    }

    /// Ends what the question started, as the program that asked it ended, and resets the test
    /// socket's connection, if it has one.
    pub(super) fn abandon(
        &mut self,
        sockets: &mut SocketSet<'static>,
        resolver: SocketHandle,
        tester: SocketHandle,
    ) {
        match self.running.take() {
            Some(Running::Resolving { mut lookup, .. }) => lookup.cancel(sockets, resolver),
            Some(Running::Testing {
                local_port: Some(_),
                ..
            }) => sockets.get_mut::<tcp::Socket>(tester).abort(),
            _ => {}
        }
        self.answer = None;
        self.closing_since = None;
        sockets.get_mut::<tcp::Socket>(tester).abort();
    }

    /// Steps the question under way, and the close of the test connection.
    pub(super) fn step(&mut self, pass: &mut Pass<'_>) {
        if self.running.is_none() {
            self.tester_free(pass);
            return;
        }
        match self.running.take() {
            Some(Running::Resolving {
                name,
                lookup,
                within_us,
                deadline_us,
            }) => self.resolve(name, lookup, within_us, deadline_us, pass),
            Some(Running::Testing {
                to,
                timeout,
                within_us,
                deadline_us,
                local_port,
            }) => self.test(to, timeout, (within_us, deadline_us), local_port, pass),
            None => {}
        }
    }

    /// Goes on with the lookup of `name`.
    fn resolve(
        &mut self,
        name: String,
        mut lookup: Lookup,
        within_us: u64,
        deadline_us: Option<u64>,
        pass: &mut Pass<'_>,
    ) {
        let deadline = deadline_us.unwrap_or_else(|| pass.now_us.saturating_add(within_us));
        if pass.now_us >= deadline {
            lookup.cancel(pass.sockets, pass.resolver);
            self.answer = Some(Answer::Resolved(Resolution::NoAnswer));
            return;
        }
        match lookup.poll(&name, pass) {
            Looked::Pending => {
                self.running = Some(Running::Resolving {
                    name,
                    lookup,
                    within_us,
                    deadline_us: Some(deadline),
                });
            }
            Looked::Failed(reason) => {
                self.answer = Some(Answer::Resolved(Resolution::Failed(reason.to_string())));
            }
            Looked::Found(found) => {
                self.answer = Some(Answer::Resolved(Resolution::Found(found)));
            }
        }
    }

    /// Goes on with the test connection to `to`: it connects from the next local port once the
    /// test socket is free, and ends with what an attempt gives for what happened (§4 item 1, §7).
    fn test(
        &mut self,
        to: SocketAddrV4,
        timeout: String,
        (within_us, deadline_us): (u64, Option<u64>),
        local_port: Option<u16>,
        pass: &mut Pass<'_>,
    ) {
        let deadline = deadline_us.unwrap_or_else(|| pass.now_us.saturating_add(within_us));
        let host = to.ip().to_string();
        let answer = |this: &mut Self, result: Result<(), Failure>| {
            this.answer = Some(Answer::Tested(result));
        };
        let Some(local_port) = local_port else {
            // The attempt's time is up: an operating system takes no wait of 0.
            if pass.now_us >= deadline {
                return answer(self, Err(Failure::no_answer(&host, to.port(), &timeout)));
            }
            if !self.tester_free(pass) {
                self.running = Some(Running::Testing {
                    to,
                    timeout,
                    within_us,
                    deadline_us: Some(deadline),
                    local_port: None,
                });
                return;
            }
            let local_port = *pass.next_port;
            *pass.next_port = local_port.checked_add(1).unwrap_or(FIRST_PORT);
            let socket = pass.sockets.get_mut::<tcp::Socket>(pass.tester);
            match socket.connect(&mut *pass.context, (*to.ip(), to.port()), local_port) {
                Ok(()) => {
                    self.running = Some(Running::Testing {
                        to,
                        timeout,
                        within_us,
                        deadline_us: Some(deadline),
                        local_port: Some(local_port),
                    });
                }
                Err(_) => answer(self, Err(Failure::no_route(&host))),
            }
            return;
        };
        let reported = pass.unreachable.iter().find(|report| {
            report.remote == *to.ip()
                && report.remote_port == to.port()
                && report.local_port == local_port
                && report.code <= 1
        });
        let socket = pass.sockets.get_mut::<tcp::Socket>(pass.tester);
        if let Some(report) = reported {
            socket.abort();
            let failure = if report.code == 0 {
                Failure::network_unreachable(&host)
            } else {
                Failure::no_route(&host)
            };
            return answer(self, Err(failure));
        }
        match socket.state() {
            tcp::State::Established | tcp::State::CloseWait => {
                // The test connection closes in order, which the peer sees as an ordinary end.
                socket.close();
                self.closing_since = Some(pass.now_us);
                answer(self, Ok(()));
            }
            // Nothing listens: the host answered the request with a reset.
            tcp::State::Closed => answer(self, Err(Failure::refused(&host, to.port()))),
            _ if pass.now_us >= deadline => {
                socket.abort();
                answer(self, Err(Failure::no_answer(&host, to.port(), &timeout)));
            }
            _ => {
                self.running = Some(Running::Testing {
                    to,
                    timeout,
                    within_us,
                    deadline_us: Some(deadline),
                    local_port: Some(local_port),
                });
            }
        }
    }
}
