//! The driver whose setting a key inside `params` in `io.toml` is (specification 25 §12.2): the
//! one that the key's entry names, by `name` or `driver`, or the `[io]` table's `driver`. Of the
//! drivers, `loopback` takes no settings and `modbus-tcp` describes its own, so a key that finds
//! the Modbus/TCP driver's settings found that driver. Each expected answer is read by hand from
//! the document.

use super::settings_below;
use crate::config_documents::key_path::read;

/// For the key at the `nth` (from 1) occurrence of `key` in `document`: how many of its names
/// reach `params`, and whether the settings found describe `key`.
fn settings_of(document: &str, key: &str, nth: usize) -> Option<(usize, bool)> {
    let start = document
        .match_indices(key)
        .nth(nth - 1)
        .unwrap_or_else(|| panic!("{key} occurs {nth} times"))
        .0;
    let (found, entries) = read(document, start);
    let found = found.expect("a key at the offset");
    settings_below(&found, &entries)
        .map(|(params, schema)| (params, schema["properties"].get(key).is_some()))
}

/// In the single-driver form, a key in `params` is the setting of the `[io]` table's `driver`,
/// written before or after `params`, by any of its names, also in an `[io.params]` heading. Wrong
/// behaviour caught: `[io.params]`'s settings without a hover, or a driver read only when it comes
/// first.
#[test]
fn a_key_in_the_single_drivers_params_is_that_drivers_setting() {
    let heading = "[io]\ndriver = \"modbus-tcp\"\n\n[io.params]\nunit_id = 2\n";
    assert_eq!(settings_of(heading, "unit_id", 1), Some((2, true)));
    let after = "[io]\nparams = { unit_id = 2 }\ndriver = \"modbus_tcp\"\n";
    assert_eq!(settings_of(after, "unit_id", 1), Some((2, true)));
}

/// With `[[io.drivers]]` headings, a key in `params` is the setting of the driver that its own
/// entry names, before or after `params`, also below an `[io.drivers.params]` heading: the first
/// entry's `loopback` takes no settings, the second's `modbus-tcp` describes `unit_id`. Wrong
/// behaviour caught: the first entry's driver, or the last one's, used for every entry.
#[test]
fn a_key_in_an_entrys_params_is_the_setting_of_the_entrys_driver() {
    let entries = "[[io.drivers]]\nname = \"loopback\"\nparams = { unit_id = 2 }\n\n\
                   [[io.drivers]]\nparams = { unit_id = 3 }\nname = \"modbus-tcp\"\n";
    assert_eq!(settings_of(entries, "unit_id", 1), None);
    assert_eq!(settings_of(entries, "unit_id", 2), Some((3, true)));
    let sub_heading =
        "[[io.drivers]]\ndriver = \"modbus-tcp\"\n\n[io.drivers.params]\nunit_id = 2\n";
    assert_eq!(settings_of(sub_heading, "unit_id", 1), Some((3, true)));
    let second = "[[io.drivers]]\nname = \"loopback\"\n\n[[io.drivers]]\nname = \"modbus-tcp\"\n\n\
                  [io.drivers.params]\nunit_id = 2\n";
    assert_eq!(settings_of(second, "unit_id", 1), Some((3, true)));
}

/// With the entries written inline, `drivers = [{ ... }, { ... }]`, a key in `params` is the
/// setting of the driver that its own inline table names, also while the user is still typing the
/// entry and none of its brackets is closed yet. Wrong behaviour caught: a driver read from the
/// other inline table of the list, or none for an entry being typed.
#[test]
fn a_key_in_an_inline_entrys_params_is_the_setting_of_that_entrys_driver() {
    let inline = "[io]\ndrivers = [\n  { driver = \"modbus-tcp\", params = { unit_id = 2 } },\n  \
                  { name = \"loopback\", params = { unit_id = 3 } },\n]\n";
    assert_eq!(settings_of(inline, "unit_id", 1), Some((3, true)));
    assert_eq!(settings_of(inline, "unit_id", 2), None);
    let typing = "[io]\ndrivers = [{ name = \"modbus-tcp\", params = { unit_id = 2";
    assert_eq!(settings_of(typing, "unit_id", 1), Some((3, true)));
}

/// A key in `params` where no driver is named has no driver's settings, also in an entry that
/// names none before one that does. `params` itself reaches the driver's settings with all of its
/// names, to list them below `io.toml`'s own description of `params`, and is no setting of the
/// driver. Wrong behaviour caught: a driver's settings guessed, an entry described by the next
/// entry's driver, or `params` described as a setting of the driver.
#[test]
fn no_driver_named_gives_no_drivers_settings() {
    assert_eq!(
        settings_of("[io.params]\nunit_id = 2\n", "unit_id", 1),
        None
    );
    let unnamed_first =
        "[[io.drivers]]\nparams = { unit_id = 2 }\n\n[[io.drivers]]\nname = \"modbus-tcp\"\n";
    assert_eq!(settings_of(unnamed_first, "unit_id", 1), None);
    let params = "[io]\ndriver = \"modbus-tcp\"\nparams = {}\n";
    assert_eq!(settings_of(params, "params", 1), Some((2, false)));
}
