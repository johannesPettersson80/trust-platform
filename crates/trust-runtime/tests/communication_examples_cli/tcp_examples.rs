//! The TCP client example as its README runs it (specification 49 §3, §4, §7, §8 item 2 and §9):
//! the weighing station connects to its simulated scale and reads the weight, which the scale sends
//! in two parts; it loses the scale, which it reports as `ClosedByPeer` and then `Refused`, raises
//! its link's alarm after the link's delay, and finds the scale again by itself; `ctl diagnose`
//! names the refused port (§8 item 4). Without its `connect` entry, the station is refused with
//! the entry to add, which the diagnosis names too.

use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use super::*;

/// The example's project under `examples`.
const EXAMPLE: &str = "communication/tcp_client";

/// The `RetryTime` of the station's `TcpClient` and the `AlarmDelay` of its `Comm.Link`, in
/// `src/main.st`.
const RETRY: Duration = Duration::from_secs(2);
const ALARM_DELAY: Duration = Duration::from_secs(10);

/// A link records an event of a kind at once and counts further ones of that kind for a minute
/// (§8 item 2). The README switches the scale off more than a minute after the start, so that the
/// events of the switch-off are recorded at once; the test does the same.
const THROTTLE: Duration = Duration::from_secs(65);

/// Why a start was given up: another socket took the chosen port before the simulated scale
/// listened there.
#[derive(Debug)]
pub(super) struct Taken(pub(super) u16);

/// Runs `test` on a fresh port, and again on another one when another socket took the port
/// before the simulated scale listened there, ten times at most.
pub(super) fn on_a_free_port(test: impl Fn(u16) -> Result<(), Taken>) {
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

pub(super) fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// The example with the scale's port `port` in place of 4001: in `runtime.toml`'s `connect` and
/// `listen` entries, and in both programs, unless `connect` leaves the station's entry out.
fn start(port: u16, connect: bool) -> runtime_process::Runtime {
    let address = leak(format!("127.0.0.1:{port}"));
    let port_input = leak(format!("Port := {port}"));
    let mut example = ExampleRuntime::new(EXAMPLE);
    if !connect {
        example = example.edit_source(
            "runtime.toml",
            "connect = [\"127.0.0.1:4001\"]",
            "connect = []",
        );
    }
    example
        .edit_source("runtime.toml", "127.0.0.1:4001", address)
        .edit_source("src/main.st", "Port := 4001", port_input)
        .edit_source("src/scale_simulator.st", "Port := 4001", port_input)
        .start()
}

/// The values that `ctl read` prints for `paths`, each as the JSON the line ends with. The read
/// answers `no completed scan` until the program's first scan is done (specification 11, "Safe state
/// in the reads"), and is then asked again.
pub(super) fn read(runtime: &runtime_process::Runtime, paths: &[&str]) -> Vec<Value> {
    let args: Vec<&str> = std::iter::once("read")
        .chain(paths.iter().copied())
        .collect();
    let mut text = String::new();
    runtime.wait_until(WAIT, "the first completed scan", || {
        let output = runtime.ctl(&args);
        text = String::from_utf8_lossy(&output.stdout).into_owned();
        let waits = runtime_process::stderr_text(&output).contains("no completed scan");
        assert!(
            waits || output.status.success(),
            "`ctl {}` failed\n{}\n{}",
            args.join(" "),
            runtime_process::describe(&output),
            runtime.diagnostics()
        );
        !waits
    });
    paths
        .iter()
        .map(|path| {
            let line = text
                .lines()
                .find(|line| line.starts_with(&format!("{path} : ")))
                .unwrap_or_else(|| panic!("{path} in the read:\n{text}"));
            let (_, value) = line.split_once(" = ").expect("a value after ' = '");
            serde_json::from_str(value).unwrap_or_else(|err| panic!("{line}: {err}"))
        })
        .collect()
}

pub(super) fn value(runtime: &runtime_process::Runtime, path: &str) -> Value {
    read(runtime, &[path]).remove(0)
}

/// Waits until `path` reads `expected`, failing with what it read meanwhile, each change once, and
/// the runtime's logs.
pub(super) fn wait_for_value(
    runtime: &runtime_process::Runtime,
    path: &str,
    expected: &str,
    what: &str,
) {
    let deadline = Instant::now() + WAIT;
    let mut seen: Vec<Value> = Vec::new();
    loop {
        let now = value(runtime, path);
        if now == expected {
            return;
        }
        if seen.last() != Some(&now) {
            seen.push(now);
        }
        assert!(
            Instant::now() < deadline,
            "timed out after {WAIT:?} waiting for {what}: {path} read {seen:?}\n{}",
            runtime.diagnostics()
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// Waits until the simulated scale listens, or found its port taken.
fn scale_listens(runtime: &runtime_process::Runtime, port: u16) -> Result<(), Taken> {
    let mut taken = false;
    runtime.wait_until(WAIT, "the simulated scale to listen", || {
        let server = read(
            runtime,
            &["Simulator.Server.State", "Simulator.Server.ErrorID"],
        );
        taken = server[1] == "PortInUse";
        taken || server[0] == "Connecting" || server[0] == "Connected"
    });
    if taken {
        return Err(Taken(port));
    }
    Ok(())
}

/// The events of the link `link` among all that the event store holds (its 1,000, which `ctl
/// events` gives at most), the oldest first. The runtime's other events come between the link's,
/// such as a task's overruns on a slow computer, so a short list may no longer hold the link's
/// earlier events.
pub(super) fn events_of(runtime: &runtime_process::Runtime, link: &str) -> Vec<Value> {
    let result = runtime.ctl_result(&["events", "--limit", "1000"]);
    let mut events: Vec<Value> = result["events"]
        .as_array()
        .expect("the events")
        .iter()
        .filter(|event| event["link"] == link)
        .cloned()
        .collect();
    events.reverse();
    events
}

#[test]
fn the_tcp_client_example_carries_the_libraries_it_uses_unchanged() {
    // An example stands on its own (its README, "What you need"), so it brings its libraries with
    // it: `Comm`, and `Alarm`, which `Comm.Link` uses. Each copy equals the shipped library, so the
    // example runs the blocks the library ships. Catches a copy left behind when the library
    // changes, and a manifest that takes a library from outside the example.
    let repo = runtime_process::repo_root();
    let example = repo.join("examples").join(EXAMPLE);
    let manifest = std::fs::read_to_string(example.join("trust-lsp.toml")).expect("the manifest");
    for library in ["comm", "alarm"] {
        assert!(
            manifest.contains(&format!("path = \"libraries/{library}\"")),
            "{library} from the example's own folder: {manifest}"
        );
        let file = format!("{library}.st");
        let shipped = std::fs::read(repo.join("libraries").join(library).join("src").join(&file))
            .expect("the shipped library");
        let copied = std::fs::read(
            example
                .join("libraries")
                .join(library)
                .join("src")
                .join(&file),
        )
        .unwrap_or_default();
        assert!(
            copied == shipped,
            "examples/{EXAMPLE}/libraries/{library}/src/{file} equals libraries/{library}/src/{file}"
        );
    }
}

#[test]
fn the_tcp_client_example_weighs_loses_its_scale_and_finds_it_again() {
    // The README's steps, at its pace. Each expected value is the README's, which specification
    // 49 gives: the reading `+0000.000 kg` with no load and `+0012.345 kg` for 12,345 g (the
    // simulator's format); `closed by <host>:<port>` and `connection refused by <host>:<port>`
    // (§7); the link's `Detail` (§9); the alarm after `AlarmDelay` without the scale (specification
    // 42 §4 item 4); a reconnection by itself every `RetryTime` (§4 item 1); and the events of §8
    // item 2, with the failed attempts and the time down. Catches a station that takes a part of a
    // reply for the reply, a lost connection that the block does not report or does not retry, an
    // alarm that comes before its delay or not at all, and a reconnection that records no
    // `attempts` or `down_ms`.
    on_a_free_port(|port| {
        let mut runtime = start(port, true);
        let started = Instant::now();
        scale_listens(&runtime, port)?;
        let peer = format!("127.0.0.1:{port}");

        // Step 5: the station connects and reads the weight, the scale's load being 0.
        runtime.wait_until(WAIT, "the first weight", || {
            value(&runtime, "Station.Weight") == "+0000.000 kg"
        });
        assert_eq!(value(&runtime, "Station.Scale.Connected"), true);

        // Step 6: its start's events. The station starts with its simulated scale, so its first
        // attempt may come before the scale listens: a `failed` (`Refused`), and then `connected`
        // after the attempts that failed and the time without the scale.
        let start = events_of(&runtime, "tcp:Station.Scale");
        let connected = start.last().expect("the station's events");
        assert_eq!(connected["event"], "connected", "{start:?}");
        assert_eq!(connected["peer"], peer.as_str(), "{start:?}");
        if start.len() == 2 {
            assert_eq!(start[0]["event"], "failed", "{start:?}");
            assert_eq!(start[0]["error"], "Refused", "{start:?}");
            assert_eq!(start[0]["attempts"], 1, "{start:?}");
            assert_eq!(connected["attempts"], 1, "{start:?}");
            let down = connected["down_ms"].as_u64().expect("down_ms");
            assert!(down >= 2_000, "down at least RetryTime: {start:?}");
        } else {
            assert_eq!(start.len(), 1, "{start:?}");
            assert!(connected.get("attempts").is_none(), "{start:?}");
        }

        // Step 7: 12.345 kg on the scale. The scale sends the number and, 0.3 s later, the unit
        // and the line's end, and the station shows only whole replies: never a part.
        runtime.ctl_ok(&["io-write", "%IW2", "12345"]);
        runtime.wait_until(WAIT, "the weight of the load", || {
            value(&runtime, "Station.Weight") == "+0012.345 kg"
        });
        for _ in 0..8 {
            std::thread::sleep(Duration::from_millis(200));
            assert_eq!(value(&runtime, "Station.Weight"), "+0012.345 kg");
        }

        // Step 8: the scale switched off, more than a minute after the start. The station asks
        // for the weight every second while it shows `Connected`, so it may ask in the scan that
        // the end reaches: that request ends with the end's cause, not `NotConnected` (§4 item 4),
        // and the station shows `ClosedByPeer` either way.
        std::thread::sleep(THROTTLE.saturating_sub(started.elapsed()));
        runtime.ctl_ok(&["io-write", "%IX0.0", "true"]);
        let off = Instant::now();
        wait_for_value(
            &runtime,
            "Station.Scale.ErrorID",
            "ClosedByPeer",
            "the station to lose the scale",
        );
        let lost = read(
            &runtime,
            &[
                "Station.Scale.Connected",
                "Station.Scale.Error",
                "Station.Scale.LastError",
                "Station.Weight",
                "Station.ScaleLink.LinkFailed.Active",
            ],
        );
        let closed_by = format!("closed by {peer}");
        assert_eq!(
            lost[..4],
            [
                Value::from(false),
                Value::from(true),
                Value::from(closed_by.as_str()),
                Value::from("")
            ]
        );
        assert_eq!(lost[4], false, "no alarm before its delay");
        wait_for_value(
            &runtime,
            "Station.Scale.ErrorID",
            "Refused",
            "the next attempt refused",
        );
        let refused = read(
            &runtime,
            &[
                "Station.Scale.State",
                "Station.Scale.LastError",
                "Station.ScaleLink.State",
                "Station.ScaleLink.Detail",
            ],
        );
        assert_eq!(refused[0], "Failed");
        let text = refused[1].as_str().expect("LastError");
        assert!(
            text.starts_with(&format!("connection refused by {peer}")),
            "{text}"
        );
        assert_eq!(refused[2], "Failed");
        let detail = refused[3].as_str().expect("Detail");
        assert!(detail.starts_with(&format!("{peer}, attempt ")), "{detail}");
        // How long this computer takes to refuse a connection to the scale's port while nothing
        // listens there: next to nothing on Linux and macOS, and about 2 s on Windows, which tries
        // again itself before it reports the refusal. The station waits `RetryTime` after each
        // failed attempt (§4 item 1), so on Windows its attempts come that much further apart.
        let asked = Instant::now();
        assert!(
            TcpStream::connect(("127.0.0.1", port)).is_err(),
            "nothing listens on the scale's port while it is off"
        );
        let refusal = asked.elapsed();

        // Step 8's diagnosis (§8 item 4): the list allows the scale's address, the test
        // connection to its port is refused, and the station's own connection is not open, so
        // the command names the cause and ends with 1. Catches a refusal named at another step or
        // in other words, and a diagnosis that ends with 0 while the link fails.
        let diagnosis = runtime.ctl(&["diagnose", "tcp:Station.Scale"]);
        let printed = String::from_utf8_lossy(&diagnosis.stdout);
        let lines: Vec<&str> = printed.lines().collect();
        assert_eq!(diagnosis.status.code(), Some(1), "{printed}");
        assert_eq!(lines.len(), 5, "{printed}");
        assert_eq!(
            lines[0],
            format!("list        ok        0 ms  allowed by \"{peer}\"")
        );
        assert!(
            lines[1].starts_with("route       ok ")
                && lines[1].ends_with(" ms  127.0.0.1 from 127.0.0.1"),
            "{printed}"
        );
        assert!(
            lines[2].starts_with("port        failed ")
                && lines[2].contains(&format!(" ms  connection refused by {peer}")),
            "{printed}"
        );
        assert!(
            lines[3].starts_with("connection  failed    0 ms  ")
                && lines[3].contains("; 1 connection, "),
            "{printed}"
        );
        let cause = format!(
            "Nothing listens on port {port} of 127.0.0.1: the host refused the test connection in "
        );
        assert!(
            lines[4].starts_with(&cause) && lines[4].ends_with(" ms."),
            "{printed}"
        );

        // Step 9: the link's alarm, after its delay without the scale.
        runtime.wait_until(WAIT + ALARM_DELAY, "the link's alarm", || {
            value(&runtime, "Station.ScaleLink.LinkFailed.Active") == true
        });
        assert!(
            off.elapsed() >= ALARM_DELAY,
            "the alarm came after {:?}",
            off.elapsed()
        );

        // Step 10: the scale switched on. The station connects at its next attempt, by itself.
        runtime.ctl_ok(&["io-write", "%IX0.0", "false"]);
        let off_for = off.elapsed();
        runtime.wait_until(WAIT, "the weight again", || {
            value(&runtime, "Station.Weight") == "+0012.345 kg"
        });
        let back = read(
            &runtime,
            &[
                "Station.Scale.Connected",
                "Station.ScaleLink.Detail",
                "Station.ScaleLink.LinkFailed.Active",
            ],
        );
        assert_eq!(back[0], true);
        let detail = back[1].as_str().expect("Detail");
        assert!(detail.starts_with(&format!("{peer}, open ")), "{detail}");
        assert_eq!(back[2], false, "the alarm goes with the fault");

        // Step 11: the events of the switch-off, recorded at once: `closed` (`ClosedByPeer`), the
        // first `failed` (`Refused`), whose further attempts the link counts, and `connected`
        // with the failed attempts and the time without the scale.
        // They are the link's events after the start's.
        let events = events_of(&runtime, "tcp:Station.Scale");
        let start_time_ns = connected["time_ns"].as_u64().expect("time_ns");
        let cycle: Vec<&Value> = events
            .iter()
            .filter(|event| event["time_ns"].as_u64().expect("time_ns") > start_time_ns)
            .collect();
        assert_eq!(cycle.len(), 3, "{events:?}");
        assert_eq!(cycle[0]["event"], "closed", "{cycle:?}");
        assert_eq!(cycle[0]["error"], "ClosedByPeer", "{cycle:?}");
        assert_eq!(cycle[0]["text"], closed_by.as_str(), "{cycle:?}");
        assert_eq!(cycle[1]["event"], "failed", "{cycle:?}");
        assert_eq!(cycle[1]["error"], "Refused", "{cycle:?}");
        assert_eq!(cycle[1]["attempts"], 1, "{cycle:?}");
        assert_eq!(cycle[2]["event"], "connected", "{cycle:?}");
        // The scale was off for `off_for`, and from the close on the station tried again
        // `RetryTime` after each refusal: at least once per `RetryTime` and refusal while the
        // scale was off (the close coming up to a second after the switch), and never more often
        // than once per `RetryTime` over the time it was down.
        let attempts = cycle[2]["attempts"].as_u64().expect("attempts");
        let down_ms = cycle[2]["down_ms"].as_u64().expect("down_ms");
        let retry_ms = RETRY.as_millis() as u64;
        let refusal_ms = refusal.as_millis() as u64;
        let off_for_ms = off_for.as_millis() as u64;
        assert!(down_ms >= ALARM_DELAY.as_millis() as u64, "{cycle:?}");
        assert!(
            attempts >= off_for_ms.saturating_sub(1_000) / (retry_ms + refusal_ms)
                && attempts <= down_ms / retry_ms,
            "{attempts} attempts, off for {off_for:?}, a refusal taking {refusal:?}: {cycle:?}"
        );

        // Step 12: the stop.
        runtime.ctl_ok(&["shutdown", "--exit"]);
        let status = runtime.wait_for_exit(WAIT);
        assert!(status.success(), "{status}\n{}", runtime.diagnostics());
        Ok(())
    });
}

#[test]
fn the_tcp_client_example_without_its_connect_entry_is_refused_with_the_entry_to_add() {
    // The README's Try-it-yourself (§3 item 1, §7): with `connect = []`, the station's attempts
    // fail with `NotAllowed`, and `LastError` names the entry to add; the runtime retries them, as
    // the link's `Detail` counts. Catches a list that does not apply, and a text that does not
    // name what to add.
    on_a_free_port(|port| {
        let mut runtime = start(port, false);
        scale_listens(&runtime, port)?;
        runtime.wait_until(WAIT, "the station refused", || {
            value(&runtime, "Station.Scale.ErrorID") == "NotAllowed"
        });
        let refused = read(
            &runtime,
            &[
                "Station.Scale.Connected",
                "Station.Scale.State",
                "Station.Scale.LastError",
            ],
        );
        let text = format!("not allowed: 127.0.0.1:{port} is not in [runtime.sockets] connect");
        assert_eq!(
            refused,
            [
                Value::from(false),
                Value::from("Failed"),
                Value::from(text.as_str())
            ]
        );
        // The diagnosis names the entry to add at its list step, and has no route and no port
        // step: it makes no test connection to an address the list does not allow (§8 item 4).
        let diagnosis = runtime.ctl(&["diagnose", "tcp:Station.Scale"]);
        let printed = String::from_utf8_lossy(&diagnosis.stdout);
        let lines: Vec<&str> = printed.lines().collect();
        assert_eq!(diagnosis.status.code(), Some(1), "{printed}");
        assert_eq!(lines.len(), 3, "{printed}");
        assert_eq!(lines[0], format!("list        failed    0 ms  {text}"));
        assert!(
            lines[1].starts_with(&format!(
                "connection  failed    0 ms  Failed · 127.0.0.1:{port}, attempt "
            )),
            "{printed}"
        );
        assert_eq!(
            lines[2],
            format!(
                "[runtime.sockets] connect does not allow 127.0.0.1:{port}; add \"127.0.0.1:{port}\" \
                 to it."
            )
        );
        runtime.ctl_ok(&["shutdown", "--exit"]);
        let status = runtime.wait_for_exit(WAIT);
        assert!(status.success(), "{status}\n{}", runtime.diagnostics());
        Ok(())
    });
}
