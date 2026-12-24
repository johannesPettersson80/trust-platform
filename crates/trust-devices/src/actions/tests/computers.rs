//! What the user does with the computers on the canvas (specification 25 §5.2): put one there, change
//! it, take it off again, install truST on it and connect a runtime that it already has.

use std::fs;
use std::time::Instant;

use serde_json::{json, Value};
use trust_runtime::search::project_choices::{self, Computer};

use super::config::request;
use super::undo::button;
use crate::actions::act;
use crate::request::ActRequest;
use crate::session::Sessions;
use crate::test_project::TempFolder;
use crate::view::computers::kept_id;
use crate::view::types::{ActReply, HostEffect, SettingTarget, Tone};

const FILLING: &str = "tls://192.168.1.30:9901";

/// The request `action` for the project in `folder`, with what the user typed.
fn asked(folder: &TempFolder, action: &str, payload: Value, typed: &[(&str, &str)]) -> ActRequest {
    let mut asked = request(action, payload);
    asked.project = Some(folder.path.clone());
    for (field, text) in typed {
        asked.values.insert((*field).to_owned(), json!(text));
    }
    asked
}

fn answered(request: ActRequest) -> ActReply {
    let mut sessions = Sessions::default();
    act(sessions.session("dc-computers", Instant::now()), request)
}

fn computers(folder: &TempFolder) -> Vec<Computer> {
    project_choices::computers(&folder.path).expect("the computers")
}

fn named(address: &str, name: &str) -> Computer {
    Computer {
        name: name.to_owned(),
        ..Computer::at(address).expect("an address")
    }
}

/// The field that the reply refuses, and why.
fn refused(reply: &ActReply) -> (&str, &str) {
    assert!(!reply.ok);
    let notice = reply.notice.as_ref().expect("a reason");
    let error = notice.field_errors.first().expect("a field");
    (error.field.as_str(), error.message.as_str())
}

fn selects(reply: &ActReply, address: &str) -> bool {
    let item = kept_id(address);
    reply.effects.last() == Some(&HostEffect::Select { item })
}

/// Specification 25 §5.2. A computer goes on the canvas when truST is installed there: the project keeps
/// it, under the name that it has already. Catches one that is added twice, and one that replaces another.
#[test]
fn a_computer_is_put_on_the_canvas_once() {
    let folder = TempFolder::new("computers-add");
    project_choices::save_computers(&folder.path, &[named("192.168.1.30", "Filling line")])
        .expect("saved");
    let install = |computer: &str| {
        let payload = json!({ "form": "computer.install", "computer": computer });
        let typed = [("user", "pi"), ("name", "plc")];
        answered(asked(&folder, "computer.install", payload, &typed))
    };
    let known = install("192.168.1.30");
    assert!(known.ok && selects(&known, "192.168.1.30"), "{known:?}");
    assert_eq!(computers(&folder), [named("192.168.1.30", "Filling line")]);

    let new = install("builder.local");
    assert!(new.ok && selects(&new, "builder.local"), "{new:?}");
    assert_eq!(
        computers(&folder),
        [
            named("192.168.1.30", "Filling line"),
            named("builder.local", ""),
        ]
    );
}

/// The form of a computer changes one that is there. Catches a form left open that brings back a computer
/// which somebody took off the canvas meanwhile.
#[test]
fn a_computer_that_is_gone_is_not_changed() {
    let folder = TempFolder::new("computers-gone");
    let typed = [("address", "192.168.1.30"), ("name", "Filling line")];
    let payload = json!({ "computer": "192.168.1.30" });
    let reply = answered(asked(&folder, "computer.save", payload, &typed));
    assert!(!reply.ok);
    assert_eq!(
        reply.notice.expect("a reason").text,
        "This computer is not on the canvas any more."
    );
    assert_eq!(computers(&folder), []);
}

/// Catches an entry that no computer can stand for: an address with a typing error, and the computer
/// that the user sits at, which is on the canvas already.
#[test]
fn an_address_that_is_none_is_refused_beside_its_field() {
    let folder = TempFolder::new("computers-refused");
    for (typed, why) in [
        ("", "Enter a host name or an IP address"),
        ("filling line", "Enter a host name or an IP address"),
        ("localhost", "That is this computer"),
        ("127.0.0.1", "That is this computer"),
    ] {
        let reply = answered(asked(
            &folder,
            "computer.save",
            json!({}),
            &[("address", typed)],
        ));
        let (field, reason) = refused(&reply);
        assert!(
            field == "address" && reason.starts_with(why),
            "{typed}: {reason}"
        );
    }
    assert_eq!(computers(&folder), []);

    let mut nowhere = asked(
        &folder,
        "computer.save",
        json!({}),
        &[("address", "10.0.0.7")],
    );
    nowhere.project = None;
    let reply = answered(nowhere);
    assert!(!reply.ok);
    assert!(reply
        .notice
        .expect("a reason")
        .text
        .starts_with("Open a project first."));
}

/// Changing a computer keeps its runtimes and its place. Catches an edit that adds a second computer,
/// one that loses the runtimes behind a forwarded port, and one that swallows another computer.
#[test]
fn a_computer_gets_another_name_and_address() {
    let folder = TempFolder::new("computers-edit");
    let forwarded = Computer {
        runtimes: vec!["tls://127.0.0.1:19901".to_owned()],
        ..named("192.168.1.30", "")
    };
    let other = named("192.168.1.31", "Capping");
    project_choices::save_computers(&folder.path, &[forwarded.clone(), other.clone()])
        .expect("saved");
    let edit = || json!({ "computer": "192.168.1.30" });

    let typed = [("address", "10.0.0.30"), ("name", "Filling")];
    let reply = answered(asked(&folder, "computer.save", edit(), &typed));
    assert!(reply.ok && selects(&reply, "10.0.0.30"), "{reply:?}");
    let filling = Computer {
        runtimes: forwarded.runtimes,
        ..named("10.0.0.30", "Filling")
    };
    assert_eq!(computers(&folder), [filling.clone(), other.clone()]);

    let taken = [("address", "192.168.1.31")];
    let payload = json!({ "computer": "10.0.0.30" });
    let reply = answered(asked(&folder, "computer.save", payload, &taken));
    assert_eq!(
        refused(&reply),
        ("address", "Capping is on the canvas already.")
    );
    assert_eq!(computers(&folder), [filling, other]);
}

/// Removing a computer without runtimes changes only the project's file, and `Undo` brings it back
/// with everything else in that file. Catches an Undo that loses the search choices.
#[test]
fn a_removed_computer_can_come_back() {
    let folder = TempFolder::new("computers-remove");
    let file = folder.write(
        ".trust-runtime/devices.toml",
        "# ours\n[discover]\nignored = [\"dev:10.0.0.9\"]\n\n[[computers]]\naddress = \
         \"192.168.1.30\"\nname = \"Filling line\"\n",
    );
    let before = fs::read_to_string(&file).expect("the file");
    let mut sessions = Sessions::default();
    let session = sessions.session("dc-computers", Instant::now());
    let payload = json!({ "computer": "192.168.1.30", "endpoints": [] });
    let reply = act(session, asked(&folder, "computer.remove", payload, &[]));
    assert!(reply.ok && reply.effects.is_empty(), "{reply:?}");
    let notice = reply.notice.expect("what happened");
    assert_eq!(notice.text, "Filling line is off the canvas.");
    assert_eq!(notice.actions[0].label, "Undo");
    assert_eq!(computers(&folder), []);
    assert!(fs::read_to_string(&file)
        .expect("the file")
        .contains("dev:10.0.0.9"));

    let reply = act(
        session,
        asked(&folder, "project.undo", button(Some(&notice)), &[]),
    );
    assert!(reply.ok, "{reply:?}");
    assert_eq!(fs::read_to_string(&file).expect("the file"), before);
}

/// Specification 25 §5.3: `Undo` takes back the last change of the project's files, a computer's name and address
/// too. Catches a change that the user can only take back by typing the old address again.
#[test]
fn a_changed_computer_gets_its_earlier_name_and_address_back() {
    let folder = TempFolder::new("computers-undo");
    let before = named("192.168.1.30", "Filling line");
    project_choices::save_computers(&folder.path, std::slice::from_ref(&before)).expect("saved");
    let mut sessions = Sessions::default();
    let session = sessions.session("dc-computers", Instant::now());
    let typed = [("address", "10.0.0.30"), ("name", "Capping")];
    let payload = json!({ "computer": "192.168.1.30" });
    let reply = act(session, asked(&folder, "computer.save", payload, &typed));
    let notice = reply.notice.expect("what happened");
    assert_eq!((reply.ok, notice.text.as_str()), (true, "Saved."));
    assert_eq!(computers(&folder), [named("10.0.0.30", "Capping")]);

    let undo = button(Some(&notice));
    assert!(act(session, asked(&folder, "project.undo", undo, &[])).ok);
    assert_eq!(computers(&folder), [before]);
}

/// The runtimes of a removed computer leave the canvas with it, the others stay. No Undo is offered,
/// as it could bring only the half back. Catches a computer that is back at once because one of its
/// runtimes still belongs to the canvas.
#[test]
fn a_computer_goes_with_its_runtimes() {
    let folder = TempFolder::new("computers-with-runtimes");
    project_choices::save_computers(&folder.path, &[named("192.168.1.30", "")]).expect("saved");
    let payload = json!({ "computer": "192.168.1.30", "endpoints": [FILLING] });
    let mut remove = asked(&folder, "computer.remove", payload, &[]);
    let other = "tls://192.168.1.31:9901";
    remove.host.settings.additional_endpoints = vec![FILLING.to_owned(), other.to_owned()];
    let reply = answered(remove);
    assert_eq!(
        reply.effects,
        [HostEffect::WriteSetting {
            key: "trust.runtime.fleetEndpoints".to_owned(),
            value: json!([other]),
            target: SettingTarget::Workspace,
        }]
    );
    let notice = reply.notice.expect("what happened");
    assert_eq!(notice.text, "Computer 192.168.1.30 is off the canvas.");
    assert_eq!(notice.actions.len(), 0);
    assert_eq!(computers(&folder), []);
}

/// Specification 25 §5.2 and specification 34 TARGET-11: the installation signs in at the computer's
/// own SSH address and never asks for the computer again; what cannot be a user or a runtime's name is
/// refused before anything starts. Catches an IPv6 address that SSH reads as a port.
#[test]
fn an_installation_knows_its_computer() {
    let folder = TempFolder::new("computers-install");
    let install = |computer: &str, user: &str, name: &str| {
        let payload = json!({ "form": "computer.install", "computer": computer });
        let typed = [("user", user), ("name", name)];
        answered(asked(&folder, "computer.install", payload, &typed))
    };
    for (computer, ssh) in [
        ("192.168.1.30", "pi@192.168.1.30"),
        ("builder.example:2222", "pi@builder.example:2222"),
        ("fe80::1", "pi@[fe80::1]"),
        ("[fe80::1]:2222", "pi@[fe80::1]:2222"),
    ] {
        let reply = install(computer, "pi", "Filling");
        assert_eq!(
            reply.effects[0],
            HostEffect::InstallComputer {
                computer: computer.to_owned(),
                ssh: ssh.to_owned(),
                name: "Filling".to_owned(),
            }
        );
        assert!(selects(&reply, computer), "its card shows how far it is");
    }
    assert_eq!(refused(&install("192.168.1.30", "", "Filling")).0, "user");
    assert_eq!(
        refused(&install("192.168.1.30", "the pi", "Filling")).0,
        "user"
    );
    assert_eq!(
        refused(&install("192.168.1.30", "pi", "Filling line")),
        (
            "name",
            "Use up to 32 letters, digits and _. The first one is a letter."
        )
    );
}

/// The runtime that an installation made joins the canvas on the computer where it began, also behind
/// an address that does not say so. Catches a runtime that lands on this computer because its port is
/// forwarded, and one whose name is not kept, so that its card is called like its first program.
#[test]
fn an_installed_runtime_joins_its_computer() {
    let folder = TempFolder::new("computers-installed");
    project_choices::save_computers(&folder.path, &[named("builder.example", "Builder")])
        .expect("saved");
    let installed = |endpoint: &str| {
        let payload = json!({
            "computer": "builder.example", "endpoint": endpoint, "label": "Packing",
        });
        answered(asked(&folder, "computer.installed", payload, &[]))
    };
    let reply = installed("tls://builder.example:9901");
    assert!(reply.ok);
    assert!(matches!(
        &reply.effects[..],
        [HostEffect::WriteSetting { value, .. }, HostEffect::StoreLabel { endpoint, label }, HostEffect::Select { .. }]
            if *value == json!(["tls://builder.example:9901"])
                && endpoint == "tls://builder.example:9901" && label == "Packing"
    ));
    assert_eq!(computers(&folder), [named("builder.example", "Builder")]);

    assert!(installed("tls://127.0.0.1:19901").ok);
    assert_eq!(computers(&folder)[0].runtimes, ["tls://127.0.0.1:19901"]);
}

/// A chip is its own computer. The runtime that its installation made stands on the canvas under the
/// name that the user gave it, the project's list of computers gets no entry, and what did not go as
/// wished is said at the chip (specification 25 §5.2). Catches a chip that is called by its port, and
/// a refused Wi-Fi password that nobody hears of.
#[test]
fn a_chip_joins_the_canvas_with_its_name_and_what_went_wrong() {
    let folder = TempFolder::new("computers-chip");
    let endpoint = "serial:///dev/ttyACM1";
    let refused = "It could not join the network Plant. Check the password.";
    let payload = json!({
        "computer": "", "endpoint": endpoint, "label": "Oven", "note": refused,
    });
    let reply = answered(asked(&folder, "computer.installed", payload, &[]));
    assert!(reply.ok);
    let effects = serde_json::to_value(&reply.effects).expect("effects");
    assert_eq!(effects.as_array().map(Vec::len), Some(3), "{effects}");
    assert_eq!(effects[0]["value"], json!([endpoint]));
    assert_eq!(effects[1]["label"], json!("Oven"));
    let item = effects[2]["item"].as_str().expect("the chip is selected");
    let notice = reply.notice.expect("what went wrong");
    assert_eq!(
        (notice.tone, notice.text.as_str()),
        (Tone::Warning, refused)
    );
    assert_eq!(notice.pane, format!("inspector:{item}"));
    assert_eq!(computers(&folder), []);
}

/// truST 0.47 kept the computers in the editor's own store. They move into the project with their
/// names and with the runtimes behind forwarded ports. Catches an update that takes the user's
/// computers away, and one that adds them again beside the ones that the project has.
#[test]
fn the_computers_of_an_earlier_release_move_into_the_project() {
    let folder = TempFolder::new("computers-adopt");
    project_choices::save_computers(&folder.path, &[named("192.168.1.31", "Capping")])
        .expect("saved");
    let payload = json!({ "computers": [
        { "ssh": "192.168.1.30:22", "name": "Filling line", "endpoints": [FILLING] },
        { "ssh": "192.168.1.31:22", "name": "Older name", "endpoints": [] },
        { "ssh": "builder.example:2222", "name": "builder.example:2222",
          "endpoints": ["tls://127.0.0.1:19901"] },
        { "ssh": "not a computer", "name": "", "endpoints": [] },
    ] });
    for nowhere in [None, Some(std::path::PathBuf::new())] {
        let mut request = asked(&folder, "computer.adopt", payload.clone(), &[]);
        request.project = nowhere;
        assert!(
            !answered(request).ok,
            "they would be forgotten without being kept"
        );
    }
    let adopt = || answered(asked(&folder, "computer.adopt", payload.clone(), &[]));
    assert!(adopt().ok && adopt().ok);
    let builder = Computer {
        runtimes: vec!["tls://127.0.0.1:19901".to_owned()],
        ..named("builder.example:2222", "")
    };
    assert_eq!(
        computers(&folder),
        [
            named("192.168.1.31", "Capping"),
            named("192.168.1.30", "Filling line"),
            builder,
        ]
    );
}

/// The forms name their computer and start with what is known. Catches a form that asks again for the
/// address of the computer that the user just clicked.
#[test]
fn a_computers_forms_start_with_what_is_known() {
    let folder = TempFolder::new("computers-forms");
    project_choices::save_computers(&folder.path, &[named("192.168.1.30:2222", "Filling line")])
        .expect("saved");
    let form = |setup: &str| {
        let payload = json!({ "setup": setup, "computer": "192.168.1.30:2222" });
        let mut open = asked(&folder, "form.open", payload, &[]);
        open.host.ssh_user = Some("pi".to_owned());
        answered(open).form.expect("a form")
    };
    let values = |setup: &str| -> Vec<Value> {
        let fields = form(setup).sections.remove(0).fields;
        fields.into_iter().map(|field| field.value).collect()
    };
    assert_eq!(values("install"), [json!("pi"), json!("plc")]);
    assert_eq!(
        values("computer"),
        [json!("192.168.1.30:2222"), json!("Filling line")]
    );
    let install = form("install");
    assert_eq!(install.title, "Install truST");
    assert!(install
        .purpose
        .expect("what it does")
        .contains("Filling line"));
    assert_eq!(form("computer").title, "Filling line");
    assert_eq!(form("computer").buttons[0].label, "Save");
}
