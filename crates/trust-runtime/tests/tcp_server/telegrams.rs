//! A device that opens a connection for each telegram, sends it and closes, as scanners and scales do
//! (specification 49 §4 item 3, §5 items 1 and 2): the program receives every telegram, however soon the
//! device is back and however slowly the program scans.

use std::io::Write;
use std::net::TcpStream;
use std::thread;
use std::time::{Duration, Instant};

use trust_runtime::value::Value;
use trust_runtime_core::sockets::history::Kind;

use super::{entry, free_port, on_free_ports, still_open, Plc};

/// One connection to `port` that sends `telegram` and closes.
fn telegram(port: u16, telegram: &[u8]) {
    let mut device = TcpStream::connect(("127.0.0.1", port)).expect("the device connects");
    device.write_all(telegram).expect("the telegram goes");
}

/// Runs scans, 5 ms apart, until `s1` has received `count` times, at most 10 s: the bytes of each.
fn received(plc: &mut Plc, count: usize) -> Vec<Vec<u8>> {
    let until = Instant::now() + Duration::from_secs(10);
    let mut found = Vec::new();
    while found.len() < count {
        assert!(Instant::now() < until, "{count} within 10 s, not {found:?}");
        plc.scan();
        let bytes = usize::try_from(plc.count("s1.Received")).expect("a count");
        if bytes > 0 {
            found.push(plc.bytes("Main.rx1", bytes));
        }
        thread::sleep(Duration::from_millis(5));
    }
    found
}

/// Specification 49 §4 item 3, §5 item 1 and §12 item 2 (checklist G878), worked by hand: a device sends five
/// telegrams of three bytes, each over a connection of its own, and none of the program's scans falls
/// between them. The server's one block receives the five in their order, each in a write of its own, and no
/// client is turned away. Catches a port that gives the block its next client while the last one's bytes
/// wait, which dropped every telegram but the last without a word.
#[test]
fn a_device_that_is_back_between_two_scans_loses_no_telegram() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[entry(port)]);
        plc.listen(1, port)?;
        for number in 1..=5 {
            telegram(port, &[number; 3]);
        }
        assert_eq!(
            received(&mut plc, 5),
            [[1; 3], [2; 3], [3; 3], [4; 3], [5; 3]]
        );
        assert!(!plc.recorded("s1", Kind::TurnedAway));
        Ok(())
    });
}

/// Specification 49 §4 item 3 and §5 item 1, worked by hand: `RxBuffer` takes 16 bytes and the first
/// connection leaves 40, which come in writes of 16, 16 and 8; the next connection's 2 come after them.
/// Catches a next client that begins with the first write after an end, while bytes are left, and a write
/// that gives the bytes of two connections.
#[test]
fn a_telegram_longer_than_the_buffer_comes_whole_before_the_next_client() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[entry(port)]);
        plc.listen(1, port)?;
        let long: Vec<u8> = (1..=40).collect();
        telegram(port, &long);
        telegram(port, &[98, 99]);
        assert_eq!(
            received(&mut plc, 4),
            [&long[..16], &long[16..32], &long[32..], &[98, 99][..]]
        );
        Ok(())
    });
}

/// Specification 49 §4 items 3 and 5: the program gives the block a `VAR_TEMP` as `RxBuffer`, which keeps no
/// value between the scans, so the block receives nothing and says `NoBuffer`. A client that sent a byte
/// and left holds up nobody: the block serves the next one. Catches a server whose bytes wait for a buffer
/// that never comes, so that it serves its first client only.
#[test]
fn a_block_without_a_buffer_makes_no_client_wait() {
    const TEMPORARY: &str = "
PROGRAM Main
VAR
    s1 : Comm.TcpServer;
    enable1 : BOOL;
    port1 : UINT;
    tx : ARRAY[0..15] OF BYTE;
END_VAR
VAR_TEMP
    rx : ARRAY[0..15] OF BYTE;
END_VAR
    s1(Enable := enable1, LocalHost := '127.0.0.1', Port := port1, RxBuffer := rx, TxBuffer := tx);
END_PROGRAM
";
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::with_program(TEMPORARY, &[entry(port)]);
        plc.listen(1, port)?;
        telegram(port, &[1]);
        plc.scan_until("the block says that it has no buffer", |plc| {
            plc.word("s1.ErrorID") == "NoBuffer"
        });
        let mut next = plc.serve("s1", port)?;
        assert!(still_open(&mut next));
        assert_eq!(plc.get("s1.Received"), Value::UDInt(0));
        Ok(())
    });
}
