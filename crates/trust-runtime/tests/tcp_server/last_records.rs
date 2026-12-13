//! A server's last records as the runtime closes its connection (specification 49 §5 item 1 and
//! §8 item 2). What the connection did since the last scan, and the clients its port turned away
//! since then, are recorded as they were, at a stop and when the program switches the server off,
//! although no scan took them.

use std::net::{Shutdown, TcpStream};

use trust_runtime::value::Value;
use trust_runtime_core::sockets::cause::Cause;
use trust_runtime_core::sockets::history::Kind;

use super::{ends_of, entry, free_port, on_free_ports, read_to_end, Plc};

/// The link of the first server of the test's program.
const S1: &str = "tcp_server:Main.s1";

/// Stops the program's sockets as a stop or a restart of the resource does (§5 item 6), and takes
/// the links' last records.
fn stop(plc: &mut Plc) {
    plc.harness.runtime_mut().close_sockets();
    plc.take_events();
}

/// The kind, the client and the cause of each record of `s1`'s link from the test's `from`th
/// record on.
fn s1_records_from(plc: &Plc, from: usize) -> Vec<(Kind, String, Option<Cause>)> {
    plc.events[from..]
        .iter()
        .filter(|record| record.link == S1)
        .map(|record| (record.kind, record.peer.clone(), record.error))
        .collect()
}

/// Specification 49 §8 item 2: a stop records at once what the server's connection did since the
/// last scan. A client that the block served and that left with no scan between is recorded as
/// `connected`, then `closed` by the client. Catches a stop that drops the events waiting for the
/// scan, which recorded nothing at all.
#[test]
fn a_stop_records_what_the_servers_connection_did_since_the_last_scan() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[entry(port)]);
        plc.listen(1, port)?;
        let mut client = TcpStream::connect(("127.0.0.1", port)).expect("the client connects");
        let client_end = ends_of(&client).to_string();
        client
            .shutdown(Shutdown::Write)
            .expect("the client ends its stream");
        // The runtime closes its end only after the block's connection noted the client's end.
        assert!(
            read_to_end(&mut client).is_empty(),
            "the server closes its end"
        );
        let from = plc.events.len();
        stop(&mut plc);
        assert_eq!(
            s1_records_from(&plc, from),
            [
                (Kind::Connected, client_end.clone(), None),
                (Kind::Closed, client_end, Some(Cause::ClosedByPeer)),
            ],
            "the stop records the client and how it left"
        );
        Ok(())
    });
}

/// Specification 49 §5 item 1 and §8 item 2: a stop records at once the clients the server's port
/// turned away since the last scan, then `closed` with no cause for the client the block served.
/// Catches a stop that drops the turned-away clients waiting for the scan.
#[test]
fn a_stop_records_the_clients_the_port_turned_away_since_the_last_scan() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[entry(port)]);
        plc.listen(1, port)?;
        let served = plc.serve("s1", port)?;
        let mut second =
            TcpStream::connect(("127.0.0.1", port)).expect("the second client connects");
        let second_end = ends_of(&second).to_string();
        // The port closes a client that finds no free block only after the first block noted it.
        assert!(read_to_end(&mut second).is_empty(), "closed at once");
        let from = plc.events.len();
        stop(&mut plc);
        assert_eq!(
            s1_records_from(&plc, from),
            [
                (Kind::TurnedAway, second_end, None),
                (
                    Kind::Closed,
                    ends_of(&served).to_string(),
                    Some(Cause::None)
                ),
            ],
            "the stop records the turned-away client, then closes the served one"
        );
        Ok(())
    });
}

/// Specification 49 §5 items 1 and 2 and §8 item 2: `Enable` FALSE closes the server's
/// connection, and the scan that closes it first records the clients its port turned away since
/// the last scan. Catches a close that drops them, or notes them once the link has left the port,
/// which records nothing.
#[test]
fn switching_a_server_off_records_the_clients_its_port_turned_away_since_the_last_scan() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[entry(port)]);
        plc.listen(1, port)?;
        let served = plc.serve("s1", port)?;
        plc.set("enable1", Value::Bool(false));
        // The runtime acts on the block's last call, which this scan makes (§5 item 4), so the
        // block keeps its client and its port until the next scan.
        plc.scan();
        let mut second =
            TcpStream::connect(("127.0.0.1", port)).expect("the second client connects");
        let second_end = ends_of(&second).to_string();
        assert!(read_to_end(&mut second).is_empty(), "closed at once");
        let from = plc.events.len();
        plc.scan();
        assert_eq!(
            plc.word("s1.State"),
            "Disabled",
            "this scan switched it off"
        );
        assert_eq!(
            s1_records_from(&plc, from),
            [
                (Kind::TurnedAway, second_end, None),
                (
                    Kind::Closed,
                    ends_of(&served).to_string(),
                    Some(Cause::None)
                ),
            ],
            "the close records the turned-away client, then closes the served one"
        );
        Ok(())
    });
}
