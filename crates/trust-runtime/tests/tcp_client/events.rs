//! The events of a `Comm.TcpClient`'s link (specification 49 §8 item 2): a connection that opens,
//! one that ends and a failed attempt, each with its members, and the connections that a stop, a
//! restart or an online change closes. The first tests run the program in the test's own runtime
//! with a debugger's control, which takes the events the scans record; the last runs the real
//! `trust-runtime` and reads its event store with `ctl events`.

use std::net::{Ipv4Addr, Shutdown, SocketAddrV4, TcpStream};
use std::time::Duration;

use serde_json::json;
use smol_str::SmolStr;
use trust_runtime::debug::{DebugControl, RuntimeEvent};
use trust_runtime::value::{Duration as PlcTime, Value};
use trust_runtime::RestartMode;
use trust_runtime_core::sockets::cause::Cause;
use trust_runtime_core::sockets::client::Carried;
use trust_runtime_core::sockets::history::{Kind, Record};

use super::runtime_process::{ExampleRuntime, Runtime};
use super::{closing_server, echo, entry, hold, wait_for, Plc, Server};

/// The program, its client allowed `connect`, with a debugger's control that takes the events.
fn plc(connect: &[String]) -> (Plc, DebugControl) {
    let mut plc = Plc::new(connect);
    let debug = DebugControl::new();
    plc.harness.runtime_mut().set_debug_control(debug.clone());
    // Windows reports a refusal only after its own tries, about 2 s (§4 item 1).
    plc.set("timeout", Value::Time(PlcTime::from_millis(10_000)));
    (plc, debug)
}

/// The socket events the scans recorded since the last call, oldest first.
fn socket_events(debug: &DebugControl) -> Vec<Record> {
    debug
        .drain_runtime_events()
        .into_iter()
        .filter_map(|event| match event {
            RuntimeEvent::Socket { record, .. } => Some(*record),
            _ => None,
        })
        .collect()
}

/// Each event's kind, cause and repeats.
fn summary(events: &[Record]) -> Vec<(Kind, Option<Cause>, Option<u32>)> {
    events
        .iter()
        .map(|event| (event.kind, event.error, event.repeats))
        .collect()
}

/// The address of this computer's loopback interface, from which and to which the tests connect.
const LOOPBACK: Ipv4Addr = Ipv4Addr::LOCALHOST;

/// Catches a link that records no event, a member missing or wrong, or a close by the block given
/// a cause: the client connects to an echo server (`connected`, from 127.0.0.1, no attempts),
/// sends 4 bytes and receives them back, and after at least 300 ms `Enable` goes FALSE (`closed`,
/// `None`, 4 bytes in and 4 out); then it is switched on to a port nothing listens on (`failed`,
/// `Refused`, its first attempt, the peer its `Host` and `Port`).
#[test]
fn a_connection_the_block_closes_and_a_refused_attempt_are_recorded() {
    let server = Server::start(echo);
    let refused = trust_test_support::refused_loopback_port();
    let (mut plc, debug) = plc(&[entry(server.port), entry(refused.port())]);
    plc.connect(server.port);
    plc.set("tx_length", Value::UDInt(4));
    plc.set("send", Value::Bool(true));
    let (bytes, _) = plc.receive("rx", 4);
    assert_eq!(bytes, [1, 2, 3, 4], "the echo of the send");
    plc.scan_for(Duration::from_millis(300));
    plc.set("enable", Value::Bool(false));
    plc.scan();
    plc.set("port", Value::UInt(refused.port()));
    plc.set("enable", Value::Bool(true));
    plc.scan_until("the refusal", |plc| plc.word("c.ErrorID").0 == "Refused");

    let events = socket_events(&debug);
    assert_eq!(
        events.iter().map(|event| event.kind).collect::<Vec<_>>(),
        [Kind::Connected, Kind::Closed, Kind::Failed]
    );
    let peer = format!("127.0.0.1:{}", server.port);
    let (connected, closed, failed) = (&events[0], &events[1], &events[2]);
    assert_eq!(connected.link, "tcp:Main.c");
    assert_eq!(connected.peer, peer);
    let local = connected.local.expect("the connection's local address");
    assert_eq!(*local.ip(), LOOPBACK);
    assert_ne!(local.port(), 0);
    assert_eq!(
        (connected.attempts, connected.down_ms, connected.error),
        (None, None, None),
        "a first connection gives no attempts"
    );

    assert_eq!(
        (&closed.link, &closed.peer, closed.local),
        (&connected.link, &peer, Some(local))
    );
    assert_eq!((closed.error, &closed.text), (Some(Cause::None), &None));
    assert_eq!(
        closed.carried,
        Some(Carried {
            bytes_in: 4,
            bytes_out: 4
        })
    );
    assert!(
        closed.open_ms.is_some_and(|open| open >= 300),
        "open at least 300 ms: {:?}",
        closed.open_ms
    );

    assert_eq!(failed.peer, format!("127.0.0.1:{}", refused.port()));
    assert_eq!(
        (failed.error, failed.attempts, failed.local),
        (Some(Cause::Refused), Some(1), None)
    );
    assert_eq!(
        failed.text.as_deref(),
        Some(plc.text("c.LastError").as_str()),
        "the text is LastError"
    );
}

/// Catches a refused attempt to a name recorded without the address that the name resolved to,
/// and an attempt to a name that does not resolve given one (§8 item 2): `localhost`, which
/// `connect` allows through 127.0.0.1 at a port nothing listens on, resolves to 127.0.0.1, which
/// refuses; a name under `.invalid` never resolves (RFC 6761). Each runs in a runtime of its own,
/// as the link would count a second failed attempt within the minute.
#[test]
fn a_failed_attempt_to_a_name_gives_the_address_it_resolved_to() {
    let refused = trust_test_support::refused_loopback_port();
    let port = refused.port();
    let failed_to = |host: &str, entry: String, cause: &str| {
        let (mut plc, debug) = plc(&[entry]);
        plc.set("host", Value::String(SmolStr::new(host)));
        plc.set("port", Value::UInt(port));
        plc.set("enable", Value::Bool(true));
        plc.scan_until("the failure", |plc| plc.word("c.ErrorID").0 == cause);
        let events = socket_events(&debug);
        assert_eq!(events.len(), 1, "the failed attempt alone: {events:?}");
        assert_eq!(
            (events[0].kind, &events[0].peer),
            (Kind::Failed, &format!("{host}:{port}"))
        );
        events[0].address
    };
    assert_eq!(
        failed_to("localhost", entry(port), "Refused"),
        Some(SocketAddrV4::new(LOOPBACK, port))
    );
    let nowhere = format!("nothing.invalid:{port}");
    assert_eq!(failed_to("nothing.invalid", nowhere, "CannotResolve"), None);
}

/// Catches a server's end recorded with another cause or another text than `LastError`'s, a second
/// connection within the minute recorded at once instead of counted, and a stop of the resource
/// that loses the counted connection or leaves the open one without its `closed`: the server ends
/// the first connection (`closed`, `ClosedByPeer`, nothing carried), the client connects again
/// 200 ms later (counted), and the scheduler closes the connections as it stops (§4 item 7): the
/// counted connection with 1 repeat, then `closed` with no cause.
#[test]
fn the_end_by_the_server_and_a_stop_are_recorded() {
    let (server, close, _) = closing_server();
    let (mut plc, debug) = plc(&[entry(server.port)]);
    plc.set("retry", Value::Time(PlcTime::from_millis(200)));
    plc.connect(server.port);
    close.send(false).expect("the server waits");
    let ((cause, _), text) = plc.failure();
    assert_eq!(cause, "ClosedByPeer");
    plc.scan_until("connected again", |plc| plc.bool("c.Connected"));

    let events = socket_events(&debug);
    assert_eq!(
        summary(&events),
        [
            (Kind::Connected, None, None),
            (Kind::Closed, Some(Cause::ClosedByPeer), None)
        ],
        "the second connection within the minute is counted, not recorded"
    );
    let closed = &events[1];
    assert_eq!(
        closed.text.as_deref(),
        Some(format!("closed by 127.0.0.1:{}", server.port).as_str())
    );
    assert_eq!(
        closed.text.as_deref(),
        Some(text.as_str()),
        "the text is LastError"
    );
    assert_eq!(closed.carried, Some(Carried::default()));

    plc.harness.runtime_mut().close_sockets();
    let events = socket_events(&debug);
    assert_eq!(
        summary(&events),
        [
            (Kind::Connected, None, Some(1)),
            (Kind::Closed, Some(Cause::None), None)
        ]
    );
    assert_eq!(events[1].peer, format!("127.0.0.1:{}", server.port));
}

/// Catches a link that credits a connection with the end of the next one: the program calls the
/// block with `Enable` FALSE, which the runtime acts on at the start of the next scan, as the
/// block's last call left it (§4 item 1).
/// Before that scan, the server ends the connection and the client's next attempt, 100 ms later,
/// connects. The link records the first connection closed by the peer, as it was, not by the
/// block.
#[test]
fn a_connection_that_ended_between_two_scans_keeps_its_own_end() {
    let (server, close, _) = closing_server();
    let (mut plc, debug) = plc(&[entry(server.port)]);
    plc.set("retry", Value::Time(PlcTime::from_millis(100)));
    plc.connect(server.port);
    plc.set("enable", Value::Bool(false));
    plc.scan();
    close.send(false).expect("the server waits");
    wait_for("the next connection", || server.connections() == 2);
    plc.scan();
    assert_eq!(
        summary(&socket_events(&debug)),
        [
            (Kind::Connected, None, None),
            (Kind::Closed, Some(Cause::ClosedByPeer), None)
        ]
    );
}

/// Ends the stream at once, then holds the connection until the client closes its end. The client
/// closes its end only after its link noted the server's, so the serving ends once the client's
/// link holds both the opened connection and its end.
fn end_at_once(stream: TcpStream) {
    stream
        .shutdown(Shutdown::Write)
        .expect("the server ends the stream");
    hold(stream);
}

/// Catches a stop that drops what the connection did since the last scan (§8 item 2): a
/// connection that opened after the last scan, and that the server ended before the stop, left
/// no record, or `closed` with no cause instead of the server's end. The block starts to connect
/// at the start of the second scan, and no scan follows; the server ends the stream at once and
/// waits for the client to close its end, and a minute's `RetryTime` keeps the next attempt out.
/// A connection that opens within the second scan's start gives `connected` to that scan; the end
/// comes after it, from the stop.
#[test]
fn a_stop_records_what_the_connection_did_since_the_last_scan() {
    let server = Server::start(end_at_once);
    let (mut plc, debug) = plc(&[entry(server.port)]);
    plc.set("retry", Value::Time(PlcTime::from_millis(60_000)));
    plc.set("port", Value::UInt(server.port));
    plc.set("enable", Value::Bool(true));
    plc.scan();
    plc.scan();
    let mut events = socket_events(&debug);
    wait_for("the client's end of the connection", || server.ended() == 1);

    plc.harness.runtime_mut().close_sockets();
    events.extend(socket_events(&debug));
    assert_eq!(
        summary(&events),
        [
            (Kind::Connected, None, None),
            (Kind::Closed, Some(Cause::ClosedByPeer), None)
        ],
        "the stop records the connection and the server's end"
    );
    assert_eq!(events[0].peer, entry(server.port));
    assert_eq!(
        events[1].text.as_deref(),
        Some(format!("closed by {}", entry(server.port)).as_str())
    );
    assert_eq!(events[1].carried, Some(Carried::default()));
}

/// Catches a restart that leaves the open connection without its `closed` (§4 item 7), or that
/// records it only at the restarted program's first scan instead of at the restart: the events
/// are there before that scan.
#[test]
fn a_restart_records_the_connection_closed() {
    let server = Server::start(hold);
    let (mut plc, debug) = plc(&[entry(server.port)]);
    plc.connect(server.port);
    plc.harness.restart(RestartMode::Cold).expect("the restart");
    assert_eq!(
        summary(&socket_events(&debug)),
        [
            (Kind::Connected, None, None),
            (Kind::Closed, Some(Cause::None), None)
        ]
    );
}

/// Catches an online change that removes the block and leaves its open connection without its
/// `closed` (§4 item 6): the changed program has no client.
#[test]
fn an_online_change_that_removes_the_block_records_its_connection_closed() {
    const WITHOUT: &str = "
PROGRAM Main
VAR
    count : UDINT;
END_VAR
    count := count + 1;
END_PROGRAM
";
    let server = Server::start(hold);
    let (mut plc, debug) = plc(&[entry(server.port)]);
    plc.connect(server.port);
    plc.change_to(WITHOUT);
    plc.scan();
    let events = socket_events(&debug);
    assert_eq!(
        summary(&events),
        [
            (Kind::Connected, None, None),
            (Kind::Closed, Some(Cause::None), None)
        ]
    );
    assert_eq!(events[1].link, "tcp:Main.c");
}

/// How long the runtime may take to build, start and connect.
const WAIT: Duration = Duration::from_secs(30);

/// A runtime whose lists allow `127.0.0.1:<port>`. Web, discovery and the mesh are off.
fn runtime_toml(port: u16) -> String {
    format!(
        r#"[bundle]
version = 1

[resource]
name = "Cpu"
cycle_interval_ms = 20

[runtime.control]
mode = "production"
debug_enabled = false

[runtime.web]
enabled = false
listen = "127.0.0.1:0"
auth = "local"
tls = false

[runtime.discovery]
enabled = false

[runtime.mesh]
enabled = false
listen = "127.0.0.1:0"
tls = false
publish = []
subscribe = {{}}

[runtime.log]
level = "info"

[runtime.retain]
mode = "none"
save_interval_ms = 1000

[runtime.watchdog]
enabled = false
timeout_ms = 5000
action = "halt"

[runtime.fault]
policy = "halt"

[runtime.sockets]
connect = ["127.0.0.1:{port}"]
"#
    )
}

/// The project: a client that connects to the test's server on `port`.
pub(super) fn project(port: u16) -> Vec<(String, String)> {
    let main = format!(
        "PROGRAM Main
VAR
    c : Comm.TcpClient;
    rx : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..15] OF BYTE;
END_VAR
    c(Enable := TRUE, Host := '127.0.0.1', Port := {port}, RxBuffer := rx, TxBuffer := tx);
END_PROGRAM
"
    );
    [
        ("runtime.toml", runtime_toml(port)),
        // The simulated driver: the program uses no I/O, and `play` needs an `io.toml`.
        (
            "io.toml",
            "[io]\ndriver = \"simulated\"\nparams = {}\n".to_string(),
        ),
        (
            "trust-lsp.toml",
            "[project]\ninclude_paths = [\"src\"]\n\n[dependencies]\n\
             Alarm = { path = \"../../libraries/alarm\", version = \"0.1.0\" }\n\
             Comm = { path = \"../../libraries/comm\", version = \"0.1.0\" }\n"
                .to_string(),
        ),
        ("src/Main.st", main),
        (
            "src/Configuration.st",
            "CONFIGURATION Cell\nTASK Cycle (INTERVAL := T#20ms, PRIORITY := 1);\n\
             PROGRAM P1 WITH Cycle : Main;\nEND_CONFIGURATION\n"
                .to_string(),
        ),
    ]
    .into_iter()
    .map(|(file, text)| (file.to_string(), text))
    .collect()
}

/// The newest `socket` event of `runtime`'s event store, as `ctl events` prints it.
fn newest_socket_event(runtime: &Runtime) -> Option<serde_json::Value> {
    let answer = runtime.ctl_result(&["events", "--limit", "50"]);
    answer["events"]
        .as_array()?
        .iter()
        .find(|event| event["type"] == "socket")
        .cloned()
}

/// Catches socket events that the running runtime does not keep in its event store, or that
/// `events.tail` gives in another form: the client of the program instance `P1` connects to the
/// test's server, and `ctl events` shows `connected` with its link, its local address and its
/// peer, and no other member but the time.
#[test]
fn the_running_runtime_keeps_the_links_events_for_ctl_events() {
    let server = Server::start(hold);
    let runtime = ExampleRuntime::written("tcp-client-events", project(server.port))
        .library("libraries/alarm")
        .library("libraries/comm")
        .start();
    runtime.wait_until(WAIT, "the connected event", || {
        newest_socket_event(&runtime).is_some()
    });
    let mut event = newest_socket_event(&runtime).expect("the event");
    let local = event["local"].as_str().unwrap_or_default().to_string();
    assert!(local.starts_with("127.0.0.1:"), "local {local}");
    assert!(event["time_ns"].is_i64() || event["time_ns"].is_u64());
    let object = event.as_object_mut().expect("an object");
    object.remove("local");
    object.remove("time_ns");
    assert_eq!(
        event,
        json!({"type": "socket", "link": "tcp:P1.c", "event": "connected",
            "peer": format!("127.0.0.1:{}", server.port)})
    );
}
