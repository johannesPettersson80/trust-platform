//! The values of the settings of fixed choices of `ads.toml`, each with what it means, which the
//! hover of the file lists (specification 25 §12.2). The file's schema takes each list into its
//! setting's `oneOf`, and a test of the file's contracts ties each list to the check that the
//! runtime makes of the setting's value (`contracts/tests.rs`).

use crate::config::choices::Choice;

/// A connection's `transport`.
pub(super) const TRANSPORT: [Choice; 2] = [
    Choice::new(
        "plain",
        "Classic ADS over TCP, unencrypted. Needs `insecure_transport = true`.",
    ),
    Choice::new(
        "secure",
        "Secure ADS, which is reserved: a connection over it does not connect yet.",
    ),
];

/// A point's `access`.
pub(super) const ACCESS: [Choice; 3] = [
    Choice::new(
        "read",
        "From TwinCAT into the variable, at each scan's input phase.",
    ),
    Choice::new(
        "write",
        "From the variable to TwinCAT, taken at each scan's output phase.",
    ),
    Choice::new(
        "read_write",
        "Both: from TwinCAT into the variable, and from the variable to TwinCAT.",
    )
    .also(&["read-write", "readwrite"]),
];

/// A point's `mode`.
pub(super) const MODE: [Choice; 2] = [
    Choice::new(
        "poll",
        "The ADS worker reads the value at each of its ticks.",
    ),
    Choice::new(
        "notify",
        "TwinCAT sends the value by an ADS notification, as `notification_mode` says.",
    ),
];

/// A point's `notification_mode`.
pub(super) const NOTIFICATION_MODE: [Choice; 2] = [
    Choice::new("on_change", "TwinCAT sends the value when it changes.")
        .also(&["on-change", "onchange"]),
    Choice::new(
        "cyclic",
        "TwinCAT sends the value at each cycle, changed or not.",
    )
    .also(&["cycle"]),
];
