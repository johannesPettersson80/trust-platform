//! The runtime's web address in a link (specification 39, §11.2 item 6): `http://` or `https://`, a
//! host and an optional port, and nothing after them. Nothing that identifies a user can be part of
//! a link, so an address with a user name or a password is refused.

const SCHEME: &str =
    "The address starts with http:// or https://, for example http://plc.local:8080.";
const CREDENTIAL: &str =
    "The address holds no user name or password: a link never carries a credential.";
const SERVER_ONLY: &str =
    "The address names the server only, such as http://plc.local:8080: no path, query or fragment.";
const HOST: &str = "The address needs a host name, an IPv4 address or an IPv6 address in brackets.";
const PORT: &str = "The port is a number from 1 to 65535.";
const BARE_IPV6: &str = "Write an IPv6 address in brackets, such as http://[fd00::1]:8080.";

/// The longest host name (RFC 1035).
const MAX_HOST: usize = 253;

/// The address `text` stands for, written `scheme://host` or `scheme://host:port` with the scheme
/// in lower case and no trailing slash.
///
/// # Errors
///
/// Why `text` cannot be the address of a runtime's web server, in words.
pub fn address(text: &str) -> Result<String, String> {
    let text = text.trim();
    let (scheme, rest) = scheme_of(text).ok_or_else(|| SCHEME.to_string())?;
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    if rest.contains('@') {
        return Err(CREDENTIAL.to_string());
    }
    if rest.contains(['/', '?', '#', '\\']) || rest.chars().any(char::is_whitespace) {
        return Err(SERVER_ONLY.to_string());
    }
    let (host, port) = host_and_port(rest)?;
    Ok(match port {
        Some(port) => format!("{scheme}://{host}:{port}"),
        None => format!("{scheme}://{host}"),
    })
}

/// The scheme in lower case and what follows it.
fn scheme_of(text: &str) -> Option<(&'static str, &str)> {
    [("http", "http://"), ("https", "https://")]
        .into_iter()
        .find_map(|(scheme, prefix)| {
            let head = text.get(..prefix.len())?;
            head.eq_ignore_ascii_case(prefix)
                .then(|| (scheme, &text[prefix.len()..]))
        })
}

/// The host as it is written in an address, brackets of an IPv6 address included, and the port.
fn host_and_port(rest: &str) -> Result<(String, Option<u16>), String> {
    let (host, port) = if let Some(inside) = rest.strip_prefix('[') {
        let (inside, after) = inside.split_once(']').ok_or_else(|| HOST.to_string())?;
        let ipv6 = inside.contains(':')
            && inside
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() || matches!(byte, b':' | b'.'));
        if !ipv6 {
            return Err(HOST.to_string());
        }
        let port = match after {
            "" => None,
            _ => Some(after.strip_prefix(':').ok_or_else(|| HOST.to_string())?),
        };
        (format!("[{inside}]"), port)
    } else {
        let (host, port) = match rest.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (rest, None),
        };
        if host.contains(':') {
            return Err(BARE_IPV6.to_string());
        }
        if !is_host_name(host) {
            return Err(HOST.to_string());
        }
        (host.to_string(), port)
    };
    let port = port.map(port_number).transpose()?;
    Ok((host, port))
}

/// A host name or an IPv4 address: labels of letters, digits, `-` and `_` between dots.
fn is_host_name(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= MAX_HOST
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        && host
            .split('.')
            .all(|label| !label.is_empty() && !label.starts_with('-') && !label.ends_with('-'))
}

/// A port: digits only, from 1 to 65535.
fn port_number(port: &str) -> Result<u16, String> {
    if !port.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(PORT.to_string());
    }
    port.parse::<u16>()
        .ok()
        .filter(|port| *port != 0)
        .ok_or_else(|| PORT.to_string())
}
