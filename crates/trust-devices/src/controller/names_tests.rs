//! Specification 25 §5.1: the names of the bar's targets.

use super::{devices_name, placed};

#[test]
fn two_targets_of_one_name_are_each_followed_by_where_they_run() {
    // Catches a picker that lists two runtimes as `Line 3` and `Line 3`, one that tells them apart
    // by a socket path, and one that renames a target whose name no other has.
    let labels = placed([
        ("Simulator", None),
        ("Line 3", Some("tcp://192.168.0.10:18080")),
        ("line 3", Some("unix:///run/trust/line3.sock")),
        ("Packer", Some("tcp://192.168.0.11:18080")),
    ]);
    assert_eq!(
        labels,
        [
            "Simulator",
            "Line 3 (192.168.0.10:18080)",
            "line 3 (this computer)",
            "Packer",
        ]
    );
}

#[test]
fn a_runtime_has_the_name_devices_and_connections_gives_it() {
    // Catches a name looked up by an endpoint with spaces around it, and a blank name taken for
    // one.
    let names = vec![
        ("tcp://192.168.0.10:18080".to_owned(), "Line 3".to_owned()),
        ("tcp://192.168.0.11:18080".to_owned(), "  ".to_owned()),
    ];
    assert_eq!(
        devices_name(&names, " tcp://192.168.0.10:18080 "),
        Some("Line 3")
    );
    assert_eq!(devices_name(&names, "tcp://192.168.0.11:18080"), None);
    assert_eq!(devices_name(&names, "tcp://192.168.0.12:18080"), None);
}
