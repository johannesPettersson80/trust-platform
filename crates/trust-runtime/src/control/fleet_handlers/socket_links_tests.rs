//! The fleet topology's socket blocks (specification 11 §6.8.1a, "Program socket blocks"), worked
//! out from the specification: each block as a link of its runtime, its kind, protocol and role,
//! its address, its health and detail by its link's state, and its `LastError`.

use serde_json::{json, Value};
use trust_runtime_core::sockets::client::LinkState;

use super::*;

/// The runtime the blocks run in.
const RUNTIME: &str = "plc";

const FAILED_DETAIL: &str = "10.0.0.5:44818, attempt 37, next in 4 s";
const LAST_ERROR: &str = "connect to 10.0.0.5:44818: connection refused (os error 111)";

/// The link of the block at `path`, a server when `serves`, as the program's scans showed it.
fn view(
    serves: bool,
    path: &str,
    target: Option<(&str, u16)>,
    state: Option<LinkState>,
    last_error: &str,
    detail: &str,
) -> LinkView {
    let kind = if serves { "tcp_server" } else { "tcp" };
    LinkView {
        link: format!("{kind}:{path}").into(),
        path: path.into(),
        serves,
        target: target.map(|(host, port)| (host.to_string(), port)),
        state,
        last_error: last_error.to_string(),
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
    // LastError while it has one. The views come in the program's order. Catches the program's
    // order kept, a server listed as a client, an empty LocalHost given as such, a Failed link not
    // in error, a switched off block with an empty detail, and a live payload without an error.
    let views = vec![
        view(
            true,
            "Main.Hmi.Server",
            Some(("", 2000)),
            Some(LinkState::Connecting),
            "",
            "listening on every interface, port 2000",
        ),
        view(
            false,
            "Main.Logix.Client",
            Some(("10.0.0.5", 44818)),
            Some(LinkState::Failed),
            LAST_ERROR,
            FAILED_DETAIL,
        ),
        view(
            false,
            "Main.Scale.Client",
            None,
            Some(LinkState::Disabled),
            "",
            "",
        ),
        view(
            true,
            "Main.Data.Server",
            Some(("192.168.10.5", 2222)),
            Some(LinkState::Connected),
            "",
            "192.168.10.7:50114, open 12 s, 1.2 kB in, 40 B out",
        ),
        view(
            false,
            "Main.Barcode.Client",
            Some(("192.168.1.20", 2112)),
            Some(LinkState::Connected),
            "",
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
                "live": { "last_error": LAST_ERROR },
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
    // address and the LastError the last scan showed, so that a block whose communication failed
    // can still be found. Catches a stopped block shown with its last health, or with the Detail
    // its last scan gave, and a stop that loses the block's address or its error.
    let stopped = view(
        false,
        "Main.Logix.Client",
        Some(("10.0.0.5", 44818)),
        None,
        LAST_ERROR,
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
    assert_eq!(endpoint.live, Some(json!({ "last_error": LAST_ERROR })));
}
