//! Specification 50 §6, §8 and §9: the messages of `Comm.EnipMessage` blocks, run by the block's
//! machine against a simulated controller.

use std::time::Duration;

use trust_enip::cause::Cause;
use trust_enip::logix::{code, DataType};
use trust_runtime_core::sockets::SocketAllowList;
use trust_runtime_services::events::EnipEvent;

use super::super::fake::Controller;
use super::super::{Allow, BlockState, Done, Machine, Message, Outcome, Service, IDLE};
use super::tags::{dints, wait_until};

fn dint() -> DataType {
    DataType::Atomic(code::DINT)
}

fn allowing(controllers: &[&Controller]) -> Allow {
    let entries = controllers
        .iter()
        .map(|controller| {
            format!("127.0.0.1:{}", controller.port())
                .parse()
                .expect("an entry")
        })
        .collect();
    Allow::new(SocketAllowList::new(entries, vec![]))
}

fn machine(controller: &Controller) -> Machine {
    Machine::new(String::from("enip_msg:Main.Msg"), allowing(&[controller]))
}

fn read(controller: &Controller, tag: &str, elements: u16) -> Message {
    Message {
        host: String::from("127.0.0.1"),
        port: controller.port(),
        slot: 0,
        service: Service::ReadTag,
        tag: tag.to_string(),
        elements,
        timeout: Duration::from_secs(5),
        data: Vec::new(),
    }
}

fn write(controller: &Controller, tag: &str, elements: u16, data: Vec<u8>) -> Message {
    Message {
        service: Service::WriteTag,
        data,
        ..read(controller, tag, elements)
    }
}

/// Runs `message` to its outcome.
fn run(machine: &mut Machine, message: Message) -> Outcome {
    machine.start(message).expect("the thread starts");
    assert!(machine.busy());
    let mut outcome = None;
    wait_until("the outcome", || {
        outcome = machine.poll();
        outcome.is_some()
    });
    assert!(!machine.busy());
    outcome.expect("an outcome")
}

/// Catches a read that loses the type or the bytes: the outcome has the type code `16#00C4` for a
/// `DINT` (§6 item 2) and the bytes as the reply carried them, and the link is `Connected` with
/// the place and the last tag (§9).
#[test]
fn a_read_gives_the_type_code_and_the_bytes_of_the_reply() {
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[1234]), true);
    let mut machine = machine(&controller);
    assert_eq!(machine.snapshot().state, BlockState::Unknown);
    let done = run(&mut machine, read(&controller, "Speed", 1)).expect("reads");
    assert_eq!(
        done,
        Done {
            data_type: 0x00C4,
            bytes: vec![0xD2, 0x04, 0x00, 0x00]
        }
    );
    let snapshot = machine.snapshot();
    assert_eq!(snapshot.state, BlockState::Connected);
    assert_eq!(
        snapshot.detail,
        format!("127.0.0.1:{} slot 0, tag Speed", controller.port())
    );
    assert_eq!(snapshot.last_error, "");
}

/// Catches a STRING's type code being taken for a structure's marker: a Logix `STRING` has the
/// handle `16#0FCE`, which `DataType` shows (§6 item 2).
#[test]
fn a_string_tags_data_type_is_its_handle() {
    let controller = Controller::start(0);
    controller.add(
        "Name",
        DataType::Structure(code::STRING_HANDLE),
        88,
        vec![0; 88],
        true,
    );
    let mut machine = machine(&controller);
    let done = run(&mut machine, read(&controller, "Name", 1)).expect("reads");
    assert_eq!(done.data_type, 0x0FCE);
    assert_eq!(done.bytes.len(), 88);
}

/// Catches a write that reads the type every time, or a session opened for each message: the type
/// and the element size are read once for the session, then each write only writes; the second
/// message finds the session open (§6 items 4 and 6).
#[test]
fn a_write_reads_the_type_once_and_the_session_stays_open() {
    let controller = Controller::start(0);
    controller.add("Setpoint", dint(), 4, dints(&[0]), true);
    let mut machine = machine(&controller);
    let done = run(
        &mut machine,
        write(&controller, "Setpoint", 1, dints(&[-7])),
    )
    .expect("writes");
    assert_eq!(
        done,
        Done {
            data_type: 0x00C4,
            bytes: Vec::new()
        }
    );
    assert_eq!(controller.bytes("Setpoint").unwrap(), dints(&[-7]));
    run(&mut machine, write(&controller, "Setpoint", 1, dints(&[8]))).expect("writes");
    assert_eq!(controller.bytes("Setpoint").unwrap(), dints(&[8]));
    assert_eq!(
        controller.log(),
        [
            "register",
            "read_tag Setpoint",
            "write_tag Setpoint",
            "write_tag Setpoint"
        ]
    );
}

/// Catches a write of fewer bytes than the elements need: 3 `DINT` need 12 bytes, `Data` holds 8,
/// so the message fails with `NoRoom` before anything is written (§6 item 4).
#[test]
fn a_data_that_is_too_short_fails_before_anything_is_written() {
    let controller = Controller::start(0);
    controller.add("Triple", dint(), 4, dints(&[1, 2, 3]), true);
    let mut machine = machine(&controller);
    let failure = run(
        &mut machine,
        write(&controller, "Triple", 3, dints(&[7, 7])),
    )
    .expect_err("too short");
    assert_eq!(failure.cause(), Cause::NoRoom);
    assert_eq!(failure.text(), "Data holds 8 bytes, the write needs 12");
    assert_eq!(controller.bytes("Triple").unwrap(), dints(&[1, 2, 3]));
    assert!(!controller
        .log()
        .iter()
        .any(|entry| entry.starts_with("write")));
}

/// Catches an input that is checked after the connection: an empty `Host`, `Elements` 0 and a bad
/// `Tag` fail as `BadInput` and `BadTag` with the words of §7, without a connection to the
/// controller; and an input that fails after a session is open leaves the session open (§6
/// items 5 and 6).
#[test]
fn the_inputs_are_checked_before_anything_is_sent() {
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[1]), true);
    let mut machine = machine(&controller);
    let mut message = read(&controller, "Speed", 1);
    message.host = String::new();
    let failure = run(&mut machine, message).expect_err("no host");
    assert_eq!(failure.cause(), Cause::BadInput);
    assert_eq!(failure.text(), "Host is empty");
    let failure = run(&mut machine, read(&controller, "Speed", 0)).expect_err("no elements");
    assert_eq!(failure.text(), "Elements is 0");
    let failure = run(&mut machine, read(&controller, "1Speed", 1)).expect_err("bad name");
    assert_eq!(failure.cause(), Cause::BadTag);
    assert!(controller.log().is_empty(), "nothing was sent");
    run(&mut machine, read(&controller, "Speed", 1)).expect("reads");
    let failure = run(&mut machine, read(&controller, "Speed", 0)).expect_err("no elements");
    assert_eq!(failure.cause(), Cause::BadInput);
    run(&mut machine, read(&controller, "Speed", 1)).expect("reads");
    assert_eq!(controller.count("register"), 1);
}

/// Catches a failed message that leaves the link `Connected`, and one that closes a session over
/// the controller's answer about a tag: a tag that is not there is `TagNotFound` and the link is
/// `Failed` with the text, until a message succeeds; the session stays. The failure is recorded
/// once, with `attempts` 1, and the next success records `connected` no more (§8, §9).
#[test]
fn a_failed_message_fails_the_link_until_one_succeeds() {
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[1]), true);
    let mut machine = machine(&controller);
    run(&mut machine, read(&controller, "Speed", 1)).expect("reads");
    let failure = run(&mut machine, read(&controller, "Missing", 1)).expect_err("no tag");
    assert_eq!(failure.cause(), Cause::TagNotFound);
    let snapshot = machine.snapshot();
    assert_eq!(snapshot.state, BlockState::Failed);
    assert_eq!(snapshot.cause, Cause::TagNotFound);
    assert!(
        snapshot
            .last_error
            .starts_with("tag Missing not found in the controller: "),
        "{}",
        snapshot.last_error
    );
    assert!(
        snapshot.detail.ends_with(", tag Missing"),
        "{}",
        snapshot.detail
    );
    let _ = run(&mut machine, read(&controller, "Missing", 1));
    run(&mut machine, read(&controller, "Speed", 1)).expect("reads");
    let snapshot = machine.snapshot();
    assert_eq!(snapshot.state, BlockState::Connected);
    assert_eq!(snapshot.last_error, "");
    assert_eq!(controller.count("register"), 1);
    let events = machine.take_records();
    let kinds: Vec<EnipEvent> = events.iter().map(|record| record.event).collect();
    assert_eq!(kinds, [EnipEvent::Connected, EnipEvent::Failed]);
    assert_eq!(events[1].error.as_deref(), Some("TagNotFound"));
    assert_eq!(events[1].attempts, Some(1));
    assert_eq!(events[1].link, "enip_msg:Main.Msg");
}

/// Catches a session kept after the controller ended it: the next message opens a new one. The
/// failure is `ConnectionLost`, the session is gone, and the next read registers again (§6 item 6).
/// The second `connected` comes within the minute that the link counts the kind, so it is counted
/// and recorded when the block goes, with `repeats` 1 and the attempts of the failure before it,
/// before the `closed` of the session that is open then (§8 item 2).
#[test]
fn a_session_the_controller_ended_is_opened_again_by_the_next_message() {
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[1]), true);
    let mut machine = machine(&controller);
    run(&mut machine, read(&controller, "Speed", 1)).expect("reads");
    controller.hang_up_next();
    let failure = run(&mut machine, read(&controller, "Speed", 1)).expect_err("hung up");
    assert_eq!(failure.cause(), Cause::ConnectionLost);
    run(&mut machine, read(&controller, "Speed", 1)).expect("reads");
    assert_eq!(controller.count("register"), 2);
    let events = machine.take_records();
    let kinds: Vec<EnipEvent> = events.iter().map(|record| record.event).collect();
    assert_eq!(
        kinds,
        [EnipEvent::Connected, EnipEvent::Failed, EnipEvent::Closed]
    );
    assert_eq!(events[2].error.as_deref(), Some("ConnectionLost"));
    machine.close();
    let last = machine.take_records();
    let kinds: Vec<EnipEvent> = last.iter().map(|record| record.event).collect();
    assert_eq!(kinds, [EnipEvent::Connected, EnipEvent::Closed]);
    assert_eq!((last[0].attempts, last[0].repeats), (Some(1), Some(1)));
    assert_eq!((last[1].error.clone(), last[1].repeats), (None, None));
}

/// Catches a connection made to a host that `[runtime.sockets] connect` does not list (§3 item 2):
/// the message fails as `NotAllowed` and the controller sees nothing.
#[test]
fn a_host_that_the_allow_list_lacks_is_not_reached() {
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[1]), true);
    let mut machine = Machine::new(
        String::from("enip_msg:Main.Msg"),
        Allow::new(SocketAllowList::default()),
    );
    let failure = run(&mut machine, read(&controller, "Speed", 1)).expect_err("not listed");
    assert_eq!(failure.cause(), Cause::NotAllowed);
    assert!(
        failure.text().starts_with("not allowed: "),
        "{}",
        failure.text()
    );
    assert!(controller.log().is_empty());
}

/// Catches a list that is read once: a change of `[runtime.sockets] connect` applies to the next
/// message of a block that was refused before (specification 49 §3 item 5).
#[test]
fn a_changed_allow_list_applies_to_the_next_message() {
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[1]), true);
    let allow = Allow::default();
    let mut machine = Machine::new(String::from("enip_msg:Main.Msg"), allow.clone());
    let failure = run(&mut machine, read(&controller, "Speed", 1)).expect_err("not listed");
    assert_eq!(failure.cause(), Cause::NotAllowed);
    allow.set(allowing(&[&controller]).get());
    run(&mut machine, read(&controller, "Speed", 1)).expect("allowed now");
}

/// Catches a `Timeout` that is not the whole message's: a controller that never answers fails the
/// message as `NoReply` within the time, 200 ms here, and not after the default 5 s (§6 item 7).
#[test]
fn the_timeout_bounds_the_whole_message() {
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[1]), true);
    controller.settings(|settings| settings.silent = true);
    let mut machine = machine(&controller);
    let mut message = read(&controller, "Speed", 1);
    message.timeout = Duration::from_millis(200);
    let started = std::time::Instant::now();
    let failure = run(&mut machine, message).expect_err("silent");
    assert_eq!(failure.cause(), Cause::NoReply);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
    // The session is closed after a failure of the connection, so the next message opens one.
    controller.settings(|settings| settings.silent = false);
    run(&mut machine, read(&controller, "Speed", 1)).expect("reads");
    assert_eq!(controller.count("register"), 2);
}

/// Catches a session that a new `Host`, `Port` or `Slot` reuses: a message to another controller
/// ends the first session, with an `UnRegisterSession` and a `closed` event without a cause, and
/// opens a new one (§6 item 6).
#[test]
fn a_message_to_another_controller_ends_the_session_first() {
    let first = Controller::start(0);
    let second = Controller::start(0);
    first.add("Speed", dint(), 4, dints(&[1]), true);
    second.add("Speed", dint(), 4, dints(&[2]), true);
    let mut machine = Machine::new(
        String::from("enip_msg:Main.Msg"),
        allowing(&[&first, &second]),
    );
    run(&mut machine, read(&first, "Speed", 1)).expect("reads");
    let done = run(&mut machine, read(&second, "Speed", 1)).expect("reads");
    assert_eq!(done.bytes, dints(&[2]));
    wait_until("UnRegisterSession", || first.count("unregister") == 1);
    assert_eq!(second.count("register"), 1);
    let events = machine.take_records();
    let closed: Vec<_> = events
        .iter()
        .filter(|record| record.event == EnipEvent::Closed)
        .collect();
    assert_eq!(closed.len(), 1);
    assert_eq!(closed[0].error, None);
    assert_eq!(closed[0].peer, format!("127.0.0.1:{}", first.port()));
    assert!(closed[0].open_ms.is_some());
}

/// Catches a session that stays open for ever: after the idle time (60 s in §6 item 6; shortened
/// here to 150 ms) the thread closes it, the link is `Disabled`, and the next message registers a
/// new one.
#[test]
fn an_idle_session_is_closed_and_the_link_is_disabled() {
    assert_eq!(IDLE, Duration::from_secs(60));
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[1]), true);
    let mut machine = machine(&controller).with_idle(Duration::from_millis(150));
    run(&mut machine, read(&controller, "Speed", 1)).expect("reads");
    wait_until("the idle close", || {
        machine.snapshot().state == BlockState::Disabled
    });
    wait_until("UnRegisterSession", || controller.count("unregister") == 1);
    run(&mut machine, read(&controller, "Speed", 1)).expect("reads");
    assert_eq!(controller.count("register"), 2);
}

/// Catches a block that goes without closing its session: closing the machine (the program
/// stopped, or an online change removed the block) ends the session and records a `closed` event
/// without a cause (§6 item 6).
#[test]
fn closing_the_machine_ends_the_session() {
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[1]), true);
    let mut machine = machine(&controller);
    run(&mut machine, read(&controller, "Speed", 1)).expect("reads");
    machine.close();
    wait_until("UnRegisterSession", || controller.count("unregister") == 1);
    let events = machine.take_records();
    let last = events.last().expect("an event");
    assert_eq!(last.event, EnipEvent::Closed);
    assert_eq!(last.error, None);
}

/// Catches a block that stays busy for ever when its thread ends without answering, one that fails
/// with another cause or other words, a link that stays `Connected`, and a stopped thread that is
/// not replaced (§7 item 4, §8 item 2). A message is handed to a thread that holds it: while it
/// lives, nothing comes and the machine is busy. When it ends, as one that panicked does, with its
/// side of the channel dropped, the next `poll` gives the failure `Other` with the words `the
/// message's worker stopped`, no longer busy; the link is `Failed` with the same words and has
/// recorded one `failed` event, `attempts` 1; and the next message starts another thread, which
/// reads the tag.
#[test]
fn a_worker_that_stopped_fails_its_message_and_the_next_message_starts_another() {
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[1234]), true);
    let mut machine = machine(&controller);
    let end = machine.hold_worker();
    machine
        .start(read(&controller, "Speed", 1))
        .expect("the stand-in takes the message");
    assert!(machine.busy());
    assert!(machine.poll().is_none(), "the thread lives and holds it");
    assert!(machine.busy());

    drop(end);
    wait_until("the thread ends", || machine.worker_ended());
    let failure = machine
        .poll()
        .expect("the stopped thread is noticed")
        .expect_err("the message fails");
    assert_eq!(failure.cause(), Cause::Other);
    assert_eq!(failure.text(), "the message's worker stopped");
    assert_eq!((failure.status(), failure.ext_status()), (0, 0));
    assert!(!machine.busy());
    assert!(machine.poll().is_none(), "the failure is given once");
    let snapshot = machine.snapshot();
    assert_eq!(snapshot.state, BlockState::Failed);
    assert_eq!(snapshot.cause, Cause::Other);
    assert_eq!(snapshot.last_error, "the message's worker stopped");
    let events = machine.take_records();
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0].event, EnipEvent::Failed);
    assert_eq!(events[0].error.as_deref(), Some("Other"));
    assert_eq!(
        events[0].text.as_deref(),
        Some("the message's worker stopped")
    );
    assert_eq!(events[0].attempts, Some(1));

    let done = run(&mut machine, read(&controller, "Speed", 1)).expect("another thread reads");
    assert_eq!(done.bytes, dints(&[1234]));
    assert_eq!(machine.snapshot().state, BlockState::Connected);
    assert_eq!(controller.count("register"), 1, "its own session");
}

/// Catches a thread that ended while it held no message being reported as a failed message: with
/// nothing in flight there is nothing to fail, so `poll` gives nothing, the link stays `Unknown`
/// and records nothing, and the next message starts another thread (§7 item 4, "the message it
/// holds").
#[test]
fn a_worker_that_stopped_without_a_message_fails_nothing() {
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[1234]), true);
    let mut machine = machine(&controller);
    let end = machine.hold_worker();
    drop(end);
    wait_until("the thread ends", || machine.worker_ended());
    assert!(machine.poll().is_none());
    assert!(!machine.busy());
    assert_eq!(machine.snapshot().state, BlockState::Unknown);
    assert!(machine.take_records().is_empty());
    let done = run(&mut machine, read(&controller, "Speed", 1)).expect("another thread reads");
    assert_eq!(done.bytes, dints(&[1234]));
}
