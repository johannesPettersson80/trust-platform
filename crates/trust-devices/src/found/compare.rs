//! `Compare with project` (specification 25 §2; specification 11, "Compare with the project"): the devices of
//! the project that the last search did not find, the found ones that the project does not use, those that are
//! not what the project says, and those that the search says nothing about.

use serde_json::Value;
use trust_runtime::search::compare::{compare, Comparison};
use trust_runtime::search::configured::{ConfiguredDevice, Facts};
use trust_runtime::search::{FoundDevice, Identity, SearchState};

use super::known::in_project;
use super::thing::{address_of, title_of};
use super::{Around, Asked, Canvas};
use crate::texts::search as texts;
use crate::view::types::{CompareList, CompareView, Row};

/// Why the last search cannot be compared: there is none, it still runs, or it has not looked everywhere.
pub(super) fn blocked(asked: Option<&Asked>) -> Option<&'static str> {
    let Some(asked) = asked.filter(|asked| asked.error.is_none()) else {
        return Some(texts::COMPARE_NO_SEARCH);
    };
    match asked.status.state {
        SearchState::Running => Some(texts::COMPARE_RUNNING),
        SearchState::Cancelled => Some(texts::COMPARE_CANCELLED),
        SearchState::Done => None,
    }
}

/// The comparison of the last search of `around` with the project on `canvas`.
pub(super) fn with_project(canvas: Canvas<'_>, around: &Around) -> Option<CompareView> {
    let asked = around.asked.as_ref()?;
    if blocked(Some(asked)).is_some() {
        return None;
    }
    let found = &asked.status.devices;
    let comparison = compare(
        &asked.status.searched(),
        found,
        &in_project(canvas),
        &around.choices.ignored,
    );
    Some(lists(&comparison, found))
}

fn lists(comparison: &Comparison, devices: &[FoundDevice]) -> CompareView {
    let device = |id: &str| devices.iter().find(|device| device.id == id);
    let title = |id: &str| device(id).map_or_else(|| id.to_owned(), title_of);
    let missing = comparison
        .missing
        .iter()
        .map(|device| row(kind(device), configured(device)));
    let unused = comparison.unused().map(|(id, standing)| {
        let title = title(id);
        let kinds: Vec<String> = standing
            .protocols
            .iter()
            .map(|protocol| texts::one_of(protocol.as_str()))
            .collect();
        let place = device(id).and_then(|device| place(device, &title));
        row(
            title,
            texts::unused_device(&kinds.join(", "), place.as_deref()),
        )
    });
    let differs = comparison.differs().flat_map(|(id, difference)| {
        let title = title(id);
        difference.fields.iter().map(move |field| {
            row(
                title.clone(),
                texts::difference(
                    field,
                    &fact(&difference.configured, field).unwrap_or_default(),
                    fact(&difference.found, field).as_deref(),
                ),
            )
        })
    });
    let not_compared = comparison.not_compared.iter().map(|skipped| {
        row(
            kind(&skipped.device),
            texts::not_compared(&configured(&skipped.device), skipped.reason.words()),
        )
    });
    CompareView {
        heading: texts::COMPARED.to_owned(),
        missing: list(
            texts::HEADING_MISSING,
            texts::EMPTY_MISSING,
            missing.collect(),
        ),
        unused: list(texts::HEADING_UNUSED, texts::EMPTY_UNUSED, unused.collect()),
        differs: list(
            texts::HEADING_DIFFERS,
            texts::EMPTY_DIFFERS,
            differs.collect(),
        ),
        not_compared: list(
            texts::HEADING_NOT_COMPARED,
            texts::EMPTY_NOT_COMPARED,
            not_compared.collect(),
        ),
    }
}

fn list(heading: &str, empty_text: &str, rows: Vec<Row>) -> CompareList {
    CompareList {
        heading: heading.to_owned(),
        rows,
        empty_text: empty_text.to_owned(),
    }
}

fn row(label: String, value: String) -> Row {
    Row {
        label,
        value,
        tone: None,
        wide: false,
        copy: None,
        link: None,
    }
}

/// The text of the fact `key`; `None` when the side did not say it.
fn fact(facts: &Facts, key: &str) -> Option<String> {
    match facts.get(key)? {
        Value::Null => None,
        Value::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    }
}

fn kind(device: &ConfiguredDevice) -> String {
    texts::one_of(device.protocol().as_str())
}

/// A device of the project in words: what names it, such as `10.0.0.9:502, unit 1`.
fn configured(device: &ConfiguredDevice) -> String {
    match device {
        ConfiguredDevice::ModbusTcp(modbus) => {
            texts::modbus_device(&modbus.address.to_string(), modbus.unit_id)
        }
        ConfiguredDevice::Ethercat(module) => {
            texts::ethercat_module(&module.model, module.position, &module.adapter)
        }
        ConfiguredDevice::Mqtt(broker) => broker.host.with_port(broker.port),
        ConfiguredDevice::Opcua(server) => server.host.with_port(server.port),
        ConfiguredDevice::Ads(system) => texts::ads_system(&system.ams_net_id, &system.host),
    }
}

/// Where a found device is when its title does not say it: the position of a terminal on its bus, as several of
/// one model differ by nothing else, or its address.
fn place(device: &FoundDevice, title: &str) -> Option<String> {
    device
        .finds
        .iter()
        .find_map(|find| match &find.identity {
            Identity::Ethercat(module) => Some(texts::ethercat_place(module.slot, &module.adapter)),
            _ => None,
        })
        .or_else(|| address_of(device).filter(|address| address != title))
}
