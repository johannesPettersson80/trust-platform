//! The program's socket blocks as connections (specification 25 §5.13 with specification 11
//! §6.8.1a, "Program socket blocks", and specification 49 §9).

use serde_json::{json, Value};

use super::peers::{connection, endpoint_of, filtered, pairs, peer_view, plain, topology_of};
use crate::texts::connections::protocol_name;
use crate::view::types::{Connection, DevicesView, Look, Mark, Tone};

const FAILED_DETAIL: &str = "10.0.0.5:44818, attempt 37, next in 4 s";
const LAST_ERROR: &str = "connect to 10.0.0.5:44818: connection refused (os error 111)";
/// The `LastError` of the client of the stopped program, as its last scan showed it.
const STOPPED_ERROR: &str = "connection refused by 10.0.0.9:9100";

/// The endpoint of the socket block at `path` of `Line runtime`, as the runtime reports it: kind
/// `client` and role `client` for a `TcpClient` (protocol `tcp`), kind `service` and role `server`
/// for a `TcpServer` (protocol `tcp_server`), its link's name in `params`, and its `LastError` in
/// `live` while it has one.
fn block(protocol: &str, path: &str, health: &str, detail: &str, error: Option<&str>) -> Value {
    let link = format!("{protocol}:{path}");
    let mut endpoint = endpoint_of(
        &format!("endpoint:runtime-a:{link}"),
        protocol,
        path,
        health,
        detail,
    );
    let (kind, role) = if protocol == "tcp" {
        ("client", "client")
    } else {
        ("service", "server")
    };
    endpoint["kind"] = json!(kind);
    endpoint["role"] = json!(role);
    endpoint["owned"] = json!(false);
    endpoint["params"] = json!({ "link": link });
    if let Some(error) = error {
        endpoint["live"] = json!({ "last_error": error });
    }
    endpoint
}

/// A client whose link is `Failed`, a server that waits for a client, a client switched off and a
/// client of a stopped program, which keeps the `LastError` its last scan showed.
fn blocks() -> Value {
    topology_of(
        vec![
            block(
                "tcp",
                "Main.Logix.Client",
                "error",
                FAILED_DETAIL,
                Some(LAST_ERROR),
            ),
            block(
                "tcp_server",
                "Main.Hmi.Server",
                "connecting",
                "listening on every interface, port 2000",
                None,
            ),
            block("tcp", "Main.Scale.Client", "disabled", "switched off", None),
            block(
                "tcp",
                "Main.Printer.Client",
                "stopped",
                "the program stopped",
                Some(STOPPED_ERROR),
            ),
        ],
        Vec::new(),
        Vec::new(),
    )
}

/// The labels and values of the first section of `block`'s inspector.
fn rows(block: &Connection) -> Vec<(&str, &str)> {
    pairs(&block.inspector.sections[0])
}

/// The issues of the blocks in `view`, each its severity word and its text.
fn issues(view: &DevicesView) -> Vec<(String, String)> {
    view.issues
        .groups
        .iter()
        .filter(|group| group.item_name.starts_with("Main."))
        .flat_map(|group| &group.issues)
        .map(|issue| (issue.severity_word.clone(), issue.text.clone()))
        .collect()
}

#[test]
fn a_socket_block_is_a_tcp_connection_in_its_links_state() {
    // Specification 25 §5.13: a socket block is a connection of the type `TCP client` or
    // `TCP server`, named after its instance path, with the role word CLIENT or SERVER; its state
    // is its link's, its detail the link's Detail; its inspector shows Protocol, Role and State
    // (the word and the detail joined by ` · `, §5.2), then Link and, while the block has one,
    // Last error. A failed link is `Error`, a fault of the issues list reading `<name>: <detail>`
    // (§5.11). A server that waits for a client is `Connecting`, which the runtime observes, so it
    // is drawn solid in the neutral tone. Once the program stops a block reads `Stopped` with the
    // detail `the program stopped`, keeping the Last error its last scan showed, and raises no
    // issue. It is no draft, has no settings and offers no Test. Catches the raw words `tcp` and
    // `tcp server`, a missing link name or error, a waiting server drawn dashed as if nothing
    // proved it, a stopped block's error hidden or raised as an issue, and a Test or form on a
    // block.
    assert_eq!(protocol_name("tcp"), "TCP client");
    assert_eq!(protocol_name("tcp_server"), "TCP server");
    let view = peer_view(blocks(), None, plain());

    let client = connection(&view, "Main.Logix.Client");
    assert_eq!(
        (
            client.protocol_name.as_str(),
            client.role_word.as_str(),
            client.dot,
            client.look
        ),
        ("TCP client", "CLIENT", Tone::Error, Look::Normal)
    );
    assert_eq!(
        rows(client),
        [
            ("Protocol", "TCP client"),
            ("Role", "CLIENT"),
            ("State", "Error · 10.0.0.5:44818, attempt 37, next in 4 s"),
            ("Link", "tcp:Main.Logix.Client"),
            ("Last error", LAST_ERROR),
        ]
    );
    assert_eq!(client.marks, Vec::new(), "a block is no draft");
    assert!(
        client.inspector.edit.is_none()
            && client
                .inspector
                .primary
                .iter()
                .all(|action| !action.label.starts_with("Test")),
        "a block has no settings and no Test: {:?}",
        client.inspector.primary
    );
    assert_eq!(
        issues(&view),
        [(
            "Fault".to_owned(),
            format!("Main.Logix.Client: {FAILED_DETAIL}")
        )],
        "only the failed block raises an issue"
    );

    let server = connection(&view, "Main.Hmi.Server");
    assert_eq!(
        (
            server.protocol_name.as_str(),
            server.role_word.as_str(),
            server.dot,
            server.look
        ),
        ("TCP server", "SERVER", Tone::Neutral, Look::Normal),
        "a server that waits for a client is Connecting, which the runtime observes: solid, neutral"
    );
    assert_eq!(
        rows(server),
        [
            ("Protocol", "TCP server"),
            ("Role", "SERVER"),
            (
                "State",
                "Connecting · listening on every interface, port 2000"
            ),
            ("Link", "tcp_server:Main.Hmi.Server"),
        ],
        "no Last error without one"
    );

    let switched_off = connection(&view, "Main.Scale.Client");
    assert_eq!(
        (switched_off.marks.as_slice(), switched_off.look),
        (&[Mark::Disabled][..], Look::Pending)
    );
    assert_eq!(rows(switched_off)[2], ("State", "Disabled · switched off"));
    let stopped = connection(&view, "Main.Printer.Client");
    assert_eq!((stopped.dot, stopped.look), (Tone::Neutral, Look::Normal));
    assert_eq!(
        rows(stopped),
        [
            ("Protocol", "TCP client"),
            ("Role", "CLIENT"),
            ("State", "Stopped · the program stopped"),
            ("Link", "tcp:Main.Printer.Client"),
            ("Last error", STOPPED_ERROR),
        ]
    );
}

#[test]
fn a_server_that_waits_for_a_client_needs_no_attention() {
    // Specification 25 §5.13 and §5.5: hiding the socket blocks reports the hidden problems; of
    // the four blocks only the failed client needs attention and is an error, since a server that
    // waits for a client is Connecting, and a block switched off or of a stopped program is no
    // problem. Catches Connecting counted as a problem, which would report every listening server.
    let view = peer_view(blocks(), None, filtered(&["tcp", "tcp_server"]));
    let filter = &view.filter;
    assert_eq!(
        (
            filter.hidden_connections,
            filter.hidden_attention,
            filter.hidden_errors,
            filter.hidden_warnings
        ),
        (4, 1, 1, 0)
    );
}
