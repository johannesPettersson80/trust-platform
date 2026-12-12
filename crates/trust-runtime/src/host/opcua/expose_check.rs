//! The `[runtime.opcua] expose` patterns that match none of the variables the OPC UA server can
//! publish (specification 11, "OPC UA server surface, security, and cold start"): the runtime warns
//! of each once the server has read the program's variables, and `trust-runtime validate` finds the
//! same before a start.

use serde_json::json;
use smol_str::SmolStr;

#[cfg(feature = "opcua-wire")]
use crate::debug::DebugSnapshot;
use crate::error::RuntimeError;
use crate::value::Value;

/// The warning event the runtime logs for each pattern that matches nothing.
pub const EXPOSE_UNMATCHED_EVENT: &str = "opcua_expose_unmatched";

/// The id of that event.
pub const EXPOSE_UNMATCHED_EVENT_ID: &str = "TRUST-RT-OPCUA-EXPOSE-001";

/// The data of the warning event for `pattern`, as `expose` writes it.
#[must_use]
pub fn expose_unmatched_event_data(pattern: &str) -> serde_json::Value {
    json!({ "event_id": EXPOSE_UNMATCHED_EVENT_ID, "pattern": pattern })
}

/// What receives, once, the patterns of `expose` that match none of the variables the server can
/// publish, in their order and as written; none when every pattern matches.
pub type UnmatchedPatternsReport = Box<dyn FnOnce(Vec<SmolStr>) + Send>;

/// The patterns of `expose`, in their order and as written, that match none of the variables of a
/// compiled program that the server can publish: the globals and the program instances' own
/// variables that are neither instances nor hidden and whose values, read through `value_of`, the
/// server's projection keeps. `max_nodes` does not count: a pattern whose variables come after the
/// limit matches them.
///
/// # Errors
///
/// [`RuntimeError::InvalidConfig`] for a pattern that is not a glob pattern, which the
/// configuration already refuses.
#[cfg(feature = "opcua-wire")]
pub fn unmatched_expose_patterns(
    variables: &[crate::CompiledVariable],
    value_of: impl Fn(u32) -> Option<Value>,
    expose: &[SmolStr],
) -> Result<Vec<SmolStr>, RuntimeError> {
    let patterns = super::compile_exposure_patterns(expose)?;
    let publishable = super::compiled_exposed_nodes(variables, value_of, &[], usize::MAX);
    Ok(patterns_matching_none(expose, &patterns, &publishable))
}

/// A build without the `opcua-wire` feature has no OPC UA server, so no pattern is matched.
///
/// # Errors
///
/// None: the signature is the same as with the feature.
#[cfg(not(feature = "opcua-wire"))]
pub fn unmatched_expose_patterns(
    _variables: &[crate::CompiledVariable],
    _value_of: impl Fn(u32) -> Option<Value>,
    _expose: &[SmolStr],
) -> Result<Vec<SmolStr>, RuntimeError> {
    Ok(Vec::new())
}

/// The names of the variables of a compiled program that the OPC UA server can publish, in the
/// order it publishes them: the globals, then the program instances' own variables, that are
/// neither instances nor hidden and whose values, read through `value_of`, the server's
/// projection keeps. `max_nodes` does not count. The language server lists with them what an
/// `expose` pattern matches (specification 25 §12.6).
#[cfg(feature = "opcua-wire")]
#[must_use]
pub fn publishable_names(
    variables: &[crate::CompiledVariable],
    value_of: impl Fn(u32) -> Option<Value>,
) -> Vec<SmolStr> {
    super::compiled_exposed_nodes(variables, value_of, &[], usize::MAX)
        .into_iter()
        .map(|node| node.name)
        .collect()
}

/// A build without the `opcua-wire` feature has no OPC UA server, so it publishes no variable.
#[cfg(not(feature = "opcua-wire"))]
#[must_use]
pub fn publishable_names(
    _variables: &[crate::CompiledVariable],
    _value_of: impl Fn(u32) -> Option<Value>,
) -> Vec<SmolStr> {
    Vec::new()
}

/// The names of `names`, in their order, that the `expose` pattern `pattern` matches, as the
/// server matches a variable's name: letter case counts.
///
/// # Errors
///
/// [`RuntimeError::InvalidConfig`] for a text that is not a glob pattern, which the configuration
/// refuses.
#[cfg(feature = "opcua-wire")]
pub fn names_matching(pattern: &SmolStr, names: &[SmolStr]) -> Result<Vec<SmolStr>, RuntimeError> {
    let patterns = super::compile_exposure_patterns(std::slice::from_ref(pattern))?;
    Ok(names
        .iter()
        .filter(|name| patterns.iter().any(|pattern| pattern.matches(name)))
        .cloned()
        .collect())
}

/// A build without the `opcua-wire` feature has no OPC UA server, so a pattern matches nothing.
///
/// # Errors
///
/// None: the signature is the same as with the feature.
#[cfg(not(feature = "opcua-wire"))]
pub fn names_matching(
    _pattern: &SmolStr,
    _names: &[SmolStr],
) -> Result<Vec<SmolStr>, RuntimeError> {
    Ok(Vec::new())
}

/// The server's check of its `expose` patterns, made once, from the first snapshot it reads.
#[cfg(feature = "opcua-wire")]
pub(super) struct UnmatchedCheck {
    expose: Vec<SmolStr>,
    patterns: Vec<glob::Pattern>,
    report: std::sync::Mutex<Option<UnmatchedPatternsReport>>,
}

#[cfg(feature = "opcua-wire")]
impl UnmatchedCheck {
    /// The check of `expose`, whose compiled patterns are `patterns`, reported to `report`.
    pub(super) fn new(
        expose: Vec<SmolStr>,
        patterns: Vec<glob::Pattern>,
        report: UnmatchedPatternsReport,
    ) -> Self {
        Self {
            expose,
            patterns,
            report: std::sync::Mutex::new(Some(report)),
        }
    }

    /// Reports the patterns that match none of the variables of `snapshot` that the server can
    /// publish, the first time only.
    pub(super) fn check(&self, snapshot: &DebugSnapshot) {
        let Some(report) = self.report.lock().ok().and_then(|mut slot| slot.take()) else {
            return;
        };
        let publishable = super::collect_exposed_nodes(snapshot, &[], usize::MAX);
        report(patterns_matching_none(
            &self.expose,
            &self.patterns,
            &publishable,
        ));
    }
}

/// The texts of `expose`, in their order, whose compiled `patterns` match none of the names of
/// `publishable`.
#[cfg(feature = "opcua-wire")]
fn patterns_matching_none(
    expose: &[SmolStr],
    patterns: &[glob::Pattern],
    publishable: &[super::ExposedNodeCandidate],
) -> Vec<SmolStr> {
    expose
        .iter()
        .zip(patterns)
        .filter(|(_, pattern)| {
            !publishable
                .iter()
                .any(|node| pattern.matches(node.name.as_str()))
        })
        .map(|(text, _)| text.clone())
        .collect()
}
