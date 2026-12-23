//! Specification 50 §2 and §7: the session and the tag services against a simulated controller.

use std::time::{Duration, Instant};

use trust_enip::cause::Cause;
use trust_enip::logix::{code, DataType};
use trust_runtime_core::sockets::SocketAllowList;

use super::super::fake::Controller;
use super::super::session::{Allow, Session, Target};
use super::super::Failure;

pub fn target(controller: &Controller, slot: u8) -> Target {
    Target {
        host: String::from("127.0.0.1"),
        port: controller.port(),
        slot,
    }
}

pub fn soon() -> Instant {
    Instant::now() + Duration::from_secs(5)
}

pub fn open(controller: &Controller, slot: u8) -> Session {
    Session::open(
        &target(controller, slot),
        soon(),
        Duration::from_secs(5),
        None,
    )
    .expect("a session")
}

pub fn dints(values: &[i32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

/// Waits for what another thread does, for at most five seconds.
pub fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn dint() -> DataType {
    DataType::Atomic(code::DINT)
}

/// Catches a session that does not carry the controller's handle, a read that loses the type,
/// and a close that does not end the session: `DINT` 1234 is `16#000004D2`, the bytes `D2 04 00
/// 00`; the controller sees RegisterSession, the read, and UnRegisterSession; a request with a
/// handle other than the controller's is refused with the encapsulation status `16#0064`.
#[test]
fn a_session_reads_a_tag_with_the_type_the_controller_gives() {
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[1234]), true);
    let mut session = open(&controller, 0);
    assert_ne!(session.handle(), 0);
    let data = session.read_tag(soon(), "Speed", 1).expect("reads");
    assert_eq!(data.ty, dint());
    assert_eq!(data.bytes, [0xD2, 0x04, 0x00, 0x00]);
    assert_eq!(controller.log(), ["register", "read_tag Speed"]);
    session.close();
    wait_until("UnRegisterSession", || controller.count("unregister") == 1);
}

/// Catches a route that is not the slot's: a controller in slot 0 reached as slot 3 answers with
/// the connection failure `0x01` and `0x0312`, which is `RouteFailed` and says the slot (§7).
#[test]
fn a_wrong_slot_is_a_route_failure_with_the_words_of_the_status() {
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[1]), true);
    let mut session = open(&controller, 3);
    let failure = session.read_tag(soon(), "Speed", 1).expect_err("no route");
    assert_eq!(failure.cause(), Cause::RouteFailed);
    assert_eq!(failure.status(), 0x01);
    assert_eq!(failure.ext_status(), 0x0312);
    assert_eq!(
        failure.text(),
        "127.0.0.1 cannot reach slot 3: connection failure, link address not valid (16#01, 16#0312)"
    );
}

/// Catches a status that is worded as another cause: each case is the table of §7 item 3.
/// `0x04` is `TagNotFound`; a write of another type, `0xFF` with `0x2107`, `TypeMismatch`; more
/// elements than the tag has, `0xFF` with `0x2105`, `OutOfRange`; a tag the program may not
/// write, `0x0F`, `AccessDenied`.
#[test]
fn the_controllers_refusals_are_worded_by_their_causes() {
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[1]), true);
    controller.add("Locked", dint(), 4, dints(&[1]), false);
    let mut session = open(&controller, 0);

    let failure = session.read_tag(soon(), "Missing", 1).expect_err("no tag");
    assert_eq!(failure.cause(), Cause::TagNotFound);
    assert_eq!(failure.status(), 0x04);
    assert!(
        failure
            .text()
            .starts_with("tag Missing not found in the controller: "),
        "{}",
        failure.text()
    );

    let failure = session.read_tag(soon(), "Speed", 2).expect_err("too many");
    assert_eq!(failure.cause(), Cause::OutOfRange);
    assert_eq!((failure.status(), failure.ext_status()), (0xFF, 0x2105));
    assert!(
        failure
            .text()
            .starts_with("tag Speed has fewer elements than asked: "),
        "{}",
        failure.text()
    );

    let failure = session
        .write_tag(
            soon(),
            "Speed",
            DataType::Atomic(code::REAL),
            (1, 4),
            &[0; 4],
        )
        .expect_err("wrong type");
    assert_eq!(failure.cause(), Cause::TypeMismatch);
    assert_eq!((failure.status(), failure.ext_status()), (0xFF, 0x2107));

    let failure = session
        .write_tag(soon(), "Locked", dint(), (1, 4), &dints(&[5]))
        .expect_err("not writable");
    assert_eq!(failure.cause(), Cause::AccessDenied);
    assert_eq!(failure.status(), 0x0F);
    assert_eq!(controller.bytes("Locked").unwrap(), dints(&[1]));
}

/// Catches a write that does not reach the controller's bytes, or one that sends a name the
/// controller does not take: `Write Tag` of a `DINT` replaces the tag's four bytes, and a name
/// that breaks the rules of §4 item 1 is refused before anything is sent (`BadTag`).
#[test]
fn a_write_replaces_the_tags_bytes_and_a_bad_name_is_refused_before_sending() {
    let controller = Controller::start(0);
    controller.add("Setpoint", dint(), 4, dints(&[0]), true);
    let mut session = open(&controller, 0);
    session
        .write_tag(soon(), "Setpoint", dint(), (1, 4), &dints(&[-7]))
        .expect("writes");
    assert_eq!(
        controller.bytes("Setpoint").unwrap(),
        [0xF9, 0xFF, 0xFF, 0xFF]
    );
    assert_eq!(controller.log(), ["register", "write_tag Setpoint"]);
    let failure = session
        .read_tag(soon(), "1Speed", 1)
        .expect_err("not a name");
    assert_eq!(failure.cause(), Cause::BadTag);
    assert!(
        failure
            .text()
            .starts_with("tag '1Speed' is not a tag name: "),
        "{}",
        failure.text()
    );
    assert_eq!(
        controller.log().len(),
        2,
        "nothing was sent for the bad name"
    );
}

/// Catches a read that keeps only the first packet: 200 `DINT` are 800 bytes, and this
/// controller answers at most 400 bytes a reply. `Read Tag` gives the first 400 with the status
/// `0x06`, and `Read Tag Fragmented` from offset 400 the rest; `read_large` asks for the
/// fragmented service from offset 0, and gets 400 and then 400 more.
#[test]
fn a_tag_larger_than_a_reply_is_read_in_parts() {
    let controller = Controller::start(0);
    let values: Vec<i32> = (0..200).collect();
    controller.add("Big", dint(), 4, dints(&values), true);
    let mut session = open(&controller, 0);
    let data = session.read_tag(soon(), "Big", 200).expect("reads");
    assert_eq!(data.bytes, dints(&values));
    assert_eq!(
        controller.log(),
        ["register", "read_tag Big", "read_fragmented Big@400"]
    );
    let data = session.read_large(soon(), "Big", 200).expect("reads");
    assert_eq!(data.bytes, dints(&values));
    assert_eq!(
        &controller.log()[3..],
        ["read_fragmented Big@0", "read_fragmented Big@400"]
    );
}

/// Catches a write that sends more than one unconnected message holds: the request of 800 bytes
/// of data does not fit 480 bytes of CIP data, so `Write Tag Fragmented` carries it in whole
/// elements. The request holds the service, the path (symbol `Big`: 6 bytes), the type, the
/// number of elements and the offset: 2 + 6 + 2 + 2 + 4 = 16 bytes, which leaves 464 bytes, 116
/// elements; the parts are 464 bytes from offset 0 and 336 bytes from offset 464.
#[test]
fn a_large_write_goes_in_parts_of_whole_elements() {
    let controller = Controller::start(0);
    controller.add("Big", dint(), 4, dints(&[0; 200]), true);
    let mut session = open(&controller, 0);
    let values: Vec<i32> = (0..200).map(|i| i * 3 - 100).collect();
    session
        .write_tag(soon(), "Big", dint(), (200, 4), &dints(&values))
        .expect("writes");
    assert_eq!(
        controller.log(),
        [
            "register",
            "write_fragmented Big@0",
            "write_fragmented Big@464"
        ]
    );
    assert_eq!(controller.bytes("Big").unwrap(), dints(&values));
}

/// Catches a packet whose one failed read fails the others: `Multiple_Service_Packet` answers
/// with the status `0x1E` when a service of it failed, and each read has its own answer. Here
/// the first tag reads and the second is not found. Also catches reads sent one by one: the
/// controller sees one registration and one packet of two services, which it runs in order.
#[test]
fn one_failed_read_of_a_packet_does_not_fail_the_others() {
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[77]), true);
    let mut session = open(&controller, 0);
    let answers = session
        .read_many(soon(), &[("Speed", 1), ("Missing", 1)])
        .expect("the packet is answered");
    assert_eq!(answers.len(), 2);
    assert_eq!(answers[0].as_ref().expect("reads").bytes, dints(&[77]));
    let failure: &Failure = answers[1].as_ref().expect_err("not found");
    assert_eq!(failure.cause(), Cause::TagNotFound);
    assert_eq!(
        controller.log(),
        ["register", "multi 2", "read_tag Speed", "read_tag Missing"]
    );
}

/// Catches a connection made without asking the list of `[runtime.sockets] connect`: with no entry
/// the attempt is refused as `NotAllowed` without a connection, and with the controller's
/// address and port it opens.
#[test]
fn a_message_connects_only_where_the_allow_list_says() {
    let controller = Controller::start(0);
    let none = Allow::new(SocketAllowList::default());
    let failure = Session::open(
        &target(&controller, 0),
        soon(),
        Duration::from_secs(5),
        Some(&none),
    )
    .expect_err("not listed");
    assert_eq!(failure.cause(), Cause::NotAllowed);
    assert!(controller.log().is_empty(), "no connection was made");
    let entry = format!("127.0.0.1:{}", controller.port());
    let listed = Allow::new(SocketAllowList::new(
        vec![entry.parse().expect("an entry")],
        vec![],
    ));
    let session = Session::open(
        &target(&controller, 0),
        soon(),
        Duration::from_secs(5),
        Some(&listed),
    )
    .expect("allowed");
    session.close();
}

/// Catches a refused session being taken for a failure of the connection: the controller answers
/// RegisterSession with the encapsulation status `0x0069`, unsupported protocol revision, which
/// is `SessionRefused`; a port nobody listens on is `Refused`.
#[test]
fn a_refused_session_and_a_refused_connection_are_told_apart() {
    let controller = Controller::start(0);
    controller.settings(|settings| settings.refuse_session = Some(0x0069));
    let failure = Session::open(
        &target(&controller, 0),
        soon(),
        Duration::from_secs(5),
        None,
    )
    .expect_err("refused");
    assert_eq!(failure.cause(), Cause::SessionRefused);
    assert!(
        failure.text().contains("refused the session"),
        "{}",
        failure.text()
    );
    // Held without listening, so that no other test's controller takes the port and answers.
    let held = trust_test_support::refused_loopback_port();
    let nobody = Target {
        host: String::from("127.0.0.1"),
        port: held.port(),
        slot: 0,
    };
    let failure = Session::open(&nobody, soon(), Duration::from_secs(5), None).expect_err("nobody");
    assert_eq!(failure.cause(), Cause::Refused);
}

/// Catches a silent controller waited for beyond the deadline, and one that hangs up taken for
/// a silent one: a reply that never comes within the deadline is `NoReply`; a connection that
/// the controller ends is `ConnectionLost`.
#[test]
fn a_silent_controller_and_a_closed_connection_are_told_apart() {
    let controller = Controller::start(0);
    controller.add("Speed", dint(), 4, dints(&[1]), true);
    let mut session = open(&controller, 0);
    controller.settings(|settings| settings.silent = true);
    let started = Instant::now();
    let failure = session
        .read_tag(Instant::now() + Duration::from_millis(200), "Speed", 1)
        .expect_err("silent");
    assert_eq!(failure.cause(), Cause::NoReply);
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "the deadline held: {:?}",
        started.elapsed()
    );

    let hung_up = Controller::start(0);
    hung_up.add("Speed", dint(), 4, dints(&[1]), true);
    hung_up.settings(|settings| settings.hang_up_at = Some(1));
    let mut session = open(&hung_up, 0);
    let failure = session.read_tag(soon(), "Speed", 1).expect_err("hung up");
    assert_eq!(failure.cause(), Cause::ConnectionLost);
}
