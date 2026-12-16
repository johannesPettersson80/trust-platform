//! `comm.diagnose` in the resource loop (specification 49 §8 item 4; specification 34 PORT-05, "A
//! diagnosis of a socket block"): the request is accepted in its pass, the loop takes the
//! diagnosis's steps over its next passes, never waiting for the network, and writes the reply when
//! they end, as the one reply in flight, so that the requests behind it wait in the link. The
//! program's blocks are those of the socket tests' fakes, whose network answers each question after
//! the polls the test scripts; the board probe's scans run them on a program that holds none of
//! their places, which closes the block's connection, as the scans of a program that no longer
//! enables its block do, and changes nothing of the diagnosis: its steps ask the block as it was
//! when they began.

use alloc::rc::Rc;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::net::{Ipv4Addr, SocketAddrV4};

use serde_json::{json, Value};
use trust_runtime_core::sockets::cause::Failure;
use trust_runtime_core::sockets::client::Event;
use trust_runtime_core::sockets::link::Happened;
use trust_runtime_core::sockets::traffic::Limits;
use trust_runtime_core::sockets::SocketAllowList;

use crate::runner::DeviceLiveValues;
use crate::sockets::blocks::fakes::{client_of, Bench, Script};
use crate::sockets::blocks::{Answer, Question};
use crate::tests::runner_platform::TestPlatform;
use crate::tests::runner_ports::{ms, Fixture};

/// The link of the one block of the fake program.
pub(super) const LINK: &str = "tcp:Main.Block";

/// `comm.diagnose` of the link `link`, as request `id`.
pub(super) fn diagnose(id: u64, link: &str) -> Value {
    json!({"id": id, "type": "comm.diagnose", "params": {"link": link}})
}

/// The answer to the route to `10.0.1.7`: the chip's own address, `10.0.1.20`.
pub(super) fn routed() -> Answer {
    Answer::Routed(Ok(Ipv4Addr::new(10, 0, 1, 20)))
}

/// The refusal of the test connection to `10.0.1.7:102`.
pub(super) fn refused() -> Answer {
    Answer::Tested(Err(Failure::refused("10.0.1.7", 102)))
}

/// Gives `live` the blocks of a program with one client of `10.0.1.7:102`, whose last attempt the
/// host refused, with `answers` to the questions of a diagnosis, each after the polls it names.
/// Returns the network's script, which keeps the questions it was asked.
pub(super) fn blocks_for(
    live: &DeviceLiveValues,
    answers: impl IntoIterator<Item = (u32, Answer)>,
) -> Rc<RefCell<Script>> {
    let mut program = client_of("10.0.1.7", 102);
    let allow = SocketAllowList::new(
        vec!["10.0.1.0/24:102".parse().expect("a connect entry")],
        vec![],
    );
    let mut bench = Bench::allowing(&mut program, Limits::COMPUTER, &allow);
    bench.script.borrow_mut().answers.extend(answers);
    {
        let mut wire = bench.wire.borrow_mut();
        wire.happened.push(Happened::Event(
            Event::Failed(Failure::refused("10.0.1.7", 102)),
            10,
        ));
        wire.next_attempt_us = Some(4_000_000);
    }
    program.call();
    bench.scan(&mut program, 0);
    let script = Rc::clone(&bench.script);
    live.set_blocks(bench.blocks);
    script
}

#[test]
fn a_diagnosis_replies_when_its_steps_end_over_several_passes_and_no_scan_waits_for_it() {
    // Specification 34 PORT-05 and specification 49 §8 item 4, worked by hand. The first scan runs
    // at 0 ms, the request comes at 0 ms and is accepted: the route is found at once and the test
    // connection's answer is scripted for the third pass after its question, which is the pass at
    // 15 ms, because the passes come every 5 ms (the loop waits until 5, 10 and 15 ms, never its
    // 1,000 ms feed interval, as the scan at 10 ms is due then too). The reply of request 1 is
    // written in the pass at 15 ms and not before; the scan at 10 ms ran in its own pass. Catches
    // a loop that waits for the network inside a pass (no pass would end before the answer), one
    // that sends the placeholder `{"diagnosis": "running"}` as the answer, and one that does not
    // wake for the diagnosis (the deadlines would be 10, 10, 20 and 20 ms, the scans').
    let fixture = Fixture::board_probe();
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    assert_eq!(fixture.take_scan_times(), vec![0], "the first scan");
    let _ = fixture.wait.take_deadlines();
    let script = blocks_for(&fixture.live, [(0, routed()), (3, refused())]);

    fixture.link.send(&diagnose(1, LINK));
    let mut deadlines = Vec::new();
    let mut replies = Vec::new();
    for at in [0, 5, 10, 15] {
        fixture.pass_at(&mut runner, at);
        deadlines.extend(fixture.wait.take_deadlines());
        if at < 15 {
            assert_eq!(
                fixture.link.take_replies(),
                Vec::<Value>::new(),
                "no reply at {at} ms"
            );
        } else {
            replies = fixture.link.take_replies();
        }
    }
    assert_eq!(deadlines, vec![ms(5), ms(10), ms(15), ms(20)]);
    assert_eq!(replies.len(), 1, "{replies:?}");
    assert_eq!(replies[0]["id"], json!(1));
    assert_eq!(replies[0]["ok"], json!(true), "{replies:?}");
    assert_eq!(
        script.borrow().asked,
        vec![
            Question::Route(Ipv4Addr::new(10, 0, 1, 7)),
            Question::Test {
                to: SocketAddrV4::new(Ipv4Addr::new(10, 0, 1, 7), 102),
                within_ms: 5_000,
                timeout: "T#5s".to_string(),
            },
        ]
    );
    assert_eq!(
        fixture.take_scan_times(),
        vec![10],
        "the scan at 10 ms ran in its pass while the diagnosis went on"
    );
}

#[test]
fn the_reply_of_a_diagnosis_is_its_report_with_the_requests_audit_record() {
    // Specification 49 §8 item 4 with the words of specification 34 PORT-05: the reply is the
    // answer `comm.diagnose` gives (`steps` with each step's result, outcome and milliseconds,
    // and the `cause`), written once, with the request's audit record (`audit-1`, the first the
    // platform numbers), which the acceptance carried. The refused port took 15 ms, the cause
    // names it, and the connection's step shows the failed link as the scan at 0 ms left it.
    // Catches a reply that drops the audit record, one that keeps the acceptance's result and a
    // report in which a step's time is the time of the pass and not of the step.
    let fixture = Fixture::board_probe();
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    let _ = blocks_for(&fixture.live, [(0, routed()), (3, refused())]);
    fixture.link.send(&diagnose(1, LINK));
    for at in [0, 5, 10, 15] {
        fixture.pass_at(&mut runner, at);
    }
    let replies = fixture.link.take_replies();
    assert_eq!(replies.len(), 1, "{replies:?}");
    assert_eq!(
        replies[0],
        json!({
            "id": 1,
            "ok": true,
            "result": {
                "steps": [
                    {"step": "list", "result": "allowed by \"10.0.1.0/24:102\"", "ok": true, "ms": 0},
                    {"step": "route", "result": "10.0.1.7 from 10.0.1.20", "ok": true, "ms": 0},
                    {
                        "step": "port",
                        "result": "connection refused by 10.0.1.7:102 (S7 communication)",
                        "ok": false,
                        "ms": 15
                    },
                    {
                        "step": "connection",
                        "result": "Failed · 10.0.1.7:102, attempt 1, next in 4 s; connection \
                                   refused by 10.0.1.7:102 (S7 communication); 0 connections, \
                                   1 failure, 0 B in, 0 B out",
                        "ok": false,
                        "ms": 0
                    },
                ],
                "cause": "Nothing listens on port 102 (S7 communication) of 10.0.1.7: the host \
                          refused the test connection in 15 ms.",
            },
            "audit_id": "audit-1",
        })
    );
}

#[test]
fn a_second_diagnosis_waits_in_the_link_until_the_first_reply_is_written() {
    // Specification 34 PORT-05: a diagnosis's reply is the one reply in flight, so the loop reads no
    // request, from any client, until it is written, and the requests behind it wait in the link.
    // Request 2, sent at the same time as request 1, is not read in the passes at 0 and 5 ms (the
    // link has been polled once, for request 1, since it began), where the diagnosis's test
    // connection is answered at 5 ms and reply 1 is written, the port having taken 5 ms. Request 2
    // is read at 10 ms and runs alone: its steps are answered at once and its reply, the port
    // having taken 0 ms, is written in the same pass. The loop here has no program, so that no scan
    // changes the block between the two diagnoses. Catches a loop that reads request 2 while
    // diagnosis 1 runs, which would answer it `Busy` or out of order, one that never reads it
    // again, and diagnoses that overlap on the one network.
    let fixture = Fixture::board_probe();
    let script = blocks_for(
        &fixture.live,
        [
            (0, routed()),
            (1, Answer::Tested(Ok(()))),
            (0, routed()),
            (0, Answer::Tested(Ok(()))),
        ],
    );
    let platform = TestPlatform {
        live_values: fixture.live.clone(),
        clock: Some(fixture.clock.clone()),
        ..TestPlatform::default()
    };
    let mut runner = fixture.stopped_on(platform, "no program");
    fixture.link.send(&diagnose(1, LINK));
    fixture.link.send(&diagnose(2, LINK));

    fixture.pass_at(&mut runner, 0);
    assert_eq!(fixture.link.take_replies(), Vec::<Value>::new());
    assert_eq!(fixture.link.polls(), 1, "request 1 was read, request 2 not");
    assert_eq!(script.borrow().asked.len(), 2, "the route and the test");

    fixture.pass_at(&mut runner, 5);
    let replies = fixture.link.take_replies();
    assert_eq!(replies.len(), 1, "{replies:?}");
    assert_eq!(replies[0]["id"], json!(1));
    assert_eq!(replies[0]["ok"], json!(true), "{replies:?}");
    assert_eq!(replies[0]["result"]["steps"][2]["step"], json!("port"));
    assert_eq!(replies[0]["result"]["steps"][2]["ms"], json!(5));
    assert_eq!(
        fixture.link.polls(),
        1,
        "no request is read in the pass that writes the reply"
    );
    assert_eq!(script.borrow().asked.len(), 2, "diagnosis 2 has not begun");

    fixture.pass_at(&mut runner, 10);
    let replies = fixture.link.take_replies();
    assert_eq!(replies.len(), 1, "{replies:?}");
    assert_eq!(replies[0]["id"], json!(2));
    assert_eq!(replies[0]["ok"], json!(true), "{replies:?}");
    assert_eq!(replies[0]["result"]["steps"][2]["ms"], json!(0));
    assert_eq!(fixture.link.polls(), 2, "request 2 was read at 10 ms");
    assert_eq!(script.borrow().asked.len(), 4, "diagnosis 2 asked its two");
}

#[test]
fn a_link_that_no_block_has_is_refused_in_its_pass_and_holds_no_reply_back() {
    // Specification 49 §8 item 4: a link that no TCP or UDP block of the program has is refused
    // with `no_block` in the pass of the request, and no reply is held back, so the request behind
    // it is read and answered in the same pass, in the order sent. Catches a loop that holds the
    // reply of a diagnosis that never began, which reads no request again, and one that answers the
    // request behind it first.
    let fixture = Fixture::board_probe();
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    let _ = blocks_for(&fixture.live, []);
    fixture.link.send(&diagnose(1, "tcp:Main.Other"));
    fixture.link.send(&json!({"id": 2, "type": "status"}));
    fixture.pass_at(&mut runner, 0);
    let replies = fixture.link.take_replies();
    assert_eq!(replies.len(), 2, "{replies:?}");
    assert_eq!(replies[0]["id"], json!(1));
    assert_eq!(replies[0]["ok"], json!(false), "{replies:?}");
    assert_eq!(replies[0]["error_code"], json!("no_block"), "{replies:?}");
    assert_eq!(replies[1]["id"], json!(2));
    assert_eq!(replies[1]["ok"], json!(true), "{replies:?}");
}
