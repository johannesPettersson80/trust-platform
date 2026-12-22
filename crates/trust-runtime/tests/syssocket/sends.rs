//! Sends and closes as CODESYS programs make them (specification 49 §14 items 2 and 7, D5, D18):
//! several in one scan, one in every scan, more than a scan takes, to a peer that does not read,
//! while the program does not read, and a last one in the scan that closes the socket.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::time::{Duration, Instant};

use socket2::SockRef;
use trust_runtime::value::Value;
use trust_runtime_core::sockets::history::Kind;

use super::stream::connected;
use super::{entry, err, pattern_bytes, Call, Plc, LOOPBACK, SLOT_COUNT};

/// A program whose handle 0 is a client of a server of the test, and the server's side of the
/// connection.
fn client() -> (Plc, TcpStream) {
    client_of(&TcpListener::bind(("127.0.0.1", 0)).expect("the test's server"))
}

/// The same, whose server and connection hold few bytes in the computer's own buffers, so that the
/// sends to a server that does not read wait after some 100 scans. With buffers of several MB, a slow
/// computer fills them for longer than the 45 s after which a connection is lost whose peer
/// acknowledges nothing (§8 item 6).
fn client_of_a_small_server() -> (Plc, TcpStream) {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    let socket = SockRef::from(&server);
    socket
        .set_recv_buffer_size(4096)
        .expect("a small receive buffer");
    // Linux gives the program's side room for a number of segments, each of 64 KB on this computer.
    #[cfg(target_os = "linux")]
    socket.set_tcp_mss(1000).expect("small segments");
    client_of(&server)
}

/// A program whose handle 0 is a client of `server`, and the server's side of the connection.
fn client_of(server: &TcpListener) -> (Plc, TcpStream) {
    let port = server.local_addr().expect("its address").port();
    let mut plc = Plc::new(&[entry(port)], &[]);
    let peer = connected(&mut plc, server, port);
    (plc, peer)
}

/// What the up to four sends of one scan answer, of `sizes` bytes each, taken one behind the other
/// from the program's buffer: the code and the count of each.
fn send_parts(plc: &mut Plc, sizes: [i32; 4]) -> [(u32, i32); 4] {
    for (index, size) in sizes.into_iter().enumerate() {
        plc.set(&format!("Main.sizes[{index}]"), Value::DInt(size));
    }
    plc.call(Call::SendParts);
    std::array::from_fn(|index| {
        (
            plc.udint(&format!("Main.codes[{index}]")),
            plc.dint(&format!("Main.gots[{index}]")),
        )
    })
}

/// The next `count` bytes that `peer` receives.
fn received(peer: &mut TcpStream, count: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; count];
    peer.read_exact(&mut bytes).expect("the program's bytes");
    bytes
}

/// Catches a layer that takes one send a scan, so that a program that sends a header and then its
/// data is answered 0 and gives the connection up, and one that loses or mixes the parts: sends of
/// 10, 4 and 6 bytes in one scan each answer their size and `ERR_OK`, and the server reads the 20
/// bytes in their order.
#[test]
fn three_sends_of_one_scan_arrive_whole_and_in_their_order() {
    let (mut plc, mut peer) = client();
    plc.load_pattern(20);
    assert_eq!(
        send_parts(&mut plc, [10, 4, 6, 0]),
        [(err::OK, 10), (err::OK, 4), (err::OK, 6), (err::OK, 0)]
    );
    plc.idle(2);
    assert_eq!(received(&mut peer, 20), pattern_bytes(20));
}

/// Catches a send that is refused while the one of the scan before is still on its way: 50 scans
/// running send 14 bytes each, fewer sends than the 64 that may be on their way at once, so none
/// depends on how fast the network takes them; each answers `ERR_OK` and 14, and the server reads
/// 700 bytes, the 14 of each send whole.
#[test]
fn a_program_sends_in_every_scan() {
    let (mut plc, mut peer) = client();
    plc.load_pattern(14);
    for scan in 0..50 {
        assert_eq!(
            plc.call(Call::Send),
            (err::OK, 14),
            "the send of scan {scan}"
        );
    }
    plc.idle(2);
    assert_eq!(received(&mut peer, 700), pattern_bytes(14).repeat(50));
}

/// Catches a scan that takes more than its buffer holds, one that refuses the part it has room for,
/// and a rest that must wait for the scan's bytes to have gone: sends of 3,000 and of 2,000 bytes
/// in one scan answer 3,000 and 1,096, which make 4,096, the most of a scan; a third, of 10,
/// answers 0 with `ERR_SOCK_WOULDBLOCK`; the next scan takes the 904 bytes that are left. The server
/// reads the 4,096 bytes of the first scan and the 904 of the second.
#[test]
fn a_scan_takes_4096_bytes_and_the_next_one_the_rest() {
    let (mut plc, mut peer) = client();
    plc.load_pattern(5010);
    assert_eq!(
        send_parts(&mut plc, [3000, 2000, 10, 0]),
        [
            (err::OK, 3000),
            (err::OK, 1096),
            (err::WOULDBLOCK, 0),
            (err::OK, 0)
        ]
    );
    plc.set("size", Value::DInt(904));
    assert_eq!(plc.call(Call::Send), (err::OK, 904), "the next scan");
    plc.idle(2);
    let mut expected = pattern_bytes(4096);
    expected.extend(pattern_bytes(904));
    assert_eq!(received(&mut peer, 5000), expected);
}

/// Catches a layer that takes bytes without end for a peer that reads nothing, that loses or repeats
/// some of them, and that never sends again once the peer reads: the program sends 4,096 bytes in
/// every scan until a call answers 0 with `ERR_SOCK_WOULDBLOCK`, which comes once the computer's own
/// buffers are full and 64 sends wait; the peer then reads every byte that was accepted, in order,
/// and a send is taken again.
#[test]
fn a_peer_that_does_not_read_keeps_sends_back_and_gets_every_accepted_byte() {
    let (mut plc, mut peer) = client_of_a_small_server();
    plc.load_pattern(4096);
    let until = Instant::now() + Duration::from_secs(60);
    let mut accepted = 0;
    loop {
        match plc.call(Call::Send) {
            (err::OK, 4096) => accepted += 1,
            answer => {
                assert_eq!(answer, (err::WOULDBLOCK, 0), "after {accepted} sends");
                break;
            }
        }
        assert!(Instant::now() < until, "still taken after {accepted} sends");
    }
    assert!(accepted >= 64, "64 sends may wait, not {accepted}");

    let expected = pattern_bytes(4096);
    let mut sent = [0u8; 4096];
    for number in 0..accepted {
        // The program goes on scanning, so that the runtime sees the sends end.
        plc.scan();
        peer.read_exact(&mut sent).expect("an accepted send");
        assert!(sent[..] == expected[..], "send {number} is whole");
    }
    plc.set("size", Value::DInt(4096));
    assert_eq!(plc.call_until_ready(Call::Send), (err::OK, 4096), "again");
}

/// Catches a close that ends the connection before the bytes of the same scan went, or that resets
/// it, so that a peer never sees a program's last message (D18), and a slot that stays taken: a send
/// of 10 bytes and a close in one scan answer 10 and `ERR_OK`; the server reads the 10 bytes and
/// then the end of the connection, which is no error. The next create asks the closed socket's block
/// how far it is, and the one after it takes slot 1 again, so that two slots are taken and no third.
#[test]
fn a_send_and_a_close_in_one_scan_deliver_the_bytes_before_the_end() {
    let (mut plc, mut peer) = client();
    plc.load_pattern(10);
    assert_eq!(plc.call(Call::SendAndClose), (err::OK, 10));
    assert_eq!(plc.udint("closed"), err::OK);
    // The program makes no call any more: the runtime finishes the close by itself.
    plc.idle(3);
    let mut bytes = Vec::new();
    peer.read_to_end(&mut bytes).expect("no reset");
    assert_eq!(bytes, pattern_bytes(10));

    assert_eq!(plc.create(1, 1), (err::OK, 0));
    assert_eq!(plc.create(2, 1), (err::OK, 0));
    assert_eq!(
        plc.kind_of(1),
        ("Stream".to_string(), 1),
        "a new socket has slot 1"
    );
    let free = (1..=SLOT_COUNT)
        .filter(|slot| plc.kind_of(*slot).0 == "Free")
        .count();
    assert_eq!(free, SLOT_COUNT - 2);
}

/// Catches a close that takes a scan more than its sends (item 2, D18), so that a program that
/// opens a new socket finds no slot although the old one's bytes have gone: fifteen sockets are open
/// beside the client in slot 1, which sends 10 bytes and closes in one scan. A create answers
/// `ERR_SOCK_NOBUFFER` while the send is on its way, and the scan whose write shows it `Done` gives
/// the slot to the new socket. The server has the 10 bytes.
#[test]
fn a_closed_sockets_slot_is_free_in_the_scan_that_shows_its_last_send_done() {
    let (mut plc, mut peer) = client();
    for slot in 1..16 {
        assert_eq!(plc.create(slot, 1), (err::OK, 0), "socket {slot}");
    }
    plc.load_pattern(10);
    plc.set("slot", Value::Int(0));
    assert_eq!(plc.call(Call::SendAndClose), (err::OK, 10));

    let until = Instant::now() + Duration::from_secs(10);
    while plc.create(16, 1).0 == err::NOBUFFER {
        assert!(
            !plc.bool("SysSocket.Tcp[1].Done"),
            "the send has gone and the slot is still taken"
        );
        assert!(Instant::now() < until, "slot 1 is free within 10 s");
    }
    assert_eq!(plc.udint("code"), err::OK);
    assert_eq!(plc.kind_of(1), ("Stream".to_string(), 1));
    assert_eq!(received(&mut peer, 10), pattern_bytes(10));
}

/// Catches a layer that keeps a program from sending because it does not read, one that takes more
/// than its hold has room for, and bytes lost, repeated or out of order behind a full hold (D5): the
/// server sends 20,000 bytes; the program sends 5 bytes in each of 20 scans and reads nothing, and
/// each send answers `ERR_OK` and 5; the layer holds 8,192 bytes and the rest waits in the runtime
/// and in the network. Reads of up to 3,000 bytes then give all 20,000 in order, and the server has
/// the 100 bytes of the sends.
#[test]
fn a_program_that_does_not_read_goes_on_sending_and_loses_no_byte() {
    let (mut plc, mut peer) = client();
    let data = pattern_bytes(20_000);
    peer.write_all(&data).expect("20,000 bytes");
    plc.wait_for_held(0, 8192);
    plc.load_pattern(5);
    for scan in 0..20 {
        assert_eq!(
            plc.call(Call::Send),
            (err::OK, 5),
            "the send of scan {scan}"
        );
    }
    assert_eq!(
        plc.dint("SysSocket.Info[1].HoldLen"),
        8192,
        "no more is held"
    );
    // The last scan's send leaves as the next one starts.
    plc.idle(2);
    assert_eq!(received(&mut peer, 100), pattern_bytes(5).repeat(20));

    let mut taken = Vec::new();
    while taken.len() < data.len() {
        let (code, count) = plc.receive(0, 3000);
        assert_eq!(code, err::OK);
        taken.extend(plc.bytes("Main.rxbuf", usize::try_from(count).expect("a count")));
    }
    assert!(taken == data, "all 20,000 bytes, in order");
}

/// Catches an end of the connection that a send answers before the reads have given every byte, or
/// that a read answers too early (item 7): the server sends 9,000 bytes and closes; the hold takes
/// 8,192, so the program learns of the end only with the last bytes. Reads give the 9,000 bytes in
/// order, no `ERR_SOCK_CLOSED` among them, then `ERR_SOCK_CLOSED` (16#211), which a send answers too.
#[test]
fn a_full_hold_gives_every_byte_before_the_end_of_the_connection() {
    let (mut plc, mut peer) = client();
    let data = pattern_bytes(9000);
    peer.write_all(&data).expect("9,000 bytes");
    drop(peer);
    plc.wait_for_held(0, 8192);
    let mut taken = Vec::new();
    while taken.len() < data.len() {
        let (code, count) = plc.receive(0, 2000);
        assert_eq!(code, err::OK, "after {} bytes", taken.len());
        taken.extend(plc.bytes("Main.rxbuf", usize::try_from(count).expect("a count")));
    }
    assert!(taken == data, "all 9,000 bytes, in order");
    assert_eq!(plc.receive(0, 10), (err::CLOSED, 0), "then the end");
    plc.load_pattern(5);
    assert_eq!(plc.call(Call::Send), (err::CLOSED, 0));
}

/// Catches a connection that the layer takes for a failed attempt because it opened and ended before
/// a write showed it (item 2, and item 7 for `SysSockConnect`), and whose bytes behind the first
/// 4,096 are lost: the server sends 5,000 bytes and closes while the program runs no scan. The
/// connect answers `ERR_OK`, reads give the 5,000 bytes in order and then `ERR_SOCK_CLOSED`
/// (16#211), which the connect answers too from then on.
#[test]
fn a_connection_that_ended_before_a_write_showed_it_gives_all_its_bytes() {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    let port = server.local_addr().expect("its address").port();
    let mut plc = Plc::new(&[entry(port)], &[]);
    assert_eq!(plc.create(0, 1), (err::OK, 0));
    plc.non_blocking(0);
    plc.address(LOOPBACK, port);
    assert_eq!(plc.call(Call::Connect).0, err::WOULDBLOCK);
    // The runtime connects before the scan after the call, and that one's writes show nothing yet.
    plc.idle(1);
    let (mut peer, _) = server.accept().expect("the program's connection");
    let data = pattern_bytes(5000);
    peer.write_all(&data).expect("5,000 bytes");
    peer.shutdown(Shutdown::Write).expect("the last byte");
    // The runtime closes its side once it has all of them.
    assert_eq!(peer.read(&mut [0; 1]).expect("the runtime's end"), 0);

    assert_eq!(plc.call_until_ready(Call::Connect).0, err::OK);
    assert!(
        !plc.bool("SysSocket.Info[1].Connected"),
        "no write showed the connection open"
    );
    let mut taken = Vec::new();
    while taken.len() < data.len() {
        let (code, count) = plc.receive(0, 2000);
        assert_eq!(code, err::OK, "after {} bytes", taken.len());
        taken.extend(plc.bytes("Main.rxbuf", usize::try_from(count).expect("a count")));
    }
    assert!(taken == data, "all 5,000 bytes, in order");
    assert_eq!(plc.receive(0, 10), (err::CLOSED, 0), "then the end");
    assert_eq!(plc.call(Call::Connect).0, err::CLOSED);
}

/// Catches a close that a peer which reads nothing keeps open for ever (D18), and one that does not
/// wait for the sends: the program sends until a call answers `ERR_SOCK_WOULDBLOCK` and closes; the
/// connection ends 5 s later, though the peer never read, and slot 1 is free for a new socket.
#[test]
fn a_close_waits_five_seconds_for_a_peer_that_does_not_read() {
    let (mut plc, _peer) = client_of_a_small_server();
    plc.load_pattern(4096);
    let until = Instant::now() + Duration::from_secs(60);
    let kept_back = loop {
        let (code, _) = plc.call(Call::Send);
        if code != err::OK {
            break code;
        }
        assert!(Instant::now() < until, "the sends are kept back in the end");
    };
    assert_eq!(kept_back, err::WOULDBLOCK);
    assert_eq!(plc.call(Call::Close).0, err::OK);
    let from = Instant::now();
    plc.scan_until("the connection ends", |plc| {
        plc.records("tcp:SysSocket.Tcp[1]")
            .iter()
            .any(|record| record.kind == Kind::Closed)
    });
    let waited = from.elapsed();
    assert!(
        waited >= Duration::from_millis(4500),
        "the close waits for the sends, not {waited:?}"
    );
    assert_eq!(plc.create(1, 1), (err::OK, 0));
    assert_eq!(plc.create(2, 1), (err::OK, 0));
    assert_eq!(plc.kind_of(1), ("Stream".to_string(), 1));
}
