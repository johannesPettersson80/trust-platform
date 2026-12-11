//! The values of the settings of fixed choices of `trust-lsp.toml`, each with what it means, which
//! the hover of the file lists (specification 25 §12.2). The file's schema takes each list into its
//! setting's `oneOf`, and `values_tests.rs` ties each list to the reading of its setting by the
//! language server and, for `vendor_profile`, by the runtime.

use serde_json::{json, Value};
use trust_runtime::config::choices::{one_of, Choice};

/// `[project] vendor_profile`, A to Z, as the runtime lists the names.
pub(super) const VENDOR_PROFILE: [Choice; 7] = [
    Choice::new(
        "beckhoff",
        "Beckhoff TwinCAT 3, which is built on CODESYS: the same as `codesys`.",
    ),
    Choice::new(
        "codesys",
        "CODESYS's language and conversion rules, and a formatting style of 4 spaces.",
    ),
    Choice::new(
        "gxworks3",
        "Mitsubishi GX Works3: IEC 61131-3's rules, and a formatting style of 4 spaces.",
    ),
    Choice::new(
        "iec",
        "IEC 61131-3's rules, without a vendor's formatting style.",
    ),
    Choice::new("mitsubishi", "The same as `gxworks3`."),
    Choice::new(
        "siemens",
        "IEC 61131-3's rules, a formatting style of 2 spaces, and `W004` and `W005` off unless \
         `[diagnostics]` switches them on.",
    ),
    Choice::new("twincat", "The same as `beckhoff`."),
];

/// `[workspace] visibility`.
pub(super) const VISIBILITY: [Choice; 3] = [
    Choice::new("public", "The workspace symbol search always shows them."),
    Choice::new("private", "Only a search with a query shows them."),
    Choice::new("hidden", "The search never shows them."),
];

/// `[diagnostics] rule_pack`.
pub(super) const RULE_PACK: [Choice; 7] = [
    Choice::new(
        "iec-safety",
        "Every warning on, and `W004`, `W005`, `W010` and `W011` errors.",
    )
    .also(&["safety"]),
    Choice::new(
        "siemens-safety",
        "Every warning on but `W004` and `W005`, and `W010` and `W011` errors.",
    ),
    Choice::new("codesys-safety", "The same as `iec-safety`."),
    Choice::new("beckhoff-safety", "The same as `iec-safety`."),
    Choice::new("twincat-safety", "The same as `iec-safety`."),
    Choice::new("mitsubishi-safety", "The same as `iec-safety`."),
    Choice::new("gxworks3-safety", "The same as `iec-safety`."),
];

/// The severity of an entry of `[diagnostics.severity_overrides]`.
pub(super) const SEVERITY: [Choice; 4] = [
    Choice::new("error", "Shown as an error.").also(&["err"]),
    Choice::new("warning", "Shown as a warning.").also(&["warn"]),
    Choice::new("info", "Shown as information.").also(&["information"]),
    Choice::new("hint", "Shown as a hint, the least of them."),
];

/// The schema of an entry of `[diagnostics.severity_overrides]`: a diagnostic's code, whose value
/// is one of [`SEVERITY`].
pub(super) fn severity_entry() -> Value {
    json!({
        "type": "string",
        "description": "The severity of the diagnostics with this code. The case does not matter.",
        "oneOf": one_of(&SEVERITY),
    })
}
