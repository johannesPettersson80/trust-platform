//! What an `EtherCAT` bus says about its terminals (specification 25 §5.13): one that dropped out, or others
//! than those of the project.

use super::fields::{array_of, non_empty, scalar};
use super::{story_texts, Endpoint, Evidence};

/// What is wrong with the terminals of the bus `endpoint`, with what to do; `None` where its driver says
/// nothing of them.
pub(super) fn trouble(endpoint: &Endpoint) -> Option<Evidence> {
    if endpoint.protocol.trim() != "ethercat" {
        return None;
    }
    if let Some((reason, check)) = story_texts::terminal_left(&endpoint.detail) {
        return Some(Evidence {
            reason,
            check: Some(check),
            fix: &[],
        });
    }
    let modules = endpoint.params.as_ref()?.get("modules");
    let expected: Vec<String> = array_of(modules)
        .iter()
        .filter_map(|module| non_empty(scalar(module.get("model"))))
        .collect();
    let expected: Vec<&str> = expected.iter().map(String::as_str).collect();
    let (reason, check) = story_texts::other_terminals(&endpoint.detail, &expected)?;
    Some(Evidence {
        reason,
        check: Some(check),
        fix: &["settings"],
    })
}
