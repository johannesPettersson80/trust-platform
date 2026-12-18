//! A socket's life: what it opens on, a refused or taken port and the retry, a changed port,
//! `Enable` FALSE, stop and restart, and online change (specification 49 §6 items 1, 4 and 5, §7,
//! §8 item 2).

use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::time::{Duration, Instant};

use smol_str::SmolStr;
use trust_runtime::value::Value;
use trust_runtime::RestartMode;
use trust_runtime_core::sockets::cause::Cause;
use trust_runtime_core::sockets::history::Kind;
use trust_runtime_core::sockets::{ListenEntry, SocketAllowList};

use super::{entry, free_port, on_free_ports, Peer, Plc, PROGRAM};

/// Waits, without scans, until `done` holds, at most 10 s.
fn wait_for(what: &str, done: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < until, "{what} within 10 s");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Catches a socket that opens on a port `listen` does not allow, with another cause or text than
/// §7 gives, or that does not try again once the list allows the port: the list names no port, so
/// `NotAllowed` names the entry to add; the list then changes at once (§3 item 5) and the socket
/// opens after its `RetryTime` of 200 ms, the link having recorded `failed`, then `connected`.
#[test]
fn a_port_that_listen_does_not_allow_fails_and_opens_once_the_list_allows_it() {
    let port = free_port();
    let mut plc = Plc::new(&[], &[]);
    plc.set("local_port", Value::UInt(port));
    plc.set("enable", Value::Bool(true));
    plc.scan_until("the socket fails", |plc| plc.word("u.State").0 == "Failed");
    assert_eq!(plc.word("u.ErrorID"), ("NotAllowed".to_string(), 1));
    assert_eq!(
        plc.text("u.LastError"),
        format!("not allowed: 127.0.0.1:{port} is not in [runtime.sockets] listen")
    );
    assert!(!plc.bool("u.Ready"));

    let listen = vec![entry(port).parse::<ListenEntry>().expect("a listen entry")];
    plc.harness
        .runtime_mut()
        .set_socket_allow_list(SocketAllowList::new(Vec::new(), listen));
    plc.scan_until("the socket opens", |plc| plc.bool("u.Ready"));
    assert_eq!(plc.kinds(), [Kind::Failed, Kind::Connected]);
}

/// Catches a port another socket holds that is given another cause than `PortInUse` or that is
/// never tried again, and a socket that takes the port while the other holds it (§6 item 1, §7): a
/// socket of the test holds the port, so the block fails with `port <port> is in use`, and once the
/// test lets it go the block opens within its `RetryTime`, the link having recorded `failed`, then
/// `connected`.
#[test]
fn a_port_in_use_fails_and_the_socket_opens_once_it_is_free() {
    on_free_ports(|| {
        // port-retry-ok: the test runs again on a fresh port when another socket took this one.
        let holder = UdpSocket::bind(("127.0.0.1", 0)).expect("the holder");
        let port = holder.local_addr().expect("its address").port();
        let mut plc = Plc::new(&[], &[entry(port)]);
        plc.set("local_port", Value::UInt(port));
        plc.set("enable", Value::Bool(true));
        plc.scan_until("the socket fails", |plc| plc.word("u.State").0 == "Failed");
        assert_eq!(plc.word("u.ErrorID"), ("PortInUse".to_string(), 9));
        let text = plc.text("u.LastError");
        assert!(
            text.starts_with(&format!("port {port} is in use (os error ")),
            "{text}"
        );

        drop(holder);
        // Another socket can take the port before the block tries it again: it then holds the
        // port when the block has had 5 s to open it.
        let until = Instant::now() + Duration::from_secs(5);
        while !plc.bool("u.Ready") {
            if Instant::now() >= until {
                assert!(
                    UdpSocket::bind(("127.0.0.1", port)).is_err(),
                    "the free port opens within 5 s"
                );
                return Err(super::Taken(port));
            }
            plc.scan();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(plc.word("u.State").0, "Connected");
        assert_eq!(plc.kinds(), [Kind::Failed, Kind::Connected]);
        Ok(())
    });
}

/// Catches a `0.0.0.0` that opens a socket, or a `LocalPort` of 0 that skips the check of
/// `LocalHost` (§6 item 1): both are refused with the text that names the fix.
#[test]
fn a_local_host_of_0_0_0_0_is_refused_also_with_local_port_0() {
    let mut plc = Plc::new(&[], &[]);
    plc.set("local_host", Value::String(SmolStr::new("0.0.0.0")));
    plc.set("enable", Value::Bool(true));
    plc.scan_until("the socket fails", |plc| plc.word("u.State").0 == "Failed");
    assert_eq!(plc.word("u.ErrorID"), ("NotAllowed".to_string(), 1));
    assert_eq!(
        plc.text("u.LastError"),
        "not allowed: LocalHost 0.0.0.0 is no address of this computer; leave LocalHost empty \
         for every interface"
    );
}

/// Catches a changed `LocalPort` that keeps the old port, a first socket that does not close with
/// `closed` and no cause, a second one that is not open on the new port, and a new socket's
/// `connected` that is recorded at once instead of counted (§6 item 1, §8 item 2): the socket moves
/// from a first port to a second and takes a datagram there. The link records `closed` at once. The
/// new socket's `connected` is the second of its kind within the minute, so the link counts it; the
/// stop of the resource records it with 1 repeat and the new port as `local`, then `closed` for the
/// socket still open.
#[test]
fn a_changed_local_port_moves_the_socket() {
    on_free_ports(|| {
        let peer = Peer::new();
        let (first, second) = (free_port(), free_port());
        let mut plc = Plc::new(&[peer.entry()], &[entry(first), entry(second)]);
        plc.open(first)?;
        plc.set("local_port", Value::UInt(second));
        let moved = format!("127.0.0.1, port {second}, open ");
        plc.scan_until("the socket moved", |plc| {
            plc.detail().starts_with(&moved) || plc.taken()
        });
        if plc.taken() {
            return Err(super::Taken(second));
        }
        assert_eq!(
            plc.kinds(),
            [Kind::Connected, Kind::Closed],
            "the second `connected` within the minute is counted"
        );
        assert_eq!(
            plc.records()[1].error,
            Some(Cause::None),
            "the block closed it"
        );
        wait_for("the first port is free", || {
            UdpSocket::bind(("127.0.0.1", first)).is_ok()
        });
        peer.send_to(second, &[9]);
        plc.scan_until("a datagram arrives", |plc| plc.count("u.Received") > 0);
        assert_eq!(plc.bytes("Main.rx", 1), [9]);

        plc.harness.runtime_mut().close_sockets();
        plc.take_events();
        let records = plc.records();
        assert_eq!(records.len(), 4, "{records:?}");
        assert_eq!(
            (records[2].kind, records[2].repeats, records[2].local),
            (
                Kind::Connected,
                Some(1),
                Some(SocketAddrV4::new(Ipv4Addr::LOCALHOST, second))
            )
        );
        assert_eq!(
            (records[3].kind, records[3].error),
            (Kind::Closed, Some(Cause::None))
        );
        Ok(())
    });
}

/// Catches an `Enable` that goes FALSE and leaves the port held, leaves `Ready` TRUE, or closes the
/// socket with a cause (§6 item 1, §8 item 2): the socket opens, and once `Enable` is FALSE the block
/// is `Disabled`, the port is free, and the link recorded `closed` with no cause.
#[test]
fn enable_false_closes_the_socket_and_frees_its_port() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[], &[entry(port)]);
        plc.open(port)?;
        plc.set("enable", Value::Bool(false));
        plc.scan_until("the socket closed", |plc| {
            plc.kinds().contains(&Kind::Closed)
        });
        assert_eq!(plc.word("u.State").0, "Disabled");
        assert!(!plc.bool("u.Ready"));
        assert_eq!(plc.word("u.ErrorID").0, "None");
        wait_for("the port is free", || {
            UdpSocket::bind(("127.0.0.1", port)).is_ok()
        });
        assert_eq!(plc.kinds(), [Kind::Connected, Kind::Closed]);
        assert_eq!(
            plc.records()[1].error,
            Some(Cause::None),
            "the block closed it"
        );
        Ok(())
    });
}

/// Runs `count` scans, 5 ms apart.
fn scans(plc: &mut Plc, count: usize) {
    for _ in 0..count {
        plc.scan();
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Catches a block that the program does not call that opens its socket, or that receives and
/// writes its outputs (§6 items 1, 2 and 4, as §4 items 1 and 2 give them): a block that is never
/// called opens no socket, the first call opens it, and a datagram that arrives while the program
/// does not call it leaves `Received` and `FromPort` as they were, and is written in the first call
/// after.
#[test]
fn a_block_the_program_does_not_call_opens_no_socket_and_keeps_its_datagram_until_it_is_called() {
    on_free_ports(|| {
        let peer = Peer::new();
        let port = free_port();
        let mut plc = Plc::new(&[peer.entry()], &[entry(port)]);
        plc.set("call", Value::Bool(false));
        plc.set("local_port", Value::UInt(port));
        plc.set("enable", Value::Bool(true));
        scans(&mut plc, 20);
        assert!(
            UdpSocket::bind(("127.0.0.1", port)).is_ok(),
            "a block that is never called opens no socket"
        );

        plc.set("call", Value::Bool(true));
        plc.scan_until("the socket opens", |plc| plc.bool("u.Ready") || plc.taken());
        if plc.taken() {
            return Err(super::Taken(port));
        }
        plc.set("call", Value::Bool(false));
        plc.scan();
        peer.send_to(port, &[4, 5, 6]);
        scans(&mut plc, 40);
        assert_eq!(
            plc.count("u.Received"),
            0,
            "an uncalled block writes nothing"
        );
        assert_eq!(plc.port("u.FromPort"), 0);

        plc.set("call", Value::Bool(true));
        plc.scan_until("the datagram is written", |plc| plc.count("u.Received") > 0);
        assert_eq!(plc.count("u.Received"), 3);
        assert_eq!(plc.bytes("Main.rx", 3), [4, 5, 6]);
        assert_eq!(plc.port("u.FromPort"), peer.port);
        Ok(())
    });
}

/// Catches an online change that closes the socket of a block that stays, or loses its datagrams
/// (§6 item 4): the block at the same path with the same `LocalHost` and `LocalPort` keeps its
/// socket, and it takes a datagram after the change without a second `connected`.
#[test]
fn an_online_change_keeps_the_socket_of_a_block_that_stays() {
    on_free_ports(|| {
        let peer = Peer::new();
        let port = free_port();
        let mut plc = Plc::new(&[peer.entry()], &[entry(port)]);
        plc.open(port)?;
        let changed = PROGRAM.replace("    small : BOOL;", "    small : BOOL;\n    added : INT;");
        plc.change_to(&changed);
        plc.scan();
        peer.send_to(port, &[5, 6, 7]);
        plc.scan_until("the datagram arrives", |plc| plc.count("u.Received") > 0);
        assert_eq!(plc.bytes("Main.rx", 3), [5, 6, 7]);
        assert_eq!(plc.kinds(), [Kind::Connected], "the same socket");
        Ok(())
    });
}

/// A program whose socket is on, on `port`, from its first scan.
fn fixed_program(port: u16) -> String {
    PROGRAM
        .replace("    enable : BOOL;", "    enable : BOOL := TRUE;")
        .replace(
            "    local_port : UINT;",
            &format!("    local_port : UINT := {port};"),
        )
}

/// Catches a stop of the resource that leaves its sockets open and a restart that does not open
/// them anew (§6 item 5): the scheduler closes the socket as it stops, so that its port is free,
/// and the block opens it again once the program runs, taking a datagram.
#[test]
fn stopping_the_resource_closes_the_socket_and_the_block_opens_it_anew() {
    on_free_ports(|| {
        let peer = Peer::new();
        let port = free_port();
        let mut plc = Plc::with_program(&fixed_program(port), &[peer.entry()], &[entry(port)]);
        plc.scan_until("open", |plc| plc.bool("u.Ready") || plc.taken());
        if plc.taken() {
            return Err(super::Taken(port));
        }
        plc.harness.runtime_mut().close_sockets();
        wait_for("the port is free", || {
            UdpSocket::bind(("127.0.0.1", port)).is_ok()
        });
        plc.scan_until("open anew", |plc| plc.bool("u.Ready"));
        peer.send_to(port, &[1, 2]);
        plc.scan_until("the datagram arrives", |plc| plc.count("u.Received") > 0);
        assert_eq!(plc.bytes("Main.rx", 2), [1, 2]);
        Ok(())
    });
}

/// Catches a restart that keeps the socket of the program before it (§6 item 5): the restart
/// closes it, so that the link records `closed` and `connected` again.
#[test]
fn a_restart_closes_the_socket_and_the_block_opens_it_anew() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::with_program(&fixed_program(port), &[], &[entry(port)]);
        plc.scan_until("open", |plc| plc.bool("u.Ready") || plc.taken());
        if plc.taken() {
            return Err(super::Taken(port));
        }
        plc.harness.restart(RestartMode::Cold).expect("the restart");
        plc.take_events();
        plc.scan_until("open anew", |plc| plc.kinds().len() >= 3);
        assert_eq!(
            plc.kinds(),
            [Kind::Connected, Kind::Closed, Kind::Connected]
        );
        Ok(())
    });
}
