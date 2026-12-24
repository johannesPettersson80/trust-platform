//! What the user does with a chip (specification 25 §5.12; specification 34 TARGET-02 and TARGET-04):
//! install truST on it, find its own settings, and restart it.

use std::time::Instant;

use serde_json::{json, Value};
use trust_test_support::fake_chip::{ChipState, FakeChip};

use super::config::request;
use crate::actions::act;
use crate::request::{ActRequest, ChipInstall, HostFacts, RunMode};
use crate::session::Sessions;
use crate::settings::{self, SettingsOwner};
use crate::targets::TargetOrigin;
use crate::view::tests::fixtures as fx;
use crate::view::types::{ActReply, DevicesView, HostEffect, ItemId, Op, Runtime, UiOp};

const SESSION: &str = "dc-test";

/// A panel that shows a chip whose runtime answers at `endpoint`, and whose project is elsewhere.
fn panel(endpoint: &str) -> (Sessions, DevicesView) {
    let host = fx::host(RunMode::Simulate, "");
    panel_with(endpoint, TargetOrigin::Configured, host)
}

/// The same with the origin of the target and what the extension says of its own in `host`.
fn panel_with(endpoint: &str, origin: TargetOrigin, host: HostFacts) -> (Sessions, DevicesView) {
    let mut status = fx::status("running", "admin");
    status["platform"] = json!("esp32c6");
    let report = fx::report(
        "host:chip",
        "controller",
        &["192.168.1.40"],
        vec![fx::runtime("chip", "Controller", "connected", Vec::new())],
    );
    let target = fx::answered(origin, endpoint, None, status, report);
    let gathered = fx::gathered(fx::open_project(), vec![target]);
    let mut view =
        crate::view::project(&gathered, &fx::request(host), Some("host:desk"), fx::NOW_MS);
    let mut panel = Sessions::default();
    let session = panel.session(SESSION, Instant::now());
    session.remember(&gathered, &view);
    settings::offer(session, &mut view);
    (panel, view)
}

fn install(typed: &[(&str, Value)]) -> ActReply {
    let mut asked: ActRequest = request(
        "chip.install",
        json!({ "form": "chip.install", "chip": "esp32c6", "port": "/dev/ttyACM0" }),
    );
    for (field, value) in typed {
        asked.values.insert((*field).to_owned(), value.clone());
    }
    act(Sessions::default().session(SESSION, Instant::now()), asked)
}

/// The installation gets what was typed, and the password travels in no effect: VS Code still has it.
/// Catches a chip that is written with a name nobody typed, and a password in an answer.
#[test]
fn an_installation_knows_its_chip() {
    let reply = install(&[
        ("name", json!(" line-3 ")),
        ("wifi", json!("Hall 3 ")),
        ("password", json!("secret words")),
    ]);
    assert!(reply.ok && reply.close_pane);
    assert_eq!(
        reply.effects,
        [HostEffect::InstallChip {
            computer: "esp32c6@/dev/ttyACM0".to_owned(),
            chip: ChipInstall {
                chip: "esp32c6".to_owned(),
                port: Some("/dev/ttyACM0".to_owned()),
                name: Some("line-3".to_owned()),
                wifi: Some("Hall 3 ".to_owned()),
                ..ChipInstall::default()
            },
        }]
    );
    let told = serde_json::to_string(&reply).expect("an answer");
    assert!(!told.contains("secret words"), "{told}");
    assert!(install(&[]).ok, "the cable alone is enough");
}

/// What the chip would refuse stands at its field before anything is written. Catches a minute of
/// writing that ends in a refusal.
#[test]
fn what_a_chip_would_refuse_is_said_at_its_field() {
    let refused = |typed: &[(&str, Value)]| {
        let reply = install(typed);
        assert!(!reply.ok && reply.effects.is_empty());
        let error = reply.notice.expect("a reason").field_errors.remove(0);
        (error.field, error.message)
    };
    let said = |field: &str, text: &str| (field.to_owned(), text.to_owned());
    assert_eq!(
        refused(&[("name", json!("line 3"))]),
        said(
            "name",
            "Use up to 32 letters, digits and hyphens. A hyphen is neither first nor last."
        )
    );
    assert_eq!(
        refused(&[("wifi", json!("x".repeat(33)))]),
        said(
            "wifi",
            "The name of a Wi-Fi network has up to 32 characters."
        )
    );
    assert_eq!(
        refused(&[("wifi", json!("Hall 3")), ("password", json!("1234567"))]),
        said("password", "A Wi-Fi password has 8 to 63 characters.")
    );
    assert_eq!(
        refused(&[("password", json!("12345678"))]),
        said(
            "wifi",
            "Type the name of the network that this password is for."
        )
    );
}

/// With two chips on USB nothing is written before the user chose one. Catches the first of two chips
/// written because nobody looked at the choice.
#[test]
fn one_of_two_chips_is_chosen_by_the_user() {
    let asked = |port: &str| {
        let mut asked = request(
            "chip.install",
            json!({ "form": "chip.install", "chip": "esp32c6" }),
        );
        asked.values.insert("port".to_owned(), json!(port));
        act(Sessions::default().session(SESSION, Instant::now()), asked)
    };
    let refused = asked("");
    assert_eq!(refused.effects.len(), 0);
    let error = refused.notice.expect("a reason").field_errors.remove(0);
    assert_eq!(
        (error.field.as_str(), error.message.as_str()),
        ("port", "Choose which chip gets this truST.")
    );
    let chosen = asked("/dev/ttyACM1");
    assert!(matches!(
        &chosen.effects[..],
        [HostEffect::InstallChip { chip, .. }] if chip.port.as_deref() == Some("/dev/ttyACM1")
    ));
}

/// Specification 34 TARGET-04: `Update truST` of a chip that the canvas reaches over its network writes
/// that chip or none. Catches the only chip on the desk that gets the firmware meant for another one.
#[test]
fn an_update_writes_only_its_own_chip() {
    let updates = json!({ "endpoint": "tcp://192.168.1.30:9901", "id": "0a1b2c", "name": "Mixer" });
    let asked = |port: Option<&str>| {
        let mut payload = json!({ "form": "chip.install", "chip": "esp32c6", "updates": updates });
        if let Some(port) = port {
            payload["port"] = json!(port);
        }
        let asked = request("chip.install", payload);
        let reply = act(Sessions::default().session(SESSION, Instant::now()), asked);
        assert!(reply.effects.is_empty(), "nothing is written");
        reply.notice.expect("a reason").text
    };
    assert_eq!(
        asked(None),
        "Connect Mixer to this computer with a USB cable that carries data, then try again."
    );
    assert_eq!(
        asked(Some("/dev/no-such-port")),
        "The chip on the USB cable does not say whether it is Mixer. Press its RESET button, wait a \
         few seconds, then try again."
    );
}

/// Specification 25 §5.9 and specification 34 TARGET-02: a chip keeps settings of its own, which no
/// file of the project holds. A chip is one card with one `Settings`: the chip's own while its project is
/// elsewhere, else the project's, with the chip's own beside them. Catches settings that only a command
/// reaches, and two entries `Settings` of which nobody knows which is which.
#[test]
fn a_chip_has_settings_of_its_own() {
    let endpoint = "tcp://192.168.1.40:9901";
    let own = SettingsOwner::Chip {
        endpoint: endpoint.to_owned(),
        model: "ESP32-C6".to_owned(),
        runtime: "Controller".to_owned(),
    };
    let owner = |panel: &mut Sessions, item: &ItemId| {
        let session = panel.session(SESSION, Instant::now());
        let scope = settings::scope(session, Some(item.as_str())).expect("its settings");
        let (effect, _) = scope.in_use.says(&scope.a_change(), false);
        (scope.owner, effect)
    };
    let card = |view: &DevicesView| {
        let mut chips = view.computers.iter().filter(|chip| chip.chip.is_some());
        chips.next().expect("the chip").runtimes[0].clone()
    };
    let beside = |card: &Runtime| {
        let actions = &card.inspector.secondary;
        actions
            .iter()
            .find(|action| action.id == "chip_settings")
            .cloned()
    };

    let (mut elsewhere, view) = panel(endpoint);
    let alone = card(&view);
    assert!(alone.inspector.settings && beside(&alone).is_none());
    assert_eq!(
        owner(&mut elsewhere, &alone.id),
        (
            own.clone(),
            "The chip uses a saved change after it restarts.".to_owned()
        )
    );

    let host = fx::host(RunMode::Online, endpoint);
    let (mut here, view) = panel_with(endpoint, TargetOrigin::Project, host);
    let project = card(&view);
    assert!(project.inspector.settings);
    assert_eq!(owner(&mut here, &project.id).0, SettingsOwner::Runtime);
    let last = project.inspector.secondary.last();
    assert_eq!(
        last,
        beside(&project).as_ref(),
        "what is seldom needed stands last"
    );
    let beside = beside(&project).expect("the chip's own settings");
    assert_eq!(beside.label, "Network and name");
    let Op::Ui {
        ui: UiOp::Settings { item, .. },
    } = &beside.op
    else {
        panic!("it opens settings: {:?}", beside.op);
    };
    assert_eq!(owner(&mut here, item).0, own);
}

/// A chip whose program is stopped uses stored settings after a restart, which starts the program: the
/// user is asked first. A program that runs is refused by the chip, and its reason is told.
#[test]
fn a_chip_restarts_when_the_user_says_so() {
    let chip = FakeChip::start(ChipState::default());
    let (mut panel, view) = panel(&chip.endpoint());
    let frame = view
        .computers
        .iter()
        .find(|computer| computer.chip.is_some());
    let frame = frame.expect("the chip").id.clone();
    let session = panel.session(SESSION, Instant::now());
    let scope = settings::scope(session, Some(frame.as_str())).expect("its settings");
    let (_, offered) = scope.in_use.says(&scope.a_change(), false);
    let offered = offered.expect("the restart");
    assert_eq!(
        offered.confirm.expect("a question").text,
        "The ESP32-C6 restarts and starts its program."
    );
    let Op::Rust { action, payload } = offered.op else {
        panic!("the engine restarts it");
    };
    let mut restart = || act(session, request(&action, payload.clone()));
    let reply = restart();
    assert!(reply.ok);
    assert_eq!(
        reply.notice.expect("a notice").text,
        "The ESP32-C6 restarts."
    );
    assert!(chip.state().running);

    let refused = restart();
    assert!(!refused.ok);
    assert_eq!(refused.notice.expect("a reason").text, "the program runs");
}
