//! What the panel of an I/O device says when another one fills some of its inputs too (specification 25 §5.14):
//! whose values the program gets there, which are those of the later one in the file.

use std::collections::BTreeMap;

use super::display_name;
use crate::exchange;
use crate::texts::cards;
use crate::texts::connections as texts;
use crate::topology::{self, Endpoint};

/// The sentence for each device of `runtime` whose inputs another one fills too, by the device's ID.
pub(super) fn of(runtime: &topology::Runtime) -> BTreeMap<String, String> {
    let mut devices: Vec<(usize, &Endpoint)> = runtime
        .endpoints
        .iter()
        .filter(|endpoint| !endpoint.as_switched(true).is_off())
        .filter_map(|endpoint| {
            let instance = topology::connection_instance_id(&endpoint.id)?;
            // A client names its devices; those on an I/O driver have their place in the file.
            let (_, place) = instance.rsplit_once(':')?;
            Some((place.parse().ok()?, endpoint))
        })
        .collect();
    devices.sort_by_key(|(place, _)| *place);
    let filled: Vec<_> = devices
        .iter()
        .map(|(_, endpoint)| {
            endpoint.settings().map_or_else(Vec::new, |params| {
                exchange::filled_inputs(endpoint.protocol.trim(), params)
            })
        })
        .collect();
    let names: Vec<String> = devices
        .iter()
        .map(|(_, endpoint)| {
            let address = endpoint.address.as_deref();
            cards::named_elsewhere(&display_name(endpoint), endpoint.protocol.trim(), address)
        })
        .collect();
    exchange::same_inputs(&filled)
        .into_iter()
        .enumerate()
        .filter(|(_, same)| !same.others.is_empty())
        .map(|(device, same)| {
            let others: Vec<&str> = same
                .others
                .iter()
                .map(|&other| names[other].as_str())
                .collect();
            let name = |&wins: &usize| (wins != device).then(|| names[wins].as_str());
            let wins: Vec<Option<&str>> = same.wins.iter().map(name).collect();
            (
                devices[device].1.id.clone(),
                texts::same_inputs(&others, &wins),
            )
        })
        .collect()
}
