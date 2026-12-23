//! A chip's own settings through the settings view (specification 25 §5.9, specification 34
//! TARGET-02), against a chip that a thread plays over TCP.

use serde_json::{json, Value};
use trust_devices::in_use::InUse;
use trust_devices::settings::{SettingsOwner, SettingsScope};
use trust_devices::view::types::{Action, Emphasis, Op, UiOp};
use trust_test_support::fake_chip::{ChipState, FakeChip};

use super::super::tests::find;
use super::{perform, SettingsRequest};

const TOKEN: &str = "the-token-of-its-owner";

fn chip(running: bool) -> FakeChip {
    FakeChip::start(ChipState {
        settings: json!({
            "device": { "name": "line-3" },
            "network": { "wifi": { "ssid": "Hall 3", "password": "secret words" } },
            "control": { "token": TOKEN },
        }),
        running,
        ..ChipState::default()
    })
}

fn ask(chip: &FakeChip, mut body: Value) -> Value {
    body["session"] = json!("test");
    body["host"] = json!({ "tokens": [{ "endpoint": chip.endpoint(), "authToken": TOKEN }] });
    let request: SettingsRequest = serde_json::from_value(body).expect("a request");
    let model = "ESP32-C6".to_owned();
    let restart = Action {
        id: "restart".to_owned(),
        label: "Restart".to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Primary,
        confirm: None,
        op: Op::Ui { ui: UiOp::Refresh },
    };
    let scope = SettingsScope {
        owner: SettingsOwner::Chip {
            endpoint: chip.endpoint(),
            model: model.clone(),
            runtime: "Conveyor node".to_owned(),
        },
        title: model.clone(),
        folder: std::path::PathBuf::new(),
        catalog: None,
        simulator: false,
        in_use: InUse::Always(
            "The chip uses a saved change after it restarts.".to_owned(),
            Some(Box::new(restart)),
        ),
    };
    match perform(&request, &scope) {
        Ok(answer) => serde_json::to_value(answer).expect("an answer"),
        Err(message) => json!({ "error": message }),
    }
}

/// `mode` with the changes `(setting's key, field, value)` on what `shown` showed; `confirmed` is a save
/// to whose question the user said yes.
fn change(chip: &FakeChip, mode: &str, shown: &Value, changes: &[(&str, &str, &str)]) -> Value {
    let changes: Vec<Value> = changes
        .iter()
        .map(|(key, field, value)| {
            let row = find(shown, key).unwrap_or_else(|| panic!("no setting {key}"));
            let mut change = json!({ "document": "device.toml", "id": row["id"], "op": "set" });
            change[*field] = json!(value);
            change
        })
        .collect();
    let mut body = json!({ "mode": mode, "revision": shown["revision"], "changes": changes });
    if mode == "confirmed" {
        body["mode"] = json!("save");
        body["confirmed"] = json!(true);
    }
    ask(chip, body)
}

/// Every setting of `device.toml` has a place with a name in plain words, a credential shows that it is
/// set, and a running program is asked about. Catches a group that only the reader of the file knows,
/// and a password in an answer.
#[test]
fn a_chip_shows_what_it_keeps() {
    let chip = chip(true);
    let shown = ask(&chip, json!({ "mode": "open" }));
    assert_eq!(shown["owner"], "chip");
    let titles: Vec<&str> = shown["sections"]
        .as_array()
        .expect("sections")
        .iter()
        .map(|section| section["title"].as_str().expect("a title"))
        .collect();
    assert_eq!(
        titles,
        [
            "Name",
            "Wi-Fi",
            "Ethernet",
            "Control access",
            "Bluetooth",
            "Time",
            "Signed downloads",
            "Board",
        ]
    );
    let name = find(&shown, "device.name").expect("the name");
    assert_eq!(name["value"], "line-3");
    let text = shown.to_string();
    assert!(
        !text.contains("secret words") && !text.contains(TOKEN),
        "{text}"
    );
    let address = chip.endpoint().replace("tcp://", "");
    let question = format!(
        "The ESP32-C6 at {address} restarts to use the new settings. The program of the runtime \
         Conveyor node stops for about 5 seconds and then starts again."
    );
    assert_eq!(shown["asks"]["text"], question.as_str());
}

/// A save on a running chip restarts it with the new name, and it is in its network still. Catches a
/// credential lost by a save, and a chip that stays stopped after it.
#[test]
fn a_save_restarts_a_chip_that_runs() {
    let chip = chip(true);
    let shown = ask(&chip, json!({ "mode": "open" }));
    let preview = change(
        &chip,
        "preview",
        &shown,
        &[("device.name", "value", "line-4")],
    );
    assert_eq!(preview["saved"], false);
    assert_eq!(
        chip.state().settings["device"]["name"],
        "line-3",
        "a preview stores nothing"
    );
    let saved = change(
        &chip,
        "confirmed",
        &shown,
        &[("device.name", "value", "line-4")],
    );
    assert_eq!(
        (&saved["saved"], &saved["problems"]),
        (&json!(true), &json!([])),
        "{saved}"
    );
    assert_eq!(saved["next"], Value::Null, "it restarted already");
    assert_eq!(
        saved["effect"],
        "The chip restarts now and uses your changes in a few seconds."
    );
    {
        let state = chip.state();
        assert_eq!(
            state.settings,
            json!({
                "device": { "name": "line-4" },
                "network": { "wifi": { "ssid": "Hall 3", "password": "secret words" } },
                "control": { "token": TOKEN },
            })
        );
        assert!(state.running);
    }
    let opened = ask(&chip, json!({ "mode": "open" }));
    assert_eq!(
        opened["revision"], saved["revision"],
        "the next change starts from this save"
    );
}

/// A save that would stop a program asks first, however it was asked for: by the button, by Ctrl+S, or
/// by a page that knows no question. Catches a machine that stops because a key was pressed.
#[test]
fn a_save_without_a_yes_stops_nothing() {
    let chip = chip(true);
    let shown = ask(&chip, json!({ "mode": "open" }));
    let asked = change(&chip, "save", &shown, &[("device.name", "value", "line-4")]);
    assert_eq!(
        (&asked["saved"], &asked["problems"]),
        (&json!(false), &json!([])),
        "{asked}"
    );
    assert_eq!(asked["asks"]["confirm"], "Save and restart");
    let state = chip.state();
    assert_eq!(state.settings["device"]["name"], "line-3");
    assert!(state.running && !state.asked.iter().any(|asked| asked == "shutdown"));
}

/// A stopped program is not started by a save: the restart is the user's next step.
#[test]
fn a_save_leaves_a_stopped_chip_stopped() {
    let chip = chip(false);
    let shown = ask(&chip, json!({ "mode": "open" }));
    assert_eq!(shown["asks"], Value::Null, "nothing stops");
    let saved = change(&chip, "save", &shown, &[("device.name", "value", "line-4")]);
    assert_eq!(saved["saved"], true);
    assert_eq!(saved["next"][0]["label"], "Restart");
    assert_eq!(
        saved["effect"],
        "The chip uses a saved change after it restarts."
    );
    assert!(!chip.state().running);
}

/// The one thing that can cut the chip off is said before it happens. A change of the name cuts
/// nothing off. Catches a warning that nobody reads because it always stands there.
#[test]
fn a_new_network_is_warned_about() {
    let chip = chip(true);
    let shown = ask(&chip, json!({ "mode": "open" }));
    let moved = change(
        &chip,
        "preview",
        &shown,
        &[
            ("network.wifi.ssid", "value", "Hall 4"),
            ("network.wifi.password", "secret", "another password"),
        ],
    );
    assert_eq!(moved["problems"], json!([]));
    let question = moved["asks"]["text"].as_str().expect("a question");
    assert!(
        question.ends_with("only the USB cable reaches it."),
        "{question}"
    );
    let named = change(
        &chip,
        "preview",
        &shown,
        &[("device.name", "value", "line-4")],
    );
    let question = named["asks"]["text"].as_str().expect("a question");
    assert!(question.ends_with("starts again."), "{question}");
}

/// A mistake stands at its setting and nothing is stored. Catches a chip that is stopped for settings
/// it then refuses.
#[test]
fn a_wrong_setting_is_said_where_it_is() {
    let chip = chip(true);
    let shown = ask(&chip, json!({ "mode": "open" }));
    let moved = change(
        &chip,
        "save",
        &shown,
        &[("network.wifi.ssid", "value", "Hall 4")],
    );
    assert_eq!(moved["saved"], false);
    let password = find(&shown, "network.wifi.password").expect("the password");
    assert_eq!(moved["problems"][0]["id"], password["id"]);
    assert_eq!(
        moved["problems"][0]["text"],
        "Type the password of the network Hall 4. The chip has only the one of its current network."
    );
    let name = change(&chip, "save", &shown, &[("device.name", "value", "line 3")]);
    assert_eq!(name["saved"], false);
    let row = find(&shown, "device.name").expect("the name");
    assert_eq!(name["problems"][0]["id"], row["id"]);
    let state = chip.state();
    assert!(state.running && !state.asked.iter().any(|asked| asked == "shutdown"));
}

/// VS Code has to use a new token from now on, and the answer says where it was typed without telling
/// it. Catches a chip that locks its own user out.
#[test]
fn a_new_token_is_kept_by_vs_code() {
    let chip = chip(false);
    let shown = ask(&chip, json!({ "mode": "open" }));
    let token = "another-token-of-its-owner";
    let saved = change(&chip, "save", &shown, &[("control.token", "secret", token)]);
    let row = find(&shown, "control.token").expect("the token");
    assert_eq!(
        saved["new_token"],
        json!({ "endpoint": chip.endpoint(), "id": row["id"] })
    );
    assert!(!saved.to_string().contains(token));
    let named = change(&chip, "save", &saved, &[("device.name", "value", "line-4")]);
    assert_eq!(named["new_token"], Value::Null);
}

/// Somebody else saved in between, or another chip has the address by now: nothing is lost, and nothing
/// is overwritten. Catches a new password that looks like the earlier one, and the settings of one chip
/// written into the next one on the same cable.
#[test]
fn a_chip_that_changed_meanwhile_is_not_overwritten() {
    let chip = chip(false);
    let refused = |change_it: &dyn Fn(&mut ChipState), another: bool| {
        let shown = ask(&chip, json!({ "mode": "open" }));
        change_it(&mut chip.state());
        let saved = change(&chip, "save", &shown, &[("device.name", "value", "line-4")]);
        assert_eq!(saved["saved"], false);
        let (told, says) = if another {
            (
                &saved["taken_back"]["text"],
                "Another chip answers here now.",
            )
        } else {
            (
                &saved["problems"][0]["text"],
                "The chip changed while you were editing.",
            )
        };
        assert!(
            told.as_str().is_some_and(|text| text.starts_with(says)),
            "{told}"
        );
        assert_eq!(chip.state().next, None);
        saved
    };
    let named = refused(
        &|state| state.settings["device"]["name"] = json!("line-9"),
        false,
    );
    assert_eq!(
        find(&named, "device.name").expect("the name")["value"],
        "line-9"
    );
    refused(
        &|state| {
            state.settings["network"]["wifi"]["password"] = json!("another password");
            state.sequence += 1;
        },
        false,
    );
    refused(
        &|state| state.runtime_id = "esp32c6-another".to_owned(),
        true,
    );
}
