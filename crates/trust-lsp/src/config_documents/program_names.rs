//! The names of the program's variables that a configuration file's settings hold (specification
//! 25 §12.6), each with how its setting names a variable: an MQTT driver's `tag` in `io.toml`, the
//! mesh's `publish` and `subscribe` in `runtime.toml`, and a point's `var` in `opcua_client.toml`
//! and `ads.toml`. A name is read only where the file writes it as a plain quoted text, as a
//! variable's name is written; a text with an escape or over several lines names nothing here.

use std::ops::Range;

use super::io_drivers::params_driver;
use super::key_path::{Entries, Text};

/// How a setting names a variable of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NameRule {
    /// A global, by its name: an ADS point's `var`.
    Global,
    /// A global, by its name, which may begin with `global.`: an OPC UA client point's `var`.
    PrefixedGlobal,
    /// A variable that a program instance declares, by the instance's name and its own: an MQTT
    /// `tag`.
    InstanceVariable,
    /// A variable, or a member or an array element below one, where a variable's name alone names
    /// the variable of the one program instance that declares it: the mesh's `publish`.
    Path,
    /// A variable, or a member below one, where a variable's name alone names the variable of the
    /// one program instance that declares it: the mesh's `subscribe`.
    Variable,
}

/// A name of a variable of the program that a setting holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProgramName {
    /// The name.
    pub(crate) text: String,
    /// Its bytes in the document, within its quotes.
    pub(crate) bytes: Range<usize>,
    /// How its setting names a variable.
    pub(crate) rule: NameRule,
}

/// A file whose settings name no variable of the program.
pub(super) fn none(_entries: &Entries) -> Vec<ProgramName> {
    Vec::new()
}

/// `runtime.toml`: each text of the mesh's `publish`, and each value of its `subscribe`, whose
/// key names the other runtime's variable.
pub(super) fn runtime_toml(entries: &Entries) -> Vec<ProgramName> {
    names(entries, |text| {
        let key = text.key.as_slice();
        if text.element && key == ["runtime", "mesh", "publish"] {
            Some(NameRule::Path)
        } else if !text.element && key.len() == 4 && key[..3] == ["runtime", "mesh", "subscribe"] {
            Some(NameRule::Variable)
        } else {
            None
        }
    })
}

/// `io.toml`: the `tag` of each mapping of a driver that takes tag mappings, the MQTT driver, as
/// the runtime decides it.
pub(super) fn io_toml(entries: &Entries) -> Vec<ProgramName> {
    names(entries, |text| {
        let (params, driver) = params_driver(&text.key, text.bytes.start, entries)?;
        (!text.element
            && text.key[params..] == ["mappings", "tag"]
            && trust_runtime::io::takes_tag_mappings(driver))
        .then_some(NameRule::InstanceVariable)
    })
}

/// `opcua_client.toml`: each point's `var`.
pub(super) fn opcua_client_toml(entries: &Entries) -> Vec<ProgramName> {
    point_vars(entries, NameRule::PrefixedGlobal)
}

/// `ads.toml`: each point's `var`.
pub(super) fn ads_toml(entries: &Entries) -> Vec<ProgramName> {
    point_vars(entries, NameRule::Global)
}

/// The `var` of each point of each connection, which `rule` reads.
fn point_vars(entries: &Entries, rule: NameRule) -> Vec<ProgramName> {
    names(entries, |text| {
        (!text.element && text.key == ["connections", "points", "var"]).then_some(rule)
    })
}

/// The name of each text of `entries` that `rule_of` gives a rule, written as a plain quoted text.
fn names(entries: &Entries, rule_of: impl Fn(&Text) -> Option<NameRule>) -> Vec<ProgramName> {
    entries
        .texts
        .iter()
        .filter(|text| text.bytes.len() == text.text.len() + 2)
        .filter_map(|text| {
            Some(ProgramName {
                rule: rule_of(text)?,
                text: text.text.clone(),
                bytes: text.bytes.start + 1..text.bytes.end - 1,
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "program_names_tests.rs"]
mod tests;
