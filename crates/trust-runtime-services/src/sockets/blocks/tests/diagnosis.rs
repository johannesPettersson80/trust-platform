//! The diagnosis of a socket block on a device (specification 49 §8 item 4; specification 34 PORT-05,
//! "A diagnosis of a socket block"): its steps take as many polls of the control loop as the
//! network needs, never wait for it, keep the block's turn while they run, and give the report the
//! portable core words. Every expected value is worked out by hand from the specification's words,
//! on a network the test scripts: a question's answer comes after the polls the test gives it, and
//! the passes are polled at times the test chooses, 100 ms and then every 2 ms.

use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::net::{Ipv4Addr, SocketAddrV4};

use smol_str::SmolStr;
use trust_runtime_core::sockets::cause::Failure;
use trust_runtime_core::sockets::client::{BlockKind, Ends, Event};
use trust_runtime_core::sockets::diagnose::{Report, Resolution};
use trust_runtime_core::sockets::link::Happened;
use trust_runtime_core::sockets::traffic::Limits;
use trust_runtime_core::sockets::{ListenEntry, SocketAllowList};
use trust_runtime_core::value::Value;

use super::super::fakes::{client_of, ends, switched_on_client, Bench, Program};
use super::super::{Answer, Begun, Diagnosed, Question};

/// The link of the one block of the fake program.
const LINK: &str = "tcp:Main.Block";

/// The lists of `[runtime.sockets]`: the entries of `connect`, and the ports of `listen`.
fn allowing(connect: &[&str], listen: &[i64]) -> SocketAllowList {
    SocketAllowList::new(
        connect
            .iter()
            .map(|entry| entry.parse().expect("a connect entry"))
            .collect(),
        listen
            .iter()
            .map(|port| ListenEntry::every_interface(*port).expect("a port"))
            .collect(),
    )
}

/// `10.0.1.<last>`, the hosts of the network the tests script; the chip is 20.
fn ip(last: u8) -> Ipv4Addr {
    Ipv4Addr::new(10, 0, 1, last)
}

/// The answer to the route to a host of the network: the chip's own address.
fn routed() -> Answer {
    Answer::Routed(Ok(ip(20)))
}

/// A client of `10.0.1.7:102` that the first scan found, with the answers the network will give.
fn bench_of(
    program: &mut Program,
    connect: &[&str],
    answers: impl IntoIterator<Item = (u32, Answer)>,
) -> Bench {
    let bench = Bench::allowing(program, Limits::COMPUTER, &allowing(connect, &[]));
    bench.script.borrow_mut().answers.extend(answers);
    bench
}

/// The steps as `ctl diagnose` lists them: name, outcome, milliseconds and result.
fn steps(report: &Report) -> Vec<(&'static str, bool, u64, String)> {
    report
        .steps
        .iter()
        .map(|step| (step.kind.name(), step.ok, step.ms, step.result.clone()))
        .collect()
}

fn step(name: &'static str, ok: bool, ms: u64, result: &str) -> (&'static str, bool, u64, String) {
    (name, ok, ms, result.to_string())
}

/// The report of the diagnosis that the poll at `now_ms` ends.
fn report_at(bench: &mut Bench, now_ms: u64) -> Report {
    match bench.blocks.poll_diagnosis(now_ms) {
        Some(Diagnosed::Report(report)) => report,
        other => panic!("the poll at {now_ms} ms should end the diagnosis: {other:?}"),
    }
}

/// The test connection to `10.0.1.7:102` that a diagnosis of a client with the default `Timeout` of
/// 5 s asks for, `within_ms` being what is left of the `Timeout`.
fn test_of(within_ms: u64) -> Question {
    Question::Test {
        to: SocketAddrV4::new(ip(7), 102),
        within_ms,
        timeout: "T#5s".to_string(),
    }
}

#[test]
fn a_diagnosis_takes_its_steps_over_several_polls_and_names_the_refused_port() {
    // Specification 49 §8 item 4 and specification 34 PORT-05: the route is found at once, the test
    // connection's answer comes at the third poll, 4 ms after the question, and the host refused
    // it, so the `port` step fails with the §7 text, after the time the test took, and the cause
    // names the port. The poll between asks nothing more. Catches a diagnosis that waits for the
    // answer inside one poll, one that asks the next question before the answer is in, and one that
    // times the steps from another clock than the polls'.
    let mut program = client_of("10.0.1.7", 102);
    let mut bench = bench_of(
        &mut program,
        &["10.0.1.0/24:102"],
        [
            (0, routed()),
            (2, Answer::Tested(Err(Failure::refused("10.0.1.7", 102)))),
        ],
    );
    {
        let mut wire = bench.wire.borrow_mut();
        wire.happened.push(Happened::Event(
            Event::Failed(Failure::refused("10.0.1.7", 102)),
            10,
        ));
        wire.next_attempt_us = Some(4_000_000);
    }
    program.call();
    bench.scan(&mut program, 20);

    assert_eq!(bench.blocks.begin_diagnosis(LINK), Begun::Started);
    assert!(bench.blocks.diagnosing());
    assert_eq!(bench.blocks.poll_diagnosis(100), None);
    assert_eq!(
        bench.script.borrow().asked,
        vec![Question::Route(ip(7)), test_of(5_000)]
    );
    assert_eq!(bench.blocks.poll_diagnosis(102), None);
    assert_eq!(
        bench.script.borrow().asked.len(),
        2,
        "one question at a time"
    );
    let report = report_at(&mut bench, 104);
    assert_eq!(
        steps(&report),
        vec![
            step("list", true, 0, "allowed by \"10.0.1.0/24:102\""),
            step("route", true, 0, "10.0.1.7 from 10.0.1.20"),
            step(
                "port",
                false,
                4,
                "connection refused by 10.0.1.7:102 (S7 communication)"
            ),
            step(
                "connection",
                false,
                0,
                "Failed · 10.0.1.7:102, attempt 1, next in 4 s; connection refused by \
                 10.0.1.7:102 (S7 communication); 0 connections, 1 failure, 0 B in, 0 B out"
            ),
        ]
    );
    assert_eq!(
        report.cause,
        "Nothing listens on port 102 (S7 communication) of 10.0.1.7: the host refused the test \
         connection in 4 ms."
    );
    assert!(!bench.blocks.diagnosing());
    assert_eq!(bench.blocks.poll_diagnosis(106), None);
}

#[test]
fn a_name_is_resolved_within_the_blocks_timeout_and_the_test_connection_gets_what_is_left() {
    // Specification 49 §8 item 4: a client's steps 1 to 4 end, as its attempt does, within the
    // block's `Timeout`, the four together: the name is resolved within 5,000 ms, the lookup takes
    // 4 ms, and the test connection gets the 4,996 ms that are left. Catches a diagnosis that gives
    // each question the whole `Timeout`, which takes up to four times as long as the attempt it
    // diagnoses, and one that times the name step from the wrong poll.
    let mut program = switched_on_client();
    let mut bench = bench_of(
        &mut program,
        &["plc7.plant.local:102"],
        [
            (2, Answer::Resolved(Resolution::Found(vec![ip(7)]))),
            (0, routed()),
            (0, Answer::Tested(Ok(()))),
        ],
    );
    assert_eq!(bench.blocks.begin_diagnosis(LINK), Begun::Started);
    assert_eq!(bench.blocks.poll_diagnosis(100), None);
    assert_eq!(bench.blocks.poll_diagnosis(102), None);
    let report = report_at(&mut bench, 104);
    assert_eq!(
        bench.script.borrow().asked,
        vec![
            Question::Resolve {
                name: "plc7.plant.local".to_string(),
                within_ms: 5_000
            },
            Question::Route(ip(7)),
            test_of(4_996),
        ]
    );
    assert_eq!(
        steps(&report),
        vec![
            step("name", true, 4, "plc7.plant.local resolves to 10.0.1.7"),
            step(
                "list",
                true,
                0,
                "10.0.1.7 allowed by \"plc7.plant.local:102\""
            ),
            step("route", true, 0, "10.0.1.7 from 10.0.1.20"),
            step(
                "port",
                true,
                0,
                "10.0.1.7:102 (S7 communication) accepted the test connection"
            ),
            step(
                "connection",
                false,
                0,
                "Connecting · plc7.plant.local:102; 0 connections, 0 failures, 0 B in, 0 B out"
            ),
        ]
    );
    assert_eq!(
        report.cause,
        "The port accepts a test connection, but the block's own connection is not open yet."
    );
}

#[test]
fn a_diagnosis_waits_for_the_attempt_that_runs_and_holds_the_blocks_turn_until_it_ends() {
    // Specification 49 §8 item 4: the test connection never overlaps the block's own attempts. A
    // diagnosis that starts while the block attempts waits for that attempt to end, asks nothing
    // meanwhile, and holds the block's turn, so that the block's next attempt waits, until its
    // steps end. Catches a diagnosis that tests the port while the attempt runs, which a device that
    // serves one connection at a time answers by dropping one of the two, and one that gives the
    // turn back before its steps end.
    let mut program = client_of("10.0.1.7", 102);
    let mut bench = bench_of(
        &mut program,
        &["10.0.1.0/24:102"],
        [(0, routed()), (0, Answer::Tested(Ok(())))],
    );
    bench.wire.borrow_mut().attempting = true;
    assert_eq!(bench.blocks.begin_diagnosis(LINK), Begun::Started);
    assert_eq!(bench.blocks.poll_diagnosis(100), None);
    assert_eq!(bench.blocks.poll_diagnosis(120), None);
    assert_eq!(bench.script.borrow().asked, Vec::<Question>::new());
    assert_eq!(bench.wire.borrow().turns, (0, 0));

    bench.wire.borrow_mut().attempting = false;
    let report = report_at(&mut bench, 140);
    assert_eq!(bench.script.borrow().asked.len(), 2);
    assert_eq!(bench.wire.borrow().turns, (1, 1));
    assert_eq!(report.steps.len(), 4);
    assert!(report.steps[..3].iter().all(|step| step.ok));
    assert_eq!(
        report.cause,
        "The port accepts a test connection, but the block's own connection is not open yet."
    );
}

#[test]
fn a_diagnosis_beside_an_open_connection_asks_for_the_route_and_opens_no_test_connection() {
    // Specification 49 §8 item 4: while the block's own connection is open, steps 3 and 4 take the
    // address it reached and step 4 makes no test connection, which a device that serves one
    // connection at a time could refuse, or answer by dropping the block's: its result is `not
    // tested: ...` and does not fail. The network is scripted with the route's answer only, so a
    // test connection fails the test. The connection opened at the scan at 20 ms, which the fake
    // network dates 2027-01-15 08:00:00 UTC (1,800,000,000 s after 1970).
    let mut program = client_of("10.0.1.7", 102);
    let mut bench = bench_of(&mut program, &["10.0.1.0/24:102"], [(0, routed())]);
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Connected(ends()), 15));
    program.call();
    bench.scan(&mut program, 20);
    assert_eq!(bench.blocks.begin_diagnosis(LINK), Begun::Started);
    let report = report_at(&mut bench, 100);
    assert_eq!(bench.script.borrow().asked, vec![Question::Route(ip(7))]);
    assert_eq!(
        steps(&report),
        vec![
            step("list", true, 0, "allowed by \"10.0.1.0/24:102\""),
            step("route", true, 0, "10.0.1.7 from 10.0.1.20"),
            step(
                "port",
                true,
                0,
                "not tested: the block's connection to 10.0.1.7:102 (S7 communication) is open"
            ),
            step(
                "connection",
                true,
                0,
                "open since 2027-01-15T08:00:00.000000Z to 10.0.1.7:102 (S7 communication), \
                 keep-alive T#30s; 1 connection, 0 failures, 0 B in, 0 B out"
            ),
        ]
    );
    assert_eq!(
        report.cause,
        "The link works: its connection to 10.0.1.7:102 (S7 communication) is open."
    );
}

#[test]
fn a_connection_that_opened_after_the_last_scan_counts_as_open() {
    // Specification 49 §8 item 4: a connection that opened after the scan the link shows counts as
    // open: step 4 makes no test connection, and step 5 gives the address it reached and since
    // when, with the counters as that scan left them, here none, as the scan left the link
    // `Connecting`. The network says the connection opened at 07:59:59.5 UTC. Catches a diagnosis
    // that tests a port beside a connection that its own scan has not yet seen, which drops it.
    let mut program = client_of("10.0.1.7", 102);
    let mut bench = bench_of(&mut program, &["10.0.1.0/24:102"], [(0, routed())]);
    bench.wire.borrow_mut().opened = Some((SocketAddrV4::new(ip(7), 102), 1_799_999_999_500_000));
    assert_eq!(bench.blocks.begin_diagnosis(LINK), Begun::Started);
    let report = report_at(&mut bench, 100);
    assert_eq!(bench.script.borrow().asked, vec![Question::Route(ip(7))]);
    assert_eq!(
        steps(&report)[2..],
        [
            step(
                "port",
                true,
                0,
                "not tested: the block's connection to 10.0.1.7:102 (S7 communication) is open"
            ),
            step(
                "connection",
                true,
                0,
                "open since 2027-01-15T07:59:59.500000Z to 10.0.1.7:102 (S7 communication), \
                 keep-alive T#30s; 0 connections, 0 failures, 0 B in, 0 B out"
            ),
        ]
    );
    assert_eq!(
        report.cause,
        "The link works: its connection to 10.0.1.7:102 (S7 communication) is open."
    );
}

#[test]
fn a_udp_sockets_diagnosis_tries_no_connection_and_shows_the_datagrams_it_dropped() {
    // Specification 49 §8 item 4 and §6: a socket on `LocalPort` 0 needs no `listen` entry, its
    // `RemoteHost` is listed and routed, no test connection is tried, as UDP has none, and its own
    // socket, open on the port the network chose, shows with the datagram its link dropped (item
    // 7). The network is scripted with the route's answer only. Catches a UDP diagnosis that
    // connects to the `RemoteHost`, which a UDP peer does not accept, and one that drops the
    // counter of dropped datagrams.
    let mut program = Program::new(BlockKind::UdpSocket);
    program.set("Enable", Value::Bool(true));
    program.set("LocalPort", Value::UInt(0));
    program.set("RemoteHost", Value::String(SmolStr::new("10.0.1.7")));
    program.set("RemotePort", Value::UInt(4002));
    program.call();
    let mut bench = bench_of(&mut program, &["10.0.1.0/24:4002"], [(0, routed())]);
    let chosen = SocketAddrV4::new(ip(20), 49_152);
    {
        let mut wire = bench.wire.borrow_mut();
        wire.happened
            .push(Happened::Event(Event::Opened(chosen), 5));
        wire.happened.push(Happened::Dropped(
            Ends {
                local: Some(chosen),
                peer: SocketAddrV4::new(ip(9), 5000),
            },
            6,
        ));
    }
    program.call();
    bench.scan(&mut program, 20);
    assert_eq!(
        bench.blocks.begin_diagnosis("udp:Main.Block"),
        Begun::Started
    );
    let report = report_at(&mut bench, 100);
    assert_eq!(bench.script.borrow().asked, vec![Question::Route(ip(7))]);
    assert_eq!(
        steps(&report),
        vec![
            step(
                "list",
                true,
                0,
                "LocalPort 0 needs no entry; allowed by \"10.0.1.0/24:4002\""
            ),
            step("route", true, 0, "10.0.1.7 from 10.0.1.20"),
            step("port", true, 0, "not tested: UDP has no connection to try"),
            step(
                "connection",
                true,
                0,
                "open since 2027-01-15T08:00:00.000000Z on every interface, port 49152; \
                 1 connection, 0 failures, 0 B in, 0 B out, 1 datagram dropped"
            ),
        ]
    );
    assert_eq!(
        report.cause,
        "The socket is open on every interface, port 49152."
    );
}

#[test]
fn a_diagnosis_that_runs_refuses_a_second_and_an_unknown_link_has_no_block() {
    // Specification 34 PORT-05: one diagnosis runs at a time, so a second `begin_diagnosis` finds
    // `Busy`, which a loop that reads no request while a reply is in flight never meets; a link that
    // no block has is `NoBlock` without a diagnosis begun. Catches a second diagnosis that replaces
    // the first, which then never answers its request, and an unknown link that begins one.
    let mut program = client_of("10.0.1.7", 102);
    let mut bench = bench_of(
        &mut program,
        &["10.0.1.0/24:102"],
        [(0, routed()), (1, Answer::Tested(Ok(())))],
    );
    assert_eq!(
        bench.blocks.begin_diagnosis("tcp:Main.Other"),
        Begun::NoBlock
    );
    assert!(!bench.blocks.diagnosing());
    assert_eq!(bench.blocks.begin_diagnosis(LINK), Begun::Started);
    assert_eq!(bench.blocks.begin_diagnosis(LINK), Begun::Busy);
    assert_eq!(bench.blocks.poll_diagnosis(100), None);
    assert_eq!(bench.blocks.begin_diagnosis(LINK), Begun::Busy);
    let _ = report_at(&mut bench, 102);
    assert_eq!(bench.blocks.begin_diagnosis(LINK), Begun::Started);
}

#[test]
fn a_restart_of_the_program_does_not_end_a_diagnosis_and_the_block_found_again_waits_for_it() {
    // Specification 49 §8 item 4: a restart of the resource, or its stop and start, does not end the
    // wait: the block found again waits for a diagnosis that still runs, so the first connection
    // of the new program's block takes no test connection's place. Catches a restart that hands the
    // new block a free turn, so that its first attempt overlaps the diagnosis's test connection.
    let mut program = client_of("10.0.1.7", 102);
    let mut bench = bench_of(
        &mut program,
        &["10.0.1.0/24:102"],
        [(0, routed()), (2, Answer::Tested(Ok(())))],
    );
    assert_eq!(bench.blocks.begin_diagnosis(LINK), Begun::Started);
    assert_eq!(bench.blocks.poll_diagnosis(100), None);
    assert_eq!(bench.wires.borrow()[0].borrow().turns, (1, 0));

    bench.blocks.finish();
    program.call();
    bench.scan(&mut program, 110);
    assert_eq!(bench.wires.borrow().len(), 2, "the block is found again");
    assert_eq!(
        bench.wires.borrow()[1].borrow().turns,
        (1, 0),
        "the new block holds the turn at once"
    );
    assert_eq!(bench.blocks.poll_diagnosis(112), None);
    let report = report_at(&mut bench, 114);
    assert_eq!(report.steps.len(), 4);
    assert_eq!(bench.wires.borrow()[1].borrow().turns, (1, 1));
    assert_eq!(bench.wires.borrow()[0].borrow().turns, (1, 0));
}

#[test]
fn a_stopped_program_has_the_connection_step_alone_and_asks_the_network_nothing() {
    // Specification 49 §8 item 4: the diagnosis tests the address the block's link shows as the
    // program's last scan left it, or the program's stop; a block whose program stopped shows no
    // address and has step 5 alone. Catches a diagnosis that tests a port for a program that is
    // not running, which the engineer reads as a fault of the plant.
    let mut program = client_of("10.0.1.7", 102);
    let mut bench = bench_of(&mut program, &["10.0.1.0/24:102"], []);
    bench.blocks.finish();
    assert_eq!(bench.blocks.begin_diagnosis(LINK), Begun::Started);
    let report = report_at(&mut bench, 100);
    assert_eq!(bench.script.borrow().asked, Vec::<Question>::new());
    assert_eq!(
        steps(&report),
        vec![step(
            "connection",
            false,
            0,
            "the program stopped; 0 connections, 0 failures, 0 B in, 0 B out"
        )]
    );
    assert_eq!(report.cause, "The program is stopped.");
}
