//! The S7 example as its README runs it (specification 51 §4, §5, §7, §8 item 2, §9 and §13): the
//! press cell reads the press's pressure and strokes from its simulated CPU and writes its setpoint
//! and start, the runtime shows the CPU as the link `s7:press1`, it loses the CPU and finds it
//! again, and the two ways in which a connection or a point fails are named: a CPU the list does
//! not allow, and a point the CPU refuses.

use super::tcp_examples::{events_of, leak, on_a_free_port, read, value, wait_for_value, Taken};
use super::*;

/// The example's project under `examples`.
const EXAMPLE: &str = "communication/s7_press";

/// The example with the simulated CPU's port `port` in place of 10102: in `runtime.toml`'s
/// `connect` and `listen` entries, in `s7.toml` and in the CPU's program, unless `connect` leaves
/// the entry out.
fn example(port: u16, connect: bool) -> ExampleRuntime {
    let address = leak(format!("127.0.0.1:{port}"));
    let port_key = leak(format!("port = {port}"));
    let port_input = leak(format!("Port := {port}"));
    let mut example = ExampleRuntime::new(EXAMPLE);
    if !connect {
        example = example.edit_source(
            "runtime.toml",
            "connect = [\"127.0.0.1:10102\"]",
            "connect = []",
        );
    }
    example
        .edit_source("runtime.toml", "127.0.0.1:10102", address)
        .edit_source("s7.toml", "port = 10102", port_key)
        .edit_source("src/press_cpu.st", "Port := 10102", port_input)
}

/// Waits until the simulated CPU listens, or found its port taken.
fn cpu_listens(runtime: &runtime_process::Runtime, port: u16) -> Result<(), Taken> {
    let mut taken = false;
    runtime.wait_until(WAIT, "the simulated CPU to listen", || {
        let server = read(runtime, &["Cpu.Server.State", "Cpu.Server.ErrorID"]);
        taken = server[1] == "PortInUse";
        taken || server[0] == "Connecting" || server[0] == "Connected"
    });
    if taken {
        return Err(Taken(port));
    }
    Ok(())
}

#[test]
fn the_s7_example_carries_the_libraries_it_uses_unchanged() {
    // An example stands on its own (its README, "What you need"), so it brings its libraries with
    // it: `Comm` with its S7 types, and `Alarm`, which `Comm.Link` uses. Each copy equals the
    // shipped library. Catches a copy left behind when a library changes, and a manifest that takes
    // a library from outside the example.
    let repo = runtime_process::repo_root();
    let example = repo.join("examples").join(EXAMPLE);
    let manifest = std::fs::read_to_string(example.join("trust-lsp.toml")).expect("the manifest");
    for (library, files) in [
        ("comm", &["comm.st", "s7.st"][..]),
        ("alarm", &["alarm.st"][..]),
    ] {
        assert!(
            manifest.contains(&format!("path = \"libraries/{library}\"")),
            "{library} from the example's own folder: {manifest}"
        );
        for file in files {
            let shipped =
                std::fs::read(repo.join("libraries").join(library).join("src").join(file))
                    .expect("the shipped library");
            let copied = std::fs::read(
                example
                    .join("libraries")
                    .join(library)
                    .join("src")
                    .join(file),
            )
            .unwrap_or_default();
            assert!(
                copied == shipped,
                "examples/{EXAMPLE}/libraries/{library}/src/{file} equals libraries/{library}/src/{file}"
            );
        }
    }
}

/// The runtime has connected and read the points: their first values, the link's `Detail` of
/// §9 and the events that began the connection (§8 item 2). `peer` is the CPU's address.
fn has_connected(runtime: &runtime_process::Runtime, peer: &str) {
    // The runtime connects and reads. It may try before the simulated CPU listens: a `failed`
    // (`Refused`) and, a `retry_ms` later, `connected` with that attempt and the time down.
    runtime.wait_until(WAIT, "the pressure to be good", || {
        value(runtime, "press1_pressure_quality") == "Good"
    });
    let first = read(
        runtime,
        &[
            "press1_pressure",
            "press1_strokes",
            "press1_moving",
            "Cell.PressLink.State",
            "Cell.PressLink.Detail",
        ],
    );
    assert_eq!(
        first[..4],
        [
            Value::from(0),
            Value::from(0),
            Value::from(false),
            Value::from("Connected")
        ]
    );
    let detail = first[4].as_str().expect("Detail");
    assert!(
        detail.starts_with(&format!("{peer}, PDU 480, open ")),
        "{detail}"
    );
    let start = events_of(runtime, "s7:press1");
    let connected = start.last().expect("the link's events");
    assert_eq!(connected["event"], "connected", "{start:?}");
    assert_eq!(connected["peer"], peer, "{start:?}");
    assert_eq!(connected["pdu"], 480, "{start:?}");
    if start.len() == 2 {
        assert_eq!(start[0]["event"], "failed", "{start:?}");
        assert_eq!(start[0]["error"], "Refused", "{start:?}");
        assert_eq!(start[0]["attempts"], 1, "{start:?}");
        assert_eq!(connected["attempts"], 1, "{start:?}");
        let down = connected["down_ms"].as_u64().expect("down_ms");
        assert!(down >= 1_000, "down at least the retry: {start:?}");
    } else {
        assert_eq!(start.len(), 1, "{start:?}");
        assert!(connected.get("attempts").is_none(), "{start:?}");
    }
}

/// The events of the switch-off: `closed`, with its cause, how long it was open and the bytes each
/// way (§8 item 2).
fn the_switch_off_is_recorded(runtime: &runtime_process::Runtime, peer: &str) {
    let events = events_of(runtime, "s7:press1");
    let closed = events
        .iter()
        .find(|event| event["event"] == "closed")
        .unwrap_or_else(|| panic!("a closed event in {events:?}"));
    assert!(
        closed["error"] == "ClosedByPeer" || closed["error"] == "ConnectionLost",
        "{closed:?}"
    );
    assert_eq!(closed["peer"], peer, "{closed:?}");
    assert!(
        closed["open_ms"].as_u64().expect("open_ms") > 0,
        "{closed:?}"
    );
    assert!(
        closed["bytes_in"].as_u64().expect("bytes_in") > 0,
        "{closed:?}"
    );
    assert!(
        closed["bytes_out"].as_u64().expect("bytes_out") > 0,
        "{closed:?}"
    );
}

/// The events of the stop, after the switch-off: the second connection came within the minute of
/// the first, so the link counted it, and records it now with its `repeats`; and the connection's
/// end, `closed` with no cause, the time it was open and the bytes each way, last (§5 item 7, §8
/// item 2).
/// Waits until the link's newest event is the stop's `closed` with no cause; fails with the link's
/// events and the runtime's logs when it does not come within `WAIT`, so that a failure shows what
/// the link recorded instead.
fn the_stop_comes(runtime: &runtime_process::Runtime) {
    let deadline = std::time::Instant::now() + WAIT;
    loop {
        let events = events_of(runtime, "s7:press1");
        if events
            .last()
            .is_some_and(|event| event["event"] == "closed" && event["error"] == "None")
        {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no `closed` with no cause after the stop within {WAIT:?}; the link's events: \
             {events:?}\n{}",
            runtime.diagnostics()
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

fn the_stop_is_recorded(runtime: &runtime_process::Runtime, peer: &str) {
    let events = events_of(runtime, "s7:press1");
    let (stopped, earlier) = events.split_last().expect("the link's events");
    assert_eq!(stopped["event"], "closed", "{events:?}");
    assert_eq!(stopped["error"], "None", "{events:?}");
    assert_eq!(stopped["peer"], peer, "{events:?}");
    assert!(
        stopped["open_ms"].as_u64().expect("open_ms") > 0,
        "{events:?}"
    );
    assert!(
        stopped["bytes_in"].as_u64().expect("bytes_in") > 0,
        "{events:?}"
    );
    assert!(stopped.get("repeats").is_none(), "{events:?}");
    let counted: Vec<_> = earlier
        .iter()
        .filter(|event| event["event"] == "connected" && event.get("repeats").is_some())
        .collect();
    let [counted] = counted.as_slice() else {
        panic!("one counted `connected` event before the stop's: {events:?}");
    };
    assert_eq!(counted["repeats"], 1, "{events:?}");
}

#[test]
fn the_s7_example_exchanges_its_points_loses_its_cpu_and_finds_it_again() {
    // The README's steps, at its pace. The expected values are the specification's: the points the
    // CPU answers are good and reach their globals, the write points reach the CPU (§5 items 3 and
    // 4), the link reads `Connected` with its `Detail` of §9 and the events of §8 item 2 with the
    // PDU size the CPU took (480); a CPU that goes away leaves the points `Stale` with their last
    // values, the link `Failed` and a `closed` event (§5 item 5, §9, §8 item 2); and a CPU that
    // comes back is connected again by itself, and the runtime writes what the program holds once
    // it has connected, the CPU having lost it (§5 item 4); and a stop, which ends the connection,
    // records what the link counted, the second connection with its `repeats`, and then `closed`
    // with no cause (§5 item 7, §8 item 2). Catches a value that does not cross, a quality that
    // stays `Good` without a connection, a global that is cleared when the CPU goes, write points
    // that are not written again after a new connection, and a stop that drops what the link
    // counted or the end of the connection.
    on_a_free_port(|port| {
        let mut runtime = example(port, true).start();
        cpu_listens(&runtime, port)?;
        let peer = format!("127.0.0.1:{port}");

        // The runtime connects and reads.
        has_connected(&runtime, &peer);

        // The program's setpoint, 600 tenths of a bar, is written to the CPU's data block.
        runtime.wait_until(WAIT, "the setpoint to reach the CPU", || {
            value(&runtime, "Cpu.Setpoint") == 600
        });

        // Go: the start is written, the press moves toward the setpoint, and its pressure and its
        // stroke come back to the globals.
        runtime.ctl_ok(&["io-write", "%IX0.1", "true"]);
        runtime.wait_until(WAIT, "the press to move", || {
            value(&runtime, "press1_moving") == true
        });
        runtime.wait_until(WAIT, "the press to make its stroke", || {
            value(&runtime, "press1_pressure") == 600 && value(&runtime, "press1_strokes") == 1
        });
        assert_eq!(value(&runtime, "press1_moving"), false);

        // Read all: a rising edge of `%IX0.2` asks the CPU once for the whole data block, a
        // `Comm.S7Get` of 12 bytes at `DB10.DBB0` (§6 items 1, 2, 5 and 9). The bytes come into
        // `Block` as the CPU holds them, most significant byte first, and the program turns them
        // into the pressure, 600 (`02 58`), and the strokes, 1 (`00 00 00 01`). Catches bytes in
        // the wrong order, a count that is not the length of the range, and an answer that never
        // shows.
        runtime.ctl_ok(&["io-write", "%IX0.2", "true"]);
        runtime.wait_until(WAIT, "the snapshot to arrive", || {
            value(&runtime, "Cell.Snapshots") == 1
        });
        assert_eq!(
            read(
                &runtime,
                &[
                    "Cell.Snapshot.Received",
                    "Cell.BlockPressure",
                    "Cell.BlockStrokes",
                    "Cell.SnapshotError",
                ],
            ),
            [
                Value::from(12),
                Value::from(600),
                Value::from(1),
                Value::from("None")
            ]
        );
        runtime.ctl_ok(&["io-write", "%IX0.2", "false"]);
        // The button must stay up for a scan, 100 ms, or the next press is no rising edge.
        std::thread::sleep(std::time::Duration::from_millis(400));

        // The CPU switched off: the connection ends, the points are `Stale` and the globals keep
        // their last values.
        runtime.ctl_ok(&["io-write", "%IX0.0", "true"]);
        wait_for_value(
            &runtime,
            "Cell.PressLink.State",
            "Failed",
            "the link to fail",
        );
        let lost = read(
            &runtime,
            &[
                "press1_pressure_quality",
                "press1_pressure",
                "Cell.PressLink.LastError",
            ],
        );
        assert_eq!(lost[0], "Stale");
        assert_eq!(lost[1], 600);
        let text = lost[2].as_str().expect("LastError");
        assert!(
            text.starts_with(&format!("closed by {peer}"))
                || text.starts_with(&format!("connection lost to {peer}")),
            "{text}"
        );

        // A snapshot while the connection is down fails at once with `NotConnected`, whose text
        // names the connection's latest error (§6 item 4, §7). Catches a request that waits for
        // a connection that is not there.
        runtime.ctl_ok(&["io-write", "%IX0.2", "true"]);
        runtime.wait_until(WAIT, "the snapshot to fail", || {
            value(&runtime, "Cell.SnapshotError") == "NotConnected"
        });
        let refused = value(&runtime, "Cell.Snapshot.LastError");
        let refused = refused.as_str().expect("LastError");
        assert!(
            refused.starts_with("not connected to press1: ") && refused.contains(&peer),
            "{refused}"
        );
        runtime.ctl_ok(&["io-write", "%IX0.2", "false"]);

        // The CPU switched on: the runtime connects again at its next attempt, by itself, and
        // writes the setpoint and the start, which the CPU lost, so that the press makes its
        // stroke again.
        runtime.ctl_ok(&["io-write", "%IX0.0", "false"]);
        runtime.wait_until(WAIT, "the pressure to be good again", || {
            value(&runtime, "press1_pressure_quality") == "Good"
        });
        runtime.wait_until(WAIT, "the CPU to hold the setpoint again", || {
            value(&runtime, "Cpu.Setpoint") == 600
        });
        runtime.wait_until(WAIT, "the press to make its stroke again", || {
            value(&runtime, "Cpu.Strokes") == 1 && value(&runtime, "Cpu.Pressure") == 600
        });
        runtime.wait_until(WAIT, "the globals to show it", || {
            value(&runtime, "press1_strokes") == 1 && value(&runtime, "press1_pressure") == 600
        });
        assert_eq!(value(&runtime, "Cell.PressLink.State"), "Connected");

        the_switch_off_is_recorded(&runtime, &peer);

        // The stop keeps the process, so that the events can be read.
        runtime.ctl_ok(&["shutdown"]);
        runtime.wait_until(WAIT, "the stop of the program", || {
            runtime.ctl_ok(&["status"]).contains("state=stopped")
        });
        the_stop_comes(&runtime);
        the_stop_is_recorded(&runtime, &peer);

        runtime.ctl_ok(&["shutdown", "--exit"]);
        let status = runtime.wait_for_exit(WAIT);
        assert!(status.success(), "{status}\n{}", runtime.diagnostics());
        Ok(())
    });
}

#[test]
fn the_s7_example_without_its_connect_entry_is_refused_with_the_entry_to_add() {
    // The README's Try-it-yourself (§3, §7, §8 item 2, §9): with `connect = []`, the runtime's
    // attempts fail with `NotAllowed`, the link reads `Failed` and its latest error names the entry
    // to add, the points stay `Stale`, and the first failed attempt is recorded. Catches a list
    // that does not apply to the S7 driver, and a text that does not name what to add.
    on_a_free_port(|port| {
        let mut runtime = example(port, false).start();
        cpu_listens(&runtime, port)?;
        runtime.wait_until(WAIT, "the link to fail", || {
            value(&runtime, "Cell.PressLink.State") == "Failed"
        });
        let text = format!("not allowed: 127.0.0.1:{port} is not in [runtime.sockets] connect");
        let refused = read(
            &runtime,
            &["Cell.PressLink.LastError", "press1_pressure_quality"],
        );
        assert_eq!(refused, [Value::from(text.as_str()), Value::from("Stale")]);
        let events = events_of(&runtime, "s7:press1");
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(events[0]["event"], "failed", "{events:?}");
        assert_eq!(events[0]["error"], "NotAllowed", "{events:?}");
        assert_eq!(events[0]["text"], text.as_str(), "{events:?}");
        runtime.ctl_ok(&["shutdown", "--exit"]);
        let status = runtime.wait_for_exit(WAIT);
        assert!(status.success(), "{status}\n{}", runtime.diagnostics());
        Ok(())
    });
}

#[test]
fn the_s7_example_with_an_address_past_the_data_block_reports_the_point() {
    // The README's second Try-it-yourself (§5 item 5, §7 item 2, §8 item 2, §9): the pressure at
    // `DB10.DBW30`, past the data block's 12 bytes, is refused by the CPU as an item error 0x05
    // while the other points are answered. The point's quality is `Error`, the link reads
    // `Degraded` with the point's text as its latest error, and a `point_failed` event is recorded.
    // Catches a point that fails the whole connection, a refusal that does not name the address,
    // the point's global and the item error, and a link that stays `Connected`.
    on_a_free_port(|port| {
        let mut runtime = example(port, true)
            .edit_source("s7.toml", "DB10.DBW0", "DB10.DBW30")
            .start();
        cpu_listens(&runtime, port)?;
        runtime.wait_until(WAIT, "the link to be degraded", || {
            value(&runtime, "Cell.PressLink.State") == "Degraded"
        });
        let text = "DB10.DBW30 (press1_pressure): address out of range (item error 0x05)";
        let degraded = read(
            &runtime,
            &[
                "press1_pressure_quality",
                "press1_pressure",
                "Cell.PressLink.LastError",
            ],
        );
        assert_eq!(
            degraded,
            [Value::from("Error"), Value::from(0), Value::from(text)]
        );
        let events = events_of(&runtime, "s7:press1");
        let failed = events
            .iter()
            .find(|event| event["event"] == "point_failed")
            .unwrap_or_else(|| panic!("a point_failed event in {events:?}"));
        assert_eq!(failed["point"], "press1_pressure", "{failed:?}");
        assert_eq!(failed["address"], "DB10.DBW30", "{failed:?}");
        assert_eq!(failed["error"], "AddressOutOfRange", "{failed:?}");
        assert_eq!(failed["text"], text, "{failed:?}");
        runtime.ctl_ok(&["shutdown", "--exit"]);
        let status = runtime.wait_for_exit(WAIT);
        assert!(status.success(), "{status}\n{}", runtime.diagnostics());
        Ok(())
    });
}
