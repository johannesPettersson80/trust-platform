//! `[runtime.sockets]` as `runtime.toml` gives it (specification 49 §3). Every expected value is
//! worked out by hand from the section's example and rules; each test names the wrong behaviour it
//! catches.

use std::net::Ipv4Addr;

use trust_runtime_core::sockets::{ConnectEntry, ConnectHost, ListenEntry, SocketAllowList};

use crate::config::parser::parse_runtime_toml_from_text;
use crate::config::tests::runtime_toml;
use crate::config::RuntimeConfig;
use crate::error::RuntimeError;

fn read(sockets: &str) -> Result<RuntimeConfig, RuntimeError> {
    parse_runtime_toml_from_text(&format!("{}\n{sockets}\n", runtime_toml()), "runtime.toml")
}

fn address(address: [u8; 4], port: u16) -> ConnectEntry {
    ConnectEntry {
        host: ConnectHost::Address(Ipv4Addr::from(address)),
        port,
    }
}

/// §3's example: four `connect` entries of the three kinds and two `listen` entries. Catches an
/// entry read as the wrong kind, a port alone read as one interface, or the lists lost on the way
/// into the configuration.
#[test]
fn the_sections_example_reads_into_the_allow_list() {
    let config = read(
        r#"[runtime.sockets]
connect = ["10.0.0.5:44818", "10.0.1.0/24:102", "plc7.plant.local:48898", "10.0.1.255:2222"]
listen = [2000, "192.168.10.5:2222"]"#,
    )
    .expect("the example of specification 49 §3");
    let expected = SocketAllowList::new(
        vec![
            address([10, 0, 0, 5], 44818),
            ConnectEntry {
                host: ConnectHost::Network {
                    first: Ipv4Addr::new(10, 0, 1, 0),
                    prefix: 24,
                },
                port: 102,
            },
            ConnectEntry {
                host: ConnectHost::Name("plc7.plant.local".into()),
                port: 48898,
            },
            address([10, 0, 1, 255], 2222),
        ],
        vec![
            ListenEntry {
                address: None,
                port: 2000,
            },
            ListenEntry {
                address: Some(Ipv4Addr::new(192, 168, 10, 5)),
                port: 2222,
            },
        ],
    );
    assert_eq!(config.sockets, expected);
}

/// §3 item 4: an absent section, a section without lists and empty lists all allow nothing.
/// Catches an absent list read as no restriction.
#[test]
fn an_absent_or_empty_list_allows_nothing() {
    for sockets in [
        "",
        "[runtime.sockets]",
        "[runtime.sockets]\nconnect = []\nlisten = []",
    ] {
        let config = read(sockets).expect(sockets);
        assert_eq!(config.sockets, SocketAllowList::default(), "{sockets:?}");
        assert!(!config
            .sockets
            .allows_address(Ipv4Addr::new(10, 0, 0, 5), 44818));
        assert!(!config.sockets.allows_listen(None, 2000));
    }
}

/// §3 item 4: a malformed entry is refused when the file is read, naming its list and the entry
/// and saying what to write, even after a good entry. Catches a malformed entry skipped, which
/// would leave the program a list other than the one written, or an error that does not say
/// which entry it is.
#[test]
fn a_malformed_entry_is_refused_naming_its_list_and_itself() {
    let cases = [
        (
            r#"connect = ["10.0.0.5:44818", "10.0.1.5/24:102"]"#,
            "runtime.sockets.connect entry '10.0.1.5/24:102': write the network with its first address, 10.0.1.0/24",
        ),
        (
            r#"connect = ["0.0.0.0:502"]"#,
            "runtime.sockets.connect entry '0.0.0.0:502': 0.0.0.0 is no address to reach; write 0.0.0.0/0 to allow every address",
        ),
        (
            "listen = [2000, 70000]",
            "runtime.sockets.listen entry 70000: the port must be a number from 1 to 65535",
        ),
        (
            r#"listen = ["0.0.0.0:2222"]"#,
            "runtime.sockets.listen entry '0.0.0.0:2222': the address must be one of the computer's own; write the port alone to allow it on every interface",
        ),
    ];
    for (lists, message) in cases {
        let error = read(&format!("[runtime.sockets]\n{lists}")).expect_err(lists);
        let text = error.to_string();
        assert!(text.contains(&format!("runtime.toml: {message}")), "{text}");
    }
}

/// A `listen` entry is a number or a text, and the section has no other key. Catches a value of
/// another kind, or a misspelt key, accepted and ignored, which leaves a list other than the one
/// meant; and a refusal that names an internal type instead of the list, the entry and what to
/// write (§3 item 4).
#[test]
fn a_listen_value_of_another_kind_or_an_unknown_key_is_refused() {
    for (value, shown) in [("true", "true"), ("2000.5", "2000.5"), ("[2000]", "[2000]")] {
        let error = read(&format!("[runtime.sockets]\nlisten = [{value}]"))
            .expect_err("a listen entry that is no port and no text");
        assert!(
            error.to_string().contains(&format!(
                "runtime.sockets.listen entry {shown}: write a port as a number, or a port on one \
                 interface as <IPv4 address>:<port>"
            )),
            "{error}"
        );
    }
    let error = read("[runtime.sockets]\nallow = [\"10.0.0.5:502\"]").expect_err("an unknown key");
    assert!(
        error.to_string().contains("unknown field `allow`"),
        "{error}"
    );
}

/// The file's other lists trim their entries, and so do these. Catches an entry refused for the
/// spaces around it.
#[test]
fn entries_are_trimmed_as_in_the_files_other_lists() {
    let config = read(
        "[runtime.sockets]\nconnect = [\" 10.0.0.5:44818 \"]\nlisten = [\"192.168.10.5:2222 \"]",
    )
    .expect("entries with spaces around them");
    assert_eq!(config.sockets.connect(), [address([10, 0, 0, 5], 44818)]);
    assert_eq!(
        config.sockets.listen(),
        [ListenEntry {
            address: Some(Ipv4Addr::new(192, 168, 10, 5)),
            port: 2222,
        }]
    );
}
