//! When a saved change is used (specification 25 §5.9, the table "When a change is used"). Every sentence
//! is taken from the specification by hand.

use std::path::Path;

use trust_runtime_client::project_files::endpoint_file_path;

use super::{runs_from, Change, InUse};
use crate::session::KnownRuntime;
use crate::test_project::TempFolder;
use crate::view::types::{Action, Emphasis, ItemId, Op, UiOp};

const RESTART: Option<&str> = Some("Restart");
const DOWNLOAD: Option<&str> = Some("Download");

fn button(id: &str, label: &str) -> Action {
    Action {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op: Op::Ui { ui: UiOp::Refresh },
    }
}

/// A runtime that answers and whose program runs. It is started from `folder` here, or runs a copy of it.
fn runtime(name: &str, folder: Option<&Path>, runs_copy: bool) -> KnownRuntime {
    KnownRuntime {
        id: ItemId(format!("runtime:{name}")),
        name: name.to_owned(),
        base_name: name.to_owned(),
        control_endpoint: Some("tls://127.0.0.1:9901".to_owned()),
        answers: true,
        folder: folder.map(Path::to_path_buf),
        runs_copy,
        simulator: false,
        chip: false,
        system: "linux".to_owned(),
        actions: vec![button("restart", "Restart"), button("transfer", "Download")],
        catalog: None,
        connections: Vec::new(),
    }
}

/// A project in which the runtime that runs from its files noted where it listens.
fn noted(endpoint: &str) -> TempFolder {
    let project = TempFolder::new("in-use");
    let file = endpoint_file_path(&project.path);
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
    let text = format!(r#"{{"schema_version":1,"endpoint":"{endpoint}","pid":1}}"#);
    std::fs::write(file, text).expect("the file");
    project
}

fn setting(path: &str, under: &str) -> Change {
    let mut change = Change::default();
    change.add_setting(&path.split('.').collect::<Vec<_>>(), under);
    change
}

fn said(runtime: &KnownRuntime, change: &Change, stored: bool) -> (String, Option<String>) {
    let (text, next) = InUse::of(runtime).says(change, stored);
    (text, next.map(|next| next.label))
}

/// The rows of the table, for the four ways in which a runtime has its files. Catches a `Restart` that
/// does not bring the change about, and a `Download` that is promised for what it never brings.
#[test]
fn every_change_says_what_puts_it_to_use() {
    let project = TempFolder::new("in-use-project");
    let same = noted("tls://0.0.0.0:9901");
    let filling = runtime("Filling", Some(&project.path), false);
    let packing = runtime("Packing", Some(&project.path), true);
    let oven = runtime("Oven", Some(&same.path), true);
    let kiln = runtime("Kiln", None, false);
    let device = Change::of("modbus_tcp");
    let variables = device.clone().with_variables(true);
    let cycle = setting("resource.cycle_interval_ms", "Program and cycle");
    let web = setting("runtime.web.listen", "Web and HMI");
    let server = Change::of("opcua");
    let restart = |name: &str| {
        format!("The runtime {name} keeps running with its current settings until you restart it.")
    };
    let download = "The runtime Packing gets a saved change with the next download.".to_owned();
    let there =
        "This belongs to the computer of the runtime Packing, so a download does not bring it. \
                 Change it there too, in its file runtime.toml."
            .to_owned();
    let launch = |name: &str| {
        format!(
            "The runtime {name} uses it when truST starts again on its computer. Restart that \
             computer, or the program trust-runtime there."
        )
    };
    for (runtime, change, stored, text, next) in [
        (&filling, &device, false, restart("Filling"), RESTART),
        (&filling, &variables, false, restart("Filling"), RESTART),
        (&filling, &web, false, restart("Filling"), RESTART),
        (&packing, &device, false, download.clone(), DOWNLOAD),
        (&packing, &cycle, false, download.clone(), DOWNLOAD),
        (&packing, &variables, false, download, DOWNLOAD),
        (&packing, &device, true, restart("Packing"), RESTART),
        (&packing, &web, false, there.clone(), None),
        (&packing, &server, false, there, None),
        (&packing, &server, true, launch("Packing"), None),
        (&oven, &device, false, restart("Oven"), RESTART),
        (&oven, &cycle, false, restart("Oven"), RESTART),
        (
            &oven,
            &variables,
            false,
            "The runtime Oven gets a saved change with the next download.".to_owned(),
            DOWNLOAD,
        ),
        (&oven, &web, false, launch("Oven"), None),
        (&kiln, &device, false, restart("Kiln"), RESTART),
        (&kiln, &server, false, launch("Kiln"), None),
    ] {
        let expected = (text, next.map(str::to_owned));
        assert_eq!(
            said(runtime, change, stored),
            expected,
            "{}: {change:?}",
            runtime.name
        );
    }

    let mut stopped = filling;
    stopped.actions.clear();
    let text = "The runtime Filling uses a saved change the next time it starts.".to_owned();
    assert_eq!(said(&stopped, &device, false), (text, None));
}

/// Specification 25 §5.9: "`Download` needs a program that stands still (§6.1): while it runs, the button is
/// grey and says" why. Its place on the card is then the one of `Online Change`, which leaves the devices out.
/// Catches an online change that is offered for a device, and that changes nothing about it.
#[test]
fn a_running_program_has_to_stop_for_a_download() {
    let project = TempFolder::new("in-use-running");
    let mut packing = runtime("Packing", Some(&project.path), true);
    packing.actions[1] = button("transfer", "Online Change");
    let (text, next) = InUse::of(&packing).says(&Change::of("modbus_tcp"), false);
    assert_eq!(
        text,
        "The runtime Packing gets a saved change with the next download."
    );
    let next = next.expect("the button that brings it about");
    assert_eq!((next.label.as_str(), next.enabled), ("Download", false));
    assert_eq!(
        next.reason.as_deref(),
        Some("Stop the program first. Online Change would not bring it.")
    );
}

/// Specification 25 §5.9: "One save of a runtime's settings can hold changes of two rows. The message then
/// says both, and names the part that its button does not bring about". Catches a user who downloads and
/// wonders why the web page still has its old port.
#[test]
fn a_save_with_two_kinds_of_changes_says_both() {
    let project = TempFolder::new("in-use-two");
    let same = noted("tls://127.0.0.1:9901");
    let mut change = setting("runtime.watchdog.timeout_ms", "Watchdog and faults");
    change.add_setting(&["runtime", "web", "listen"], "Web and HMI");
    change.add_setting(&["runtime", "web", "auth"], "Web and HMI");
    assert_eq!(
        said(&runtime("Packing", Some(&project.path), true), &change, false),
        (
            "The runtime Packing gets a saved change with the next download. What you changed under Web \
             and HMI belongs to its computer, so a download does not bring it. Change it there too, in \
             its file runtime.toml."
                .to_owned(),
            Some("Download".to_owned())
        )
    );
    change.add_setting(&["runtime", "discovery", "enabled"], "Discovery");
    assert_eq!(
        said(&runtime("Oven", Some(&same.path), true), &change, false),
        (
            "The runtime Oven keeps running with its current settings until you restart it. What you \
             changed under Web and HMI and under Discovery is used when truST starts again on its \
             computer. Restart that computer, or the program trust-runtime there."
                .to_owned(),
            Some("Restart".to_owned())
        )
    );
}

/// Specification 25 §5.9: a run target that has a copy stores a change at once "when that runtime answers
/// and can store it, which a chip cannot", and only one "that leaves the variables of the program as they
/// are". Catches a program that stops because its devices have values that it does not declare.
#[test]
fn a_copy_stores_only_what_its_program_can_run_with() {
    let project = TempFolder::new("in-use-stores");
    let device = Change::of("modbus_tcp");
    let packing = runtime("Packing", Some(&project.path), true);
    assert!(InUse::of(&packing).stores(&device));
    assert!(!InUse::of(&packing).stores(&device.clone().with_variables(true)));
    let chip = KnownRuntime {
        chip: true,
        ..packing.clone()
    };
    assert!(!InUse::of(&chip).stores(&device));
    let silent = KnownRuntime {
        answers: false,
        ..packing.clone()
    };
    assert!(!InUse::of(&silent).stores(&device));
    let own = KnownRuntime {
        runs_copy: false,
        ..packing
    };
    assert!(!InUse::of(&own).stores(&device), "it has the files already");
}

/// Specification 11 §6.8.0a: a runtime notes in its project where it listens. Catches a run target on
/// another computer that is taken for the one that runs from these files, because its port is the same.
#[test]
fn a_runtime_that_runs_from_the_files_is_known_by_its_note() {
    let project = noted("tls://0.0.0.0:9901");
    let runs = |endpoint: &str| runs_from(&project.path, Some(endpoint));
    assert!(runs("tls://127.0.0.1:9901"));
    assert!(runs("tls://localhost:9901"));
    assert!(!runs("tls://127.0.0.1:9902"));
    assert!(!runs("tls://10.0.0.7:9901"));
    assert!(!runs_from(&project.path, None));
    let nobody = TempFolder::new("in-use-nobody");
    assert!(!runs_from(&nobody.path, Some("tls://127.0.0.1:9901")));
}
