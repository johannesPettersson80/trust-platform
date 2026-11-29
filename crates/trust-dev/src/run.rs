//! Agent-facing runtime validation helpers.

use serde_json::Value as JsonValue;

/// The answer of the Agent API's `runtime.validate` (specification 20 §7): the checks and the
/// report of `trust-runtime validate`, which makes the start's checks of the project.
pub(crate) fn validate_json_payload(bundle: std::path::PathBuf) -> anyhow::Result<JsonValue> {
    Ok(trust_runtime::bundle::validate::validate_project(&bundle)?.report())
}
