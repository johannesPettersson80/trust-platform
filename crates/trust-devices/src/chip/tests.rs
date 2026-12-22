//! The settings of a chip as the user sees and changes them (specification 34 TARGET-02), against a
//! chip that a thread plays over TCP.

use serde_json::{json, Value};
use trust_runtime::security::SECRET_MARKER;
use trust_test_support::fake_chip::{ChipState, FakeChip};

use super::{check, read, save, without_credentials, ChipSettings, Refusal};
use crate::request::HostFacts;

const TOKEN: &str = "the-token-of-its-owner";

fn chip(running: bool) -> FakeChip {
    FakeChip::start(ChipState {
        settings: json!({
            "device": { "name": "line-3" },
            "network": { "wifi": {
                "ssid": "Hall 3", "password": "secret words", "address": "", "dns": []
            } },
            "control": { "token": TOKEN, "port": 9901 },
            "bluetooth": null,
        }),
        running,
        ..ChipState::default()
    })
}

/// VS Code's stored token of `chip`.
fn owner(chip: &FakeChip) -> HostFacts {
    let token = json!({ "tokens": [{ "endpoint": chip.endpoint(), "authToken": TOKEN }] });
    serde_json::from_value(token).expect("the facts")
}

fn shown() -> Value {
    json!({
        "device": { "name": "line-3" },
        "network": { "wifi": { "ssid": "Hall 3", "password": SECRET_MARKER } },
        "control": { "token": SECRET_MARKER, "port": 9901 },
    })
}

/// A credential shows as set and nothing else; what the chip leaves empty is no setting. Catches a
/// password in an answer, and a list of settings that nobody made.
#[test]
fn a_chip_tells_that_a_password_is_set_and_not_the_password() {
    let chip = chip(true);
    let read = read(&chip.endpoint(), &owner(&chip)).expect("read");
    assert_eq!((read.stopped, read.values), (false, shown()));
}

/// Without its token a chip tells nothing, in words that say what to do.
#[test]
fn a_chip_asks_for_its_token() {
    let chip = chip(true);
    let refused = read(&chip.endpoint(), &HostFacts::default()).expect_err("no token");
    assert_eq!(
        refused,
        "The chip asks for its access token. Enter it on the chip's card, then try again."
    );
}

/// Changing the name keeps the password and the token, although no answer ever told them. Catches a
/// chip that leaves its network because somebody gave it another name.
#[test]
fn a_save_keeps_the_credentials() {
    let chip = chip(true);
    let mut changed = shown();
    changed["device"]["name"] = json!("line-4");
    save(&chip.endpoint(), &owner(&chip), &changed, false).expect("saved");
    let state = chip.state();
    assert_eq!(
        state.settings,
        json!({
            "device": { "name": "line-4" },
            "network": { "wifi": { "ssid": "Hall 3", "password": "secret words" } },
            "control": { "token": TOKEN, "port": 9901 },
        })
    );
    assert!(state.running, "the program runs again");
}

/// A stopped program stays stopped: the settings wait for the next start. Catches a machine that
/// moves because somebody saved a time server.
#[test]
fn a_save_does_not_start_a_stopped_program() {
    let chip = chip(false);
    save(&chip.endpoint(), &owner(&chip), &shown(), true).expect("saved");
    let state = chip.state();
    assert!(!state.running);
    assert!(state.next.is_some(), "stored for the next start");
    assert!(!state.asked.iter().any(|asked| asked == "device.reset"), "{:?}", state.asked);
}

/// What the chip says of a setting reaches the user in its words.
#[test]
fn a_refusal_of_the_chip_is_told() {
    let chip = chip(false);
    chip.state().refuses = Some("network.ethernet: the ESP32-C6 has no Ethernet".to_owned());
    assert_eq!(
        save(&chip.endpoint(), &owner(&chip), &shown(), true),
        Err("network.ethernet: the ESP32-C6 has no Ethernet".to_owned())
    );
}

/// The checks that need no chip: a stored password belongs to its network, a kept credential is not
/// checked again, and every other rule is the reader's own (specification 11).
#[test]
fn a_new_network_needs_its_password() {
    let stored = ChipSettings {
        stopped: true,
        values: shown(),
    };
    assert_eq!(check(&shown(), &stored), Ok(()));
    let mut moved = shown();
    moved["network"]["wifi"]["ssid"] = json!("Hall 4");
    assert_eq!(
        check(&moved, &stored),
        Err(Refusal::PasswordMissing(
            "Type the password of the network Hall 4. The chip has only the one of its current \
             network."
                .to_owned()
        ))
    );
    moved["network"]["wifi"]["password"] = json!("another password");
    assert_eq!(check(&moved, &stored), Ok(()));
    moved["network"]["wifi"]["password"] = json!("short");
    let Err(Refusal::Reader(refused)) = check(&moved, &stored) else {
        panic!("5 characters are too few");
    };
    assert!(refused.starts_with("network.wifi.password must be"), "{refused}");
    assert!(!refused.contains("short"), "{refused}");
}

/// After a save the view knows the settings without asking the chip, which restarts. Catches a typed
/// password that comes back to the panel.
#[test]
fn a_typed_credential_does_not_come_back() {
    let mut typed = shown();
    typed["network"]["wifi"]["password"] = json!("another password");
    assert_eq!(without_credentials(typed), shown());
    let open = json!({ "network": { "wifi": { "ssid": "Guests", "password": "" } } });
    assert_eq!(
        without_credentials(open),
        json!({ "network": { "wifi": { "ssid": "Guests" } } })
    );
}
