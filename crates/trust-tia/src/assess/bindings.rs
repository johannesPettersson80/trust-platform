//! Flat process image bit proposals for specification 53 §5.1.

use std::collections::BTreeMap;

use serde::Serialize;

use super::Schedule;
use crate::{Application, Area, Binding, Inventory};

/// A proposed address spelling, independent of the target module and partition.
#[derive(Debug, Serialize)]
pub struct BitMapping<'a> {
    pub path: &'a str,
    pub address: String,
}

impl<'a> BitMapping<'a> {
    pub(crate) fn from_binding(source: &'a Binding) -> Option<Self> {
        let area = match source.area {
            Area::Input => 'I',
            Area::Output => 'Q',
            Area::Memory => return None,
        };
        let bit = source.bit?;
        // The byte alone cannot distinguish a flat leaf from an IEC path.
        let byte = source.byte;
        if bit > 7 || source.address != format!("%{area}X{byte}.{bit}") {
            return None;
        }
        Some(Self {
            path: &source.path,
            address: format!("%{area}{byte}.{bit}"),
        })
    }
}

impl Schedule {
    pub(super) fn bindings<'a>(
        &mut self,
        app: &'a Application,
        target: Option<&Inventory>,
    ) -> Vec<BitMapping<'a>> {
        let links = target.and_then(|t| t.bindings.as_deref());
        if target.is_some() && links.is_none() {
            self.missing("target.bindings", "missing_bindings");
        }
        let mut mapped = BTreeMap::new();
        for link in links.unwrap_or_default() {
            if mapped.insert(&link.path, link).is_some() {
                self.reject(&link.path, "duplicate_binding");
            }
        }
        let partition = target.and_then(|t| t.event.as_ref()?.partition);
        let mut proposals = Vec::new();
        let mut counts = BTreeMap::new();
        for source in &app.bindings {
            let link = mapped.remove(&source.path);
            if source.area == Area::Memory {
                self.reject(&source.path, "marker_outside_partition");
                continue;
            }
            let proposed = BitMapping::from_binding(source);
            let address_matches = link.and_then(|link| link.address.as_ref()).map(|address| {
                address == &source.address
                    || proposed.as_ref().is_some_and(|bit| &bit.address == address)
            });
            if let Some(bit) = proposed {
                *counts.entry(&source.address).or_insert(0usize) += 1;
                proposals.push(bit);
            } else {
                self.missing(&source.path, "unverified_io_shape");
            }
            if links.is_none() {
                continue;
            }
            let Some(link) = link else {
                self.missing(&source.path, "unbound_io");
                continue;
            };
            self.check(
                &format!("{}.address", source.path),
                address_matches,
                "address_mismatch",
            );
            if link.partition.is_none() {
                self.missing(&format!("{}.partition", source.path), "missing_observation");
            } else if partition.is_some() && partition != link.partition {
                self.reject(&source.path, "partition_mismatch");
            }
        }
        for source in &app.bindings {
            if counts.get(&source.address).is_some_and(|&n| n > 1) {
                self.reject(&source.path, "overlapping_bit");
            }
        }
        for path in mapped.keys() {
            self.reject(path, "unexpected_binding");
        }
        proposals
    }
}
