//! The fleet topology's socket blocks (specification 11 §6.8.1a, "Program socket blocks"), worked
//! out from the specification: each block as a link of its runtime, its kind, protocol and role,
//! its address, its health and detail by its link's state, and its latest error with its cause and
//! what to check (specification 49 §7).

use serde_json::{json, Value};
use trust_runtime_core::sockets::cause::Cause;
use trust_runtime_core::sockets::client::LinkState;

use super::*;

/// The runtime the blocks run in.
const RUNTIME: &str = "plc";

const FAILED_DETAIL: &str = "10.0.0.5:44818, attempt 37, next in 4 s";
/// A refusal's `LastError` (specification 49 §7: `connection refused by <host>:<port>`, the
/// protocol port 44818 names, and the operating system's code).
const LAST_ERROR: &str = "connection refused by 10.0.0.5:44818 (EtherNet/IP) (os error 111)";
/// What to check after a refusal (§7's table, `Refused`).
const REFUSED_CHECK: &str =
    "nothing listens on that port of the host: whether the device's server \
     for that protocol is switched on, and whether the port is right";

/// The link of the block at `path`, a server when `serves`, as the program's scans showed it, with
/// its latest error and that error's cause.
fn view(
    serves: bool,
    path: &str,
    target: Option<(&str, u16)>,
    state: Option<LinkState>,
    error: Option<(&str, Cause)>,
    detail: &str,
) -> LinkView {
    let kind = if serves { "tcp_server" } else { "tcp" };
    let (last_error, cause) = error.unwrap_or(("", Cause::None));
    LinkView {
        link: format!("{kind}:{path}").into(),
        path: path.into(),
        serves,
        target: target.map(|(host, port)| (host.to_string(), port)),
        state,
        last_error: last_error.to_string(),
        cause,
        detail: detail.to_string(),
    }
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
    // Detail, or `switched off` for a block switched off, whose Detail is empty; live holds its
    // latest error while it has one: its LastError, its cause's name and what to check
    // (specification 49 §7: `Refused` with its row's text; a connected block that recovered keeps
    // the error a peer's close left, `ClosedByPeer`). The views come in the program's order.
    // Catches the program's order kept, a server listed as a client, an empty LocalHost given as
    // such, a Failed link not in error, a switched off block with an empty detail, a live payload
    // without an error, and an error without its cause or what to check, or with another cause's.
    let views = vec![
        view(
            true,
            "Main.Hmi.Server",
            Some(("", 2000)),
            Some(LinkState::Connecting),
            None,
            "listening on every interface, port 2000",
        ),
        view(
            false,
            "Main.Logix.Client",
            Some(("10.0.0.5", 44818)),
            Some(LinkState::Failed),
            Some((LAST_ERROR, Cause::Refused)),
            FAILED_DETAIL,
        ),
        view(
            false,
            "Main.Scale.Client",
            None,
            Some(LinkState::Disabled),
            None,
            "",
        ),
        view(
            true,
            "Main.Data.Server",
            Some(("192.168.10.5", 2222)),
            Some(LinkState::Connected),
            None,
            "192.168.10.7:50114, open 12 s, 1.2 kB in, 40 B out",
        ),
        view(
            false,
            "Main.Barcode.Client",
            Some(("192.168.1.20", 2112)),
            Some(LinkState::Connected),
            Some(("closed by 192.168.1.20:2112", Cause::ClosedByPeer)),
            "192.168.1.20:2112, open 3 min 5 s, 18 kB in, 2 kB out",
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
                "detail": "192.168.1.20:2112, open 3 min 5 s, 18 kB in, 2 kB out",
                "live": {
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
                "live": { "last_error": LAST_ERROR, "cause": "Refused", "check": REFUSED_CHECK },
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
    // address and the latest error the last scan showed, with its cause and what to check, so that
    // a block whose communication failed can still be found. Catches a stopped block shown with its
    // last health, or with the Detail its last scan gave, and a stop that loses the block's address
    // or its error.
    let stopped = view(
        false,
        "Main.Logix.Client",
        Some(("10.0.0.5", 44818)),
        None,
        Some((LAST_ERROR, Cause::Refused)),
        FAILED_DETAIL,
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
        Some(json!({ "last_error": LAST_ERROR, "cause": "Refused", "check": REFUSED_CHECK }))
    );
}
