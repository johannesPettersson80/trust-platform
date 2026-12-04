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
