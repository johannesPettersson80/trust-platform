//! What stands at an address that the user typed (specification 25 §5.2, specification 11, 6.8.0b).
//!
//! An address without a scheme names a machine, and the user need not know which connection it
//! serves: a chip and a runtime on this computer serve `tcp://`, a runtime on another computer
//! serves `tls://`. The panel finds out. It asks over `tcp://` without the token first, so that a
//! token never crosses a network in plain text unless the runtime there has asked for it so.

use std::time::Duration;

use trust_runtime_client::{probe, ProbeTimeouts, TargetProbe};

use super::runtimes::normalize_endpoint;
use crate::address;

/// How long the panel waits for a machine that the user just named: longer than for the ones that
/// it asks again and again, as a refusal here costs the user a second look at a right address.
const WAITS: ProbeTimeouts = ProbeTimeouts {
    connect: Duration::from_millis(1_500),
    status: Duration::from_millis(3_000),
};

/// The control endpoint that an address stands for, and what answered there.
#[derive(Debug)]
pub(super) struct Reached {
    pub(super) endpoint: String,
    pub(super) probe: TargetProbe,
}

/// The port of a control connection on a chip, and on a computer where truST was installed over SSH
/// (specification 34, PORT-06 and TARGET-11).
const PORT: u16 = 9901;

/// Whether `typed` is only a machine's name or IPv4 address, without a port.
pub(super) fn only_a_host(typed: &str) -> bool {
    let typed = typed.trim();
    !typed.is_empty() && !typed.contains(|ch: char| ch == ':' || ch == '/' || ch.is_whitespace())
}

/// `typed` with the usual port when it is [`only_a_host`].
fn with_port(typed: &str) -> String {
    let typed = typed.trim();
    if only_a_host(typed) {
        format!("{typed}:{PORT}")
    } else {
        typed.to_owned()
    }
}

/// Asks what stands at `typed`; `None` when it is no address.
pub(super) fn reach(typed: &str, token: Option<&str>) -> Option<Reached> {
    let typed = &with_port(typed);
    let endpoint = normalize_endpoint(typed)?;
    let ask = |endpoint: String, token: Option<&str>| Reached {
        probe: probe(&endpoint, true, token, WAITS),
        endpoint,
    };
    let Some(other_computer) = without_scheme(typed, &endpoint) else {
        return Some(ask(endpoint, token));
    };
    let plain = ask(endpoint, None);
    match plain.probe {
        TargetProbe::AuthFailed(_) if token.is_some() => Some(ask(plain.endpoint, token)),
        TargetProbe::Reachable(_) | TargetProbe::AuthFailed(_) => Some(plain),
        _ => Some(ask(format!("tls://{other_computer}"), token)),
    }
}

/// The endpoint that `typed` stands for while nothing answers there.
pub(super) fn expected(typed: &str) -> Option<String> {
    let typed = &with_port(typed);
    let endpoint = normalize_endpoint(typed)?;
    Some(match without_scheme(typed, &endpoint) {
        Some(other_computer) => format!("tls://{other_computer}"),
        None => endpoint,
    })
}

/// The endpoint of `known` that `typed` names, whatever connection it turned out to serve.
pub(super) fn shown_already<'a>(typed: &str, known: &'a [String]) -> Option<&'a String> {
    let typed = &with_port(typed);
    let endpoint = normalize_endpoint(typed)?;
    let encrypted = without_scheme(typed, &endpoint).map(|address| format!("tls://{address}"));
    known
        .iter()
        .find(|known| **known == endpoint || Some(*known) == encrypted.as_ref())
}

/// `host:port` of another computer, when `typed` names no scheme; `endpoint` is what it reads as.
fn without_scheme<'a>(typed: &'a str, endpoint: &str) -> Option<&'a str> {
    let other = address::endpoint_host(endpoint).is_some_and(|host| !address::is_loopback(&host));
    (!typed.contains("://") && other).then_some(typed)
}

#[cfg(test)]
mod tests {
    use super::expected;

    /// Specification 11, 6.8.0b: only a loopback address is served over `tcp://` by a runtime on a
    /// computer, and an address that names its scheme keeps it. Catches the dead end of an address
    /// that is saved as `tcp://` for a runtime that only ever serves `tls://`.
    #[test]
    fn an_address_of_another_computer_stands_for_its_encrypted_endpoint() {
        for (typed, endpoint) in [
            ("192.168.50.22:9901", "tls://192.168.50.22:9901"),
            (" press.local:9901 ", "tls://press.local:9901"),
            ("127.0.0.1:9901", "tcp://127.0.0.1:9901"),
            ("localhost:9901", "tcp://localhost:9901"),
            ("tcp://192.168.50.22:9901", "tcp://192.168.50.22:9901"),
            ("tls://192.168.50.22:9901", "tls://192.168.50.22:9901"),
            ("192.168.50.22", "tls://192.168.50.22:9901"),
            ("localhost", "tcp://localhost:9901"),
        ] {
            assert_eq!(expected(typed).as_deref(), Some(endpoint), "{typed}");
        }
        for typed in ["", "  ", "press line:9901", "192.168.50.22:port", "fe80::1"] {
            assert_eq!(expected(typed), None, "{typed}");
        }
    }
}
