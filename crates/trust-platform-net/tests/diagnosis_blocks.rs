//! The questions of a diagnosis on a chip's network, against a peer on the other end of a cable
//! (specification 49 §8 item 4; specification 34 PORT-05, "A diagnosis of a socket block", and
//! Appendix D.2): the route that the chip's address and gateway give, a name looked up through the
//! chip's name server, and a test connection from a socket of the network's own that ends as an
//! attempt ends: refused, accepted and closed in order, without an answer within the time, or
//! reported unreachable by a router. Each expected value is worked out from the specification, not
//! from what the code returns.

mod support;

use std::net::{Ipv4Addr, SocketAddrV4};

use support::bench::{
    allow, cause_and_text, dns_answer, events, failures, pool, pool_of, timing, udp_socket, Bench,
    CHIP, MODBUS, PEER,
};
use trust_platform_net::smoltcp::socket::{tcp, udp};
use trust_platform_net::{BlockSockets, Pool};
use trust_runtime_core::sockets::cause::Failure;
use trust_runtime_core::sockets::diagnose::Resolution;
use trust_runtime_services::sockets::blocks::{Answer, Question};

/// The sockets the device has for blocks.
const DEVICE: usize = 4;

/// A pool of one TCP socket for a client of the peer, which the diagnosis's questions do not use.
fn client_pool(bench: &mut Bench) -> BlockSockets {
    pool(
        bench,
        (1, DEVICE),
        allow(&["10.0.0.1:502", "10.0.0.1:503"], &[]),
    )
}

/// The test connection to the peer's `port`, which a block with a `Timeout` of `timeout_ms` asks
/// for.
fn test_question(port: u16, timeout_ms: u64) -> Question {
    Question::Test {
        to: SocketAddrV4::new(PEER, port),
        within_ms: timeout_ms,
        timeout: format!("T#{timeout_ms}ms"),
    }
}

/// Runs the bench a millisecond at a time until the network has the answer to the question under
/// way, and gives it with the milliseconds it took; none within `limit_ms`.
fn answered(bench: &mut Bench, sockets: &BlockSockets, limit_ms: u64) -> Option<(u64, Answer)> {
    let start = bench.millis();
    for _ in 0..limit_ms {
        bench.run(1);
        if let Some(answer) = sockets.answer() {
            return Some((bench.millis() - start, answer));
        }
    }
    None
}

/// §8 item 4 step 3: the route is the address of the chip's own network that reaches the
/// destination, found without sending anything and answered at once, with no pump between the
/// question and the answer: an address of the chip's own network gives the chip's address, an
/// address beyond it gives none without a gateway, and with a gateway every address gives the
/// chip's. Catches a route that waits for a pump, and one that answers for an address that no route
/// reaches.
#[test]
fn a_route_is_found_at_once_from_the_chips_address_and_gateway() {
    let mut bench = Bench::plain();
    let sockets = client_pool(&mut bench);
    bench.run(2);
    sockets.ask(Question::Route(PEER));
    assert_eq!(sockets.answer(), Some(Answer::Routed(Ok(CHIP))));
    assert_eq!(sockets.answer(), None, "an answer is taken once");
    sockets.ask(Question::Route(Ipv4Addr::new(192, 0, 2, 9)));
    assert_eq!(sockets.answer(), Some(Answer::Routed(Err(None))));

    let mut routed = Bench::new(Vec::new(), Some(Ipv4Addr::new(10, 0, 0, 254)));
    let sockets = client_pool(&mut routed);
    routed.run(2);
    sockets.ask(Question::Route(Ipv4Addr::new(192, 0, 2, 9)));
    assert_eq!(sockets.answer(), Some(Answer::Routed(Ok(CHIP))));
}

/// §8 item 4 step 4 and §7: a host with nothing listening answers the test connection with a reset,
/// and the question ends with `Refused`, within a few milliseconds and not at its 3,000 ms. Catches
/// a refusal that is reported as no answer, and a test connection that is never made.
#[test]
fn a_refused_test_connection_is_answered_as_refused_within_a_few_milliseconds() {
    let mut bench = Bench::plain();
    let sockets = client_pool(&mut bench);
    bench.run(2);
    sockets.ask(test_question(MODBUS, 3_000));
    let (took, answer) = answered(&mut bench, &sockets, 100).expect("an answer");
    assert_eq!(
        answer,
        Answer::Tested(Err(Failure::refused("10.0.0.1", MODBUS)))
    );
    assert!(took < 50, "answered after {took} ms");
}

/// §8 item 4 step 4: a host that accepts is answered with success, and the test connection is
/// closed in order, which the peer sees as an ordinary end; the test socket is free for the next
/// question as soon as the peer has closed its side. Catches a test connection that is reset (the
/// peer would see no end), one that stays open (the next question would wait a second), and a test
/// socket that cannot be used twice.
#[test]
fn an_accepted_test_connection_is_closed_in_order_and_the_socket_is_used_again() {
    let mut bench = Bench::plain();
    let listener = bench.listen(MODBUS);
    let sockets = client_pool(&mut bench);
    bench.run(2);
    sockets.ask(test_question(MODBUS, 3_000));
    let (_, answer) = answered(&mut bench, &sockets, 100).expect("an answer");
    assert_eq!(answer, Answer::Tested(Ok(())));
    bench.run(20);
    assert_eq!(
        bench.socket(listener).state(),
        tcp::State::CloseWait,
        "the peer saw the chip's FIN: an ordinary close"
    );
    bench.socket(listener).close();
    bench.run(20);
    let _again = bench.listen(MODBUS);
    sockets.ask(test_question(MODBUS, 3_000));
    let (took, answer) = answered(&mut bench, &sockets, 200).expect("a second answer");
    assert_eq!(answer, Answer::Tested(Ok(())));
    assert!(took < 100, "the second test took {took} ms");
}

/// §8 item 4 step 4 and specification 34 Appendix D.2: a peer that does not close its side leaves
/// the test socket closing, and the next question resets it one second after the first closed it
/// and goes on: the second answer comes after that second, not before and not much after. Catches a
/// test socket that is never freed when a peer does not close, and one that is reset at once, which
/// would hide the first connection's end from the peer.
#[test]
fn a_peer_that_does_not_close_holds_the_test_socket_for_one_second() {
    let mut bench = Bench::plain();
    let _first = bench.listen(MODBUS);
    let _second = bench.listen(MODBUS);
    let sockets = client_pool(&mut bench);
    bench.run(2);
    sockets.ask(test_question(MODBUS, 3_000));
    let (_, answer) = answered(&mut bench, &sockets, 100).expect("an answer");
    assert_eq!(answer, Answer::Tested(Ok(())));
    sockets.ask(test_question(MODBUS, 3_000));
    assert!(
        answered(&mut bench, &sockets, 900).is_none(),
        "the test socket is closing: the next test waits for it"
    );
    let (_, answer) = answered(&mut bench, &sockets, 400).expect("the second answer");
    assert_eq!(answer, Answer::Tested(Ok(())));
}

/// §8 item 4 step 4, §4 item 1: a peer that answers nothing leaves the test connection without an
/// answer within the time the diagnosis gives: `NoAnswer` after 300 ms, with the block's `Timeout`
/// as the program gave it, and not before. Catches a question that waits for the stack's own
/// give-up and one that ends early.
#[test]
fn a_peer_that_answers_nothing_gives_no_answer_at_the_time_the_diagnosis_gives() {
    let mut bench = Bench::plain();
    bench.deaf = true;
    let sockets = client_pool(&mut bench);
    bench.run(2);
    sockets.ask(test_question(MODBUS, 300));
    assert!(
        answered(&mut bench, &sockets, 290).is_none(),
        "still waiting at 290 ms"
    );
    let (_, answer) = answered(&mut bench, &sockets, 40).expect("an answer by 330 ms");
    assert_eq!(
        answer,
        Answer::Tested(Err(Failure::no_answer("10.0.0.1", MODBUS, "T#300ms")))
    );
}

/// §10 item 2: a router's report that the host or the network is unreachable ends the test
/// connection as it ends an attempt: `no route to <host>` for code 1 and `network unreachable for
/// <host>` for code 0, long before its time. Catches a report that is not read, and a code that
/// gives the other text.
#[test]
fn a_routers_report_ends_the_test_connection_as_it_ends_an_attempt() {
    for (code, expected) in [
        (1_u8, Failure::no_route("10.0.0.1")),
        (0, Failure::network_unreachable("10.0.0.1")),
    ] {
        let mut bench = Bench::plain();
        bench.report = Some(code);
        let sockets = client_pool(&mut bench);
        bench.run(2);
        sockets.ask(test_question(MODBUS, 3_000));
        let (took, answer) = answered(&mut bench, &sockets, 200).expect("an answer");
        assert_eq!(answer, Answer::Tested(Err(expected)), "code {code}");
        assert!(took < 100, "answered after {took} ms");
    }
}

/// §8 item 4 and specification 34 Appendix D.2: the test connection has a socket of its own, so a
/// question beside a block whose connection is open leaves the block's socket, its connection and
/// the pool as they were. Catches a test that borrows a block's socket, which would reset the open
/// connection or find none free, and a question that takes a place of the pool.
#[test]
fn the_test_connection_has_its_own_socket_beside_an_open_connection() {
    let mut bench = Bench::plain();
    let accepted = bench.listen(MODBUS);
    let _other = bench.listen(503);
    let sockets = client_pool(&mut bench);
    let link = sockets.link(timing(3_000, 500, 30));
    assert_eq!(link.opened_since(), None, "no connection yet");
    link.connect("10.0.0.1", MODBUS, timing(3_000, 500, 30));
    bench.run(100);
    assert!(link.is_open());
    let (reached, _) = link.opened_since().expect("the open connection");
    assert_eq!(reached, SocketAddrV4::new(PEER, MODBUS));

    sockets.ask(test_question(503, 3_000));
    let (_, answer) = answered(&mut bench, &sockets, 100).expect("an answer");
    assert_eq!(answer, Answer::Tested(Ok(())));
    bench.run(50);
    assert!(link.is_open(), "the block's connection is untouched");
    assert!(bench.socket(accepted).is_active());
    assert_eq!(
        sockets.sockets(),
        1,
        "the question took no place of the pool"
    );
}

/// §8 item 4: a diagnosis takes the block's turn once no attempt is under way, and the block starts
/// no attempt until the turn is given back. A peer that answers nothing keeps the attempt going for
/// the block's `Timeout` (400 ms), so the turn is refused until it ends, at 401 ms; with the turn
/// taken, the retry that falls due 100 ms later makes no attempt and records nothing for 500 ms
/// more; when the turn is given back, an attempt starts at once. Catches a turn given while an
/// attempt runs (two connections would overlap), one that does not hold the next attempt back, and
/// one that is never given back.
#[test]
fn a_diagnosis_takes_the_turn_after_the_attempt_and_holds_the_next_one_back() {
    let mut bench = Bench::plain();
    bench.deaf = true;
    let sockets = client_pool(&mut bench);
    let link = sockets.link(timing(400, 100, 30));
    link.connect("10.0.0.1", MODBUS, timing(400, 100, 30));
    bench.run(100);
    assert!(!link.take_turn(), "the attempt runs until 400 ms");
    bench.run(350);
    assert_eq!(
        failures(&events(&link)),
        vec![cause_and_text(&Failure::no_answer(
            "10.0.0.1", MODBUS, "T#400ms"
        ))]
    );
    assert!(link.take_turn(), "the attempt ended: the turn is free");
    bench.run(500);
    assert!(
        events(&link).is_empty(),
        "no attempt, so no failure, while the diagnosis holds the turn"
    );
    link.give_turn();
    bench.run(5);
    assert!(!link.take_turn(), "the next attempt started at once");
}

/// §3 item 2 and §8 item 4 step 1: a name is looked up through the chip's name server, one query,
/// and the answer is the address it gives; a name server that answers nothing ends the question
/// with no answer at the time the diagnosis gives. Catches a name that is not looked up, a lookup
/// that waits past the time, and an answer that is not the server's.
#[test]
fn a_name_is_resolved_through_the_chips_name_server_within_the_time_given() {
    let mut bench = Bench::new(vec![PEER], None);
    let server = udp_socket(&mut bench, 53);
    let sockets = pool_of(
        &mut bench,
        Pool { tcp: 1, udp: 0 },
        DEVICE,
        allow(&["10.0.0.1:502"], &[]),
    );
    bench.run(2);
    sockets.ask(Question::Resolve {
        name: "plc7.plant.local".to_string(),
        within_ms: 1_000,
    });
    let mut answer = None;
    let mut queries = 0;
    for _ in 0..200 {
        bench.run(1);
        let socket = bench.sockets.get_mut::<udp::Socket>(server);
        if let Ok((query, meta)) = socket.recv() {
            queries += 1;
            let (query, endpoint) = (query.to_vec(), meta.endpoint);
            socket
                .send_slice(&dns_answer(&query, PEER), endpoint)
                .expect("the answer goes out");
        }
        if let Some(found) = sockets.answer() {
            answer = Some(found);
            break;
        }
    }
    assert_eq!(queries, 1);
    assert_eq!(
        answer,
        Some(Answer::Resolved(Resolution::Found(vec![PEER])))
    );

    // A name server that answers nothing.
    let mut quiet = Bench::new(vec![PEER], None);
    let sockets = client_pool(&mut quiet);
    quiet.run(2);
    sockets.ask(Question::Resolve {
        name: "plc7.plant.local".to_string(),
        within_ms: 400,
    });
    assert!(
        answered(&mut quiet, &sockets, 390).is_none(),
        "still waiting at 390 ms"
    );
    let (_, answer) = answered(&mut quiet, &sockets, 40).expect("an answer by 430 ms");
    assert_eq!(answer, Answer::Resolved(Resolution::NoAnswer));
}
