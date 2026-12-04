//! The web origin of another runtime, which this runtime sends a request to (specification 11,
//! runtime discovery).

/// The web origin that `url` names: `http://` or `https://`, a host and an optional port, with at
/// most one terminal slash, which the origin leaves out. The host is a name of ASCII letters,
/// digits, `-`, `.` and `_`, an IPv4 address, or an IPv6 address in brackets; the port is a
/// decimal number up to 65535. Anything else, a path, a query, a fragment or user-info included, is
/// `None`, so that a request to `<origin>/api/control` reaches that runtime's control route and no
/// other (checklist G427).
pub(super) fn runtime_web_origin(url: &str) -> Option<String> {
    let url = url.trim();
    let (scheme, rest) = url.split_once("://")?;
    if !matches!(scheme, "http" | "https") {
        return None;
    }
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    let port = match authority.strip_prefix('[') {
        Some(bracketed) => {
            let (address, after) = bracketed.split_once(']')?;
            address.parse::<std::net::Ipv6Addr>().ok()?;
            match after {
                "" => None,
                _ => Some(after.strip_prefix(':')?),
            }
        }
        None => {
            let (host, port) = match authority.split_once(':') {
                Some((host, port)) => (host, Some(port)),
                None => (authority, None),
            };
            let name_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_');
            if host.is_empty() || !host.chars().all(name_char) {
                return None;
            }
            port
        }
    };
    if let Some(port) = port {
        let decimal = !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit());
        if !decimal || port.parse::<u16>().is_err() {
            return None;
        }
    }
    Some(format!("{scheme}://{authority}"))
}

#[cfg(test)]
#[path = "runtime_web_origin/contract_tests.rs"]
mod contract_tests;
