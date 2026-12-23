//! What carries the control connection to another computer (specification 25 §5.2): whether it is
//! encrypted, or a USB cable. It says nothing of the traffic between the programs, which has lines of
//! its own.

use trust_runtime_client::ControlEndpoint;

use crate::address;
use crate::texts::computers as texts;
use crate::topology::{Host, RuntimeOrigin};

/// What carries the control connections to the runtimes of `host`; `None` where no runtime has been
/// asked, as an address alone proves no connection.
pub(crate) fn carried_by(host: &Host) -> Option<String> {
    let mut carriers: Vec<&'static str> = Vec::new();
    let asked = host.all_runtimes().filter(|runtime| {
        matches!(
            runtime.origin,
            RuntimeOrigin::Answered
                | RuntimeOrigin::Unreachable
                | RuntimeOrigin::AuthFailed(_)
                | RuntimeOrigin::UnknownCertificate(_)
        )
    });
    for endpoint in asked.filter_map(|runtime| runtime.control_endpoint.as_deref()) {
        if let Some(carrier) = carrier(endpoint.trim()) {
            if !carriers.contains(&carrier) {
                carriers.push(carrier);
            }
        }
    }
    (!carriers.is_empty()).then(|| carriers.join(", "))
}

/// What carries the control connection to `endpoint`; none for a socket of this computer.
fn carrier(endpoint: &str) -> Option<&'static str> {
    // A port of this computer that leads to a runtime of another one.
    let forwarded = address::on_this_computer(endpoint);
    Some(match ControlEndpoint::parse(endpoint)? {
        ControlEndpoint::Tls(_) if forwarded => texts::FORWARDED_TLS,
        ControlEndpoint::Tls(_) => texts::TLS,
        ControlEndpoint::Tcp(_) if forwarded => texts::FORWARDED_TCP,
        ControlEndpoint::Tcp(_) => texts::TCP,
        ControlEndpoint::Serial(_) => texts::USB_SERIAL,
        #[cfg(unix)]
        ControlEndpoint::Unix(_) => return None,
    })
}
