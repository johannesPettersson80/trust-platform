//! A device at a runtime elsewhere (specification 25 §5.6 and §5.9): it goes into the project on this computer,
//! whatever the run target is, and the project remembers that it is for that runtime.

use std::time::Instant;

use serde_json::{json, Value};
use trust_runtime::search::project_choices::{self, Elsewhere};
use trust_runtime_client::TargetProbe;

use super::config::{configured_topology, named, request, save_of, seen_in};
use super::undo::button;
use crate::actions::act;
use crate::gather::TargetReport;
use crate::targets::TargetOrigin;
use crate::test_project::TempFolder;
use crate::view::tests::fixtures as fx;

const PACKING: &str = "tcp://192.168.1.30:9901";
const WRAPPING: &str = "tcp://192.168.1.30:9902";

/// The runtime at `endpoint` with the resource `name`, in `state`, whose store holds `program`.
fn runtime(
    origin: TargetOrigin,
    endpoint: &str,
    name: &str,
    state: &str,
    program: Option<Value>,
) -> TargetReport {
    let mut status = fx::status(state, "admin");
    status["resource"] = json!(name);
    status["version"] = json!("0.49.0");
    status["program_control"] = json!("keeps_control");
    let mut own = fx::runtime(name, name, "connected", Vec::new());
    own["control_endpoint"] = json!(endpoint);
    let picture = fx::report("host:hall", "hall", &["192.168.1.30"], vec![own]);
    let mut report = fx::answered(origin, endpoint, Some(name), status, picture);
    report.live.program = program.map(|active| Ok(json!({ "active": active })));
    report
}

/// Packing is new and has no program. The run target is another runtime with this project, or the Simulator.
/// Wrong behaviour caught: the refusal of 24 December 2026, when a device could be added only at the run target;
/// a device that nobody can say afterwards which runtime it is for; and an `Undo` that leaves the runtime in the
/// project, whose devices would then stand at it.
#[test]
fn a_device_goes_to_the_project_whatever_the_run_target_is() {
    for origin in [TargetOrigin::Project, TargetOrigin::Simulator] {
        let folder = TempFolder::new("elsewhere");
        let run_target = runtime(origin, WRAPPING, "line", "running", None);
        let new = runtime(
            TargetOrigin::Configured,
            PACKING,
            "Packing",
            "stopped",
            Some(Value::Null),
        );
        let (mut panel, view) = seen_in(
            &folder,
            Some(configured_topology(false)),
            vec![run_target, new],
        );
        let packing = named(&view, "Packing");
        assert!(packing.connections.is_empty(), "{origin:?}");
        let session = panel.session("dc-test", Instant::now());
        let mut save = save_of(packing.id.as_str());
        save.project = Some(folder.path.clone());

        let reply = act(session, save);

        assert!(reply.ok, "{origin:?}: {reply:?}");
        let notice = reply.notice.as_ref().expect("a notice");
        assert_eq!(notice.text, "Saved.");
        assert_eq!(
            notice.detail.as_deref(),
            Some("The runtime Packing gets a saved change with the next download.")
        );
        let written = std::fs::read_to_string(folder.join("io.toml")).expect("the device");
        assert!(written.contains("10.0.0.9:502"), "{written}");
        assert_eq!(
            project_choices::runtimes(&folder.path),
            Ok(vec![Elsewhere {
                address: PACKING.to_owned(),
                ..Elsewhere::default()
            }])
        );

        let mut undo = request("project.undo", button(Some(notice)));
        undo.project = Some(folder.path.clone());
        assert!(act(session, undo).ok);
        assert_eq!(project_choices::runtimes(&folder.path), Ok(Vec::new()));
        assert!(!folder.join("io.toml").exists(), "it was not there before");
    }
}

/// The run target does not answer. At the address of another computer it is a runtime that gets this project
/// with a `Download`; at one of this computer it is the project's own, which nobody started. Wrong behaviour
/// caught: this computer's own runtime among the runtimes elsewhere that the project is for.
#[test]
fn the_projects_own_runtime_is_none_elsewhere() {
    for (endpoint, elsewhere) in [("tcp://127.0.0.1:9900", false), (PACKING, true)] {
        let folder = TempFolder::new("silent-run-target");
        let silent = fx::probed(
            TargetOrigin::Project,
            endpoint,
            Some("Line"),
            TargetProbe::Unreachable,
        );
        let project = Some(configured_topology(false));
        let (mut panel, view) = seen_in(&folder, project, vec![silent]);
        let mut save = save_of(named(&view, "Line").id.as_str());
        save.project = Some(folder.path.clone());

        let reply = act(panel.session("dc-test", Instant::now()), save);

        assert!(reply.ok, "{endpoint}: {reply:?}");
        let known = project_choices::runtimes(&folder.path).expect("the note");
        assert_eq!(known.len(), usize::from(elsewhere), "{endpoint}: {known:?}");
    }
}

/// Something else stands where the project keeps its note, so that it cannot be written. Wrong behaviour caught:
/// a device that is saved and does not stand at its runtime, and nobody says why.
#[test]
fn a_runtime_that_the_project_cannot_note_is_said() {
    let folder = TempFolder::new("without-a-note");
    std::fs::create_dir_all(project_choices::path(&folder.path)).expect("a folder in its place");
    let new = runtime(
        TargetOrigin::Configured,
        PACKING,
        "Packing",
        "stopped",
        Some(Value::Null),
    );
    let (mut panel, view) = seen_in(&folder, Some(configured_topology(false)), vec![new]);
    let mut save = save_of(named(&view, "Packing").id.as_str());
    save.project = Some(folder.path.clone());

    let reply = act(panel.session("dc-test", Instant::now()), save);

    assert!(reply.ok, "{reply:?}");
    let detail = reply
        .notice
        .and_then(|notice| notice.detail)
        .expect("what comes of it");
    let expected =
        "The runtime Packing gets a saved change with the next download. The project cannot \
                    remember this runtime, so its devices may not show there: ";
    assert!(detail.starts_with(expected), "{detail}");
    assert!(detail.contains("devices.toml"), "{detail}");
}
