//! The names of the program's variables that a configuration file's settings hold (specification
//! 25 §12.6), each with how its setting names a variable: an MQTT driver's `tag` in `io.toml`; the
//! mesh's `publish` and `subscribe`, an HMI write rule's `path`, an alert's `variable` and the
//! OpenOT producers in `runtime.toml`; a point's `var` in `opcua_client.toml` and `ads.toml`; a
//! plant's command sources and feedback targets in `simulation.toml`; and a service's `writes` in
//! `trust.toml`.
//! A name is read only where the file writes it as a plain quoted text, as a variable's name is
//! written; a text with an escape or over several lines names nothing here.

use std::ops::Range;

use trust_runtime::simulation::{plant_name, PlantName};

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
    /// A variable, or a member or an array element below one, as [`Self::Path`] names it, which
    /// each sample writes, so not a constant: the mesh's `subscribe`.
    Variable,
    /// A point that the runtime HMI writes, as an HMI binding's path names it: a global, a program
    /// instance, or a variable, a member or an array element below one, but not a variable by its
    /// name alone (specification 39 §7 item 2): an HMI write rule's `path`.
    HmiPoint,
    /// What an HMI write rule's `path` that ends with `.*` names before it, whose points the rule
    /// covers: anything that [`Self::HmiPoint`] names, or a namespace.
    HmiBelow,
    /// A value that the historian records, by the name that it gives it: an alert's `variable`.
    Alert,
    /// A function block instance that a program instance declares, as `Program.Instance`: an
    /// OpenOT producer.
    Producer,
    /// A variable that holds a number, as [`Self::Path`] names it but without an array element: a
    /// plant's command source or feedback target.
    PlantValue,
    /// An instance of the Control library's `PID`, by its path after `pid:`: a plant's feedback
    /// target.
    PlantController,
    /// A variable that holds one value, which a service writes, as [`Self::Path`] names it: a text
    /// of a service's `writes`.
    ServiceWrite,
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
    /// The service whose `writes` holds it, as a variable has one service that writes it
    /// (specification 48 RU-63); `None` in another setting.
    pub(crate) service: Option<String>,
}

/// `runtime.toml`: each text of the mesh's `publish`, and each value of its `subscribe`, whose
/// key names the other runtime's variable; each HMI write rule's `path` and each alert's
/// `variable`, without the spaces around it, which the runtime ignores, and of a `path` that ends
/// with `.*` the part before it, but no `path` that names another runtime's value (`peer:path`);
/// and the OpenOT producers, `producer_instance` and each text of `producer_instances`.
pub(super) fn runtime_toml(entries: &Entries) -> Vec<ProgramName> {
    let mut found = names(entries, |text| {
        let key = text.key.as_slice();
        if text.element && key == ["runtime", "mesh", "publish"] {
            Some(NameRule::Path)
        } else if !text.element && key.len() == 4 && key[..3] == ["runtime", "mesh", "subscribe"] {
            Some(NameRule::Variable)
        } else if !text.element && key == ["runtime", "web", "hmi", "write", "path"] {
            Some(NameRule::HmiPoint)
        } else if !text.element && key == ["runtime", "observability", "alerts", "variable"] {
            Some(NameRule::Alert)
        } else if (!text.element && key == ["runtime", "openot", "producer_instance"])
            || (text.element && key == ["runtime", "openot", "producer_instances"])
        {
            Some(NameRule::Producer)
        } else {
            None
        }
    });
    found.retain(|name| !(name.rule == NameRule::HmiPoint && name.text.contains(':')));
    for name in &mut found {
        if matches!(name.rule, NameRule::HmiPoint | NameRule::Alert) {
            trim(name);
        }
        if name.rule == NameRule::HmiPoint
            && let Some(before) = name.text.strip_suffix(".*")
        {
            name.text = before.to_owned();
            name.bytes.end -= 2;
            name.rule = NameRule::HmiBelow;
        }
    }
    found
}

/// `name` without the spaces around its text, in its text and its bytes.
fn trim(name: &mut ProgramName) {
    let start = name.text.len() - name.text.trim_start().len();
    let end = name.text.trim_end().len();
    if start < end {
        name.text = name.text[start..end].to_owned();
        name.bytes = name.bytes.start + start..name.bytes.start + end;
    }
}

/// `simulation.toml`: each text of a plant's `command_sources` and `feedback_targets` that names
/// a program variable as the runtime reads it, and of a feedback target `pid:` and a path, the path
/// (specification 46 §13.1, §13.2). An address, a `pid:` command source and a text that is no path
/// name nothing here: the runtime reads the first and refuses the others.
pub(super) fn simulation_toml(entries: &Entries) -> Vec<ProgramName> {
    let mut found = names(entries, |text| {
        let key = text.key.as_slice();
        let command = if !text.element {
            return None;
        } else if key == ["plants", "command_sources"] {
            true
        } else if key == ["plants", "feedback_targets"] {
            false
        } else {
            return None;
        };
        Some(match plant_name(&text.text, command)? {
            PlantName::Variable(_) => NameRule::PlantValue,
            PlantName::Controller(_) => NameRule::PlantController,
        })
    });
    for name in &mut found {
        if name.rule == NameRule::PlantController
            && let Some(path) = name.text.strip_prefix("pid:")
        {
            name.text = path.to_owned();
            name.bytes.start += "pid:".len();
        }
    }
    found
}

/// `trust.toml`: each text of a service's `writes`, `[services.<name>]`, with the service's name,
/// in the order in which the build reads them (specification 48 RU-63): the services in the order
/// in which the file first names each, by a heading or a key, as the table of the services keeps
/// them, and each service's `writes` in its order.
pub(super) fn trust_toml(entries: &Entries) -> Vec<ProgramName> {
    let mut found: Vec<ProgramName> = entries
        .texts
        .iter()
        .filter(|text| {
            text.element
                && matches!(text.key.as_slice(), [services, _, writes] if services == "services" && writes == "writes")
        })
        .filter_map(|text| {
            let mut name = plain(text, NameRule::ServiceWrite)?;
            name.service = Some(text.key[1].clone());
            Some(name)
        })
        .collect();
    let services = service_order(entries);
    found.sort_by_key(|name| {
        services
            .iter()
            .position(|service| Some(service) == name.service.as_ref())
            .unwrap_or(usize::MAX)
    });
    found
}

/// The services of `trust.toml`, `[services.<name>]`, in the order in which the file first names
/// each: by a heading, `[services.recipe]`, or by a key, `services.recipe.heartbeat = "500ms"`
/// or one under such a heading.
fn service_order(entries: &Entries) -> Vec<String> {
    let headings = entries
        .headings
        .iter()
        .map(|heading| (heading.start, &heading.path));
    let keys = entries
        .keys
        .iter()
        .map(|(names, bytes)| (bytes.start, names));
    let mut named: Vec<(usize, &String)> = headings
        .chain(keys)
        .filter_map(|(at, names)| match names.as_slice() {
            [services, service, ..] if services == "services" => Some((at, service)),
            _ => None,
        })
        .collect();
    named.sort_by_key(|(at, _)| *at);
    let mut order: Vec<String> = Vec::new();
    for (_, service) in named {
        if !order.contains(service) {
            order.push(service.clone());
        }
    }
    order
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
        .filter_map(|text| plain(text, rule_of(text)?))
        .collect()
}

/// The name that `text` holds by `rule`, where the file writes it as a plain quoted text, whose
/// bytes within the quotes are its text.
fn plain(text: &Text, rule: NameRule) -> Option<ProgramName> {
    (text.bytes.len() == text.text.len() + 2).then(|| ProgramName {
        rule,
        text: text.text.clone(),
        bytes: text.bytes.start + 1..text.bytes.end - 1,
        service: None,
    })
}

#[cfg(test)]
#[path = "program_names_tests.rs"]
mod tests;
