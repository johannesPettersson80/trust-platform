//! What does not work at a runtime, and what the user does instead (specification 25 §5.2, "What cannot
//! work"). Every kind of thing is on offer at every runtime, so that whoever chooses it reads why: in
//! place of the fields where there is nothing to fill in, and else above them.

use super::catalog::Catalog;
use crate::texts::forms as texts;
use crate::topology;
use crate::view::states;

/// What a form knows of the runtime that it adds to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the flags are independent facts of the runtime"
)]
pub struct At<'a> {
    /// Its name.
    pub name: &'a str,
    /// Whether it is the simulator, which runs no service.
    pub simulator: bool,
    /// Whether it is the truST of a chip.
    pub chip: bool,
    /// The operating system of its computer, such as `windows`; empty while nobody knows it, and for a
    /// chip.
    pub system: &'a str,
    /// Whether it drives an `EtherCAT` bus already.
    pub drives_a_bus: bool,
    /// Whether its project is not on this computer.
    pub elsewhere: bool,
}

/// Why something does not work there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Limit {
    /// The runtime could use nothing that the form asks, so the reason stands in place of the fields.
    Unusable(String),
    /// The reason stands above the fields, which another runtime of the project can use.
    Warning(String),
}

impl Limit {
    /// Its sentence.
    pub(crate) fn text(&self) -> &str {
        match self {
            Self::Unusable(text) | Self::Warning(text) => text,
        }
    }
}

/// Why the runtime `at`, which has `catalog`, does not use a new connection of `protocol`; `None` when it
/// does, and for a protocol that nobody knows.
pub(crate) fn limit(catalog: &Catalog, protocol: &str, at: At<'_>) -> Option<Limit> {
    let schema = catalog.offered(protocol)?;
    let title = schema
        .picker
        .as_ref()
        .map_or(schema.title.as_str(), |picker| picker.title.as_str());
    if at.chip && !on_a_chip(protocol) {
        return Some(Limit::Unusable(texts::not_on_a_chip(protocol, title)));
    }
    if at.chip && at.elsewhere {
        return Some(Limit::Unusable(texts::chip_elsewhere(at.name)));
    }
    if catalog.protocol(protocol).is_none() {
        return Some(Limit::Unusable(texts::not_known_there(title)));
    }
    if at.elsewhere && topology::declares_variables(protocol) {
        return Some(Limit::Unusable(texts::declared_elsewhere(at.name)));
    }
    if protocol == ETHERCAT && at.drives_a_bus {
        return Some(Limit::Unusable(texts::second_bus(at.name)));
    }
    if at.simulator && states::is_service(protocol) {
        return Some(Limit::Warning(texts::NOT_IN_THE_SIMULATOR.to_owned()));
    }
    texts::missing_on(protocol, at.system).map(Limit::Warning)
}

/// The protocol of which a runtime drives one bus.
pub(crate) const ETHERCAT: &str = "ethercat";

/// Whether the truST of a chip has the driver of `protocol`. It has none of the servers, and no client
/// that a computer runs beside the program.
fn on_a_chip(protocol: &str) -> bool {
    trust_runtime::io::driver_on_a_chip(protocol)
}
