//! Specification 11, runtime discovery: the probe takes a runtime's web origin, `http://` or
//! `https://`, a host and an optional port, with at most one terminal slash (checklist G427).

use super::*;

/// The forms of a runtime's address that a user types: an address with a port, a name without
/// one, a terminal slash, IPv6 in brackets, and outer spaces. Wrong behaviour caught: a rule that
/// refuses an origin the web IDE offers, or keeps the slash, so that the probe would ask for
/// `//api/control`.
#[test]
fn a_runtimes_web_origin_is_taken_without_its_terminal_slash() {
    for (url, origin) in [
        ("http://127.0.0.1:8080", "http://127.0.0.1:8080"),
        ("http://127.0.0.1:8080/", "http://127.0.0.1:8080"),
        ("https://plc-a.local", "https://plc-a.local"),
        (
            "https://plc_a.plant.example:443/",
            "https://plc_a.plant.example:443",
        ),
        ("http://[::1]:8080", "http://[::1]:8080"),
        ("http://[fe80::1]/", "http://[fe80::1]"),
        ("http://10.0.0.5:65535", "http://10.0.0.5:65535"),
        ("  http://10.0.0.5:18080  ", "http://10.0.0.5:18080"),
    ] {
        assert_eq!(runtime_web_origin(url).as_deref(), Some(origin), "{url}");
    }
}

/// A URL with more than an origin, or another form, is refused, so that the runtime never sends
/// its request to a route that the URL names. Wrong behaviour caught: the probe as it was, which
/// took `http://127.0.0.1:8080/api/setup/apply#` and posted to the runtime's own setup, because the
/// request drops the fragment (G427).
#[test]
fn a_url_with_more_than_an_origin_is_refused() {
    for url in [
        "http://127.0.0.1:8080/api/setup/apply#",
        "http://127.0.0.1:8080/api/rollback?",
        "http://127.0.0.1:8080#",
        "http://127.0.0.1:8080?probe=1",
        "http://127.0.0.1:8080/x",
        "http://127.0.0.1:8080//",
        "http://plant:secret@127.0.0.1:8080",
        "http://127.0.0.1:8080:9090",
        "http://127.0.0.1:",
        "http://127.0.0.1:65536",
        "http://127.0.0.1:+80",
        "http://[::1",
        "http://[::1]x",
        "http://[::1]:",
        "http://[plc-a]",
        "http://::1",
        "http://plc a",
        "http://",
        "http:///",
        "127.0.0.1:8080",
        "ftp://127.0.0.1",
        "",
    ] {
        assert_eq!(runtime_web_origin(url), None, "{url}");
    }
}

/// Specification 11, runtime discovery: the probe takes the address and the port as a user types
/// them. A `url` with a scheme or with its own port is taken as it is, an IPv6 address without
/// brackets is put in brackets, and a `url` without a port takes `port` when it is given. Wrong
/// behaviour caught: the Online panel's join as it was in JavaScript (U22), which dropped the port
/// of a bracketed IPv6 address without one, `[::1]`, or a join that adds a second port to an
/// address that names its own.
#[test]
fn a_typed_address_takes_the_port_only_when_it_names_none() {
    for (url, port, address) in [
        ("plc-a", "8080", "plc-a:8080"),
        ("  plc-a ", " 8080 ", "plc-a:8080"),
        ("plc-a", "", "plc-a"),
        ("10.0.0.5:18080", "8080", "10.0.0.5:18080"),
        ("https://plc-a", "8080", "https://plc-a"),
        ("http://10.0.0.5:18080/", "8080", "http://10.0.0.5:18080/"),
        ("fe80::1", "8080", "[fe80::1]:8080"),
        ("::1", "", "[::1]"),
        ("[::1]", "8080", "[::1]:8080"),
        ("[::1]:9000", "8080", "[::1]:9000"),
    ] {
        assert_eq!(
            typed_runtime_address(url, port),
            address,
            "{url:?} {port:?}"
        );
    }
}

/// Specification 11, runtime discovery: a typed address names the runtime itself when it names the
/// origin that the probe reached the runtime by, its web interface's scheme with the probe's `Host`.
/// An address with a scheme is compared as a browser compares origins: without case, an IPv6
/// address in its shortest form, and a port of 80 for `http` or 443 for `https` counting as none.
/// An address without a scheme is compared by its host and port, and takes the runtime's scheme.
/// Wrong behaviour caught: a text comparison, which takes the web IDE's own address with the port 80
/// that its port field fills in for a page without one for another runtime; a comparison that
/// ignores the scheme or the port; and an address without a scheme taken as `http://`, as the
/// Online panel took it, so that the IDE of a runtime that serves HTTPS took its own runtime for
/// another one and asked it over HTTP (U22).
#[test]
fn a_typed_address_names_the_runtime_itself_by_the_origin_it_was_reached_by() {
    for (address, tls, host, own) in [
        (
            "http://plc-a:80",
            false,
            Some("plc-a"),
            Some("http://plc-a:80"),
        ),
        (
            "http://plc-a",
            false,
            Some("plc-a:80"),
            Some("http://plc-a"),
        ),
        (
            "https://plc-a",
            true,
            Some("plc-a:443"),
            Some("https://plc-a"),
        ),
        (
            "http://PLC-A:8080",
            false,
            Some("plc-a:8080"),
            Some("http://PLC-A:8080"),
        ),
        (
            "http://[fe80:0::1]:8080",
            false,
            Some("[FE80::1]:8080"),
            Some("http://[fe80:0::1]:8080"),
        ),
        (
            "plc-a:8443",
            true,
            Some("plc-a:8443"),
            Some("https://plc-a:8443"),
        ),
        ("plc-a", true, Some("plc-a"), Some("https://plc-a")),
        ("plc-a:443", true, Some("plc-a"), Some("https://plc-a:443")),
        (
            "plc-a:8080",
            false,
            Some("plc-a:8080"),
            Some("http://plc-a:8080"),
        ),
        ("plc-a:80", true, Some("plc-a"), None),
        ("http://plc-a:8080", true, Some("plc-a:8080"), None),
        ("https://plc-a:443", false, Some("plc-a"), None),
        ("http://plc-a:8081", false, Some("plc-a:8080"), None),
        ("http://127.0.0.1:8080", false, Some("localhost:8080"), None),
        ("http://plc-a:8080", false, None, None),
        ("http://plc-a", false, Some(""), None),
        (
            "http://plc-a:8080",
            false,
            Some("plc-a:8080/api/control"),
            None,
        ),
    ] {
        assert_eq!(
            own_origin(address, tls, host).as_deref(),
            own,
            "{address} with TLS {tls} and Host {host:?}"
        );
    }
}
