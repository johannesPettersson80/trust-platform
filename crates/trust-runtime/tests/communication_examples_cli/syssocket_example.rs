//! The SysSocket example as its README runs it (specification 49 §14 items 4 to 8 and 12): the
//! weighing station, written with the calls of CODESYS's SysSocket library, connects to its
//! simulated scale and reads the weight, loses the scale, reports why with CODESYS's result codes,
//! and finds the scale again; its socket is a link of the runtime, whose events and diagnosis name
//! the causes of a `Comm.TcpClient`'s. Without its `connect` entry the station is refused with the
//! entry to add, and a socket that was never made non-blocking is refused with the words of item 5.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use super::tcp_examples::{events_of, read, value};
use super::*;

/// The example's project under `examples`.
const EXAMPLE: &str = "communication/syssocket";

/// `ERR_SOCK_CLOSED`, `ERR_SOCK_CONNREFUSED`, `ERR_SECURITY_CHECKS_FAILED` and `ERR_NOT_SUPPORTED`
/// as CODESYS numbers them (specification 49 §14 item 6).
const CLOSED: u64 = 0x211;
const REFUSED: u64 = 0x209;
const NOT_ALLOWED: u64 = 0x39;
const NOT_SUPPORTED: u64 = 0x18;

/// A link records an event of a kind at once and counts further ones of that kind for a minute
/// (§8 item 2). The README switches the scale off more than a minute after the start, so that the
/// events of the switch-off are recorded at once; the test does the same.
const THROTTLE: Duration = Duration::from_secs(65);

/// Why a start was given up: another socket took the chosen port before the simulated scale
/// listened there.
#[derive(Debug)]
struct Taken(u16);

/// Runs `test` on a fresh port, and again on another one when another socket took the port before
/// the simulated scale listened there, ten times at most.
fn on_a_free_port(test: impl Fn(u16) -> Result<(), Taken>) {
    let mut taken = Vec::new();
    for _ in 0..10 {
        match test(free_port()) {
            Ok(()) => return,
            Err(Taken(port)) => taken.push(port),
        }
    }
    panic!("another socket took each chosen port before the simulated scale listened: {taken:?}");
}

/// A port that no socket held a moment ago.
// port-retry-ok: `on_a_free_port` starts the example again on a fresh port when this one was taken
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a free loopback port")
        .port()
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// The example with the scale's port `port` in place of 4001: in `runtime.toml`'s `connect` and
/// `listen` entries and in both programs; without the station's `connect` entry when `connect` is
/// false, and with its socket left blocking when `non_blocking` is false.
fn start(port: u16, connect: bool, non_blocking: bool) -> runtime_process::Runtime {
    let address = leak(format!("127.0.0.1:{port}"));
    let htons = leak(format!("SysSockHtons({port})"));
    let mut example = ExampleRuntime::new(EXAMPLE);
    if !connect {
        example = example.edit_source(
            "runtime.toml",
            "connect = [\"127.0.0.1:4001\"]",
            "connect = []",
        );
    }
    if !non_blocking {
        example = example.edit_source(
            "src/main.st",
            "                SysSockIoctl(Socket, SOCKET_FIONBIO, ADR(NonBlocking));\n",
            "",
        );
    }
    example
        .edit_source("runtime.toml", "127.0.0.1:4001", address)
        .edit_source("src/main.st", "SysSockHtons(4001)", htons)
        .edit_source("src/scale_device.st", "SysSockHtons(4001)", htons)
        .start()
}

/// Waits until the simulated scale listens, or found its port taken: its first waiting socket is
/// `SysSocket.Srv[3]`, after the station's socket 1 and the scale's listener 2.
fn scale_listens(runtime: &runtime_process::Runtime, port: u16) -> Result<(), Taken> {
    let mut taken = false;
    runtime.wait_until(WAIT, "the simulated scale to listen", || {
        let waiting = read(
            runtime,
            &["SysSocket.Srv[3].State", "SysSocket.Srv[3].ErrorID"],
        );
        taken = waiting[1] == "PortInUse";
        taken || waiting[0] == "Connecting" || waiting[0] == "Connected"
    });
    if taken {
        return Err(Taken(port));
    }
    Ok(())
}

/// The value of `path` as a number.
fn number(runtime: &runtime_process::Runtime, path: &str) -> u64 {
    value(runtime, path)
        .as_u64()
        .unwrap_or_else(|| panic!("{path} is a number"))
}

/// The events of the station's sockets, `tcp:SysSocket.Tcp[n]` of each slot `n`, among all that the
/// event store holds (its 1,000, which `ctl events` gives at most), the oldest first. A socket
/// takes the lowest free slot, so the name of the station's link changes as the scale's sockets
/// and the station's come and go.
fn sockets_events(runtime: &runtime_process::Runtime) -> Vec<Value> {
    let result = runtime.ctl_result(&["events", "--limit", "1000"]);
    let mut events: Vec<Value> = result["events"]
        .as_array()
        .expect("the events")
        .iter()
        .filter(|event| {
            event["link"]
                .as_str()
                .is_some_and(|link| link.starts_with("tcp:SysSocket.Tcp["))
        })
        .cloned()
        .collect();
    events.reverse();
    events
}

#[test]
fn the_syssocket_example_carries_the_libraries_it_uses_unchanged() {
    // An example stands on its own (its README, "What you need"), so it brings its libraries with
    // it: `SysSocket`, `Comm`, which its blocks come from, and `Alarm`, which `Comm.Link` uses.
    // Each copy equals the shipped library file by file, so the example runs the calls the library
    // ships. Catches a copy left behind when a library changes, a file added to or missing from
    // the copy, and a manifest that takes a library from outside the example.
    let repo = runtime_process::repo_root();
    let example = repo.join("examples").join(EXAMPLE);
    let manifest = std::fs::read_to_string(example.join("trust-lsp.toml")).expect("the manifest");
    for library in ["syssocket", "comm", "alarm"] {
        assert!(
            manifest.contains(&format!("path = \"libraries/{library}\"")),
            "{library} from the example's own folder: {manifest}"
        );
        let files = |root: &std::path::Path| -> Vec<(std::ffi::OsString, Vec<u8>)> {
            let mut files: Vec<_> = std::fs::read_dir(root.join("src"))
                .unwrap_or_else(|error| panic!("the sources of {library}: {error}"))
                .map(|entry| {
                    let path = entry.expect("a directory entry").path();
                    (
                        path.file_name().expect("a file name").to_owned(),
                        std::fs::read(&path).expect("a source file"),
                    )
                })
                .collect();
            files.sort();
            files
        };
        let shipped = files(&repo.join("libraries").join(library));
        let copied = files(&example.join("libraries").join(library));
        assert!(!shipped.is_empty(), "libraries/{library} has sources");
        assert!(
            copied == shipped,
            "examples/{EXAMPLE}/libraries/{library}/src equals libraries/{library}/src"
        );
    }
}

#[test]
fn the_syssocket_example_weighs_loses_its_scale_and_finds_it_again() {
    // The README's steps, at its pace. Each expected value is the README's, which specification 49
    // §14 gives: the reading `+0000.000 kg` with no load and `+0012.345 kg` for 12,345 g (the
    // simulator's format); the station's step 2 while it is connected; `ERR_SOCK_CLOSED` (16#211)
    // when the scale ends the connection and `ERR_SOCK_CONNREFUSED` (16#209) at each attempt while
    // nothing listens (§14 item 6); the socket's link `tcp:SysSocket.Tcp[n]` with the events of §8
    // item 2 and the diagnosis of §8 item 4. Catches a station that takes a part of a reply for the
    // reply, a lost connection that no call reports or reports with another code, a station that
    // does not connect again, and a socket of the layer that is no link of the runtime.
    on_a_free_port(|port| {
        let mut runtime = start(port, true, true);
        let started = Instant::now();
        scale_listens(&runtime, port)?;
        let peer = format!("127.0.0.1:{port}");

        // Step 6: the station connects with `SysSockConnect` and reads the weight, the load being 0.
        runtime.wait_until(WAIT, "the first weight", || {
            value(&runtime, "Station.Weight") == "+0000.000 kg"
        });
        let connected = read(&runtime, &["Station.Step", "Station.Failure"]);
        assert_eq!(connected, [Value::from(2), Value::from(0)]);

        // Step 7: the layer's four sockets: the station's, the scale's listener, the station's
        // connection that the listener accepted, and the next that waits.
        let kinds = read(
            &runtime,
            &[
                "SysSocket.Info[1].Kind",
                "SysSocket.Info[2].Kind",
                "SysSocket.Info[3].Kind",
                "SysSocket.Info[4].Kind",
            ],
        );
        assert_eq!(kinds, ["Stream", "Listener", "Stream", "Waiting"]);
        assert_eq!(value(&runtime, "SysSocket.Tcp[1].State"), "Connected");

        // Step 8: the socket's events: it connected to the scale's address, after a failed attempt
        // when the scale was not yet listening.
        let start = events_of(&runtime, "tcp:SysSocket.Tcp[1]");
        let first = start.last().expect("the station's events");
        assert_eq!(first["event"], "connected", "{start:?}");
        assert_eq!(first["peer"], peer.as_str(), "{start:?}");
        assert!(
            start[..start.len() - 1]
                .iter()
                .all(|event| event["event"] == "failed"),
            "only failed attempts before it: {start:?}"
        );

        // Step 9: 12.345 kg on the scale; the station shows only whole replies.
        runtime.ctl_ok(&["io-write", "%IW2", "12345"]);
        runtime.wait_until(WAIT, "the weight of the load", || {
            value(&runtime, "Station.Weight") == "+0012.345 kg"
        });

        // Step 10: the scale switched off, more than a minute after the start. The station's next
        // receive answers `ERR_SOCK_CLOSED`, and the station has no weight; its next attempt is
        // refused, since nothing listens.
        std::thread::sleep(THROTTLE.saturating_sub(started.elapsed()));
        runtime.ctl_ok(&["io-write", "%IX0.0", "true"]);
        // The station notes the cause in its step 2, closes the socket and clears the weight in
        // step 3, and waits in step 4: the three are read together, since the next attempt comes
        // 2 s later.
        let mut lost = Vec::new();
        runtime.wait_until(WAIT, "the station to lose the scale", || {
            lost = read(
                &runtime,
                &["Station.Step", "Station.Failure", "Station.Weight"],
            );
            lost[0] == 4
        });
        assert_eq!(lost, [Value::from(4), Value::from(CLOSED), Value::from("")]);
        runtime.wait_until(WAIT, "the next attempt refused", || {
            number(&runtime, "Station.Failure") == REFUSED
        });

        // The socket the station closed is a block that is switched off, whose link keeps what its
        // connection ended with; its diagnosis says so and ends with 1 (§8 item 4). The station
        // makes a new socket every 2 s, and while that one attempts to connect its block is
        // switched on: the diagnosis is asked again then.
        let until = Instant::now() + WAIT;
        let printed = loop {
            let diagnosis = runtime.ctl(&["diagnose", "tcp:SysSocket.Tcp[1]"]);
            let printed = String::from_utf8_lossy(&diagnosis.stdout).into_owned();
            if printed.ends_with("The block is switched off.\n") {
                assert_eq!(diagnosis.status.code(), Some(1), "{printed}");
                break printed;
            }
            assert!(
                Instant::now() < until,
                "the diagnosis of the switched-off block within {WAIT:?}: {printed}"
            );
            std::thread::sleep(Duration::from_millis(50));
        };
        let lines: Vec<&str> = printed.lines().collect();
        assert_eq!(lines.len(), 2, "{printed}");
        assert!(
            lines[0].starts_with("connection  failed    0 ms  Disabled; ")
                && lines[0].contains(&format!("connection refused by {peer}")),
            "{printed}"
        );

        // Step 11: the scale switched on. The station connects at its next attempt, by itself.
        runtime.ctl_ok(&["io-write", "%IX0.0", "false"]);
        runtime.wait_until(WAIT, "the weight again", || {
            value(&runtime, "Station.Weight") == "+0012.345 kg"
        });
        assert_eq!(read(&runtime, &["Station.Step", "Station.Failure"]), [2, 0]);

        // Step 12: the events of the switch-off, recorded at once: `closed` (`ClosedByPeer`), the
        // first `failed` (`Refused`) and `connected`, on the station's sockets.
        let events = sockets_events(&runtime);
        let after: Vec<&Value> = events
            .iter()
            .filter(|event| event["time_ns"].as_u64() > first["time_ns"].as_u64())
            .collect();
        let closed_by = format!("closed by {peer}");
        // The position of the first event of a kind, with the cause `error` unless that is empty.
        let at = |kind: &str, error: &str| {
            after.iter().position(|event| {
                event["event"] == kind && (error.is_empty() || event["error"] == error)
            })
        };
        let closed = at("closed", "ClosedByPeer").expect("the connection's end");
        let failed = at("failed", "Refused").expect("a refused attempt");
        let back = at("connected", "").expect("the connection again");
        assert_eq!(after[closed]["text"], closed_by.as_str(), "{after:?}");
        assert!(closed < failed && failed < back, "in order: {after:?}");
        assert_eq!(after[back]["peer"], peer.as_str(), "{after:?}");

        // Step 13: the stop.
        runtime.ctl_ok(&["shutdown", "--exit"]);
        let status = runtime.wait_for_exit(WAIT);
        assert!(status.success(), "{status}\n{}", runtime.diagnostics());
        Ok(())
    });
}

#[test]
fn the_syssocket_example_without_its_connect_entry_is_refused_with_the_entry_to_add() {
    // The README's first Try-it-yourself (§3 item 1, §7, §14 item 6): with `connect = []`, the
    // call that follows the first `SysSockConnect` answers `ERR_SECURITY_CHECKS_FAILED` (16#39),
    // and the socket's block says `NotAllowed` and names the list and the address that it lacks.
    // Catches a list that does not apply to the layer's sockets and a result code of another cause.
    on_a_free_port(|port| {
        let mut runtime = start(port, false, true);
        scale_listens(&runtime, port)?;
        runtime.wait_until(WAIT, "the station refused", || {
            number(&runtime, "Station.Failure") == NOT_ALLOWED
        });
        // The block keeps its error after the station closed the socket, until the next socket
        // attempts to connect.
        let text = format!("not allowed: 127.0.0.1:{port} is not in [runtime.sockets] connect");
        runtime.wait_until(WAIT, "the socket's block to show the refusal", || {
            read(
                &runtime,
                &["SysSocket.Tcp[1].ErrorID", "SysSocket.Tcp[1].LastError"],
            ) == [Value::from("NotAllowed"), Value::from(text.as_str())]
        });
        runtime.ctl_ok(&["shutdown", "--exit"]);
        let status = runtime.wait_for_exit(WAIT);
        assert!(status.success(), "{status}\n{}", runtime.diagnostics());
        Ok(())
    });
}

#[test]
fn the_syssocket_example_without_a_non_blocking_socket_is_refused_with_the_reason() {
    // The README's second Try-it-yourself (§14 items 5 and 6): without the `SOCKET_FIONBIO` call
    // the socket stays blocking, and `SysSockConnect`, which would wait, does nothing on the
    // network and answers `ERR_NOT_SUPPORTED` (16#18), with the reason in the socket's
    // `LastError`, which stays readable after the program closed the socket. Catches a blocking
    // call that waits, one that answers success, and a refusal without its words.
    on_a_free_port(|port| {
        let mut runtime = start(port, true, false);
        scale_listens(&runtime, port)?;
        runtime.wait_until(WAIT, "the station refused", || {
            number(&runtime, "Station.Failure") == NOT_SUPPORTED
        });
        // A new socket of the station, 2 s after the refusal, takes the slot and its words away:
        // the words and their count are read together, and again until a refusal has both.
        let mut reason = Vec::new();
        runtime.wait_until(WAIT, "the refusal's words", || {
            reason = read(
                &runtime,
                &["SysSocket.Info[1].LastError", "SysSocket.Info[1].Refusals"],
            );
            reason[1] == 1
        });
        assert_eq!(
            reason,
            [
                Value::from(
                    "SysSockConnect refused: the socket is blocking; make it non-blocking with SysSockIoctl and SOCKET_FIONBIO"
                ),
                Value::from(1)
            ]
        );
        runtime.ctl_ok(&["shutdown", "--exit"]);
        let status = runtime.wait_for_exit(WAIT);
        assert!(status.success(), "{status}\n{}", runtime.diagnostics());
        Ok(())
    });
}

#[test]
fn the_syssocket_example_reads_a_scale_that_the_test_plays() {
    // The README's third Try-it-yourself: the station is written for any device that answers the
    // request `W` CR LF with a reading and the line's end, so with the simulated scale switched
    // off it connects to a scale of the test's own, which answers in two parts as a scale behind a
    // serial-to-Ethernet converter may, and ends its line with LF alone, as `nc` does. The scale
    // going away is `ERR_SOCK_CLOSED` (§14 item 6). Catches a station that works with its
    // simulated scale only, takes the first part of a reading for the reading, sends another
    // request, or does not report the end of the connection.
    on_a_free_port(|port| {
        let mut runtime = start(port, true, true);
        scale_listens(&runtime, port)?;
        runtime.wait_until(WAIT, "the first weight", || {
            value(&runtime, "Station.Weight") == "+0000.000 kg"
        });
        runtime.ctl_ok(&["io-write", "%IX0.0", "true"]);
        runtime.wait_until(WAIT, "the station's attempt to be refused", || {
            number(&runtime, "Station.Failure") == REFUSED
        });
        // Nothing listens on the port now. Another socket may have taken it since.
        let Ok(scale) = TcpListener::bind(("127.0.0.1", port)) else {
            return Err(Taken(port));
        };
        scale.set_nonblocking(true).expect("a non-blocking scale");
        let until = Instant::now() + WAIT;
        let mut station = loop {
            match scale.accept() {
                Ok((station, _)) => break station,
                Err(_) => {
                    assert!(
                        Instant::now() < until,
                        "the station connects within {WAIT:?}"
                    );
                    std::thread::sleep(Duration::from_millis(25));
                }
            }
        };
        station
            .set_nonblocking(false)
            .expect("a blocking connection");
        station
            .set_read_timeout(Some(WAIT))
            .expect("a read timeout");
        let mut request = [0u8; 3];
        station.read_exact(&mut request).expect("the request");
        assert_eq!(request, [0x57, 0x0D, 0x0A], "W, CR, LF");

        // The reading comes in two parts, the second ending with LF alone, as a line typed into
        // `nc` does.
        station.write_all(b"+0001.000").expect("the number");
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(
            value(&runtime, "Station.Weight"),
            "",
            "a part of a reading is no reading"
        );
        station
            .write_all(b" kg\n")
            .expect("the unit and the line's end");
        runtime.wait_until(WAIT, "the weight of the test's scale", || {
            value(&runtime, "Station.Weight") == "+0001.000 kg"
        });
        assert_eq!(read(&runtime, &["Station.Step", "Station.Failure"]), [2, 0]);

        // The scale goes: the station reports `ERR_SOCK_CLOSED` (the README's `nc` stopped).
        drop(station);
        runtime.wait_until(WAIT, "the station to lose the test's scale", || {
            number(&runtime, "Station.Failure") == CLOSED
        });

        runtime.ctl_ok(&["shutdown", "--exit"]);
        let status = runtime.wait_for_exit(WAIT);
        assert!(status.success(), "{status}\n{}", runtime.diagnostics());
        Ok(())
    });
}
