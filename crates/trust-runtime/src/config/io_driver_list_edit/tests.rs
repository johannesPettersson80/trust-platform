use serde_json::json;

use super::*;
use crate::config::io_config_from_text;

/// The drivers of `text` as the runtime reads them: name, parameters and `enabled`.
fn drivers(text: &str) -> Vec<(String, serde_json::Value, bool)> {
    io_config_from_text(text)
        .expect("a valid I/O configuration")
        .drivers
        .iter()
        .map(|driver| {
            let params = serde_json::to_value(&driver.params).expect("parameters as JSON");
            (driver.name.to_string(), params, driver.enabled)
        })
        .collect()
}

fn params(entries: &[(&str, serde_json::Value)]) -> Vec<(String, serde_json::Value)> {
    entries
        .iter()
        .map(|(key, value)| ((*key).to_owned(), value.clone()))
        .collect()
}

/// Two Modbus/TCP couplers of one line, the second disabled, with comments, as Devices &
/// Connections writes them.
const TWO_COUPLERS: &str = r#"# Line A field devices

# The filling station's coupler
[[io.drivers]]
name = "modbus-tcp"
[io.drivers.params]
address = "10.0.0.2:502" # filling
unit_id = 1

# The capping station's coupler
[[io.drivers]]
name = "modbus-tcp"
enabled = false
[io.drivers.params]
address = "10.0.0.3:502" # capping
unit_id = 2 # set on the coupler's front panel
"#;

/// The first coupler of [`TWO_COUPLERS`] alone, as it is written there.
const FIRST_COUPLER: &str = r#"# Line A field devices

# The filling station's coupler
[[io.drivers]]
name = "modbus-tcp"
[io.drivers.params]
address = "10.0.0.2:502" # filling
unit_id = 1
"#;

/// One board's GPIO in the `driver` and `params` form, with its outputs' safe values.
const ONE_BOARD: &str = r#"# The press's I/O
[io]
# The board's own pins
driver = "gpio"

# Pins of the press
[io.params]
chip = "/dev/gpiochip0" # the 40-pin header
outputs = [{ address = "%QX0.0", line = 27 }]

# The press stops with its valve closed
[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
"#;

/// Specification 11, I/O configuration routes: an add puts the new driver after the last one,
/// enabled, with its parameters, and every other line and comment stays as it is written, so the
/// second coupler of one name keeps its `enabled = false` and its comments. Catches an add that
/// rewrites the file from its values, one that merges drivers of one name, and one that writes the
/// new driver anywhere but last.
#[test]
fn a_driver_added_after_two_of_its_name_keeps_every_line_before_it() {
    let added = add_io_driver(
        TWO_COUPLERS,
        "modbus-tcp",
        &params(&[("address", json!("10.0.0.4:502")), ("unit_id", json!(3))]),
    )
    .expect("add");

    assert!(added.starts_with(TWO_COUPLERS), "{added}");
    assert_eq!(
        drivers(&added),
        [
            (
                "modbus-tcp".to_owned(),
                json!({ "address": "10.0.0.2:502", "unit_id": 1 }),
                true
            ),
            (
                "modbus-tcp".to_owned(),
                json!({ "address": "10.0.0.3:502", "unit_id": 2 }),
                false
            ),
            (
                "modbus-tcp".to_owned(),
                json!({ "address": "10.0.0.4:502", "unit_id": 3 }),
                true
            ),
        ]
    );
    // The new driver's parameters are a table of their own, in the order given.
    assert!(
        added.ends_with("[io.drivers.params]\naddress = \"10.0.0.4:502\"\nunit_id = 3\n"),
        "{added}"
    );
}

/// Specification 11, I/O configuration routes: a file of the `driver` and `params` form holds its
/// driver and the new one as `[[io.drivers]]` entries after an add, the stored driver first with
/// its name, the comment before it and its parameters as written, and the safe state stays after
/// the drivers with its comment. Catches an add that drops the stored driver, one that leaves the
/// `driver` key beside the new `drivers` (which the runtime refuses), and one that drops comments.
#[test]
fn a_driver_added_to_a_file_of_one_driver_makes_it_a_file_of_driver_tables() {
    let added = add_io_driver(
        ONE_BOARD,
        "modbus-tcp",
        &params(&[("address", json!("10.0.0.4:502"))]),
    )
    .expect("add");

    assert_eq!(
        drivers(&added),
        [
            (
                "gpio".to_owned(),
                json!({
                    "chip": "/dev/gpiochip0",
                    "outputs": [{ "address": "%QX0.0", "line": 27 }],
                }),
                true
            ),
            (
                "modbus-tcp".to_owned(),
                json!({ "address": "10.0.0.4:502" }),
                true
            ),
        ]
    );
    for comment in [
        "# The press's I/O",
        "# The board's own pins",
        "# Pins of the press",
        "chip = \"/dev/gpiochip0\" # the 40-pin header",
        "# The press stops with its valve closed",
    ] {
        assert!(added.contains(comment), "{comment} in {added}");
    }
    let last_driver = added.rfind("[[io.drivers]]").expect("driver tables");
    let safe_state = added.find("[[io.safe_state]]").expect("the safe state");
    assert!(last_driver < safe_state, "{added}");
    assert_eq!(
        io_config_from_text(&added)
            .expect("a valid I/O configuration")
            .safe_state
            .outputs
            .len(),
        1
    );
}

/// Specification 11, I/O configuration routes: an entry of a `drivers = [ … ]` list is added as an
/// inline table, laid out as the list's last entry is, and the comment in the list stays. Catches
/// an add that turns the list into tables or lays it out again.
#[test]
fn a_driver_added_to_a_list_is_laid_out_as_its_last_entry() {
    let text = r#"[io]
drivers = [
  { name = "modbus-tcp", params = { address = "10.0.0.2:502" } }, # filling
  { name = "mqtt", params = { broker = "10.0.0.9:1883" } }
]
"#;
    let added =
        add_io_driver(text, "gpio", &params(&[("backend", json!("libgpiod"))])).expect("add");

    assert_eq!(
        added,
        r#"[io]
drivers = [
  { name = "modbus-tcp", params = { address = "10.0.0.2:502" } }, # filling
  { name = "mqtt", params = { broker = "10.0.0.9:1883" } },
  { name = "gpio", params = { backend = "libgpiod" } }
]
"#
    );
}

/// Specification 11, I/O configuration routes: in a list whose last entry ends with a comma, the new
/// entry ends with one too, and the comment at the end of the last entry's line stays on that line.
/// Catches an add that moves the comment to the new driver.
#[test]
fn a_driver_added_to_a_list_with_a_closing_comma_keeps_the_comment_of_the_line_before() {
    let text = "[io]\ndrivers = [\n  { name = \"mqtt\" }, # plant\n]\n";

    assert_eq!(
        add_io_driver(text, "loopback", &[]).expect("add"),
        "[io]\ndrivers = [\n  { name = \"mqtt\" }, # plant\n  { name = \"loopback\", params = {} },\n]\n"
    );
}

/// Specification 11, I/O configuration routes: an entry removed from a list of lines takes its own
/// comments, the line above it and the comment at the end of its line, and the comment at the end
/// of the line before it stays there, also when the last entry is removed. Catches a remove that
/// drops the comment of the line before the entry, which toml_edit keeps with the entry, or that
/// leaves one entry's comment on another driver.
#[test]
fn an_entry_removed_from_a_list_takes_its_own_comments() {
    let text = "[io]\ndrivers = [ # line A\n  { name = \"modbus-tcp\" }, # filling\n  # the plant broker\n  { name = \"mqtt\" }, # plant\n  { name = \"loopback\" } # bench\n]\n";

    assert_eq!(
        remove_io_driver(text, 0).expect("remove the coupler"),
        "[io]\ndrivers = [ # line A\n  # the plant broker\n  { name = \"mqtt\" }, # plant\n  { name = \"loopback\" } # bench\n]\n"
    );
    assert_eq!(
        remove_io_driver(text, 1).expect("remove the broker"),
        "[io]\ndrivers = [ # line A\n  { name = \"modbus-tcp\" }, # filling\n  { name = \"loopback\" } # bench\n]\n"
    );
    assert_eq!(
        remove_io_driver(text, 2).expect("remove the bench"),
        "[io]\ndrivers = [ # line A\n  { name = \"modbus-tcp\" }, # filling\n  # the plant broker\n  { name = \"mqtt\" } # plant\n]\n"
    );
}

/// Specification 11, I/O configuration routes: a file whose list of drivers is empty holds the new
/// driver as its one entry. Catches an add that leaves the empty list, which the runtime refuses.
#[test]
fn a_driver_added_to_an_empty_list_is_its_one_entry() {
    let added = add_io_driver("[io]\ndrivers = []\n", "simulated", &[]).expect("add");

    assert_eq!(drivers(&added), [("simulated".to_owned(), json!({}), true)]);
}

/// Specification 11, I/O configuration routes: a remove takes out the driver at its place, the
/// second of two of one name, with its comments, and the first stays exactly as it is written.
/// Catches a remove of the first driver of the name, and one that rewrites the file.
#[test]
fn the_second_of_two_drivers_of_one_name_is_removed_and_the_first_stays_as_written() {
    let removed = remove_io_driver(TWO_COUPLERS, 1).expect("remove");

    assert_eq!(removed, FIRST_COUPLER);
}

/// Specification 11, I/O configuration routes: the first of two drivers is removed, and the second
/// keeps its comments and its `enabled = false`. Catches a remove that counts places from the end.
#[test]
fn the_first_of_two_drivers_is_removed_and_the_second_keeps_its_enabled() {
    let removed = remove_io_driver(TWO_COUPLERS, 0).expect("remove");

    assert_eq!(
        drivers(&removed),
        [(
            "modbus-tcp".to_owned(),
            json!({ "address": "10.0.0.3:502", "unit_id": 2 }),
            false
        )]
    );
    assert!(removed.starts_with("# Line A field devices\n"), "{removed}");
    assert!(
        removed.contains("# The capping station's coupler"),
        "{removed}"
    );
    assert!(
        removed.contains("unit_id = 2 # set on the coupler's front panel"),
        "{removed}"
    );
    assert!(!removed.contains("filling"), "{removed}");
}

/// Specification 11, I/O configuration routes: `io.toml` needs a driver, so the last driver gives
/// way to the loopback driver without parameters, in the form that the file holds, and the other
/// lines stay. Catches a remove that leaves a file without a driver, which the runtime refuses, and
/// one that keeps the removed driver.
#[test]
fn the_last_driver_gives_way_to_the_loopback_driver_in_every_form() {
    let loopback = [("loopback".to_owned(), json!({}), true)];

    let tables = remove_io_driver(FIRST_COUPLER, 0).expect("remove from tables");
    assert_eq!(drivers(&tables), loopback);
    assert!(tables.starts_with("# Line A field devices\n"), "{tables}");

    let single = remove_io_driver(ONE_BOARD, 0).expect("remove from the single form");
    assert_eq!(drivers(&single), loopback);
    assert!(
        single.contains("# The board's own pins\ndriver = \"loopback\"\n"),
        "{single}"
    );
    assert!(
        single.contains("# Pins of the press\n[io.params]\n"),
        "{single}"
    );
    assert!(
        single.contains("# The press stops with its valve closed"),
        "{single}"
    );

    let list = remove_io_driver(
        "[io]\ndrivers = [{ name = \"mqtt\", params = { broker = \"10.0.0.9:1883\" } }]\n",
        0,
    )
    .expect("remove from a list");
    assert_eq!(
        list,
        "[io]\ndrivers = [{ name = \"loopback\", params = {} }]\n"
    );
}

/// Specification 11, I/O configuration routes: a remove names a place among the drivers, and a
/// place without a driver is refused without quoting the file, which may hold credentials. Catches
/// a remove that removes the last driver for a place past it.
#[test]
fn a_remove_of_a_place_without_a_driver_is_refused_without_quoting_the_file() {
    for (text, place) in [(TWO_COUPLERS, 2), (ONE_BOARD, 1)] {
        let error = remove_io_driver(text, place).expect_err("no driver at the place");
        let message = error.to_string();
        assert!(message.contains(&format!("no driver {place}")), "{message}");
        assert!(!message.contains("10.0.0"), "{message}");
    }
}

/// Specification 11, I/O configuration routes: a replace puts one driver in the place of every
/// driver, and the comment before them and the safe state stay. Catches a replace that keeps one
/// of the old drivers, and one that drops the safe state.
#[test]
fn a_replace_puts_one_driver_in_the_place_of_every_driver() {
    let text = format!(
        "{TWO_COUPLERS}\n[[io.safe_state]]\naddress = \"%QX0.0\"\nvalue = \"FALSE\" # valve closed\n"
    );
    let replaced = replace_io_drivers(
        &text,
        "gpio",
        &params(&[
            ("backend", json!("libgpiod")),
            ("chip", json!("/dev/gpiochip0")),
        ]),
    )
    .expect("replace");

    assert_eq!(
        drivers(&replaced),
        [(
            "gpio".to_owned(),
            json!({ "backend": "libgpiod", "chip": "/dev/gpiochip0" }),
            true
        )]
    );
    assert!(
        replaced.starts_with("# Line A field devices\n"),
        "{replaced}"
    );
    assert!(
        replaced.contains("value = \"FALSE\" # valve closed"),
        "{replaced}"
    );
    assert!(!replaced.contains("modbus-tcp"), "{replaced}");
}

/// Specification 11, I/O configuration routes: a replace keeps a file of the `driver` and `params`
/// form so, its parameters a table of their own with its header and comment, written in the order
/// given. Catches a replace that turns the file into driver tables, and one that keeps an old
/// parameter.
#[test]
fn a_replace_keeps_the_form_of_a_file_of_one_driver() {
    let replaced = replace_io_drivers(
        ONE_BOARD,
        "simulated",
        &params(&[("input_count", json!(8)), ("mode", json!("static"))]),
    )
    .expect("replace");

    assert_eq!(
        replaced,
        r#"# The press's I/O
[io]
# The board's own pins
driver = "simulated"

# Pins of the press
[io.params]
input_count = 8
mode = "static"

# The press stops with its valve closed
[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
"#
    );
}

/// Specification 11, I/O configuration routes. Catches a file with a driver in both forms, which the runtime
/// refuses, whose list goes without a word when one of the two is changed.
#[test]
fn a_file_with_both_forms_is_refused() {
    let text = "[io]\ndriver = \"loopback\"\n\n[[io.drivers]]\nname = \"mqtt\"\n";
    for refused in [
        add_io_driver(text, "gpio", &[]).expect_err("both forms"),
        remove_io_driver(text, 0).expect_err("both forms"),
        set_driver_enabled(text, 0, false).expect_err("both forms"),
    ] {
        assert!(refused.to_string().contains(BOTH_DRIVER_FORMS), "{refused}");
    }
}
