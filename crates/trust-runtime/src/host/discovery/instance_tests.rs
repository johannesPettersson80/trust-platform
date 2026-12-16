//! The instance name that announces a runtime, and the removal of a service whatever its instance
//! name (specification 11, runtime discovery; checklist G716). Every expected value is worked out by
//! hand; nothing here starts mDNS.

use super::*;

/// A runtime name of 60 bytes: `truST-` before it makes 66, more than the 63 that a DNS label holds.
const LONG_NAME: &str = "Bottling_Line_7_Filler_Main_Conveyor_Drive_Station_Unit_0042";

/// The full mDNS name of the service with the instance name `instance`.
fn fullname(instance: &str) -> String {
    format!("{instance}.{SERVICE_TYPE}")
}

/// An entry of the runtime with the ID `id` and the name `name`.
fn entry(id: &str, name: &str) -> DiscoveryEntry {
    DiscoveryEntry {
        id: SmolStr::new(id),
        name: SmolStr::new(name),
        addresses: Vec::new(),
        web_port: Some(8080),
        web_tls: false,
        mesh_port: None,
        control: None,
        host_group: None,
        site: None,
        last_seen_ns: 1,
    }
}

/// The IDs of `entries`, in their order.
fn ids(entries: &IndexMap<SmolStr, DiscoveryEntry>) -> Vec<&str> {
    entries.keys().map(SmolStr::as_str).collect()
}

/// The instance name is `<service_name>-<runtime name>` up to 58 bytes, and a longer one is cut at
/// the last character boundary at or before byte 58: `truST-` is 6 bytes, so a runtime name keeps
/// its first 52 bytes, and a 2-byte `Ö` that would end at byte 59 goes, leaving 57 bytes. Wrong
/// behaviour caught: no shortening (a name over 63 bytes is never sent, checklist G716), a cut at
/// 63 bytes, which leaves no room for the ` (2)` that mDNS appends to a name another service holds,
/// or a cut inside a character.
#[test]
fn an_instance_name_is_shortened_at_a_character_boundary_to_58_bytes() {
    let a = |count: usize| "A".repeat(count);
    let long_service = "S".repeat(70);
    for (service_name, runtime_name, expected) in [
        (
            "truST",
            "MarkerRes".to_string(),
            "truST-MarkerRes".to_string(),
        ),
        ("truST", a(52), format!("truST-{}", a(52))),
        ("truST", a(53), format!("truST-{}", a(52))),
        (
            "truST",
            LONG_NAME.to_string(),
            "truST-Bottling_Line_7_Filler_Main_Conveyor_Drive_Station_U".to_string(),
        ),
        ("truST", format!("{}ÖB", a(51)), format!("truST-{}", a(51))),
        (long_service.as_str(), "Main".to_string(), "S".repeat(58)),
    ] {
        let name = instance_name(service_name, &runtime_name);
        assert_eq!(name, expected, "{service_name}-{runtime_name}");
    }
    assert_eq!(instance_name("truST", LONG_NAME).len(), 58);
    assert_eq!(instance_name("truST", &format!("{}ÖB", a(51))).len(), 57);
}

/// A removal takes away the runtime that its own service resolved to, also when the service's name
/// was shortened. Wrong behaviour caught: a removal matched only by the name's `-<runtime name>`
/// ending, which a shortened name lacks, so a stopped runtime with a long name stayed listed.
#[test]
fn a_removal_takes_away_the_runtime_that_its_own_service_resolved_to() {
    let long = fullname(&instance_name("truST", LONG_NAME));
    let marker = fullname("truST-MarkerRes");
    let mut sightings = Sightings::default();
    let mut entries = IndexMap::new();
    sightings.resolved(&long, entry("long-1", LONG_NAME), &mut entries);
    sightings.resolved(&marker, entry("marker-1", "MarkerRes"), &mut entries);

    sightings.removed(&long, &mut entries);
    assert_eq!(ids(&entries), ["marker-1"], "the long name's runtime goes");
    sightings.removed(&marker, &mut entries);
    assert!(entries.is_empty(), "{entries:?}");
}

/// Two runtimes named `Main`: mDNS renamed the later one's service `truST-Main (2)`. Each removal
/// takes away its own runtime alone. Wrong behaviour caught: the removal of `truST-Main` took away
/// both runtimes named `Main`, and that of `truST-Main (2)` none, since it does not end in `-Main`.
#[test]
fn a_removal_takes_away_only_its_own_runtime_when_two_share_a_name() {
    let first = fullname("truST-Main");
    let renamed = fullname("truST-Main (2)");
    let mut sightings = Sightings::default();
    let mut entries = IndexMap::new();
    sightings.resolved(&first, entry("main-1", "Main"), &mut entries);
    sightings.resolved(&renamed, entry("main-2", "Main"), &mut entries);

    sightings.removed(&first, &mut entries);
    assert_eq!(ids(&entries), ["main-2"], "only the first runtime goes");
    sightings.removed(&renamed, &mut entries);
    assert!(entries.is_empty(), "{entries:?}");
}

/// A name belongs to one service at a time: when `truST-Pump` resolves to another runtime ID, the
/// runtime that it resolved to before is gone, as when a spare controller with the same project
/// replaces one that broke and so sent no goodbye. A second resolution of the same runtime keeps
/// it. A runtime that restarted under a new name keeps its entry when its old name goes. Wrong
/// behaviour caught: the runtime before stayed listed after its name went to another one, for as
/// long as the other one announced it; a runtime that dropped from the list when its own name
/// resolved again; or a runtime that went from the list while its new name still announced it.
#[test]
fn a_runtime_is_listed_while_one_of_its_services_resolves_to_it() {
    let pump = fullname("truST-Pump");
    let mut sightings = Sightings::default();
    let mut entries = IndexMap::new();
    sightings.resolved(&pump, entry("pump-old", "Pump"), &mut entries);
    sightings.resolved(&pump, entry("pump-new", "Pump"), &mut entries);
    assert_eq!(
        ids(&entries),
        ["pump-new"],
        "the name went to another runtime"
    );
    sightings.resolved(&pump, entry("pump-new", "Pump"), &mut entries);
    assert_eq!(
        ids(&entries),
        ["pump-new"],
        "the name resolved to the same runtime again"
    );

    let old = fullname("truST-Old");
    let new = fullname("truST-New");
    sightings.resolved(&old, entry("press-1", "Old"), &mut entries);
    sightings.resolved(&new, entry("press-1", "New"), &mut entries);
    sightings.removed(&old, &mut entries);
    assert_eq!(
        ids(&entries),
        ["pump-new", "press-1"],
        "its new name announces it"
    );
    assert_eq!(entries["press-1"].name, "New");
    sightings.removed(&new, &mut entries);
    assert_eq!(ids(&entries), ["pump-new"]);
}

/// The removal of a service that this browse never resolved takes away the entries that its name
/// names, as before: an entry whose runtime name ends the instance name. Wrong behaviour caught: such
/// a removal ignored, so an entry that came from elsewhere stayed after its runtime went.
#[test]
fn a_removal_of_a_service_never_resolved_takes_away_the_runtime_that_its_name_names() {
    let mut sightings = Sightings::default();
    let mut entries = IndexMap::new();
    entries.insert(SmolStr::new("a-1"), entry("a-1", "runtime-a"));
    entries.insert(SmolStr::new("b-1"), entry("b-1", "runtime-b"));

    sightings.removed(&fullname("truST-runtime-a"), &mut entries);
    assert_eq!(ids(&entries), ["b-1"]);
}
