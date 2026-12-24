//! Addresses as the panel shows them: a control endpoint as host and port, never a local socket's
//! path (specification 25 §5.1 and §5.6); the address that names another computer; and the
//! subnet that groups computers into networks (decision O29).

use std::net::{IpAddr, Ipv4Addr};

use crate::topology::Host;

/// The host and port of a control endpoint, without its `tcp://` scheme. A local socket has no
/// address to show, and its path is never shown.
pub(crate) fn host_and_port(endpoint: &str) -> Option<String> {
    let endpoint = endpoint.trim();
    if endpoint.is_empty() || endpoint.starts_with("unix://") {
        return None;
    }
    let address = endpoint
        .split_once("://")
        .map_or(endpoint, |(_, rest)| rest)
        .trim_end_matches('/');
    (!address.is_empty()).then(|| address.to_owned())
}

/// An address as a card has room for it: `10.0.0.5:4840` for `opc.tcp://10.0.0.5:4840/`.
pub(crate) fn without_scheme(address: &str) -> &str {
    let address = address.trim();
    address
        .split_once("://")
        .map_or(address, |(_, rest)| rest)
        .trim_end_matches('/')
}

/// The address of a mesh locator: `10.0.0.5:7447` for `tcp/10.0.0.5:7447`.
pub(crate) fn of_locator(locator: &str) -> &str {
    let locator = locator.trim();
    match locator.split_once('/') {
        Some(("tcp" | "tls" | "udp" | "quic" | "ws", address)) => address,
        _ => without_scheme(locator),
    }
}

/// An endpoint as the user would type it: a network address without its scheme, a serial port whole.
/// `None` for a local socket, which nobody types.
pub(crate) fn typed(endpoint: &str) -> Option<String> {
    let endpoint = endpoint.trim();
    if endpoint.starts_with("serial://") || endpoint.starts_with("usb://") {
        return Some(endpoint.to_owned());
    }
    host_and_port(endpoint)
}

/// Whether the endpoint is a local control socket.
pub(crate) fn is_local_socket(endpoint: &str) -> bool {
    endpoint.trim().starts_with("unix://")
}

/// The host of a control endpoint: `localhost` for a local socket.
pub(crate) fn endpoint_host(endpoint: &str) -> Option<String> {
    if is_local_socket(endpoint) {
        return Some("localhost".to_owned());
    }
    let address = host_and_port(endpoint)?;
    if let Some(bracketed) = address.strip_prefix('[') {
        return bracketed
            .split_once(']')
            .map(|(host, _)| host.to_owned())
            .filter(|host| !host.is_empty());
    }
    if address.parse::<IpAddr>().is_ok() {
        return Some(address);
    }
    let host = address
        .rsplit_once(':')
        .map_or(address.as_str(), |(host, _)| host);
    (!host.is_empty()).then(|| host.to_owned())
}

/// The computer at `address` as SSH takes it, before `:<port>`: an IPv6 address in brackets.
pub(crate) fn for_ssh(address: &str) -> String {
    match address.parse::<std::net::Ipv6Addr>() {
        Ok(address) => format!("[{address}]"),
        Err(_) => address.to_owned(),
    }
}

/// Whether an address names this computer only: `localhost`, a loopback address or the
/// unspecified address.
pub(crate) fn is_loopback(address: &str) -> bool {
    let address = address.trim().trim_start_matches('[').trim_end_matches(']');
    address.eq_ignore_ascii_case("localhost")
        || address
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified())
}

/// Whether a control endpoint is on this computer.
pub(crate) fn on_this_computer(endpoint: &str) -> bool {
    endpoint_host(endpoint).is_some_and(|host| is_loopback(&host))
}

/// Whether two control endpoints are the same one of this computer: the same local socket, or the same port
/// under two names of this computer, as `tls://0.0.0.0:9901` and `tls://127.0.0.1:9901`.
pub(crate) fn same_here(one: &str, other: &str) -> bool {
    let port = |endpoint: &str| Some(host_and_port(endpoint)?.rsplit_once(':')?.1.to_owned());
    one.trim() == other.trim()
        || (on_this_computer(one)
            && on_this_computer(other)
            && port(one).is_some_and(|one| port(other) == Some(one)))
}

/// The first address of a computer that is not a loopback address: one it reports, else the host
/// of one of its runtimes' control endpoints.
pub(crate) fn remote_address(host: &Host) -> Option<String> {
    host.ips
        .iter()
        .map(|ip| ip.trim().to_owned())
        .find(|ip| !ip.is_empty() && !is_loopback(ip))
        .or_else(|| {
            host.all_runtimes()
                .filter_map(|runtime| runtime.control_endpoint.as_deref())
                .filter_map(endpoint_host)
                .find(|address| !is_loopback(address))
        })
        .or_else(|| host.kept.as_ref().map(|kept| kept.address.clone()))
}

/// Where the user reaches the computer: the address that it was put on the canvas with, else the one
/// of its runtimes' endpoints, else one that it reports itself, which can be on a network that
/// nobody else sees.
pub(crate) fn reached_at(host: &Host) -> Option<String> {
    let kept = host.kept.as_ref().map(|kept| kept.address.clone());
    kept.or_else(|| {
        host.all_runtimes()
            .filter_map(|runtime| runtime.control_endpoint.as_deref())
            .filter_map(endpoint_host)
            .find(|address| !is_loopback(address))
    })
    .or_else(|| remote_address(host))
}

/// The IPv4 subnet of a computer, from the address that the user put it on the canvas with, else its
/// first IPv4 address that is not a loopback address, with the prefix its runtime reports or else `/24` (decision O29). No runtime reports its
/// prefix yet, so the prefix is `/24`.
pub(crate) fn subnet(host: &Host) -> Option<String> {
    let reported = host.ips.iter().map(|ip| ip.trim().to_owned());
    let endpoints = host
        .all_runtimes()
        .filter_map(|runtime| runtime.control_endpoint.as_deref())
        .filter_map(endpoint_host);
    let kept = host.kept.iter().map(|kept| kept.host().to_owned());
    kept.chain(reported)
        .chain(endpoints)
        .filter_map(|address| address.parse::<Ipv4Addr>().ok())
        .find(|ip| !ip.is_loopback() && !ip.is_unspecified())
        .map(|ip| {
            let [a, b, c, _] = ip.octets();
            format!("{a}.{b}.{c}.0/24")
        })
}
