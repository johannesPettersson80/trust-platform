//! Specification 39, §21.5 item 3: the value streams take the HMI's cross-site check first. A
//! request whose `Origin` is not the runtime's own is refused with 403 before the upgrade, whatever
//! it names; the runtime's own page and a program, which sends no `Origin`, open the stream.
//! Browsers let any page open a websocket to any address, so the check is what keeps another
//! site's page from reading the stream (checklist G424). Every request here comes from loopback
//! and names the runtime by its address, which `local` authentication admits, so a refusal can
//! only be the check's.

use super::*;
use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;

/// Opens the value stream with `origin` as its `Origin`, as a browser sends it for a page of that
/// origin, or with none, or returns the HTTP status that refused it.
fn open_stream_from(
    base: &str,
    query: &str,
    origin: Option<&str>,
) -> Result<WebSocket<TcpStream>, u16> {
    let address = base.trim_start_matches("http://");
    let stream = TcpStream::connect(address).expect("connect to the web server");
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .expect("a read timeout");
    let mut request = format!("ws://{address}/ws/hmi{query}")
        .into_client_request()
        .expect("a websocket request");
    if let Some(origin) = origin {
        request.headers_mut().insert(
            "Origin",
            HeaderValue::from_str(origin).expect("an ASCII origin"),
        );
    }
    match tungstenite::client(request, stream) {
        Ok((socket, _)) => Ok(socket),
        Err(tungstenite::HandshakeError::Failure(tungstenite::Error::Http(response))) => {
            Err(response.status().as_u16())
        }
        Err(error) => panic!("the stream handshake failed: {error}"),
    }
}

/// Another site's page is refused with 403: for a page that exists and for one that does not, so
/// that it learns nothing of the pages either; for a popup and a faceplate; for a sandboxed page,
/// whose `Origin` is `null`; and for a page served by another port of the same computer, which is
/// another site. Catches a stream that upgrades whatever the `Origin`, as it did (G424).
#[test]
fn another_sites_page_cannot_open_the_value_stream() {
    let root = hmi_project("stream-foreign-origin");
    let running = start(&root, WebAuthMode::Local, None);
    let port: u16 = running
        .base
        .rsplit(':')
        .next()
        .and_then(|port| port.parse().ok())
        .expect("the server's port");
    let other_port = format!("http://127.0.0.1:{}", port.wrapping_add(1).max(1));
    let refusals: Vec<_> = [
        ("?page=overview", "http://attacker.example"),
        ("?page=no-such-page", "http://attacker.example"),
        ("?popup=details", "http://attacker.example"),
        ("?faceplate=overview/p101", "http://attacker.example"),
        ("?page=overview", "null"),
        ("?page=overview", other_port.as_str()),
    ]
    .into_iter()
    .map(|(query, origin)| {
        let status = open_stream_from(&running.base, query, Some(origin)).err();
        (query, origin, status)
    })
    .collect();
    for (query, origin, status) in refusals {
        assert_eq!(status, Some(403), "{query} from {origin}");
    }
}

/// The runtime's own page, whose `Origin` is the runtime's address, and a program, which sends no
/// `Origin`, open the stream and receive its first message, the update period (§5.3 item 2).
/// Catches a check that refuses the display's own page or the extension host's bridge.
#[test]
fn the_runtimes_own_page_and_a_program_open_the_value_stream() {
    let root = hmi_project("stream-own-origin");
    let running = start(&root, WebAuthMode::Local, None);
    for origin in [Some(running.base.as_str()), None] {
        let mut socket = open_stream_from(&running.base, "?page=overview", origin)
            .unwrap_or_else(|status| panic!("{origin:?}: refused with {status}"));
        assert_eq!(
            next_message(&mut socket),
            json!({ "period_ms": 250, "stale_ms": 750 }),
            "{origin:?}"
        );
    }
}

/// The check comes first: in `token` mode another site's page without the token is refused with
/// 403, while a program without the token gets authentication's 401, so the page learns nothing
/// of the runtime's authentication. Catches a check placed after authentication.
#[test]
fn another_sites_page_is_refused_before_authentication() {
    let root = hmi_project("stream-foreign-origin-token");
    let running = start(&root, WebAuthMode::Token, Some("stream-token"));
    let foreign = open_stream_from(
        &running.base,
        "?page=overview",
        Some("http://attacker.example"),
    )
    .err();
    let program = open_stream_from(&running.base, "?page=overview", None).err();
    assert_eq!((foreign, program), (Some(403), Some(401)));
}
