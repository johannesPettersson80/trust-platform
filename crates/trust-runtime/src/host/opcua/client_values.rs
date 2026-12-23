//! The values of the settings of fixed choices of `opcua_client.toml` that `[runtime.opcua]` has
//! not, each with what it means, which the hover of the file lists (specification 25 §12.2). The
//! file's schema takes each list into its setting's `oneOf`, and a test of the file's contracts
//! ties each list to the runtime's reading of the file (`tests/client_contracts.rs`). A
//! connection's security policy and mode take the lists of `[runtime.opcua]`
//! (`config/values.rs`).

use crate::config::choices::Choice;

/// A connection's `auth`.
pub(super) const AUTH: [Choice; 2] = [
    Choice::new(
        "anonymous",
        "Logs in without a user name or password, which the connection then does not give.",
    ),
    Choice::new(
        "username",
        "Logs in with `username` and `password`, which the connection then needs.",
    )
    .also(&["user_name", "user"]),
];

/// A point's `type`, by the IEC type of the variable that the point's `var` names.
pub(super) const POINT_TYPE: [Choice; 12] = [
    Choice::new("bool", "Boolean, for a `BOOL` variable.").also(&["boolean"]),
    Choice::new("sint", "8-bit integer, for a `SINT` variable.").also(&["sbyte", "int8"]),
    Choice::new("int", "16-bit integer, for an `INT` or a `SINT` variable.").also(&["int16"]),
    Choice::new("dint", "32-bit integer, for a `DINT` variable.").also(&["int32"]),
    Choice::new("lint", "64-bit integer, for a `LINT` variable.").also(&["int64"]),
    Choice::new(
        "usint",
        "Unsigned 8-bit integer, for a `USINT` or a `BYTE` variable.",
    )
    .also(&["byte", "uint8"]),
    Choice::new(
        "uint",
        "Unsigned 16-bit integer, for a `UINT`, `USINT`, `WORD` or `BYTE` variable.",
    )
    .also(&["uint16"]),
    Choice::new(
        "udint",
        "Unsigned 32-bit integer, for a `UDINT` or a `DWORD` variable.",
    )
    .also(&["uint32"]),
    Choice::new(
        "ulint",
        "Unsigned 64-bit integer, for a `ULINT` or an `LWORD` variable.",
    )
    .also(&["uint64"]),
    Choice::new("real", "32-bit floating point, for a `REAL` variable.")
        .also(&["float", "float32"]),
    Choice::new("lreal", "64-bit floating point, for an `LREAL` variable.")
        .also(&["double", "float64"]),
    Choice::new(
        "string",
        "Text, for a `STRING`, `WSTRING`, `CHAR` or `WCHAR` variable, or the name of an \
         enumeration's value.",
    ),
];

/// A point's `access`. The runtime parses `write` too but refuses a point that only writes, as it
/// reads a node before it reports it good, so the list leaves it out.
pub(super) const POINT_ACCESS: [Choice; 2] = [
    Choice::new("read", "From the node into the variable."),
    Choice::new(
        "read_write",
        "From the node into the variable, and the variable's value to the node.",
    )
    .also(&["readwrite", "read-write"]),
];
