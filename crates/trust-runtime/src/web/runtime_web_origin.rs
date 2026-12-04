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

/// The address that a user typed as `url` and `port`: a `url` with a scheme or with its own port as
/// it is, an IPv6 address without brackets put in brackets, and `port` added to a `url` without a
/// port when it is given (specification 11, runtime discovery). Whether the result names a runtime
/// is decided by the origin rule, as for any target.
pub(super) fn typed_runtime_address(url: &str, port: &str) -> String {
    let url = url.trim();
    let port = port.trim();
    if url.contains("://") {
        return url.to_owned();
    }
    let host = if url.matches(':').count() >= 2 && !url.contains(['[', ']']) {
        format!("[{url}]")
    } else {
        url.to_owned()
    };
    let names_a_port = match host.strip_prefix('[') {
        Some(bracketed) => !bracketed.ends_with(']'),
        None => host.contains(':'),
    };
    if names_a_port || port.is_empty() {
        host
    } else {
        format!("{host}:{port}")
    }
}

/// The web origin of this runtime that the typed `address` names, when it names this runtime as a
/// request reached it: `https` when this runtime's web interface serves TLS and `http` otherwise,
/// with the request's `Host` (specification 11, runtime discovery). An address with a scheme names
/// it when its origin is that one, compared as a browser compares origins: without case, an IPv6
/// address in its shortest form, and a port of 80 for `http` or 443 for `https` counting as none.
/// An address without a scheme names it when its host and port are that origin's, compared alike,
/// and its origin is then this runtime's scheme with the address.
pub(super) fn own_origin(address: &str, tls: bool, host: Option<&str>) -> Option<String> {
    let scheme = if tls { "https" } else { "http" };
    let own = comparable_origin(&format!("{scheme}://{}", host?.trim()))?;
    let origin = if address.contains("://") {
        runtime_web_origin(address)?
    } else {
        runtime_web_origin(&format!("{scheme}://{address}"))?
    };
    (comparable_origin(&origin)? == own).then_some(origin)
}

/// The scheme, host and port of a web origin, in the form in which a browser compares origins.
fn comparable_origin(url: &str) -> Option<(String, String, u16)> {
    let origin = runtime_web_origin(url)?;
    let (scheme, authority) = origin.split_once("://")?;
    let (host, port) = match authority.strip_prefix('[') {
        Some(bracketed) => {
            let (address, after) = bracketed.split_once(']')?;
            let address: std::net::Ipv6Addr = address.parse().ok()?;
            (format!("[{address}]"), after.strip_prefix(':'))
        }
        None => match authority.split_once(':') {
            Some((host, port)) => (host.to_ascii_lowercase(), Some(port)),
            None => (authority.to_ascii_lowercase(), None),
        },
    };
    let port = match port {
        Some(port) => port.parse().ok()?,
        None if scheme == "https" => 443,
        None => 80,
    };
    Some((scheme.to_owned(), host, port))
}

#[cfg(test)]
#[path = "runtime_web_origin/contract_tests.rs"]
mod contract_tests;
