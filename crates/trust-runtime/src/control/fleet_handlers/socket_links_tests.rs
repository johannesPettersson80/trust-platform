//! The fleet topology's socket blocks (specification 11 §6.8.1a, "Program socket blocks"), worked
//! out from the specification: each block as a link of its runtime, its kind, protocol and role,
//! its address, its health and detail by its link's state, its link's counters (specification 49
//! §8 item 7), and its latest error with its cause and what to check (§7).

use std::net::SocketAddrV4;

use serde_json::{json, Value};
use trust_runtime_core::sockets::cause::Cause;
use trust_runtime_core::sockets::client::{BlockKind, LinkState};
use trust_runtime_core::sockets::history::{Counts, LastUse};

use super::*;

/// The runtime the blocks run in.
const RUNTIME: &str = "plc";

/// When bytes last went in and out in the example of §6.8.1a: 2026-12-13T10:15:42.123456Z and
/// 2026-12-13T10:15:41.987654Z, in microseconds since 1970.
const LAST_IN_US: u64 = 1_797_156_942_123_456;
const LAST_OUT_US: u64 = 1_797_156_941_987_654;

/// A failing client that never connected: 37 failed attempts, each a failure (§8 item 7).
const NEVER_CONNECTED: Counts = Counts {
    connections: 0,
    failures: 37,
    bytes_in: 0,
    bytes_out: 0,
    last_in_us: None,
    last_out_us: None,
    dropped: 0,
};

const FAILED_DETAIL: &str = "10.0.0.5:44818, attempt 37, next in 4 s";
/// A refusal's `LastError` (specification 49 §7: `connection refused by <host>:<port>`, the
/// protocol port 44818 names, and the operating system's code).
const LAST_ERROR: &str = "connection refused by 10.0.0.5:44818 (EtherNet/IP) (os error 111)";
/// What to check after a refusal (§7's table, `Refused`).
const REFUSED_CHECK: &str =
    "nothing listens on that port of the host: whether the device's server \
     for that protocol is switched on, and whether the port is right";

/// The link of the block at `path`, a server when `serves`, as the program's scans showed it, with
/// its latest error and that error's cause, and no counts.
fn view(
    serves: bool,
    path: &str,
    target: Option<(&str, u16)>,
    state: Option<LinkState>,
    error: Option<(&str, Cause)>,
    detail: &str,
) -> LinkView {
    let kind = if serves {
        BlockKind::TcpServer
    } else {
        BlockKind::TcpClient
    };
    let (last_error, cause) = error.unwrap_or(("", Cause::None));
    LinkView {
        link: format!("{}:{path}", kind.link_kind()).into(),
        path: path.into(),
        kind,
        of_layer: false,
        target: target.map(|(host, port)| (host.to_string(), port)),
        last_use: None,
        remote: None,
        answers: false,
        state,
        last_error: last_error.to_string(),
        cause,
        detail: detail.to_string(),
        counts: Counts::default(),
        times: None,
        open: None,
    }
}

/// `view` with the link's counters `counts`.
fn counting(counts: Counts, view: LinkView) -> LinkView {
    LinkView { counts, ..view }
}

/// The endpoints as the topology answer holds them.
fn answer(endpoints: &[FleetEndpoint]) -> Value {
    serde_json::to_value(endpoints).expect("endpoints as JSON")
}

#[test]
fn each_block_is_a_link_with_its_kind_address_state_and_last_error() {
    // §6.8.1a "Program socket blocks": a TcpClient is a client with protocol tcp and role client,
    // a TcpServer a service with protocol tcp_server and role server, in the order of their links'
    // names, which puts tcp: before tcp_server: (':' before '_'); each is named after its instance
    // path, with the ID endpoint:<runtime>:<link> and its link's name in params. Its address is
    // its Host and Port, or its LocalHost and Port with 0.0.0.0 for every interface, and none
    // while it is switched off. Its health follows the link's state (Connecting, Connected,
    // Failed, Disabled to connecting, connected, error, disabled) and its detail is the link's
    // Detail, or `switched off` for a block switched off, whose Detail is empty. live holds the
    // link's counters (specification 49 §8 item 7), the times once bytes went that way, and its
    // latest error while it has one: its LastError, its cause's name and what to check (§7:
    // `Refused` with its row's text; a connected block that recovered keeps the error a peer's
    // close left, `ClosedByPeer`). The views come in the program's order. The counts fit each
    // block: the failing client never connected and failed 37 times; the barcode client's peer
    // closed its first connection (1 failure) and it connected again (2 connections), its bytes
    // adding up both. Catches the program's order kept, a server listed as a client, an empty
    // LocalHost given as such, a Failed link not in error, a switched off block with an empty
    // detail, counters left out or given as other counts, and an error without its cause or what
    // to check, or with another cause's.
    let views = vec![
        view(
            true,
            "Main.Hmi.Server",
            Some(("", 2000)),
            Some(LinkState::Connecting),
            None,
            "listening on every interface, port 2000",
        ),
        counting(
            NEVER_CONNECTED,
            view(
                false,
                "Main.Logix.Client",
                Some(("10.0.0.5", 44818)),
                Some(LinkState::Failed),
                Some((LAST_ERROR, Cause::Refused)),
                FAILED_DETAIL,
            ),
        ),
        view(
            false,
            "Main.Scale.Client",
            None,
            Some(LinkState::Disabled),
            None,
            "",
        ),
        counting(
            Counts {
                connections: 1,
                failures: 0,
                bytes_in: 1_234,
                bytes_out: 40,
                last_in_us: Some(LAST_IN_US),
                last_out_us: Some(LAST_OUT_US),
                dropped: 0,
            },
            view(
                true,
                "Main.Data.Server",
                Some(("192.168.10.5", 2222)),
                Some(LinkState::Connected),
                None,
                "192.168.10.7:50114, open 12 s, 1.2 kB in, 40 B out",
            ),
        ),
        counting(
            Counts {
                connections: 2,
                failures: 1,
                bytes_in: 18_500,
                bytes_out: 2_100,
                last_in_us: Some(LAST_IN_US),
                last_out_us: Some(LAST_OUT_US),
                dropped: 0,
            },
            view(
                false,
                "Main.Barcode.Client",
                Some(("192.168.1.20", 2112)),
                Some(LinkState::Connected),
                Some(("closed by 192.168.1.20:2112", Cause::ClosedByPeer)),
                "192.168.1.20:2112, open 3 min 5 s, 18 kB in, 2.0 kB out",
            ),
        ),
    ];
    assert_eq!(
        answer(&endpoints_of(RUNTIME, views)),
        json!([
            {
                "id": "endpoint:plc:tcp:Main.Barcode.Client",
                "kind": "client",
                "protocol": "tcp",
                "name": "Main.Barcode.Client",
                "address": "192.168.1.20:2112",
                "role": "client",
                "health": "connected",
                "detail": "192.168.1.20:2112, open 3 min 5 s, 18 kB in, 2.0 kB out",
                "live": {
                    "connections": 2,
                    "failures": 1,
                    "bytes_in": 18_500,
                    "bytes_out": 2_100,
                    "last_in_us": LAST_IN_US,
                    "last_out_us": LAST_OUT_US,
                    "last_error": "closed by 192.168.1.20:2112",
                    "cause": "ClosedByPeer",
                    "check": "the peer's own log: its limit of connections, a request it refused, \
                              an idle timeout"
                },
                "params": { "link": "tcp:Main.Barcode.Client" },
                "owned": false,
                "supports_test": false,
                "source": "self"
            },
            {
                "id": "endpoint:plc:tcp:Main.Logix.Client",
                "kind": "client",
                "protocol": "tcp",
                "name": "Main.Logix.Client",
                "address": "10.0.0.5:44818",
                "role": "client",
                "health": "error",
                "detail": FAILED_DETAIL,
                "live": {
                    "connections": 0,
                    "failures": 37,
                    "bytes_in": 0,
                    "bytes_out": 0,
                    "last_error": LAST_ERROR,
                    "cause": "Refused",
                    "check": REFUSED_CHECK
                },
                "params": { "link": "tcp:Main.Logix.Client" },
                "owned": false,
                "supports_test": false,
                "source": "self"
            },
            {
                "id": "endpoint:plc:tcp:Main.Scale.Client",
                "kind": "client",
                "protocol": "tcp",
                "name": "Main.Scale.Client",
                "role": "client",
                "health": "disabled",
                "detail": "switched off",
                "live": { "connections": 0, "failures": 0, "bytes_in": 0, "bytes_out": 0 },
                "params": { "link": "tcp:Main.Scale.Client" },
                "owned": false,
                "supports_test": false,
                "source": "self"
            },
            {
                "id": "endpoint:plc:tcp_server:Main.Data.Server",
                "kind": "service",
                "protocol": "tcp_server",
                "name": "Main.Data.Server",
                "address": "192.168.10.5:2222",
                "role": "server",
                "health": "connected",
                "detail": "192.168.10.7:50114, open 12 s, 1.2 kB in, 40 B out",
                "live": {
                    "connections": 1,
                    "failures": 0,
                    "bytes_in": 1_234,
                    "bytes_out": 40,
                    "last_in_us": LAST_IN_US,
                    "last_out_us": LAST_OUT_US
                },
                "params": { "link": "tcp_server:Main.Data.Server" },
                "owned": false,
                "supports_test": false,
                "source": "self"
            },
            {
                "id": "endpoint:plc:tcp_server:Main.Hmi.Server",
                "kind": "service",
                "protocol": "tcp_server",
                "name": "Main.Hmi.Server",
                "address": "0.0.0.0:2000",
                "role": "server",
                "health": "connecting",
                "detail": "listening on every interface, port 2000",
                "live": { "connections": 0, "failures": 0, "bytes_in": 0, "bytes_out": 0 },
                "params": { "link": "tcp_server:Main.Hmi.Server" },
                "owned": false,
                "supports_test": false,
                "source": "self"
            }
        ])
    );
}

#[test]
fn a_stopped_programs_block_reads_stopped_with_its_last_address_and_error() {
    // §6.8.1a "Program socket blocks": once the program stops, its blocks stay listed until it
    // starts again, with the health stopped and the detail `the program stopped`, keeping the
    // address and the latest error the last scan showed, with its cause and what to check, and
    // the counters as the stop left them, so that a block whose communication failed can still
    // be found (specification 49 §8 item 7). Catches a stopped block shown with
    // its last health, or with the Detail its last scan gave, and a stop that loses the block's
    // address, its counters or its error.
    let stopped = counting(
        NEVER_CONNECTED,
        view(
            false,
            "Main.Logix.Client",
            Some(("10.0.0.5", 44818)),
            None,
            Some((LAST_ERROR, Cause::Refused)),
            FAILED_DETAIL,
        ),
    );
    let endpoints = endpoints_of(RUNTIME, vec![stopped]);
    let [endpoint] = endpoints.as_slice() else {
        panic!("one endpoint: {endpoints:?}");
    };
    assert_eq!(
        (endpoint.health.as_str(), endpoint.detail.as_str()),
        ("stopped", "the program stopped")
    );
    assert_eq!(endpoint.address.as_deref(), Some("10.0.0.5:44818"));
    assert_eq!(
        endpoint.live,
        Some(json!({
            "connections": 0,
            "failures": 37,
            "bytes_in": 0,
            "bytes_out": 0,
            "last_error": LAST_ERROR,
            "cause": "Refused",
            "check": REFUSED_CHECK
        }))
    );
}

#[test]
fn a_time_shows_once_bytes_went_that_way() {
    // §6.8.1a "Program socket blocks": live gives `last_in_us` and `last_out_us` once bytes went
    // that way (specification 49 §8 item 7). A client that connected and received 12 bytes, at
    // 2026-12-13T10:15:42.123456Z, and sent none has the first and not the second. Catches a time
    // given before bytes went that way, as 0 or null, and the times of the two ways swapped.
    let received = counting(
        Counts {
            connections: 1,
            bytes_in: 12,
            last_in_us: Some(LAST_IN_US),
            ..Counts::default()
        },
        view(
            false,
            "Main.Scale.Client",
            Some(("10.0.0.7", 4001)),
            Some(LinkState::Connected),
            None,
            "10.0.0.7:4001, open 2 s, 12 B in, 0 B out",
        ),
    );
    let endpoints = endpoints_of(RUNTIME, vec![received]);
    assert_eq!(
        endpoints.first().and_then(|endpoint| endpoint.live.clone()),
        Some(json!({
            "connections": 1,
            "failures": 0,
            "bytes_in": 12,
            "bytes_out": 0,
            "last_in_us": LAST_IN_US
        }))
    );
}

/// `view` as a block of the SysSocket layer.
fn of_layer(view: LinkView) -> LinkView {
    LinkView {
        of_layer: true,
        ..view
    }
}

/// A block of the layer that is switched off, after a socket at `address` when the program had one,
/// whose last attempt failed when `failed`.
fn switched_off(serves: bool, path: &str, address: Option<(&str, u16)>, failed: bool) -> LinkView {
    let error = failed.then_some((LAST_ERROR, Cause::Refused));
    LinkView {
        last_use: address.map(|(host, port)| LastUse {
            target: (host.to_string(), port),
            failed,
        }),
        ..of_layer(view(
            serves,
            path,
            None,
            Some(LinkState::Disabled),
            error,
            "",
        ))
    }
}

/// A block of the layer that listens on `port` of every interface, with the client `peer` when it
/// serves one.
fn listens(path: &str, port: u16, peer: Option<&str>) -> LinkView {
    let peer: Option<SocketAddrV4> = peer.map(|peer| peer.parse().expect("an address"));
    let (state, detail) = match peer {
        Some(peer) => (LinkState::Connected, format!("{peer}, open 5 s")),
        None => (
            LinkState::Connecting,
            format!("listening on every interface, port {port}"),
        ),
    };
    let shown = view(true, path, Some(("", port)), Some(state), None, &detail);
    LinkView {
        open: peer.map(|peer| (peer, LAST_IN_US)),
        ..of_layer(shown)
    }
}

/// The name, address, health and detail of each endpoint of `views`.
fn summary(views: Vec<LinkView>) -> Vec<[String; 4]> {
    endpoints_of(RUNTIME, views)
        .into_iter()
        .map(|endpoint| {
            let address = endpoint.address.unwrap_or_default();
            [endpoint.name, address, endpoint.health, endpoint.detail]
        })
        .collect()
}

/// Specification 11 §6.8.1a: of the blocks that the SysSocket layer holds ready, those that the
/// program has used are listed, also after it closed its socket, with the address it had. A CODESYS
/// program closes a socket whose connection failed at once and tries again later: its connection
/// has failed all that time. Catches the 48 blocks of a program with one socket, a refused address
/// that is gone before anybody reads why, a closed connection in error, and a block that the
/// program itself declares left out while it is switched off.
#[test]
fn a_codesys_program_shows_the_sockets_that_it_used() {
    let views = vec![
        view(
            false,
            "Main.Scale.Client",
            None,
            Some(LinkState::Disabled),
            None,
            "",
        ),
        of_layer(view(
            false,
            "SysSocket.Tcp[1]",
            Some(("10.0.0.5", 44818)),
            Some(LinkState::Connected),
            None,
            "10.0.0.5:44818, open 5 s",
        )),
        switched_off(false, "SysSocket.Tcp[2]", Some(("10.0.0.6", 44818)), true),
        switched_off(false, "SysSocket.Tcp[3]", Some(("10.0.0.7", 44818)), false),
        switched_off(false, "SysSocket.Tcp[4]", None, false),
        switched_off(true, "SysSocket.Srv[1]", None, false),
    ];
    assert_eq!(
        summary(views.clone()),
        [
            ["Main.Scale.Client", "", "disabled", "switched off"],
            [
                "SysSocket.Tcp[1]",
                "10.0.0.5:44818",
                "connected",
                "10.0.0.5:44818, open 5 s"
            ],
            [
                "SysSocket.Tcp[2]",
                "10.0.0.6:44818",
                "error",
                "closed by the program after a failed attempt"
            ],
            [
                "SysSocket.Tcp[3]",
                "10.0.0.7:44818",
                "closed",
                "closed by the program"
            ],
        ]
    );
    let endpoints = answer(&endpoints_of(RUNTIME, views));
    assert_eq!(
        endpoints[0]["params"],
        json!({ "link": "tcp:Main.Scale.Client" })
    );
    assert_eq!(
        endpoints[2]["params"],
        json!({ "link": "tcp:SysSocket.Tcp[2]", "library": "SysSocket" })
    );
    assert_eq!(endpoints[2]["live"]["last_error"], json!(LAST_ERROR));
}

/// Specification 11 §6.8.1a: the sockets of the layer that listen on one address are one endpoint,
/// however many blocks wait for clients there, and its clients are listed in it. Its ID holds its
/// address, so that it stays the same while clients come and go through other blocks. Catches a
/// listener that shows five times, a client that hides that others are connected too, counters
/// that shrink when a client leaves, and an endpoint that changes with every client.
#[test]
fn a_listener_of_a_codesys_program_is_one_endpoint_with_its_clients() {
    let counts = |connections| Counts {
        connections,
        bytes_in: 100,
        ..Counts::default()
    };
    let waiting = vec![
        listens("SysSocket.Srv[2]", 2000, None),
        listens("SysSocket.Srv[3]", 2000, None),
        listens("SysSocket.Srv[5]", 3000, None),
    ];
    assert_eq!(
        summary(waiting.clone()),
        [
            [
                "SysSocket.Srv[2]",
                "0.0.0.0:2000",
                "connecting",
                "listening on every interface, port 2000"
            ],
            [
                "SysSocket.Srv[5]",
                "0.0.0.0:3000",
                "connecting",
                "listening on every interface, port 3000"
            ],
        ]
    );
    let served = vec![
        counting(
            counts(1),
            switched_off(true, "SysSocket.Srv[1]", Some(("", 2000)), false),
        ),
        counting(
            counts(1),
            listens("SysSocket.Srv[2]", 2000, Some("10.0.0.9:51234")),
        ),
        listens("SysSocket.Srv[3]", 2000, None),
        counting(
            counts(1),
            listens("SysSocket.Srv[4]", 2000, Some("10.0.0.8:40022")),
        ),
    ];
    let waiting = answer(&endpoints_of(RUNTIME, waiting));
    let served = answer(&endpoints_of(RUNTIME, served));
    assert_eq!(served.as_array().map(Vec::len), Some(1));
    assert_eq!(
        served[0]["id"],
        json!("endpoint:plc:tcp_server:SysSocket:0.0.0.0:2000")
    );
    assert_eq!(served[0]["id"], waiting[0]["id"]);
    assert_eq!(served[0]["health"], json!("connected"));
    assert_eq!(served[0]["detail"], json!("2 clients"));
    assert_eq!(
        served[0]["live"],
        json!({
            "connections": 3,
            "failures": 0,
            "bytes_in": 300,
            "bytes_out": 0,
            "clients": [
                { "address": "10.0.0.9:51234", "link": "tcp_server:SysSocket.Srv[2]" },
                { "address": "10.0.0.8:40022", "link": "tcp_server:SysSocket.Srv[4]" }
            ]
        })
    );
}
