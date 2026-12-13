//! The blocks' links as the scans show them to the fleet topology (specification 11 §6.8.1a,
//! "Program socket blocks"): each block's link as of the program's last scan, stopped once the
//! program stops, and the blocks of a changed program from its first scan.

use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

use trust_runtime_core::sockets::cause::Cause;
use trust_runtime_core::sockets::client::LinkState;
use trust_runtime_core::sockets::history::Counts;
use trust_runtime_core::sockets::{ConnectEntry, SocketAllowList};

use super::{ALARM, COMM};
use crate::harness::TestHarness;
use crate::runtime::{new_traffic, LinkView, SharedTraffic};

/// How long a client may take to connect to a listener of this computer.
const CONNECT_WAIT: Duration = Duration::from_secs(10);

/// A program whose client connects to `port` of this computer and whose server is switched off,
/// in a task of 10 ms.
fn program(port: u16) -> String {
    format!(
        "
PROGRAM Main
VAR
    c : Comm.TcpClient;
    s : Comm.TcpServer;
    rx : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..15] OF BYTE;
    server_rx : ARRAY[0..15] OF BYTE;
    server_tx : ARRAY[0..15] OF BYTE;
END_VAR
    c(Enable := TRUE, Host := '127.0.0.1', Port := {port}, RxBuffer := rx, TxBuffer := tx);
    s(Enable := FALSE, Port := 2000, RxBuffer := server_rx, TxBuffer := server_tx);
END_PROGRAM
CONFIGURATION Plant
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
"
    )
}

/// The links `store` lists, in the order of their names.
fn views(store: &SharedTraffic) -> Vec<LinkView> {
    let mut views = store.link_views();
    views.sort_by(|one, other| one.link.cmp(&other.link));
    views
}

/// The link of the program's client: `target` as its last order gave it, in `state`.
fn client(target: Option<u16>, state: LinkState, detail: &str) -> LinkView {
    LinkView {
        link: "tcp:P1.c".into(),
        path: "P1.c".into(),
        serves: false,
        target: target.map(|port| ("127.0.0.1".to_string(), port)),
        state: Some(state),
        last_error: String::new(),
        cause: Cause::None,
        detail: detail.to_string(),
        counts: Counts::default(),
    }
}

/// The link of the program's server, which is switched off: no address and an empty `Detail`.
fn server() -> LinkView {
    LinkView {
        link: "tcp_server:P1.s".into(),
        path: "P1.s".into(),
        serves: true,
        target: None,
        state: Some(LinkState::Disabled),
        last_error: String::new(),
        cause: Cause::None,
        detail: String::new(),
        counts: Counts::default(),
    }
}

#[test]
fn the_scans_show_each_blocks_link_and_a_stop_shows_it_stopped() {
    // Specification 11 §6.8.1a, "Program socket blocks": the topology lists each block's link as
    // of the program's last scan. The first scan runs before the program calls the blocks, so
    // both are switched off; the next scan, a few milliseconds later, starts the client's attempt
    // to its Host and Port and shows it at once; the scan at which the client's connection opens
    // shows it connected, its Detail giving the peer, the time open and the bytes each way; the
    // server stays switched off. Once the program stops, both read stopped and keep their
    // addresses and counters; when it starts again, the client connects anew and its counters
    // start again from 0 with the program (specification 49 §8 item 7), so its one connection
    // reads 1, not 2. Catches links that the scans do not show, a change of state shown only half
    // a second after its scan, a stop that drops the links or leaves them as they ran, one that
    // loses the client's address or counters, and counters that go on from before the stop.
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a listener");
    let port = listener.local_addr().expect("its address").port();
    let program = program(port);
    let mut harness =
        TestHarness::from_sources(&[ALARM, COMM, program.as_str()]).expect("the program");
    let allowed = format!("127.0.0.1:{port}")
        .parse::<ConnectEntry>()
        .expect("an entry");
    harness
        .runtime_mut()
        .set_socket_allow_list(SocketAllowList::new(vec![allowed], Vec::new()));
    let store = new_traffic();
    harness.runtime_mut().set_socket_traffic(store.clone());

    harness.cycle();
    assert_eq!(
        views(&store),
        [client(None, LinkState::Disabled, ""), server()]
    );

    harness.cycle();
    let attempt = views(&store);
    assert_eq!(
        (attempt[0].target.clone(), attempt[1].clone()),
        (Some(("127.0.0.1".to_string(), port)), server()),
        "{attempt:?}"
    );
    assert!(
        matches!(
            attempt[0].state,
            Some(LinkState::Connecting | LinkState::Connected)
        ),
        "the attempt shows at once: {attempt:?}"
    );

    let start = Instant::now();
    let connected = loop {
        let shown = views(&store);
        if shown[0].state == Some(LinkState::Connected) {
            break shown;
        }
        assert!(start.elapsed() < CONNECT_WAIT, "never connected: {shown:?}");
        thread::sleep(Duration::from_millis(10));
        harness.cycle();
    };
    // Its one connection counts (specification 49 §8 item 7); no bytes went yet.
    let open = LinkView {
        counts: Counts {
            connections: 1,
            ..Counts::default()
        },
        ..client(
            Some(port),
            LinkState::Connected,
            &format!("127.0.0.1:{port}, open 0 s, 0 B in, 0 B out"),
        )
    };
    assert_eq!(connected, [open.clone(), server()]);

    harness.runtime_mut().close_sockets();
    let stopped = |view: LinkView| LinkView {
        state: None,
        ..view
    };
    assert_eq!(views(&store), [stopped(open.clone()), stopped(server())]);

    let start = Instant::now();
    let again = loop {
        harness.cycle();
        let shown = views(&store);
        if shown[0].state == Some(LinkState::Connected) {
            break shown;
        }
        assert!(start.elapsed() < CONNECT_WAIT, "never again: {shown:?}");
        thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(again[0].counts, open.counts, "{again:?}");
}

/// A program whose server `name` is switched off, in a task of 10 ms.
fn switched_off_server(name: &str) -> String {
    format!(
        "
PROGRAM Main
VAR
    {name} : Comm.TcpServer;
    rx : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..15] OF BYTE;
END_VAR
    {name}(Enable := FALSE, Port := 2000, RxBuffer := rx, TxBuffer := tx);
END_PROGRAM
CONFIGURATION Plant
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
"
    )
}

/// The link of the server `name` of `switched_off_server`, as a scan shows it.
fn switched_off(name: &str) -> LinkView {
    LinkView {
        link: format!("tcp_server:P1.{name}").into(),
        path: format!("P1.{name}").into(),
        ..server()
    }
}

#[test]
fn a_restart_and_an_online_change_show_the_blocks_at_their_first_scan() {
    // Specification 11 §6.8.1a, "Program socket blocks": once the program stops, its blocks read
    // stopped until it starts again, and the first scan after the start shows them as they run,
    // even a block whose state the stop did not change, as here a server switched off; a block
    // that an online change removed is no longer listed from the changed program's first scan,
    // and the block it added is. Catches links that read stopped while the program runs, and,
    // after an online change, the removed block listed or the added one missing.
    let first = switched_off_server("first");
    let mut harness =
        TestHarness::from_sources(&[ALARM, COMM, first.as_str()]).expect("the program");
    let store = new_traffic();
    harness.runtime_mut().set_socket_traffic(store.clone());
    harness.cycle();
    harness.cycle();
    assert_eq!(views(&store), [switched_off("first")]);

    harness.runtime_mut().close_sockets();
    let stopped = LinkView {
        state: None,
        ..switched_off("first")
    };
    assert_eq!(views(&store), [stopped]);
    harness.cycle();
    assert_eq!(
        views(&store),
        [switched_off("first")],
        "the first scan after the start"
    );

    let second = switched_off_server("second");
    harness
        .reload_sources(&[ALARM, COMM, second.as_str()])
        .expect("the online change");
    harness.cycle();
    assert_eq!(views(&store), [switched_off("second")]);
}
