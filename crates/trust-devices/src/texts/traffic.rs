//! The words of a socket block's connection (specification 25 §5.13; specification 49 §8): what
//! happened to it between its bytes, and the steps of its test.

use serde_json::Value;
use trust_runtime::runtime_core::sockets::history::time;

use super::story;

/// The answer to the test of a client whose connection is open.
pub const WORKS: &str = "The connection works.";
/// The program ended the connection, or was stopped.
const CLOSED_BY_THE_PROGRAM: &str = "Closed by the program";
/// An attempt failed, and nobody says why.
const DID_NOT_CONNECT: &str = "It did not connect";

/// What a socket block opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Socket {
    /// A connection to a server.
    Client,
    /// A port that clients connect to.
    Server,
    /// A UDP socket.
    Udp,
}

impl Socket {
    /// What the block opens whose link is `link`, such as `tcp_server:Main.Hmi.Server`.
    #[must_use]
    pub fn of(link: &str) -> Self {
        match link.split(':').next() {
            Some("tcp_server") => Self::Server,
            Some("udp") => Self::Udp,
            _ => Self::Client,
        }
    }
}

/// What happened to the connection, from the members of the runtime's `event` (specification 49 §8
/// item 2).
#[must_use]
pub fn happened(socket: Socket, event: &Value) -> String {
    let text = |member: &str| {
        event
            .get(member)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
    };
    let number = |member: &str| event.get(member).and_then(Value::as_u64);
    // Less than a second says nothing to anybody.
    let after = |member: &str| match number(member) {
        Some(ms) if ms >= 1_000 => format!(" after {}", time(ms)),
        _ => String::new(),
    };
    let kind = text("event").unwrap_or_default();
    let peer = text("peer").unwrap_or("the other side");
    let why = text("text").and_then(story::sentence);
    let said = match (kind, socket) {
        ("connected", Socket::Client) => format!("Connected to {peer}{}", after("down_ms")),
        ("connected", Socket::Server) => format!("{peer} connected"),
        ("connected", Socket::Udp) | ("listening", _) => format!("Listens on {peer}"),
        ("closed", _) => format!(
            "{}{}",
            why.unwrap_or_else(|| CLOSED_BY_THE_PROGRAM.to_owned()),
            after("open_ms")
        ),
        ("failed", _) => why.unwrap_or_else(|| DID_NOT_CONNECT.to_owned()),
        ("turned_away", Socket::Udp) => {
            format!("A message from {peer} was dropped: the project does not allow it")
        }
        ("turned_away", _) => format!("{peer} was turned away: no connection was free"),
        (other, _) => why
            .or_else(|| story::sentence(&other.replace('_', " ")))
            .unwrap_or_default(),
    };
    match number("repeats") {
        Some(count) if count > 1 => format!("{said} ({count} times)"),
        _ => said,
    }
}

/// A step of the test in a few words, and the fact that belongs to it: an address, or how long the
/// port took to answer. `result` is what the runtime says about the step (specification 49 §8 item 4).
#[must_use]
pub fn step(
    socket: Socket,
    name: &str,
    ok: bool,
    result: &str,
    milliseconds: u64,
) -> (String, String) {
    // One address is a fact; the list of several is a text to study.
    let behind = |sign: &str| match result.split_once(sign) {
        Some((_, fact)) if ok && !fact.contains(';') => fact.to_owned(),
        _ => String::new(),
    };
    let (said, fact) = match (name, ok) {
        ("name", true) => ("Name found", behind(" resolves to ")),
        ("name", false) => ("Name not found", String::new()),
        ("list", true) => ("Allowed by the project", String::new()),
        ("list", false) => ("Not allowed by the project", String::new()),
        ("route", true) => {
            let from = behind(" from ");
            let fact = if from.is_empty() {
                from
            } else {
                format!("from {from}")
            };
            ("Network reachable", fact)
        }
        ("route", false) => ("Network not reachable", String::new()),
        ("port", true) => ("Port open", took(milliseconds)),
        ("port", false) => ("Port not open", String::new()),
        ("connection", true) if result.starts_with("waiting for a client") => {
            ("Waiting for a client", String::new())
        }
        ("connection", true) if socket == Socket::Udp => ("Socket open", String::new()),
        ("connection", false) if socket == Socket::Udp => ("Socket not open", String::new()),
        ("connection", true) => ("Connected", String::new()),
        ("connection", false) => ("Not connected", String::new()),
        // A step that a newer runtime takes says itself what it found.
        (_, _) => (result, took(milliseconds)),
    };
    (said.to_owned(), fact)
}

fn took(milliseconds: u64) -> String {
    match milliseconds {
        0 => String::new(),
        milliseconds => super::graph::milliseconds(&milliseconds.to_string()),
    }
}

/// The runtime's `cause` of what the test found, without the number that the operating system gives an
/// error.
#[must_use]
pub fn cause(cause: &str) -> String {
    format!("{}.", story::reason_of(cause))
}

#[cfg(test)]
mod tests {
    use super::{cause, happened, step, Socket};
    use serde_json::{json, Value};

    /// Specification 49 §8 item 2 gives the events, their members and the words of their `text`; its
    /// §9 gives a time in its two largest units: 8,013 s are 2 h 13 min 33 s, 725 s are 12 min 5 s.
    /// Catches the raw members shown to a person, the number of an operating system, a client that a
    /// server serves described as if the program had called it, and a repeated event told as one.
    #[test]
    fn every_event_is_said_in_words() {
        let client = "10.0.0.5:44818";
        let cases: [(Socket, Value, &str); 13] = [
            (
                Socket::Client,
                json!({ "event": "connected", "local": "10.0.0.2:50312", "peer": client }),
                "Connected to 10.0.0.5:44818",
            ),
            (
                Socket::Client,
                json!({ "event": "connected", "peer": client, "attempts": 37, "down_ms": 725_000 }),
                "Connected to 10.0.0.5:44818 after 12 min 5 s",
            ),
            (
                Socket::Client,
                json!({ "event": "closed", "peer": client, "error": "PeerSilent",
                    "text": "10.0.0.5:44818 (EtherNet/IP) answered nothing for 45 s (os error 110)",
                    "open_ms": 8_013_000, "bytes_in": 1_200_512, "bytes_out": 380_226 }),
                "10.0.0.5:44818 (EtherNet/IP) answered nothing for 45 s after 2 h 13 min",
            ),
            (
                Socket::Client,
                json!({ "event": "closed", "peer": client, "error": "ClosedByPeer",
                    "text": "closed by 10.0.0.5:44818 (EtherNet/IP)", "open_ms": 999 }),
                "Closed by 10.0.0.5:44818 (EtherNet/IP)",
            ),
            (
                Socket::Client,
                json!({ "event": "closed", "peer": client, "error": "None", "open_ms": 45_000 }),
                "Closed by the program after 45 s",
            ),
            (
                Socket::Client,
                json!({ "event": "failed", "peer": client, "error": "Refused", "attempts": 1,
                    "text": "connection refused by 10.0.0.5:44818 (EtherNet/IP) (os error 111)" }),
                "Connection refused by 10.0.0.5:44818 (EtherNet/IP)",
            ),
            (
                Socket::Client,
                json!({ "event": "failed", "peer": client }),
                "It did not connect",
            ),
            (
                Socket::Server,
                json!({ "event": "listening", "peer": "every interface, port 2000" }),
                "Listens on every interface, port 2000",
            ),
            (
                Socket::Server,
                json!({ "event": "connected", "local": "10.0.0.2:2000", "peer": "10.0.0.9:51234" }),
                "10.0.0.9:51234 connected",
            ),
            (
                Socket::Server,
                json!({ "event": "turned_away", "peer": "10.0.0.8:40022", "repeats": 12 }),
                "10.0.0.8:40022 was turned away: no connection was free (12 times)",
            ),
            (
                Socket::Udp,
                json!({ "event": "connected", "local": "0.0.0.0:5005", "peer": "every interface, port 5005" }),
                "Listens on every interface, port 5005",
            ),
            (
                Socket::Udp,
                json!({ "event": "turned_away", "peer": "10.0.0.8:5005" }),
                "A message from 10.0.0.8:5005 was dropped: the project does not allow it",
            ),
            (
                Socket::Client,
                json!({ "event": "key_changed" }),
                "Key changed",
            ),
        ];
        for (socket, event, words) in cases {
            assert_eq!(happened(socket, &event), words, "{event}");
        }
    }

    /// The results are those of specification 49 §8 item 4. Catches a step shown in the runtime's own
    /// words, a time of 0 ms, a fact beside a step that failed, and a server or a UDP socket said to be
    /// connected.
    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "one assertion for each step that a runtime reports"
    )]
    fn a_step_is_a_few_words_and_a_fact() {
        let words = |socket, name, ok, result, ms| {
            let (said, fact) = step(socket, name, ok, result, ms);
            [said, fact]
        };
        let client = Socket::Client;
        assert_eq!(
            words(client, "name", true, "scale.local resolves to 10.0.1.7", 3),
            ["Name found", "10.0.1.7"]
        );
        assert_eq!(
            words(
                client,
                "name",
                false,
                "cannot resolve scale.local: no IPv4 address",
                3
            ),
            ["Name not found", ""]
        );
        assert_eq!(
            words(client, "list", true, "allowed by \"10.0.1.7:4001\"", 0),
            ["Allowed by the project", ""]
        );
        assert_eq!(
            words(client, "route", true, "10.0.1.7 from 10.0.1.2", 0),
            ["Network reachable", "from 10.0.1.2"]
        );
        assert_eq!(
            words(
                client,
                "route",
                true,
                "10.0.1.7 from 10.0.1.2; 10.0.2.7 from 10.0.2.2",
                0
            ),
            ["Network reachable", ""]
        );
        assert_eq!(
            words(
                client,
                "port",
                true,
                "10.0.1.7:4001 accepted the test connection",
                2
            ),
            ["Port open", "2 ms"]
        );
        assert_eq!(
            words(
                client,
                "port",
                true,
                "not tested: the block's connection to 10.0.1.7:4001 is open",
                0
            ),
            ["Port open", ""]
        );
        assert_eq!(
            words(
                client,
                "port",
                false,
                "connection refused by 10.0.1.7:4001 (os error 111)",
                1
            ),
            ["Port not open", ""]
        );
        assert_eq!(
            words(
                client,
                "connection",
                true,
                "open since 2026-12-13T10:15:42.123456Z to 10.0.1.7:4001",
                0
            ),
            ["Connected", ""]
        );
        assert_eq!(
            words(
                Socket::Server,
                "connection",
                true,
                "waiting for a client; 3 connections",
                0
            ),
            ["Waiting for a client", ""]
        );
        assert_eq!(
            words(
                Socket::Udp,
                "connection",
                true,
                "open since 2026-12-13T10:15:42.123456Z",
                0
            ),
            ["Socket open", ""]
        );
        assert_eq!(
            words(
                client,
                "connection",
                false,
                "the program stopped; 1 connection",
                0
            ),
            ["Not connected", ""]
        );
        assert_eq!(
            words(client, "handshake", true, "the certificate is trusted", 4),
            ["the certificate is trusted", "4 ms"]
        );
    }

    /// Catches the number of an operating system in the sentence, and one without its full stop.
    #[test]
    fn the_cause_is_a_sentence_without_a_number_of_the_system() {
        assert_eq!(
            cause("10.0.0.5 cannot be reached: no route to 10.0.0.5 (os error 113)."),
            "10.0.0.5 cannot be reached: no route to 10.0.0.5."
        );
        assert_eq!(cause("The program is stopped."), "The program is stopped.");
    }

    /// The names of links are those of specification 49 §9.
    #[test]
    fn a_link_names_what_it_opens() {
        assert_eq!(Socket::of("tcp:Main.Scale"), Socket::Client);
        assert_eq!(Socket::of("tcp_server:Main.Hmi.Server"), Socket::Server);
        assert_eq!(Socket::of("udp:Main.Tank.Asker"), Socket::Udp);
    }
}
