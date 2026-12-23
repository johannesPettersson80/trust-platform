//! `Undo` takes back the change that its button names, and no other (specification 25 §5.9).

use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use trust_runtime::search::project_choices::{self, Computer};

use super::config::request;
use crate::actions::act;
use crate::request::ActRequest;
use crate::session::{Session, Sessions};
use crate::test_project::TempFolder;
use crate::texts::settings as texts;
use crate::undo;
use crate::view::types::{ActReply, Notice, Op};

/// A project with three computers on its canvas.
fn plant(tag: &str) -> TempFolder {
    let folder = TempFolder::new(tag);
    let computers =
        ["10.0.0.1", "10.0.0.2", "10.0.0.3"].map(|at| Computer::at(at).expect("an address"));
    project_choices::save_computers(&folder.path, &computers).expect("saved");
    folder
}

fn computers(folder: &TempFolder) -> Vec<String> {
    let computers = project_choices::computers(&folder.path).expect("the computers");
    computers
        .into_iter()
        .map(|computer| computer.address)
        .collect()
}

fn asked(folder: PathBuf, action: &str, payload: Value) -> ActRequest {
    let mut asked = request(action, payload);
    asked.project = Some(folder);
    asked
}

fn removal(folder: &TempFolder, address: &str) -> ActRequest {
    let payload = json!({ "computer": address, "endpoints": [] });
    asked(folder.path.clone(), "computer.remove", payload)
}

/// What the `Undo` button of `notice` asks for, as the page sends it.
pub(super) fn button(notice: Option<&Notice>) -> Value {
    let actions = &notice.expect("a notice").actions;
    let undo = actions
        .iter()
        .find(|action| action.id == "undo")
        .expect("Undo");
    match &undo.op {
        Op::Rust { action, payload } if action == "project.undo" => payload.clone(),
        other => panic!("Undo does {other:?}"),
    }
}

fn press(session: &mut Session, folder: &TempFolder, button: Value) -> ActReply {
    act(session, asked(folder.path.clone(), "project.undo", button))
}

/// Two changes, and the button of the first one is still on the screen. Catches an `Undo` that takes
/// back another change than the one it stands beside.
#[test]
fn a_button_takes_back_its_own_change() {
    let folder = plant("undo-own");
    let mut sessions = Sessions::default();
    let session = sessions.session("dc-undo", Instant::now());
    let first = button(act(session, removal(&folder, "10.0.0.1")).notice.as_ref());
    let second = button(act(session, removal(&folder, "10.0.0.2")).notice.as_ref());

    let late = press(session, &folder, first);
    assert!(!late.ok);
    assert_eq!(late.notice.expect("a reason").text, texts::NOT_THE_LAST);
    assert_eq!(computers(&folder), ["10.0.0.3"]);

    assert!(press(session, &folder, second.clone()).ok);
    assert_eq!(computers(&folder), ["10.0.0.2", "10.0.0.3"]);
    let again = press(session, &folder, second);
    assert_eq!(again.notice.expect("a reason").text, texts::NOTHING_TO_UNDO);
}

/// An action works on a copy of the session, and the settings are saved while it does. Catches an
/// action that brings the change before that save back as the last one, and an `Undo` that the
/// session forgets to have done.
#[test]
fn an_action_that_ends_late_keeps_the_later_change() {
    let folder = plant("undo-late");
    let mut sessions = Sessions::default();
    let session = sessions.session("dc-undo", Instant::now());
    let first = button(act(session, removal(&folder, "10.0.0.1")).notice.as_ref());
    let mut slow = session.action_copy("op-1".to_owned());
    let second = button(act(session, removal(&folder, "10.0.0.2")).notice.as_ref());
    session.absorb_action(&mut slow);
    assert_eq!(
        press(session, &folder, first)
            .notice
            .expect("a reason")
            .text,
        texts::NOT_THE_LAST
    );

    let mut undoing = session.action_copy("op-2".to_owned());
    assert!(press(&mut undoing, &folder, second.clone()).ok);
    session.absorb_action(&mut undoing);
    let again = press(session, &folder, second);
    assert_eq!(again.notice.expect("a reason").text, texts::NOTHING_TO_UNDO);
    assert_eq!(computers(&folder), ["10.0.0.2", "10.0.0.3"]);
}

/// While one change of a project is made, the next one waits. Catches two saves of one file of which
/// the second writes over the first.
#[test]
fn changes_are_made_one_after_another() {
    let folder = plant("undo-alone");
    let first = undo::alone();
    let request = removal(&folder, "10.0.0.1");
    let second = thread::spawn(move || {
        act(
            Sessions::default().session("dc-undo", Instant::now()),
            request,
        )
        .ok
    });
    thread::sleep(Duration::from_millis(60));
    assert_eq!(
        computers(&folder).len(),
        3,
        "it waits for the change that is being made"
    );
    drop(first);
    assert!(second.join().expect("the action"));
    assert_eq!(computers(&folder), ["10.0.0.2", "10.0.0.3"]);
}
