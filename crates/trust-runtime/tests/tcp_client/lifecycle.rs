//! A connection's life: retries, a changed address, stop and restart, and online change
//! (specification 49 §4 items 1, 6 and 7, §9).

use std::io::Write;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use trust_runtime::value::{Duration as PlcTime, Value};
use trust_runtime::RestartMode;
use trust_runtime_core::sockets::{ConnectEntry, SocketAllowList};

use super::{closing_server, echo, entry, hold, wait_for, Plc, Server, PROGRAM};

/// Catches a block that stays down after the server ended its connection, connects again before
/// `RetryTime`, or shows the lost connection otherwise than `Connected` FALSE and `Failed` (§4
/// item 1, §9). The wait counts from the moment the server closed, before the runtime can know.
#[test]
fn a_lost_connection_shows_failed_and_connects_again_after_retry_time() {
    let (server, close, ended) = closing_server();
    let mut plc = Plc::new(&[entry(server.port)]);
    plc.set("retry", Value::Time(PlcTime::from_millis(500)));
    plc.connect(server.port);
    close.send(false).expect("the server waits");
    let (cause, _) = plc.failure();
    assert_eq!(cause, ("ClosedByPeer".to_string(), 6));
    let closed = ended
        .recv_timeout(Duration::from_secs(10))
        .expect("the moment the server closed");

    plc.scan_until("connected again", |plc| plc.bool("c.Connected"));
    let waited = closed.elapsed();
    assert!(
        waited >= Duration::from_millis(500),
        "connected again {waited:?} after the server closed, before RetryTime T#500ms"
    );
    assert_eq!(plc.word("c.State"), ("Connected".to_string(), 2));
    assert!(!plc.bool("c.Error"));
    wait_for("the server's second connection", || {
        server.connections() == 2
    });
}

/// Catches a block that gives up after failed attempts, or does not connect once the server is
/// back (§4 item 1: it tries again for as long as `Enable` stays TRUE). The port is the test's
/// own, so no other socket takes it while nothing listens there.
#[test]
fn a_block_connects_once_its_server_is_back() {
    let held = trust_test_support::held_loopback_port();
    let port = held.port();
    let mut plc = Plc::new(&[entry(port)]);
    plc.set("timeout", Value::Time(PlcTime::from_millis(1_000)));
    plc.set("retry", Value::Time(PlcTime::from_millis(200)));
    plc.set("port", Value::UInt(port));
    plc.set("enable", Value::Bool(true));
    plc.failure();

    let server = Server::on(held.listen(), echo);
    plc.scan_until("connected", |plc| plc.bool("c.Connected"));
    assert!(!plc.bool("c.Error"), "the connection ends the error");
    wait_for("the server's connection", || server.connections() == 1);
}

/// Catches a changed `Host` or `Port` that keeps the old connection, or does not connect to the
/// new address (§4 item 1).
#[test]
fn a_changed_port_closes_the_connection_and_connects_to_the_new_one() {
    let (first, second) = (Server::start(hold), Server::start(hold));
    let mut plc = Plc::new(&[entry(first.port), entry(second.port)]);
    plc.connect(first.port);

    plc.set("port", Value::UInt(second.port));
    // The write after the change shows the block not connected, so Connected TRUE once the new
    // port took a connection is the new connection's.
    plc.scan_until("connected to the new port", |plc| {
        second.connections() == 1 && plc.bool("c.Connected")
    });
    wait_for("the old connection closed", || first.ended() == 1);
}

/// A program whose client connects to `port` of this computer from its first call.
fn fixed_program(port: u16) -> String {
    format!(
        "
PROGRAM Main
VAR
    c : Comm.TcpClient;
    rx : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..15] OF BYTE;
END_VAR
    c(Enable := TRUE, Host := '127.0.0.1', Port := {port}, RxBuffer := rx, TxBuffer := tx);
END_PROGRAM
"
    )
}

/// Catches a restart that keeps the connections of the program before it (§4 item 7): the block
/// is called with the same address after the restart, so only a new connection shows the old one
/// closed.
#[test]
fn a_restart_closes_the_connection_and_the_block_connects_anew() {
    let server = Server::start(hold);
    let mut plc = Plc::with_program(&fixed_program(server.port), &[entry(server.port)]);
    plc.scan_until("connected", |plc| plc.bool("c.Connected"));

    plc.harness.restart(RestartMode::Cold).expect("the restart");
    wait_for("the connection closed", || server.ended() == 1);
    plc.scan_until("connected anew", |plc| plc.bool("c.Connected"));
    wait_for("the new connection", || server.connections() == 2);
}

/// Catches a stop of the resource that leaves its connections open (§4 item 7): the scheduler
/// closes them as it stops, and the block connects anew once the program runs again.
#[test]
fn stopping_the_resource_closes_the_connection() {
    let server = Server::start(hold);
    let mut plc = Plc::with_program(&fixed_program(server.port), &[entry(server.port)]);
    plc.scan_until("connected", |plc| plc.bool("c.Connected"));

    plc.harness.runtime_mut().close_sockets();
    wait_for("the connection closed", || server.ended() == 1);
    plc.scan_until("connected anew", |plc| plc.bool("c.Connected"));
    wait_for("the new connection", || server.connections() == 2);
}

/// Catches an online change that closes the connection of a block that stays, writes it before
/// the program has called it, or reports an error for its buffers, which the change leaves out of
/// reach until that call (§4 items 2, 5 and 6, §12 item 2 "Online change").
#[test]
fn a_block_that_stays_keeps_its_connection_and_receives_once_called_again() {
    let (go, going) = mpsc::channel::<()>();
    let server = Server::start(move |mut stream| {
        if going.recv().is_ok() {
            stream.write_all(&[5, 6, 7]).expect("send the 3 bytes");
        }
        hold(stream);
    });
    let mut plc = Plc::new(&[entry(server.port)]);
    plc.connect(server.port);
    plc.set("call", Value::Bool(false));
    plc.scan();
    plc.scan();

    plc.change_to(PROGRAM);
    go.send(()).expect("the server waits");
    plc.scan_for(Duration::from_millis(500));
    assert_eq!(plc.count("c.Received"), 0, "no write before the call");
    assert!(!plc.bool("c.Error"), "no error for the buffers");
    assert!(plc.bool("c.Connected"));

    plc.set("call", Value::Bool(true));
    let (bytes, _) = plc.receive("Main.rx", 3);
    assert_eq!(bytes, [5, 6, 7]);
    assert!(!plc.bool("c.Error"));
    assert_eq!(server.connections(), 1, "the same connection");
}

/// Catches a send request that the program made just before an online change and that the
/// runtime takes before the program has called the block in the changed program, when its
/// `TxBuffer` is out of reach: it then fails with `NoBuffer` (§4 items 5 and 6). The request
/// waits for that call and is then sent, without an error: after a change to the same program,
/// which the runtime must notice too, and after a change to a changed one.
#[test]
fn a_send_requested_before_an_online_change_goes_once_the_block_is_called() {
    let server = Server::start(echo);
    let mut plc = Plc::new(&[entry(server.port)]);
    plc.connect(server.port);
    plc.set("tx_length", Value::UDInt(4));
    let changed = PROGRAM.replace("    small : BOOL;", "    small : BOOL;\n    added : INT;");
    for (what, program) in [
        ("the same program", PROGRAM),
        ("a changed program", changed.as_str()),
    ] {
        plc.set("send", Value::Bool(false));
        plc.scan();
        plc.set("send", Value::Bool(true));
        // The call notes the edge; the runtime would take the request before the next scan.
        plc.scan();

        plc.change_to(program);
        // The echo may come in the write that shows Done: each write's bytes are kept as it comes.
        let started = Instant::now();
        let (mut done, mut bytes) = (false, Vec::new());
        while !done || bytes.len() < 4 {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "{what}: Done and the echo within 10 s, not {bytes:?}"
            );
            plc.scan();
            assert!(
                !plc.bool("c.Error"),
                "{what}: {:?}: {}",
                plc.word("c.ErrorID"),
                plc.text("c.LastError")
            );
            done |= plc.bool("c.Done");
            let received = usize::try_from(plc.count("c.Received")).expect("a count");
            bytes.extend(plc.bytes("Main.rx", received));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(bytes, [1, 2, 3, 4], "{what}");
    }
    assert_eq!(server.connections(), 1, "the same connection");
}

/// Catches a connection that keeps the `[runtime.sockets]` it started with (§3, §4 item 1: each
/// attempt checks `Host` and `Port` against the list): a block that the list refused connects at
/// its next attempt once the list allows its address, without being switched off and on.
#[test]
fn a_changed_list_reaches_the_next_attempt_of_a_block_already_connecting() {
    let server = Server::start(hold);
    let mut plc = Plc::new(&[]);
    plc.set("retry", Value::Time(PlcTime::from_millis(200)));
    plc.set("port", Value::UInt(server.port));
    plc.set("enable", Value::Bool(true));
    let ((cause, _), _) = plc.failure();
    assert_eq!(cause, "NotAllowed");

    let allowed = entry(server.port)
        .parse::<ConnectEntry>()
        .expect("a connect entry");
    plc.harness
        .runtime_mut()
        .set_socket_allow_list(SocketAllowList::new(vec![allowed], Vec::new()));
    plc.scan_until("connected", |plc| plc.bool("c.Connected"));
    wait_for("the server's connection", || server.connections() == 1);
}

/// Catches an online change that keeps the connection of a block the changed program no longer
/// has (§4 item 6).
#[test]
fn the_connection_of_a_block_that_is_gone_is_closed() {
    const WITHOUT: &str = "
PROGRAM Main
VAR
    count : UDINT;
END_VAR
    count := count + 1;
END_PROGRAM
";
    let server = Server::start(hold);
    let mut plc = Plc::new(&[entry(server.port)]);
    plc.connect(server.port);

    plc.change_to(WITHOUT);
    plc.scan();
    wait_for("the connection closed", || server.ended() == 1);
}
