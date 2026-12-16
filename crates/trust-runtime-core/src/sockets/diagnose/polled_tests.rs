//! Specification 49 §8 item 4 on a runtime that polls its network between its scans (specification
//! 34 PORT-05): the steps are the ones the other tests prove, asked as futures that stay pending
//! until their answers are in. Every expected value is worked out by hand from the same item and
//! the same network as the blocking tests'. Each test names the wrong behaviour it catches.

use super::*;
use core::cell::Cell;
use core::future::poll_fn;
use core::pin::pin;
use core::task::{Context, Poll, Waker};

/// The network of the blocking tests whose every answer comes only at a later poll: a question
/// stays pending for `lag` polls before it asks the network, which then answers as in the blocking
/// tests.
struct Lagging {
    network: Network,
    lag: usize,
    /// How many polls of a question found no answer yet.
    pending: usize,
}

impl Lagging {
    fn new(network: Network, lag: usize) -> Self {
        Self {
            network,
            lag,
            pending: 0,
        }
    }
}

impl PollProbe for Lagging {
    fn now_ms(&mut self) -> u64 {
        self.network.now_ms()
    }

    fn resolve(
        &mut self,
        name: &str,
        port: u16,
        within_ms: u64,
    ) -> impl Future<Output = Resolution> {
        let name = name.to_string();
        let mut waited = 0;
        poll_fn(move |_| {
            if waited < self.lag {
                waited += 1;
                self.pending += 1;
                return Poll::Pending;
            }
            Poll::Ready(self.network.resolve(&name, port, within_ms))
        })
    }

    fn route(&mut self, to: Ipv4Addr) -> impl Future<Output = Result<Ipv4Addr, Option<i32>>> {
        let mut waited = 0;
        poll_fn(move |_| {
            if waited < self.lag {
                waited += 1;
                self.pending += 1;
                return Poll::Pending;
            }
            Poll::Ready(Probe::route(&mut self.network, to))
        })
    }

    fn test(
        &mut self,
        to: SocketAddrV4,
        within_ms: u64,
        timeout: &str,
    ) -> impl Future<Output = Result<(), Failure>> {
        let timeout = timeout.to_string();
        let mut waited = 0;
        poll_fn(move |_| {
            if waited < self.lag {
                waited += 1;
                self.pending += 1;
                return Poll::Pending;
            }
            Poll::Ready(self.network.test(to, within_ms, &timeout))
        })
    }
}

/// Polls the diagnosis of `block` until it is ready, and gives its report and how many polls it
/// took.
fn polled(block: &Block, allow: &SocketAllowList, probe: &mut impl PollProbe) -> (Report, usize) {
    let mut future = pin!(diagnose_polled(block, allow, probe));
    let mut context = Context::from_waker(Waker::noop());
    for polls in 1..=1_000 {
        if let Poll::Ready(report) = future.as_mut().poll(&mut context) {
            return (report, polls);
        }
    }
    panic!("the diagnosis did not end within 1,000 polls");
}

fn two_addresses() -> Network {
    Network::default()
        .resolves("scale.plant.local", &["10.0.1.7", "10.0.1.8"], 3)
        .route("10.0.1.7", "10.0.1.2")
        .route("10.0.1.8", "10.0.1.2")
        .port("10.0.1.7", Port::Refuses(1))
        .port("10.0.1.8", Port::Accepts(2))
}

fn named_client() -> Block {
    Block {
        detail: "scale.plant.local:4001, attempt 37, next in 4 s".into(),
        ..client("scale.plant.local", 4001)
    }
}

/// The same steps over answers that come two polls late as over answers that come at once. A
/// diagnosis that asks again after a pending poll, takes an answer for another question, or words
/// a step differently when it waited would show here: the steps, the order of the questions and
/// the report are those of `a_name_with_two_addresses_is_tested_in_order_until_one_accepts`, and
/// the poll count is worked out: five questions (the name, two routes, two test connections), each
/// pending for two polls, so ten polls end pending and the eleventh is ready.
#[test]
fn answers_that_come_late_give_the_report_of_answers_that_come_at_once() {
    let allow = lists(&["10.0.1.0/24:4001"], &[]);
    let mut at_once = two_addresses();
    let expected = diagnose(&named_client(), &allow, &mut at_once);

    let mut late = Lagging::new(two_addresses(), 2);
    let (report, polls) = polled(&named_client(), &allow, &mut late);

    assert_eq!(report, expected);
    assert_eq!(late.network.asked, at_once.asked);
    assert_eq!(late.pending, 10);
    assert_eq!(polls, 11);
}

/// A network whose clock the poller moves, 10 ms for each poll, as a chip's loop moves it between
/// two passes, and which answers a question when the clock stands at 30.
struct Passing<'a> {
    clock: &'a Cell<u64>,
}

/// The future of `answer`, which is ready once `clock` stands at 30 or later.
fn answered_at_30<T>(clock: &Cell<u64>, answer: T) -> impl Future<Output = T> {
    let mut answer = Some(answer);
    poll_fn(move |_| match answer.take() {
        Some(found) if clock.get() >= 30 => Poll::Ready(found),
        Some(found) => {
            answer = Some(found);
            Poll::Pending
        }
        None => Poll::Pending,
    })
}

impl PollProbe for Passing<'_> {
    fn now_ms(&mut self) -> u64 {
        self.clock.get()
    }

    fn resolve(&mut self, _: &str, _: u16, _: u64) -> impl Future<Output = Resolution> {
        answered_at_30(self.clock, Resolution::Found(vec![ip("10.0.1.7")]))
    }

    fn route(&mut self, _: Ipv4Addr) -> impl Future<Output = Result<Ipv4Addr, Option<i32>>> {
        answered_at_30(self.clock, Ok(ip("10.0.1.2")))
    }

    fn test(
        &mut self,
        _: SocketAddrV4,
        _: u64,
        _: &str,
    ) -> impl Future<Output = Result<(), Failure>> {
        answered_at_30(self.clock, Ok(()))
    }
}

/// A step's time is the time that passed between its question and its answer on the probe's
/// clock, whichever polls they came in. The clock reads 10 at the first poll, 20 at the second,
/// and 30 at the third, where the name's answer is ready, so the step `name` took 30 − 10 = 20 ms;
/// the route and the list take none, being answered at once on the same reading. Catches a step
/// that times itself by polls or reports 0 because it did not wait inside one call.
#[test]
fn a_step_that_waited_over_polls_takes_the_time_that_passed() {
    let clock = Cell::new(0);
    let mut probe = Passing { clock: &clock };
    let block = Block {
        state: Some(LinkState::Connected),
        open: Some((SocketAddrV4::new(ip("10.0.1.7"), 4001), SINCE_US)),
        ..named_client()
    };
    let allow = lists(&["10.0.1.0/24:4001"], &[]);
    let mut future = pin!(diagnose_polled(&block, &allow, &mut probe));
    let mut context = Context::from_waker(Waker::noop());
    let report = loop {
        clock.set(clock.get() + 10);
        if let Poll::Ready(report) = future.as_mut().poll(&mut context) {
            break report;
        }
    };
    let name = &report.steps[0];
    assert_eq!(
        (name.kind, name.ok, name.ms),
        (StepKind::Name, true, 20),
        "{name:?}"
    );
    // The route's answer needs the clock at 30, which it has: the question asked at 30 is ready.
    assert_eq!(report.steps[2].kind, StepKind::Route);
    assert_eq!(report.steps[2].ms, 0);
}
