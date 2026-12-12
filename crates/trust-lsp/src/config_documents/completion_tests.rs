//! What completion offers in a configuration document (specification 14 §6.6.12; specification
//! 25 §12.4). Each text marks the position with `|`; each expected item is worked out by hand from
//! the program's description of the file: io.toml's sections, the mesh's settings in
//! `runtime.toml` with their kinds, values and defaults, a `fleet.toml` runtime's keys, and the
//! settings of the Modbus/TCP driver.

use std::ops::Range;

use tower_lsp::lsp_types::Url;

use super::{offers, Offer, OfferKind};

const RUNTIME_REFERENCE: &str = "[runtime.toml reference](https://johannespettersson80.github.io/\
                                 trust-platform/reference/config/runtime-toml/)";
const IO_REFERENCE: &str = "[io.toml reference](https://johannespettersson80.github.io/\
                            trust-platform/reference/config/io-toml/)";

/// What completion offers at the position that `marked` marks with `|`, in a file named `name`.
fn offered(name: &str, marked: &str) -> Option<(Range<usize>, Vec<Offer>)> {
    let offset = marked.find('|').expect("a position");
    let text = marked.replacen('|', "", 1);
    let uri = Url::parse(&format!("file:///plant/{name}")).expect("a file URI");
    let file = super::super::file_of(&uri).expect("a configuration file");
    offers(file, &text, offset)
}

fn labels(offers: &[Offer]) -> Vec<&str> {
    offers.iter().map(|offer| offer.label.as_str()).collect()
}

fn find<'o>(offers: &'o [Offer], label: &str) -> &'o Offer {
    offers
        .iter()
        .find(|offer| offer.label == label)
        .expect(label)
}

/// What a key's item shows and writes: its label, kind, detail and text, whether the text is a
/// snippet, and whether choosing it asks for the suggestions that follow.
type KeyShown<'o> = (&'o str, OfferKind, Option<&'o str>, &'o str, bool, bool);

/// What a value's item shows and writes: its label, kind, detail, text and whether it is selected
/// first.
fn shown(offers: &[Offer]) -> Vec<(&str, OfferKind, Option<&str>, &str, bool)> {
    offers
        .iter()
        .map(|offer| {
            (
                offer.label.as_str(),
                offer.kind,
                offer.detail.as_deref(),
                offer.text.as_str(),
                offer.preselect,
            )
        })
        .collect()
}

/// In a heading, the sections of `io.toml`, in the order of their names, each followed by those
/// below it: `[io]`, which the file must give, its list of drivers with each driver's `params`,
/// the single-driver form's `params`, and the list of safe values. A list's heading has double
/// brackets; each item replaces the brackets and what they hold, and documents the section with
/// its hover. Wrong behaviour caught: a list of sections offered with single brackets, which TOML
/// reads as one table, a section missed below a list, or an item that leaves the typed bracket.
#[test]
fn a_heading_offers_the_sections_of_the_file_with_their_brackets() {
    let (bytes, offers) = offered("io.toml", "[|]").expect("the sections");
    assert_eq!(bytes, 0..2);
    let headings: Vec<(&str, Option<&str>)> = offers
        .iter()
        .map(|offer| (offer.label.as_str(), offer.detail.as_deref()))
        .collect();
    assert_eq!(
        headings,
        [
            ("[io]", Some("section · required")),
            ("[[io.drivers]]", Some("list of sections · optional")),
            ("[io.drivers.params]", Some("section · optional")),
            ("[io.params]", Some("section · optional")),
            ("[[io.safe_state]]", Some("list of sections · optional")),
        ]
    );
    for offer in &offers {
        assert_eq!(offer.kind, OfferKind::Section);
        assert_eq!(offer.text, offer.label);
        assert!(!offer.snippet && !offer.again && !offer.preselect);
    }
    let io = offers[0]
        .documentation
        .as_deref()
        .expect("the hover of [io]");
    assert!(io.starts_with("**`io`** · section · required"), "{io}");
    assert!(io.ends_with(IO_REFERENCE), "{io}");
}

/// A section that another heading of the file gives is left out, but one that a list holds is
/// offered for each entry, and the heading at the position does not count. Wrong behaviour caught:
/// a second `[io]`, which TOML refuses, offered; a driver's `params` withheld from the second
/// driver; or the heading being edited withheld from itself.
#[test]
fn a_section_that_the_file_has_is_left_out_unless_a_list_holds_it() {
    let (_, offers) =
        offered("io.toml", "[io]\ndriver = \"loopback\"\n\n[|]").expect("the sections");
    assert_eq!(
        labels(&offers),
        [
            "[[io.drivers]]",
            "[io.drivers.params]",
            "[io.params]",
            "[[io.safe_state]]"
        ]
    );
    let two_drivers = "[[io.drivers]]\nname = \"loopback\"\n[io.drivers.params]\n\n\
                       [[io.drivers]]\nname = \"gpio\"\n[|]";
    let (_, offers) = offered("io.toml", two_drivers).expect("the sections");
    assert_eq!(
        labels(&offers),
        [
            "[io]",
            "[[io.drivers]]",
            "[io.drivers.params]",
            "[io.params]",
            "[[io.safe_state]]"
        ]
    );
    let (bytes, offers) = offered("io.toml", "[io.par|ams]").expect("the sections");
    assert_eq!(bytes, 0..11);
    assert!(labels(&offers).contains(&"[io.params]"));
}

/// At a key of `[runtime.mesh]`, which gives `enabled`, the mesh's other settings, A to Z, each
/// with its kind and `optional`, as its hover says them. A setting writes `name = ` and asks for
/// its values where it has some to offer: fixed choices (`role`), `true` and `false` (`tls`), or a
/// default that is one value (`listen`, `zenohd_version`). A table of names writes an inline table.
/// Wrong behaviour caught: `enabled` offered twice, a table of names written as a setting, values
/// asked for where there are none, or an item without the setting's hover.
#[test]
fn a_key_offers_the_keys_that_its_section_does_not_give_yet() {
    let (bytes, offers) =
        offered("runtime.toml", "[runtime.mesh]\nenabled = true\n|").expect("the keys");
    assert_eq!(bytes, 30..30);
    let keys: Vec<KeyShown<'_>> = offers
        .iter()
        .map(|offer| {
            (
                offer.label.as_str(),
                offer.kind,
                offer.detail.as_deref(),
                offer.text.as_str(),
                offer.snippet,
                offer.again,
            )
        })
        .collect();
    let setting = OfferKind::Setting;
    let names = "table of names and texts · optional";
    assert_eq!(
        keys,
        [
            (
                "auth_token",
                setting,
                Some("text · optional"),
                "auth_token = ",
                false,
                false
            ),
            (
                "connect",
                setting,
                Some("list of texts · optional"),
                "connect = ",
                false,
                false
            ),
            (
                "listen",
                setting,
                Some("text · optional"),
                "listen = ",
                false,
                true
            ),
            (
                "plugin_versions",
                OfferKind::Section,
                Some(names),
                "plugin_versions = { $0 }",
                true,
                false
            ),
            (
                "publish",
                setting,
                Some("list of texts · optional"),
                "publish = ",
                false,
                false
            ),
            (
                "role",
                setting,
                Some("text · optional"),
                "role = ",
                false,
                true
            ),
            (
                "subscribe",
                OfferKind::Section,
                Some(names),
                "subscribe = { $0 }",
                true,
                false
            ),
            (
                "tls",
                setting,
                Some("true or false · optional"),
                "tls = ",
                false,
                true
            ),
            (
                "zenohd_version",
                setting,
                Some("text · optional"),
                "zenohd_version = ",
                false,
                true
            ),
        ]
    );
    let role = find(&offers, "role")
        .documentation
        .as_deref()
        .expect("the hover of role");
    assert!(
        role.starts_with("**`runtime.mesh.role`** · text · optional"),
        "{role}"
    );
    assert!(role.ends_with(RUNTIME_REFERENCE), "{role}");
}

/// Where an `=` follows the key at the position, each item replaces the typed name with its name
/// alone, and the key at the position does not count as given. Wrong behaviour caught: a second
/// `=` written, `role = = "peer"`, or the edited key's own name withheld.
#[test]
fn where_an_equals_follows_a_key_writes_its_name_alone() {
    let (bytes, offers) =
        offered("runtime.toml", "[runtime.mesh]\nro| = \"peer\"").expect("the keys");
    assert_eq!(bytes, 15..17);
    assert_eq!(
        labels(&offers),
        [
            "auth_token",
            "connect",
            "enabled",
            "listen",
            "plugin_versions",
            "publish",
            "role",
            "subscribe",
            "tls",
            "zenohd_version"
        ]
    );
    for offer in &offers {
        assert_eq!(offer.text, offer.label);
        assert!(!offer.snippet && !offer.again);
    }
}

/// In an entry of a list of sections, only the keys of that entry count as given: the second
/// `[[runtime]]` of a `fleet.toml` offers `name` again, the first offers the `name` that only the
/// second gives, and each key says that a runtime must give it. Wrong behaviour caught: one
/// runtime's keys withheld from another, or a required key called optional.
#[test]
fn each_entry_of_a_list_gives_its_own_keys() {
    let (_, offers) = offered("fleet.toml", "[[runtime]]\nname = \"line-a\"\n|").expect("the keys");
    let keys: Vec<(&str, Option<&str>)> = offers
        .iter()
        .map(|offer| (offer.label.as_str(), offer.detail.as_deref()))
        .collect();
    assert_eq!(
        keys,
        [
            ("control_endpoint", Some("text · required")),
            ("path", Some("text · required")),
            ("web_port", Some("whole number · required")),
        ]
    );
    let second = "[[runtime]]\nname = \"line-a\"\n\n[[runtime]]\n|";
    let first = "[[runtime]]\n|\n\n[[runtime]]\nname = \"line-b\"";
    for marked in [second, first] {
        let (_, offers) = offered("fleet.toml", marked).expect("the keys");
        assert_eq!(
            labels(&offers),
            ["control_endpoint", "name", "path", "web_port"],
            "{marked}"
        );
    }
}

/// A key whose value is a section writes an inline table, and one whose value is a list of
/// sections a list of one inline table, as the examples write a driver's `params` and a plant's
/// `actuators`, with the cursor in the braces and the keys of the section asked for. Wrong
/// behaviour caught: `params = ` with no braces, which TOML refuses, or `actuators` not offered.
#[test]
fn a_key_that_takes_a_section_or_a_list_of_sections_writes_its_braces() {
    let (_, offers) =
        offered("io.toml", "[[io.drivers]]\nname = \"modbus-tcp\"\n|").expect("the keys");
    assert_eq!(labels(&offers), ["driver", "enabled", "params"]);
    let params = find(&offers, "params");
    assert_eq!(
        (
            params.kind,
            params.text.as_str(),
            params.snippet,
            params.again
        ),
        (OfferKind::Section, "params = { $0 }", true, true)
    );
    let (_, offers) = offered("simulation.toml", "[[plants]]\n|").expect("the keys");
    let actuators = find(&offers, "actuators");
    assert_eq!(
        (
            actuators.kind,
            actuators.text.as_str(),
            actuators.snippet,
            actuators.again
        ),
        (OfferKind::Section, "actuators = [{ $0 }]", true, true)
    );
}

/// In an inline table of a list of sections, where the `actuators` item leaves the cursor, the keys
/// of the list's entries that the inline table does not give yet, and in a value their values: a
/// plant actuator's settings besides `kind`, and for `kind` its two ways of following the command,
/// `"continuous"` first as the default (specification 46 §3.4). Wrong behaviour caught: nothing
/// offered where the `actuators` item asks for the suggestions, the plant's keys in place of the
/// actuator's, or the keys of the other entries counted as given.
#[test]
fn an_inline_table_of_a_list_offers_the_keys_and_values_of_its_entries() {
    let marked = "[[plants]]\nactuators = [{ kind = \"on-off\", | }]";
    let (bytes, offers) = offered("simulation.toml", marked).expect("the actuator's keys");
    assert_eq!(bytes, 43..43);
    assert_eq!(
        labels(&offers),
        [
            "characteristic_exponent",
            "deadband",
            "initial_applied",
            "lag_s",
            "maximum",
            "minimum",
            "minimum_off_s",
            "minimum_on_s",
            "rate_down_per_s",
            "rate_up_per_s",
            "slip_jump",
            "stiction_band"
        ]
    );
    let two = "[[plants]]\nactuators = [{ kind = \"on-off\" }, { | }]";
    let (_, offers) = offered("simulation.toml", two).expect("the second actuator's keys");
    assert!(labels(&offers).contains(&"kind"), "{:?}", labels(&offers));
    let (_, offers) = offered("simulation.toml", "[[plants]]\nactuators = [{ kind = | }]")
        .expect("the actuator's kinds");
    let choice = OfferKind::Choice;
    assert_eq!(
        shown(&offers),
        [
            (
                "\"continuous\"",
                choice,
                Some("default"),
                "\"continuous\"",
                true
            ),
            ("\"on-off\"", choice, None, "\"on-off\"", false),
        ]
    );
    assert_eq!(
        offers[0].documentation.as_deref(),
        Some("Follows the command.")
    );
}

/// In a driver's `params`, the settings of the driver that the entry names, besides the ones that
/// the inline table gives: for `modbus-tcp`, its settings without `address`, among them the
/// device's expected identity, `vendor_name`, `product_code` and `revision` (specification 11,
/// "Compare with the project"), each with its hover below `io.drivers[].params`. Wrong behaviour
/// caught: no keys in `params`, whose keys the file's own schema leaves open, or the settings of
/// another driver.
#[test]
fn a_drivers_params_offer_the_settings_of_the_driver() {
    let marked = "[[io.drivers]]\nname = \"modbus-tcp\"\n\
                  params = { address = \"192.0.2.10:502\", |}";
    let (_, offers) = offered("io.toml", marked).expect("the driver's settings");
    assert_eq!(
        labels(&offers),
        [
            "input_function",
            "input_points",
            "input_start",
            "on_error",
            "output_function",
            "output_points",
            "output_start",
            "product_code",
            "revision",
            "timeout_ms",
            "unit_id",
            "vendor_name"
        ]
    );
    assert_eq!(
        find(&offers, "input_points").text,
        "input_points = [{ $0 }]"
    );
    let unit_id = find(&offers, "unit_id");
    assert_eq!(unit_id.detail.as_deref(), Some("whole number · optional"));
    let hover = unit_id
        .documentation
        .as_deref()
        .expect("the hover of unit_id");
    assert!(
        hover.starts_with(
            "**`io.drivers[].params.unit_id`** · whole number · optional\n\n\
             The unit identifier that every request carries, 0 to 255."
        ),
        "{hover}"
    );
}

/// In a value of fixed choices, its values as the file writes them, each with what it means, the
/// default marked and selected first, also on a line between entries; after an `=` with no space,
/// each value after a space; and in a typed text, the item replaces the text. Wrong behaviour
/// caught: a value without its quotes, `role =peer`, a typed `"cl"` left beside the chosen value,
/// no default, or no values on a line between entries.
#[test]
fn a_value_offers_its_fixed_choices_with_the_default_first_selected() {
    let (bytes, offers) = offered("runtime.toml", "[runtime.mesh]\nrole = |").expect("the values");
    assert_eq!(bytes, 22..22);
    let choice = OfferKind::Choice;
    assert_eq!(
        shown(&offers),
        [
            ("\"peer\"", choice, Some("default"), "\"peer\"", true),
            ("\"client\"", choice, None, "\"client\"", false),
            ("\"router\"", choice, None, "\"router\"", false),
        ]
    );
    assert_eq!(
        offers[1].documentation.as_deref(),
        Some("Only connects to `connect`.")
    );
    let (bytes, offers) = offered("runtime.toml", "[runtime.mesh]\nrole =|").expect("the values");
    assert_eq!(bytes, 21..21);
    assert_eq!(offers[0].text, " \"peer\"");
    let between = "[runtime.mesh]\nrole = |\nenabled = true";
    let (bytes, offers) = offered("runtime.toml", between).expect("the values");
    assert_eq!(bytes, 22..22);
    assert_eq!(labels(&offers), ["\"peer\"", "\"client\"", "\"router\""]);
    let (bytes, offers) =
        offered("runtime.toml", "[runtime.mesh]\nrole = \"cl|\"").expect("the values");
    assert_eq!(bytes, 22..26);
    assert_eq!(labels(&offers), ["\"peer\"", "\"client\"", "\"router\""]);
}

/// A `true` or `false` setting offers both, its default selected; a setting whose default is one
/// value offers it, a text in quotes where TOML does not read the default as a text, and a number
/// as it is; a driver's setting offers its driver's values. Wrong behaviour caught: a text's
/// default written bare, `listen = 0.0.0.0:5200`, which TOML refuses, or a driver's values missed.
#[test]
fn a_value_offers_true_and_false_and_the_default() {
    let value = OfferKind::Value;
    let values = |file: &str, marked: &str| offered(file, marked).expect("the values").1;
    assert_eq!(
        shown(&values("runtime.toml", "[runtime.mesh]\ntls = |")),
        [
            ("true", value, None, "true", false),
            ("false", value, Some("default"), "false", true),
        ]
    );
    assert_eq!(
        shown(&values("runtime.toml", "[runtime.mesh]\nlisten = |")),
        [(
            "\"0.0.0.0:5200\"",
            value,
            Some("default"),
            "\"0.0.0.0:5200\"",
            true
        )]
    );
    assert_eq!(
        labels(&values(
            "runtime.toml",
            "[runtime.mesh]\nzenohd_version = |"
        )),
        ["\"1.7.2\""]
    );
    let modbus = "[[io.drivers]]\nname = \"modbus-tcp\"\nparams = { ";
    let on_error = values("io.toml", &format!("{modbus}on_error = |}}"));
    assert_eq!(
        shown(&on_error),
        [
            (
                "\"fault\"",
                OfferKind::Choice,
                Some("default"),
                "\"fault\"",
                true
            ),
            ("\"warn\"", OfferKind::Choice, None, "\"warn\"", false),
            ("\"ignore\"", OfferKind::Choice, None, "\"ignore\"", false),
        ]
    );
    assert_eq!(
        on_error[1].documentation.as_deref(),
        Some(
            "Keeps the resource running, with the driver's health degraded. \
             Also written `warning`."
        )
    );
    assert_eq!(
        shown(&values("io.toml", &format!("{modbus}unit_id = |}}"))),
        [("1", value, Some("default"), "1", true)]
    );
}

/// Nothing is offered in a comment, after an entry's value, inside a list, on a line that TOML
/// cannot read, for a value with none to offer, such as a list of texts or a driver's `params`, or
/// in a table that the file does not take. Wrong behaviour caught: keys offered in a comment or
/// after a complete entry, or an empty list of items shown as an empty suggestion box.
#[test]
fn nothing_is_offered_where_the_place_takes_nothing() {
    for (file, marked) in [
        ("runtime.toml", "[runtime.mesh]\n# ro|"),
        ("runtime.toml", "[runtime.mesh]\nrole = \"peer\" |"),
        ("runtime.toml", "[runtime.mesh]\nconnect = [|]"),
        ("runtime.toml", "[runtime.mesh]\nrole peer|"),
        ("runtime.toml", "[runtime.mesh]\nconnect = |"),
        (
            "io.toml",
            "[[io.drivers]]\nname = \"modbus-tcp\"\nparams = |",
        ),
        ("runtime.toml", "[nonsense]\n|"),
    ] {
        assert_eq!(offered(file, marked), None, "{marked}");
    }
}
