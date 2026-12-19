//! How the editor reached this host during this refresh (specification 25 §5.2).
//! This is independent of PLC execution, field I/O, and traffic between programs.

use std::collections::BTreeSet;

use serde::Serialize;
use trust_runtime_client::ControlEndpoint;

use super::{address, Computer, FleetHostView, Host, HostOrigin, RuntimeOrigin, Tone};
use crate::view::types::Row;

/// The editor's control paths to one host, summarized for its wire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ControlRoute {
    /// The local computer's actual frame ID.
    pub from: String,
    /// The observed transports, never the assumed physical network.
    pub label: String,
    /// Whether all, some or none of the control addresses responded successfully.
    pub state: String,
    /// The tone of the wire and its label.
    pub tone: Tone,
    /// Only a route that answered in full is solid.
    pub established: bool,
}

fn transport(endpoint: &str, computer: Option<&Computer>) -> Option<&'static str> {
    let forwarded = computer.is_some_and(|computer| {
        computer.endpoints.iter().any(|bound| bound == endpoint)
            && address::endpoint_host(endpoint).is_some_and(|name| address::is_loopback(&name))
    });
    Some(match ControlEndpoint::parse(endpoint)? {
        ControlEndpoint::Tcp(_) if forwarded => "Forwarded TCP",
        ControlEndpoint::Tls(_) if forwarded => "Forwarded TLS",
        ControlEndpoint::Tcp(_) => "TCP",
        ControlEndpoint::Tls(_) => "TLS",
        ControlEndpoint::Serial(port) => {
            if ["/dev/ttyACM", "/dev/ttyUSB"].into_iter().any(|prefix| {
                port.strip_prefix(prefix)
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
            }) {
                "USB serial"
            } else {
                "Serial"
            }
        }
        #[cfg(unix)]
        ControlEndpoint::Unix(_) => return None,
    })
}

pub(super) fn describe(view: &mut FleetHostView, host: &Host, local: &str, computers: &[Computer]) {
    let computer = computers.iter().find(|saved| saved.id() == host.id);
    let mut transports = BTreeSet::new();
    let mut targets = BTreeSet::new();
    let mut online = 0;
    let mut refused = false;
    for runtime in host.all_runtimes() {
        if !matches!(
            runtime.origin,
            RuntimeOrigin::Answered | RuntimeOrigin::Unreachable | RuntimeOrigin::AuthFailed(_)
        ) || runtime.managed.is_some()
        {
            continue;
        }
        let Some(endpoint) = runtime.control_endpoint.as_deref() else {
            continue;
        };
        let Some(label) = transport(endpoint, computer) else {
            continue;
        };
        if !targets.insert(endpoint) {
            continue;
        }
        transports.insert(label);
        online += usize::from(runtime.origin == RuntimeOrigin::Answered);
        refused |= matches!(runtime.origin, RuntimeOrigin::AuthFailed(_));
    }
    let count = targets.len();
    if count == 0 {
        return;
    }
    let label = transports.into_iter().collect::<Vec<_>>().join(" + ");
    let (state, tone) = if online == count {
        ("Connected".to_owned(), Tone::Ok)
    } else if online > 0 {
        (format!("{online} of {count} online"), Tone::Warning)
    } else if refused {
        ("Authentication failed".to_owned(), Tone::Error)
    } else {
        ("Offline".to_owned(), Tone::Warning)
    };
    if host.origin == HostOrigin::Unanswered
        && targets.iter().any(|target| target.starts_with("serial://"))
    {
        "Controller".clone_into(&mut view.kind_label);
    }
    if count > 1 || label != "TCP" {
        view.summary.push(Row {
            label: "Control".to_owned(),
            value: format!("{label} · {state}"),
            tone: Some(tone),
            copy: None,
            wide: false,
        });
    }
    view.control_route = Some(ControlRoute {
        from: local.to_owned(),
        label,
        state,
        tone,
        established: online == count,
    });
}
