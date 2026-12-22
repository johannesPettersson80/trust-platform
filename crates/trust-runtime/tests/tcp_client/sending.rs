//! Sending: a rising edge of `Send` asks for a send, which the runtime checks in order and hands to
//! the network, `Busy` until it has, then `Done` (specification 49 §4 items 4 and 5).

use std::io::Read;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use trust_runtime::value::Value;

use super::{echo, entry, hold, Plc, Server};

/// Catches `Busy` that rises only at the next write or falls before the send is done, and `Done`
/// that shows for more than one write or not at all (§4 item 4).
#[test]
fn busy_rises_with_the_edge_and_holds_until_done_shows_once() {
    let server = Server::start(echo);
    let mut plc = Plc::new(&[entry(server.port)]);
    plc.connect(server.port);
    plc.set("tx_length", Value::UDInt(4));
    plc.set("send", Value::Bool(true));
    plc.scan();
    assert!(plc.bool("c.Busy"), "Busy in the call that sees the edge");
    assert!(!plc.bool("c.Done"));

    let mut dones = 0;
    for _ in 0..100 {
        plc.scan();
        if plc.bool("c.Done") {
            dones += 1;
            assert!(!plc.bool("c.Busy"), "Busy falls when Done shows");
        } else if dones == 0 {
            assert!(plc.bool("c.Busy"), "Busy holds until Done");
        } else {
            assert!(!plc.bool("c.Busy"));
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(dones, 1, "Done shows for one write");
}

/// 16 MiB, more than the operating systems keep for a connection that its peer does not read.
const LARGE: usize = 16 * 1024 * 1024;

/// A program whose client sends from 16 MiB.
const LARGE_TX: &str = r#"
PROGRAM Main
VAR
    c : Comm.TcpClient;
    enable : BOOL;
    port : UINT;
    send : BOOL;
    tx_length : UDINT;
    rx : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..16777215] OF BYTE;
END_VAR
    c(Enable := enable, Host := '127.0.0.1', Port := port, TxLength := tx_length, Send := send,
      RxBuffer := rx, TxBuffer := tx);
END_PROGRAM
"#;

/// Catches `Busy` that falls, or `Done` that shows, before the network has taken every byte of
/// the send (§4 item 4): a server that reads nothing holds a send of 16 MiB in progress across
/// the scans, until it reads them all.
#[test]
fn busy_holds_across_scans_until_the_network_has_taken_every_byte() {
    let (go, going) = mpsc::channel::<()>();
    let (counted, count) = mpsc::channel::<usize>();
    let server = Server::start(move |mut stream| {
        if going.recv().is_ok() {
            let (mut total, mut buffer) = (0, vec![0u8; 64 * 1024]);
            while total < LARGE {
                match stream.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => total += read,
                }
            }
            let _ = counted.send(total);
        }
        hold(stream);
    });
    let mut plc = Plc::with_program(LARGE_TX, &[entry(server.port)]);
    plc.connect(server.port);
    plc.set(
        "tx_length",
        Value::UDInt(u32::try_from(LARGE).expect("a length")),
    );
    plc.set("send", Value::Bool(true));
    plc.scan_for(Duration::from_millis(500));
    assert!(
        plc.bool("c.Busy"),
        "Busy while the server reads nothing: Done {}, Error {}, {:?}",
        plc.bool("c.Done"),
        plc.bool("c.Error"),
        plc.text("c.LastError")
    );
    assert!(!plc.bool("c.Done"));

    go.send(()).expect("the server waits");
    plc.scan_until("the send done", |plc| plc.bool("c.Done"));
    assert!(!plc.bool("c.Busy"));
    assert!(!plc.bool("c.Error"));
    assert_eq!(
        count.recv_timeout(Duration::from_secs(10)),
        Ok(LARGE),
        "the server read every byte"
    );
}

/// Catches a refusal with another cause or text than §7 gives, or the cause of a later check where
/// an earlier one refuses; and a `TxLength` of 0 that is not done at once (§4 items 4 and 5, §7).
#[test]
fn the_send_refusals_come_with_their_causes_and_texts() {
    let server = Server::start(echo);
    let mut plc = Plc::new(&[entry(server.port)]);
    // A rising edge of Send, and with `twice` a second one in the same scan.
    let edge = |plc: &mut Plc, tx_length: u32, twice: bool| {
        plc.set("send", Value::Bool(false));
        plc.scan();
        plc.set("tx_length", Value::UDInt(tx_length));
        plc.set("send", Value::Bool(true));
        plc.set("again", Value::Bool(twice));
        plc.scan();
    };
    let refusal = |plc: &Plc| {
        assert!(plc.bool("c.Error"));
        (plc.word("c.ErrorID"), plc.text("c.LastError"))
    };

    // Not connected comes before a TxLength larger than TxBuffer.
    edge(&mut plc, 99, false);
    plc.scan();
    assert_eq!(
        refusal(&plc),
        (
            ("NotConnected".to_string(), 12),
            "send refused: not connected".to_string()
        )
    );

    plc.connect(server.port);
    edge(&mut plc, 17, false);
    plc.scan();
    assert_eq!(
        refusal(&plc),
        (
            ("TxLengthTooLarge".to_string(), 13),
            "send refused: TxLength 17 exceeds TxBuffer (16 bytes)".to_string()
        )
    );

    edge(&mut plc, 4, false);
    plc.break_reference("TxBuffer");
    plc.scan();
    assert_eq!(
        refusal(&plc),
        (
            ("NoBuffer".to_string(), 16),
            "no TxBuffer: its reference is NULL".to_string()
        )
    );

    // A second edge in the scan of the first finds the first send busy.
    edge(&mut plc, 4, true);
    plc.scan();
    assert_eq!(
        refusal(&plc),
        (
            ("SendBusy".to_string(), 11),
            "send refused: the previous send is busy".to_string()
        )
    );
    assert!(plc.bool("c.Busy"), "the first send goes on");
    plc.scan_until("the first send done", |plc| plc.bool("c.Done"));

    edge(&mut plc, 0, false);
    plc.scan();
    assert!(plc.bool("c.Done"), "a TxLength of 0 is done at once");
    assert!(!plc.bool("c.Error"));
    assert_eq!(plc.word("c.ErrorID"), ("None".to_string(), 0));
}

/// A `VAR_TEMP` keeps no value between the scans, so a send that is given one is refused with
/// `NoBuffer`, and the program runs on (§4 item 5, §7). Catches a scan that ends with
/// `ReferenceLifetime` at the call, as it did to 0.47.1, and a runtime that sends the bytes of a
/// variable whose call has ended (specification 44 §7.3).
#[test]
fn a_var_temp_given_as_a_buffer_is_refused_and_the_program_runs_on() {
    const TEMP: &str = r#"
PROGRAM Main
VAR
    c : Comm.TcpClient;
    rx : ARRAY[0..3] OF BYTE;
    port : UINT;
    enable : BOOL;
    send : BOOL;
    scans : UDINT;
END_VAR
VAR_TEMP
    scratch : ARRAY[0..3] OF BYTE;
END_VAR
    c(Enable := enable, Host := '127.0.0.1', Port := port, Send := send, TxLength := 4,
        RxBuffer := rx, TxBuffer := scratch);
    scans := scans + 1;
END_PROGRAM
"#;
    let server = Server::start(echo);
    let mut plc = Plc::with_program(TEMP, &[entry(server.port)]);
    plc.connect(server.port);
    plc.set("send", Value::Bool(true));
    plc.scan_until("the refusal", |plc| plc.bool("c.Error"));
    assert_eq!(plc.word("c.ErrorID"), ("NoBuffer".to_string(), 16));
    assert_eq!(
        plc.text("c.LastError"),
        "no TxBuffer: its variable keeps no value between the scans"
    );
    assert!(plc.bool("c.Connected"), "the connection stays");
    let scans = plc.count("scans");
    plc.scan();
    assert_eq!(plc.count("scans"), scans + 1, "the program runs on");
}

/// Catches a send that a block switched off leaves busy, or ends without `Aborted` (§4 item 1).
#[test]
fn enable_false_during_a_send_ends_it_with_aborted() {
    let server = Server::start(echo);
    let mut plc = Plc::new(&[entry(server.port)]);
    plc.connect(server.port);
    plc.set("tx_length", Value::UDInt(4));
    plc.set("send", Value::Bool(true));
    plc.scan();
    // The runtime hands the send to the network before this scan, whose call switches the block
    // off; the next closes the connection, the send still in progress for the block.
    plc.set("enable", Value::Bool(false));
    plc.scan();
    plc.scan();
    assert!(plc.bool("c.Error"));
    assert_eq!(plc.word("c.ErrorID"), ("Aborted".to_string(), 15));
    assert_eq!(plc.text("c.LastError"), "send aborted: Enable went FALSE");
    assert!(!plc.bool("c.Busy"));
    assert!(!plc.bool("c.Connected"));
    assert_eq!(plc.word("c.State"), ("Disabled".to_string(), 5));
}
