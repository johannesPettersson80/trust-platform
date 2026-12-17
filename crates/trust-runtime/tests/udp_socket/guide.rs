//! The Comm library's guide: the example of its UDP Socket chapter runs against a transmitter the
//! test plays (specification 49 §12 item 1).

use std::thread;
use std::time::{Duration, Instant};

use trust_runtime::value::Duration as PlcTime;

use super::{free_port, on_free_ports, Peer, Plc, Taken};

/// The first example of the guide that names `UdpSocket`: a tank's monitor asking its level
/// transmitter.
fn example() -> String {
    let guide = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/guides/COMM_LIBRARY_GUIDE.md"
    ))
    .expect("the Comm guide");
    guide
        .split("```iecst")
        .skip(1)
        .filter_map(|rest| rest.split("```").next())
        .find(|example| example.contains("UdpSocket"))
        .expect("the UDP socket's example")
        .to_string()
}

/// Catches a guide example that does not work as the guide says: its request leaves as one
/// datagram of the letter `L`, 16#4C, from the block's port, and the digits of the transmitter's
/// answer `1250` land in `Millimetres` as ((1 * 10 + 2) * 10 + 5) * 10 + 0 = 1,250 (§12 item 1,
/// §6 items 2 and 3). The socket receives on every interface, as the example gives no `LocalHost`,
/// so `listen` names the port alone.
#[test]
fn the_guides_example_asks_the_transmitter_and_keeps_its_level() {
    on_free_ports(|| {
        let peer = Peer::new();
        let port = free_port();
        let program = example()
            .replace("'10.0.1.7'", "'127.0.0.1'")
            .replace("LocalPort := 4001", &format!("LocalPort := {port}"))
            .replace(
                "RemotePort := 4002",
                &format!("RemotePort := {}", peer.port),
            );
        let mut plc = Plc::with_program(&program, &[peer.entry()], &[port.to_string()]);
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            plc.scan();
            if plc.bool("Transmitter.Ready") {
                break;
            }
            if plc.word("Transmitter.State").0 == "Failed"
                && plc.word("Transmitter.ErrorID").0 == "PortInUse"
            {
                return Err(Taken(port));
            }
            assert!(Instant::now() < until, "the socket opens within 10 s");
            thread::sleep(Duration::from_millis(5));
        }
        // The program's time goes on 100 ms a scan until its timer has run out, 1 s after the socket
        // opened, and the socket has sent the request, which `Done` says.
        let until = Instant::now() + Duration::from_secs(10);
        while !plc.bool("Transmitter.Done") {
            assert!(Instant::now() < until, "the request went within 10 s");
            plc.harness.advance_time(PlcTime::from_millis(100));
            plc.scan();
            thread::sleep(Duration::from_millis(5));
        }
        let (request, from) = peer.receive();
        assert_eq!(request, [0x4C], "the request, as one datagram");
        assert_eq!(from.port(), port, "from the block's port");

        peer.send_to(port, b"1250");
        plc.scan_until("the level", |plc| plc.count("Millimetres") > 0);
        assert_eq!(plc.count("Millimetres"), 1_250);
        Ok(())
    });
}
