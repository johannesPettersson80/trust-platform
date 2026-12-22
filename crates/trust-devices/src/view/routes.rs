//! How this computer controls another one (specification 25 §5.2): what carries the control
//! connection and whether the runtimes there answer. It says nothing of the traffic between the
//! programs, which has lines of its own, and nothing of the cable, which nobody asked.

use std::collections::BTreeSet;

use trust_runtime_client::ControlEndpoint;

use super::types::{ArrowAt, Pill, Route, Tone, Wire};
use crate::address;
use crate::inputs::Facts;
use crate::texts::{computers as texts, graph, states};
use crate::topology::{Host, RuntimeOrigin};

/// The line to `host`, whose card says `reachability`; none to a computer on which no runtime has
/// been asked, as an address alone proves no connection.
pub(crate) fn to(host: &Host, reachability: &Pill, facts: &Facts) -> Option<Route> {
    let mut transports: Vec<&'static str> = Vec::new();
    let mut asked = BTreeSet::new();
    let mut answering = 0;
    let mut connected = false;
    let mut secure = true;
    for runtime in host.all_runtimes() {
        if !matches!(
            runtime.origin,
            RuntimeOrigin::Answered
                | RuntimeOrigin::Unreachable
                | RuntimeOrigin::AuthFailed(_)
                | RuntimeOrigin::UnknownCertificate(_)
        ) {
            continue;
        }
        let Some(endpoint) = runtime.control_endpoint.as_deref().map(str::trim) else {
            continue;
        };
        let Some(transport) = transport(endpoint) else {
            continue;
        };
        if !asked.insert(endpoint) {
            continue;
        }
        if !transports.contains(&transport) {
            transports.push(transport);
        }
        secure &= endpoint.starts_with("tls://");
        answering += usize::from(runtime.origin == RuntimeOrigin::Answered);
        connected |= facts.connected.as_deref() == Some(endpoint);
    }
    if asked.is_empty() {
        return None;
    }
    let everyone = answering == asked.len();
    let (word, tone) = if connected {
        (states::CONNECTED.to_owned(), Tone::Ok)
    } else if everyone {
        (graph::REACHABLE.to_owned(), Tone::Ok)
    } else if answering > 0 {
        (texts::some_answer(answering, asked.len()), Tone::Warning)
    } else {
        (reachability.word.clone(), reachability.tone)
    };
    Some(Route {
        label: transports.join(", "),
        word,
        wire: Wire {
            proven: everyone,
            live: connected,
            tone,
            arrow: ArrowAt::None,
            secure,
        },
    })
}

/// What carries the control connection to `endpoint`; none for a socket of this computer.
fn transport(endpoint: &str) -> Option<&'static str> {
    // A port of this computer that leads to a runtime of another one.
    let forwarded = address::on_this_computer(endpoint);
    Some(match ControlEndpoint::parse(endpoint)? {
        ControlEndpoint::Tls(_) if forwarded => texts::FORWARDED_TLS,
        ControlEndpoint::Tls(_) => "TLS",
        ControlEndpoint::Tcp(_) if forwarded => texts::FORWARDED_TCP,
        ControlEndpoint::Tcp(_) => "TCP",
        ControlEndpoint::Serial(_) => texts::USB_SERIAL,
        #[cfg(unix)]
        ControlEndpoint::Unix(_) => return None,
    })
}
