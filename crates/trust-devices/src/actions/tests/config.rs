//! The form and connection actions of `act`: the runtime each one resolves from the session, the
//! form it opens, and what it writes. Every expected value is written out, taken from the runtime's
//! own answers and the paragraph of specification 25 that each test names. A runtime case runs
//! against the scripted fake runtime, so nothing reaches the network.

use std::time::Instant;

use serde_json::{json, Map, Value};
use trust_runtime::control::offline_comm_schema_json;
use trust_runtime_client::TargetProbe;

use crate::actions::act;
use crate::fake_runtime::{FakeRuntime, Reply, Script};
use crate::gather::{LiveData, ProjectInputs, Reach, TargetReport};
use crate::request::{ActOp, ActRequest, HostFacts, RunMode, Token};
use crate::session::Sessions;
use crate::settings::IntoCopy;
use crate::targets::{Target, TargetOrigin};
use crate::test_project::{runtime_toml, TempFolder};
use crate::view::tests::fixtures as fx;
use crate::view::types::{
    Connection, DevicesView, FieldError, HostEffect, ItemId, Op, Refresh, Runtime, Tone,
};

/// The project's runtime `line`, which its local control socket tells apart:
/// `["runtime","panel",null,"at:unix:///tmp/trust-runtime-line.sock"]`.
pub(super) const RUNTIME: &str =
    "trust-fleet-v1:WyJydW50aW1lIiwicGFuZWwiLG51bGwsImF0OnVuaXg6Ly8vdG1wL3RydXN0LXJ1bnRpbWUtbGluZS5zb2NrIl0";
/// The `modbus_tcp:0` connection of that runtime: `["endpoint","panel",null,"at:unix:///tmp/
/// trust-runtime-line.sock","endpoint:at:unix:///tmp/trust-runtime-line.sock:modbus_tcp"]`, the
/// identity `comm.apply`'s `instance_id` maps to.
pub(super) const CONNECTION: &str =
    "trust-fleet-v1:WyJlbmRwb2ludCIsInBhbmVsIixudWxsLCJhdDp1bml4Oi8vL3RtcC90cnVzdC1ydW50aW1lLWxpbmUuc29jayIsImVuZHBvaW50OmF0OnVuaXg6Ly8vdG1wL3RydXN0LXJ1bnRpbWUtbGluZS5zb2NrOm1vZGJ1c190Y3AiXQ";
/// The form that a `modbus_tcp` connection on `RUNTIME` has (`forms::form_id`).
const FORM: &str =
    "modbus_tcp@trust-fleet-v1:WyJydW50aW1lIiwicGFuZWwiLG51bGwsImF0OnVuaXg6Ly8vdG1wL3RydXN0LXJ1bnRpbWUtbGluZS5zb2NrIl0";
/// The pane that a result of that form is addressed to (specification 25 §5.13).
const PANE: &str =
    "form:modbus_tcp@trust-fleet-v1:WyJydW50aW1lIiwicGFuZWwiLG51bGwsImF0OnVuaXg6Ly8vdG1wL3RydXN0LXJ1bnRpbWUtbGluZS5zb2NrIl0";
/// The token that the extension stored for a runtime's control endpoint.
pub(super) const TOKEN: &str = "token-1";

/// A request that performs `action` with `payload`, no form values and no host facts.
pub(super) fn request(action: &str, payload: Value) -> ActRequest {
    ActRequest {
        wait: false,
        session: "dc-test".to_owned(),
        op: ActOp {
            action: action.to_owned(),
            payload,
        },
        values: Map::new(),
        project: None,
        host: HostFacts::default(),
    }
}

/// The `modbus_tcp` form values that a test submits.
fn values(request: &mut ActRequest) {
    request
        .values
        .insert("address".to_owned(), json!("10.0.0.9:502"));
    request.values.insert("unit_id".to_owned(), json!(1));
}

/// The `comm.apply` requests that arrived at `runtime`.
pub(super) fn applied(runtime: &FakeRuntime) -> Vec<Value> {
    runtime
        .requests()
        .into_iter()
        .filter(|request| request["type"] == "comm.apply")
        .collect()
}

/// The project inputs of the tests: the tool's own catalog, the configured topology, and the
/// folder of the open project when a test has one.
fn inputs(folder: Option<&TempFolder>, topology: Option<Value>) -> ProjectInputs {
    ProjectInputs {
        projects: Vec::new(),
        chosen: folder.map(|folder| folder.path.clone()),
        topology: topology.map(Ok),
        managed: Ok(Vec::new()),
        managed_topologies: std::collections::BTreeMap::new(),
        managed_sources: std::collections::BTreeMap::new(),
        runtimes: Vec::new(),
        computers: Ok(Vec::new()),
        catalog: offline_comm_schema_json(None),
    }
}

/// A session that has seen the view of `topology` and `targets` without a project folder, and that
/// view.
pub(super) fn seen(topology: Option<Value>, targets: Vec<TargetReport>) -> (Sessions, DevicesView) {
    seen_with(None, topology, targets)
}

/// As [`seen`], with the project of `topology` in `folder`.
pub(super) fn seen_in(
    folder: &TempFolder,
    topology: Option<Value>,
    targets: Vec<TargetReport>,
) -> (Sessions, DevicesView) {
    seen_with(Some(folder), topology, targets)
}

fn seen_with(
    folder: Option<&TempFolder>,
    topology: Option<Value>,
    targets: Vec<TargetReport>,
) -> (Sessions, DevicesView) {
    let gathered = fx::gathered(inputs(folder, topology), targets);
    let view = crate::view::project(
        &gathered,
        &fx::request(fx::host(RunMode::Online, "")),
        None,
        fx::NOW_MS,
    );
    let mut panel = Sessions::default();
    panel
        .session("dc-test", Instant::now())
        .remember(&gathered, &view);
    (panel, view)
}

/// The runtime of `view` shown as `name`.
pub(super) fn named<'a>(view: &'a DevicesView, name: &str) -> &'a Runtime {
    view.computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .find(|runtime| runtime.name == name)
        .unwrap_or_else(|| panic!("a runtime named {name}"))
}

/// The `modbus_tcp` connection of `runtime`.
pub(super) fn modbus(runtime: &Runtime) -> &Connection {
    runtime
        .connections
        .iter()
        .find(|connection| connection.protocol == "modbus_tcp")
        .expect("the modbus_tcp connection of the runtime")
}

/// The project's configured topology: the runtime `line` on `host:line-pc`, stopped, with its
/// `modbus_tcp` connection (`10.0.0.5:502`, unit 2), disabled when `disabled`.
pub(super) fn configured_topology(disabled: bool) -> Value {
    let (health, detail) = if disabled {
        (
            "disabled",
            "Disabled in io.toml; it will not run until enabled again.",
        )
    } else {
        (
            "configured_policy",
            "Configured in io.toml; runtime is not running.",
        )
    };
    json!({
        "schema_version": 4,
        "hosts": [{
            "host_id": "host:line-pc", "hostname": "line-pc", "arch": "aarch64", "os": "linux",
            "ips": ["127.0.0.1"], "containers": [], "source": "config",
            "runtimes": [{
                "runtime_id": "line", "name": "line",
                "control_endpoint": "unix:///tmp/trust-runtime-line.sock", "mode": "stopped",
                "cycle_ms": 100, "health": "configured_policy",
                "detail": "Configured in project files; runtime is not running.",
                "source": "config",
                "endpoints": [{
                    "id": "endpoint:line:modbus_tcp", "kind": "field", "protocol": "modbus_tcp",
                    "name": "Modbus meter", "role": "client", "health": health, "detail": detail,
                    "owned": true, "supports_test": true, "source": "config",
                    "params": { "address": "10.0.0.5:502", "unit_id": 2 },
                }],
            }],
        }],
        "links": [], "shared": [], "external": [],
    })
}

/// A `fleet.topology` answer: the runtime `runtime_id` named `name` on `host`, with its
/// `modbus_tcp` connection.
pub(super) fn topology_of(host: &str, runtime_id: &str, name: &str) -> Value {
    json!({
        "schema_version": 4,
        "hosts": [{
            "host_id": host, "hostname": host, "arch": "aarch64", "os": "linux",
            "ips": ["127.0.0.1"], "containers": [], "source": "self",
            "runtimes": [{
                "runtime_id": runtime_id, "name": name, "mode": "online", "cycle_ms": 10,
                "health": "connected", "detail": "Runtime answered fleet.topology.",
                "source": "self",
                "endpoints": [{
                    "id": format!("endpoint:{runtime_id}:modbus_tcp"), "kind": "field",
                    "protocol": "modbus_tcp", "name": "Modbus meter", "role": "client",
                    "health": "connected", "detail": "Driver is healthy.", "owned": true,
                    "supports_test": true, "source": "self",
                    "params": { "address": "10.0.0.5:502", "unit_id": 2 },
                }],
            }],
        }],
        "links": [], "shared": [], "external": [],
    })
}

/// The catalog that a runtime serves: one protocol with one field of its own.
fn served_catalog() -> Value {
    json!({
        "protocols": [{
            "id": "mqtt",
            "title": "MQTT (served)",
            "supports_test": true,
            "fields": [{ "id": "broker", "type": "string", "label": "Address" }],
        }],
    })
}

/// A scripted runtime that answers the gather for `topology` and its `comm.apply`.
pub(super) fn script(topology: Value) -> Script {
    Script::running()
        .answer("status", Reply::Result(fx::status("running", "admin")))
        .answer("fleet.topology", Reply::Result(topology))
}

/// The report of the project's own runtime, answered at `runtime.endpoint` (online mode).
pub(super) fn project_target(runtime: &FakeRuntime) -> TargetReport {
    project_target_with(runtime, topology_of("host:line-pc", "line", "line"))
}

/// The report of the project's own runtime, answered at `runtime.endpoint` with `topology`
/// (online mode).
pub(super) fn project_target_with(runtime: &FakeRuntime, topology: Value) -> TargetReport {
    fx::answered(
        TargetOrigin::Project,
        &runtime.endpoint,
        None,
        fx::status("running", "admin"),
        topology,
    )
}

/// The report of a configured runtime that did not answer, labelled `label`.
fn silent_target(endpoint: &str, label: &str) -> TargetReport {
    TargetReport {
        target: Target {
            origin: TargetOrigin::Configured,
            endpoint: endpoint.to_owned(),
            enabled: true,
            token: None,
            label: Some(label.to_owned()),
            managed: None,
            events: false,
            plants: None,
        },
        reach: Reach::Probe(TargetProbe::Unreachable),
        live: LiveData::default(),
    }
}

/// A `connection.save` request of the `modbus_tcp` form of `runtime` with the test's values.
pub(super) fn save_of(runtime: &str) -> ActRequest {
    let mut save = request(
        "connection.save",
        json!({
            "form": format!("modbus_tcp@{runtime}"),
            "protocol": "modbus_tcp",
            "runtime": runtime,
        }),
    );
    values(&mut save);
    save
}

/// The action `action` of the `modbus_tcp` form of `runtime` with the test's values.
fn live_of(runtime: &str, action: &str) -> ActRequest {
    let mut live = request(
        action,
        json!({
            "form": format!("modbus_tcp@{runtime}"),
            "protocol": "modbus_tcp",
            "runtime": runtime,
        }),
    );
    values(&mut live);
    live
}

#[test]
fn save_writes_the_project_and_selects_what_it_wrote() {
    // Specification 25 §5.4 "Successful Save preserves its result and selects/focuses the saved
    // node": the id comes from `comm.apply`, without a second read of the topology. The form closes, so the notice stands in the panel of what was saved. A wrong
    // implementation re-reads the topology, or selects the wrong connection.
    let project = TempFolder::new("save-select");
    let (mut panel, _view) = seen_in(&project, Some(configured_topology(false)), Vec::new());
    let session = panel.session("dc-test", Instant::now());

    let reply = act(session, save_of(RUNTIME));

    assert!(reply.ok, "{reply:?}");
    let notice = reply.notice.expect("a notice");
    assert_eq!(notice.pane, format!("inspector:{CONNECTION}"));
    assert_eq!(notice.text, "Saved.");
    assert_eq!(notice.tone, Tone::Ok);
    assert!(reply.close_pane);
    assert_eq!(reply.refresh, Refresh::Now);
    assert_eq!(
        reply.effects,
        vec![HostEffect::Select {
            item: ItemId(CONNECTION.to_owned()),
        }]
    );
    let io = std::fs::read_to_string(project.join("io.toml")).expect("the io.toml was written");
    assert!(io.contains("10.0.0.9:502"), "{io}");
}

/// The changes that `runtime` was asked to store.
fn stored(runtime: &FakeRuntime) -> Vec<Value> {
    applied(runtime)
        .into_iter()
        .map(|request| request["params"].clone())
        .collect()
}

/// A save on the project's runtime that answers at `runtime`, with the project in `project`.
fn save_on_the_run_target(
    project: &TempFolder,
    runtime: &FakeRuntime,
) -> crate::view::types::ActReply {
    let (mut panel, view) = seen_in(
        project,
        Some(configured_topology(false)),
        vec![project_target(runtime)],
    );
    let session = panel.session("dc-test", Instant::now());
    let mut save = save_of(named(&view, "line").id.as_str());
    save.host
        .tokens
        .insert(runtime.endpoint.clone(), Token::new(TOKEN));
    act(session, save)
}

#[test]
fn a_run_target_with_its_own_copy_of_the_project_stores_the_change_too() {
    // Specification 25 §5.14: the project on this computer is what the user edits, and the run
    // target stores the same change, so that its restart is enough to use it. A wrong
    // implementation writes the runtime alone, which the next Download undoes, or the project
    // alone, which a restart does not show.
    let project = TempFolder::new("save-both");
    let runtime = FakeRuntime::start(script(topology_of("host:line-pc", "line", "line")));

    let reply = save_on_the_run_target(&project, &runtime);

    assert!(reply.ok, "{reply:?}");
    let notice = reply.notice.expect("a notice");
    assert_eq!(notice.text, "Saved.");
    assert_eq!(
        (notice.tone, notice.detail.as_deref()),
        (
            Tone::Ok,
            Some("The runtime line uses a saved change the next time it starts.")
        )
    );
    let io = std::fs::read_to_string(project.join("io.toml")).expect("the io.toml was written");
    assert!(io.contains("10.0.0.9:502"), "{io}");
    let sent = stored(&runtime);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0]["protocol"], json!("modbus_tcp"));
    assert_eq!(sent[0]["action"], json!("add"));
    assert_eq!(
        sent[0]["params"],
        json!({ "address": "10.0.0.9:502", "unit_id": 1 })
    );
    assert_eq!(
        sent[0].get("credential_channel"),
        None,
        "a remote runtime decides the credential channel itself"
    );
}

/// Specification 25 §5.9: what the settings of a connection saved in the project is stored in the copy of the
/// run target too. The change names what the user saw, and what the files hold now. Catches a restart that
/// is offered although the run target never got the change, and one that overwrites what somebody else
/// changed there.
#[test]
fn what_the_settings_saved_reaches_the_copy_of_the_run_target() {
    let project = TempFolder::new("save-settings");
    let coupler = |unit: u8| {
        format!(
            "[[io.drivers]]\nname = \"modbus-tcp\"\nparams = {{ address = \"10.0.0.5:502\", unit_id = \
             {unit} }}\n"
        )
    };
    let settings = runtime_toml("line", "unix:///tmp/trust-runtime-line.sock", None);
    project.write("runtime.toml", &settings);
    project.write("io.toml", &coupler(2));
    let runtime = FakeRuntime::start(script(topology_of("host:line-pc", "line", "line")));
    let (mut panel, view) = seen_in(
        &project,
        Some(configured_topology(false)),
        vec![project_target(&runtime)],
    );
    let session = panel.session("dc-test", Instant::now());
    let device = named(&view, "line").connections[0].id.as_str();
    project.write("io.toml", &coupler(9));

    let change = IntoCopy::of(session, device).expect("a copy that takes changes");
    assert!(change.store(device, &HostFacts::default()));

    let sent = stored(&runtime);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0]["action"], json!("edit"));
    assert_eq!(sent[0]["instance_id"], json!("modbus_tcp:0"));
    let unit = |params: &str| sent[0][params]["unit_id"].clone();
    assert_eq!(
        (unit("expected_params"), unit("params")),
        (json!(2), json!(9))
    );
}

#[test]
fn a_run_target_that_runs_from_the_projects_files_is_written_once() {
    // Specification 25 §5.14: a runtime started from the project's own folder has the change as
    // soon as the project has it. It notes there where it listens. A wrong implementation adds the
    // connection a second time.
    let project = TempFolder::new("save-once");
    let runtime = FakeRuntime::start(script(topology_of("host:line-pc", "line", "line")));
    let note = json!({ "schema_version": 1, "endpoint": runtime.endpoint, "pid": 1 });
    let file = trust_runtime_client::project_files::endpoint_file_path(&project.path);
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
    std::fs::write(file, note.to_string()).expect("the note");

    let reply = save_on_the_run_target(&project, &runtime);

    assert!(reply.ok, "{reply:?}");
    assert_eq!(
        reply.notice.map(|notice| notice.text).as_deref(),
        Some("Saved.")
    );
    assert_eq!(stored(&runtime), Vec::<Value>::new());
    let io = std::fs::read_to_string(project.join("io.toml")).expect("the io.toml was written");
    assert_eq!(io.matches("modbus-tcp").count(), 1, "{io}");
}

#[test]
fn a_run_target_that_refuses_the_change_keeps_its_own_and_says_so() {
    // Specification 25 §5.9: the project has the change, and what a run target did not store it gets with
    // the next download. A wrong implementation offers a restart, which changes nothing there, or
    // reports a failure although the project was written.
    let project = TempFolder::new("save-refused");
    let refusal = "It changed since you opened it. Open it again.";
    let runtime = FakeRuntime::start(script(topology_of("host:line-pc", "line", "line")).answer(
        "comm.apply",
        Reply::Result(json!({
            "protocol": "modbus_tcp", "action": "add", "applied": false,
            "message": "Configuration was not applied.",
            "field_errors": [{ "field": "instance_id", "message": refusal }],
        })),
    ));

    let reply = save_on_the_run_target(&project, &runtime);

    assert!(reply.ok, "{reply:?}");
    let notice = reply.notice.expect("a notice");
    assert_eq!(notice.text, "Saved.");
    assert_eq!(
        (notice.tone, notice.detail.as_deref()),
        (
            Tone::Ok,
            Some("The runtime line gets a saved change with the next download.")
        )
    );
    assert!(project.join("io.toml").is_file());
}

#[test]
fn save_writes_to_the_runtime_chosen_in_the_form() {
    // Specification 25 §5.14 "`Save` writes to the runtime chosen in the form": a runtime of another
    // project is written over its control channel (O16), and the open project stays as it is. A
    // wrong implementation always writes the project, or ignores the chosen runtime.
    let project = TempFolder::new("save-other");
    let peer = FakeRuntime::start(script(topology_of("host:cell-node", "cell", "cell1")));
    let (mut panel, view) = seen_in(
        &project,
        Some(configured_topology(false)),
        vec![fx::answered(
            TargetOrigin::Configured,
            &peer.endpoint,
            Some("cell1"),
            fx::status("running", "admin"),
            topology_of("host:cell-node", "cell", "cell1"),
        )],
    );
    let session = panel.session("dc-test", Instant::now());
    let cell = named(&view, "cell1");
    let mut save = save_of(cell.id.as_str());
    save.host
        .tokens
        .insert(peer.endpoint.clone(), Token::new(TOKEN));

    let reply = act(session, save);

    assert!(reply.ok, "{reply:?}");
    assert_eq!(
        reply.effects,
        vec![HostEffect::Select {
            item: modbus(cell).id.clone(),
        }]
    );
    assert_eq!(
        reply.notice.map(|notice| notice.text).as_deref(),
        Some("Saved in the runtime cell1.")
    );
    assert_eq!(stored(&peer).len(), 1);
    assert!(
        !project.join("io.toml").exists(),
        "another runtime's connection is not this project's"
    );
}

#[test]
fn validate_reports_field_errors_without_writing() {
    // The runtime's own `comm.apply` `validate` replaces the panel's client-side
    // check (specification 25 §5.9); a refused field is a field error of that field, the driver's own
    // rule (specification 11 §6.5) as a sentence about the field by its name (specification 25 §5.14),
    // and nothing is written. A wrong implementation reports success, or writes the io.toml.
    let project = TempFolder::new("validate");
    let (mut panel, _view) = seen_in(&project, Some(configured_topology(false)), Vec::new());
    let session = panel.session("dc-test", Instant::now());
    let mut check = request(
        "form.validate",
        json!({ "form": FORM, "protocol": "modbus_tcp", "runtime": RUNTIME }),
    );
    check
        .values
        .insert("address".to_owned(), json!("not-an-address"));
    check.values.insert("unit_id".to_owned(), json!(1));

    let reply = act(session, check);

    assert!(!reply.ok);
    assert_eq!(
        reply.notice.as_ref().map(|notice| notice.tone),
        Some(Tone::Error)
    );
    assert_eq!(
        reply
            .notice
            .as_ref()
            .map(|notice| notice.field_errors.clone()),
        Some(vec![FieldError {
            field: "address".to_owned(),
            message: "Address must be an IPv4 address with a port from 1 to 65535, such as \"192.168.1.10:502\", not \"not-an-address:502\"."
                .to_owned(),
        }])
    );
    assert!(
        !project.join("io.toml").exists(),
        "validation writes nothing"
    );
}

#[test]
fn an_unknown_protocol_opens_no_form() {
    // Never a silent fallback to another protocol; the notice names the protocol
    // that was asked for, and no form is returned.
    let project = TempFolder::new("an-unknown-protocol-open");
    let (mut panel, _view) = seen_in(&project, Some(configured_topology(false)), Vec::new());
    let session = panel.session("dc-test", Instant::now());

    let reply = act(
        session,
        request(
            "form.open",
            json!({ "protocol": "mystery", "runtime": RUNTIME }),
        ),
    );

    assert!(!reply.ok);
    assert_eq!(reply.form, None);
    assert_eq!(
        reply.notice.as_ref().map(|notice| notice.text.as_str()),
        Some("This runtime does not know mystery. Update truST there, then try again.")
    );
}

#[test]
fn remove_disable_and_enable_send_their_action_for_the_instance() {
    // Each names the connection's instance ID (`modbus_tcp:0`), taken from the
    // session's own entry, and its own `comm.apply` action; `Enable` writes the connection enabled
    // again, which an upsert does and an edit does not (specification 11, communication apply
    // mutation). A wrong implementation sends the whole connection identity as the instance ID, or
    // the wrong action.
    let runtime = FakeRuntime::start(script(topology_of("host:line-pc", "line", "line")));
    let (mut panel, view) = seen(
        Some(configured_topology(false)),
        vec![project_target(&runtime)],
    );
    let session = panel.session("dc-test", Instant::now());
    let item = named(&view, "line").id.as_str().to_owned();
    let connection = modbus(named(&view, "line")).id.as_str().to_owned();

    for (action, expected) in [
        ("connection.remove", "remove"),
        ("connection.disable", "disable"),
        ("connection.enable", "upsert"),
    ] {
        let mut change = request(
            action,
            json!({
                "form": format!("modbus_tcp@{item}"),
                "protocol": "modbus_tcp",
                "runtime": item,
                "connection": connection,
            }),
        );
        change
            .host
            .tokens
            .insert(runtime.endpoint.clone(), Token::new(TOKEN));
        values(&mut change);

        let reply = act(session, change);

        assert!(reply.ok, "{action}");
        assert_eq!(reply.refresh, Refresh::Now, "{action}");
        let sent = applied(&runtime);
        let last = sent.last().expect("a comm.apply reached the runtime");
        assert_eq!(last["params"]["action"], json!(expected), "{action}");
        assert_eq!(
            last["params"]["instance_id"],
            json!("modbus_tcp:0"),
            "{action}"
        );
    }
}

/// Specification 25 §5.3: a panel that turns its connection off goes on showing it; only a form is
/// opened again on what was stored. Catches a panel that is replaced by a form.
#[test]
fn a_panel_stays_when_its_connection_is_turned_off() {
    let runtime = FakeRuntime::start(script(topology_of("host:line-pc", "line", "line")));
    let (mut panel, view) = seen(
        Some(configured_topology(false)),
        vec![project_target(&runtime)],
    );
    let session = panel.session("dc-test", Instant::now());
    let item = named(&view, "line").id.as_str().to_owned();
    let connection = modbus(named(&view, "line")).id.as_str().to_owned();
    let mut change = request(
        "connection.disable",
        json!({ "protocol": "modbus_tcp", "runtime": item, "connection": connection }),
    );
    change
        .host
        .tokens
        .insert(runtime.endpoint.clone(), Token::new(TOKEN));

    let reply = act(session, change);

    assert!(reply.ok, "{reply:?}");
    assert_eq!(reply.form, None);
    let notice = reply.notice.expect("it says what it did");
    assert_eq!(notice.pane, format!("inspector:{connection}"));
}

/// Specification 25 §5.3: a device that is turned off and on again before a restart was used all the time, so
/// the message says no more than `Turned on.` Catches a `Restart` that the user is asked for although nothing
/// waits, and a device that the program does not use yet and of which nobody says so.
#[test]
fn a_device_that_is_turned_on_again_before_the_restart_waits_for_nothing() {
    for (in_use, waits) in [(true, false), (false, true)] {
        let mut topology = topology_of("host:line-pc", "line", "line");
        let meter = &mut topology["hosts"][0]["runtimes"][0]["endpoints"][0];
        meter["health"] = json!("disabled");
        meter["live"] = json!({ "in_use": in_use });
        let runtime = FakeRuntime::start(script(topology.clone()));
        let (mut panel, view) = seen(
            Some(configured_topology(true)),
            vec![project_target_with(&runtime, topology)],
        );
        let session = panel.session("dc-test", Instant::now());
        let item = named(&view, "line").id.as_str().to_owned();
        let connection = modbus(named(&view, "line")).id.as_str().to_owned();
        let mut change = request(
            "connection.enable",
            json!({ "protocol": "modbus_tcp", "runtime": item, "connection": connection }),
        );
        change
            .host
            .tokens
            .insert(runtime.endpoint.clone(), Token::new(TOKEN));

        let reply = act(session, change);

        assert!(reply.ok, "{reply:?}");
        let notice = reply.notice.expect("it says what it did");
        assert_eq!(notice.text, "Turned on in the runtime line.");
        assert_eq!(
            (notice.detail.is_some(), notice.until_start.is_some()),
            (waits, waits),
            "{notice:?}"
        );
        assert!(notice.actions.is_empty(), "{notice:?}");
    }
}

/// Specification 25 §5.3: turned on again from its form, a device that the program still uses waits for nothing
/// either, as long as the form still says what the device has. Catches the message that asks for a restart because
/// the form sent its fields along, and one that leaves out the restart that a changed field needs.
#[test]
fn turned_on_from_its_form_a_device_waits_only_for_a_changed_field() {
    for (unit_id, waits) in [(None, false), (Some(3), true)] {
        let mut topology = topology_of("host:line-pc", "line", "line");
        let meter = &mut topology["hosts"][0]["runtimes"][0]["endpoints"][0];
        meter["health"] = json!("disabled");
        meter["live"] = json!({ "in_use": true });
        let runtime = FakeRuntime::start(script(topology.clone()));
        let (mut panel, view) = seen(
            Some(configured_topology(true)),
            vec![project_target_with(&runtime, topology)],
        );
        let session = panel.session("dc-test", Instant::now());
        let of_the_meter = json!({
            "protocol": "modbus_tcp",
            "runtime": named(&view, "line").id,
            "connection": modbus(named(&view, "line")).id,
        });
        let mut asked = |action: &str, payload: Value, values: Map<String, Value>| {
            let mut asked = request(action, payload);
            asked.values = values;
            let token = Token::new(TOKEN);
            asked.host.tokens.insert(runtime.endpoint.clone(), token);
            act(session, asked)
        };
        let form = asked("form.open", of_the_meter, Map::new())
            .form
            .expect("the form of the device");
        let fields = form.sections.iter().flat_map(|section| &section.fields);
        let mut typed: Map<String, Value> = fields
            .map(|field| (field.id.clone(), field.value.clone()))
            .collect();
        if let Some(unit_id) = unit_id {
            typed.insert("unit_id".to_owned(), json!(unit_id));
        }
        let turn_on = form.buttons.iter().find(|button| button.id == "enable");
        let Op::Rust { action, payload } = &turn_on.expect("Turn on").op else {
            panic!("Turn on asks nothing");
        };

        let reply = asked(action, payload.clone(), typed);

        assert!(reply.ok, "{reply:?}");
        let notice = reply.notice.expect("it says what it did");
        assert_eq!(notice.text, "Turned on in the runtime line.");
        assert_eq!(notice.detail.is_some(), waits, "{notice:?}");
    }
}

#[test]
fn enable_writes_a_disabled_connection_enabled_with_the_forms_values() {
    // Specification 11 (communication apply mutation): `Enable` of a disabled connection writes it
    // enabled with the form's values, through the real `comm.apply` into the open project's own
    // files here, while an edit keeps a disabled instance disabled (checklist G533). A wrong
    // implementation sends `edit`, so `Enable` writes the values and leaves the connection disabled.
    let project = TempFolder::new("enable-disabled");
    std::fs::write(
        project.join("io.toml"),
        concat!(
            "[[io.drivers]]\n",
            "name = \"modbus-tcp\"\n",
            "enabled = false # field bus\n",
            "params = { address = \"10.0.0.5:502\", unit_id = 2 }\n",
        ),
    )
    .expect("write io.toml");
    let (mut panel, _view) = seen_in(&project, Some(configured_topology(true)), Vec::new());
    let session = panel.session("dc-test", Instant::now());
    let mut enable = request(
        "connection.enable",
        json!({
            "form": FORM,
            "protocol": "modbus_tcp",
            "runtime": RUNTIME,
            "connection": CONNECTION,
        }),
    );
    values(&mut enable);

    let reply = act(session, enable);

    assert!(reply.ok, "{reply:?}");
    let io: toml::Table = std::fs::read_to_string(project.join("io.toml"))
        .expect("the io.toml was written")
        .parse()
        .expect("the io.toml is TOML");
    let driver = &io["io"]["drivers"][0];
    // Specifications 11 (communication apply) and 25 §5.9. Assuming that
    // enabled means an absent key would reward deleting the operator's comment.
    assert_eq!(driver["enabled"].as_bool(), Some(true));
    assert_eq!(driver["params"]["address"].as_str(), Some("10.0.0.9:502"));
    assert_eq!(driver["params"]["unit_id"].as_integer(), Some(1));
    assert_eq!(
        std::fs::read_to_string(project.join("io.toml")).unwrap(),
        concat!(
            "[[io.drivers]]\n",
            "name = \"modbus-tcp\"\n",
            "enabled = true # field bus\n",
            "params = { address = \"10.0.0.9:502\", unit_id = 1 }\n",
        )
    );
}

#[test]
fn save_to_a_runtime_that_does_not_answer_writes_nothing() {
    // A runtime that is not the open project's own and does not answer is
    // refused, and nothing is written. A wrong implementation writes the project's files instead,
    // or reaches the runtime anyway.
    let project = TempFolder::new("silent-runtime");
    let runtime = FakeRuntime::start(Script::running());
    let (mut panel, view) = seen(None, vec![silent_target(&runtime.endpoint, "cell1")]);
    let session = panel.session("dc-test", Instant::now());
    let mut save = save_of(named(&view, "cell1").id.as_str());
    save.project = Some(project.path.clone());

    let reply = act(session, save);

    assert!(!reply.ok);
    assert_eq!(
        reply.notice.as_ref().map(|notice| notice.text.as_str()),
        Some(
            "The runtime cell1 does not answer, and its project is not on this computer, so nothing \
             was saved."
        )
    );
    assert_eq!(
        applied(&runtime),
        Vec::<Value>::new(),
        "nothing reached the runtime"
    );
    assert!(
        !project.join("io.toml").exists(),
        "nothing was written to the project"
    );
}

#[test]
fn save_to_an_unknown_runtime_writes_nothing() {
    // An ID the session does not know, and a session that has shown no view
    // yet, are refused. A wrong implementation falls back to the open project's files, which is
    // the wrong `io.toml` for a runtime it cannot resolve.
    let project = TempFolder::new("unknown-runtime");
    let runtime = FakeRuntime::start(Script::running());
    let (mut panel, _view) = seen(Some(configured_topology(false)), Vec::new());
    let session = panel.session("dc-test", Instant::now());
    let mut unknown = save_of("trust-fleet-v1:mystery");
    unknown.project = Some(project.path.clone());

    let not_shown = act(session, unknown);

    assert!(!not_shown.ok);
    assert_eq!(
        not_shown.notice.as_ref().map(|notice| notice.text.as_str()),
        Some("This runtime is not on the canvas any more. Open Devices & Connections again.")
    );
    assert!(
        !project.join("io.toml").exists(),
        "an unknown runtime writes nothing"
    );

    // A session that has shown no view at all.
    let mut blank = Sessions::default();
    let session = blank.session("dc-test", Instant::now());
    let mut fresh = save_of(RUNTIME);
    fresh.project = Some(project.path.clone());

    let no_view = act(session, fresh);

    assert!(!no_view.ok);
    assert_eq!(
        no_view.notice.as_ref().map(|notice| notice.text.as_str()),
        Some("This runtime is not on the canvas any more. Open Devices & Connections again."),
        "in words, without the identity of the runtime"
    );
    assert!(
        !project.join("io.toml").exists(),
        "a session without a view writes nothing"
    );
    assert_eq!(
        applied(&runtime),
        Vec::<Value>::new(),
        "nothing reached a runtime"
    );
}

#[test]
fn form_open_for_an_edit_shows_the_connections_current_values() {
    // Specification 25 §5.4 and §5.14: `Edit` opens the form of the connection with its current
    // values, and a disabled connection shows that it is disabled. A wrong implementation shows
    // the field defaults or an empty prefill, and hides the disabled state.
    let project = TempFolder::new("form-open-for-an-edit-sh");
    let (mut panel, _view) = seen_in(&project, Some(configured_topology(true)), Vec::new());
    let session = panel.session("dc-test", Instant::now());

    let reply = act(
        session,
        request(
            "form.open",
            json!({
                "protocol": "modbus_tcp",
                "runtime": RUNTIME,
                "connection": CONNECTION,
            }),
        ),
    );

    assert!(reply.ok);
    let form = reply.form.expect("form.open answers the form");
    assert_eq!(form.id, format!("{FORM}#{CONNECTION}"));
    assert_eq!(form.title, "Modbus TCP");
    assert_eq!(
        form.runtime.as_ref().map(|runtime| runtime.name.as_str()),
        Some("line")
    );
    assert_eq!(
        form.buttons.first().map(|button| button.id.as_str()),
        Some("enable"),
        "a disabled connection offers Enable"
    );
    assert_eq!(
        form.note.as_deref(),
        Some(
            "This connection is turned off. Its settings are kept, and the runtime leaves it out."
        )
    );
    let field = |id: &str| {
        form.sections
            .iter()
            .flat_map(|section| &section.fields)
            .find(|field| field.id == id)
            .unwrap_or_else(|| panic!("the field {id}"))
    };
    assert_eq!(field("address").value, json!("10.0.0.5:502"));
    assert_eq!(field("unit_id").value, json!(2));
    let test = form
        .buttons
        .iter()
        .find(|button| button.id == "test")
        .expect("the Test button of a protocol that supports it");
    assert_eq!(
        (test.enabled, test.reason.as_deref()),
        (true, None),
        "this computer reaches the device of a project here, whether its program runs or not"
    );
}

#[test]
fn form_open_uses_the_catalog_that_the_runtime_serves() {
    // Specification 25 §5.14 "Its catalog always comes from Rust, from the runtime when one serves
    // it"; §5.13 "`Test` needs the connection's runtime to answer". A wrong implementation always
    // uses the tool's own catalog with its many `mqtt` fields, or marks a runtime that answers
    // unreachable.
    let peer = FakeRuntime::start(Script::running());
    let mut target = fx::answered(
        TargetOrigin::Configured,
        &peer.endpoint,
        Some("cell1"),
        fx::status("running", "admin"),
        topology_of("host:cell-node", "cell", "cell1"),
    );
    target.live.schema = Some(Ok(served_catalog()));
    let (mut panel, view) = seen(Some(configured_topology(false)), vec![target]);
    let session = panel.session("dc-test", Instant::now());
    let item = named(&view, "cell1").id.as_str().to_owned();

    let reply = act(
        session,
        request("form.open", json!({ "protocol": "mqtt", "runtime": item })),
    );

    assert!(reply.ok);
    let form = reply.form.expect("form.open answers the form");
    assert_eq!(form.title, "MQTT broker", "in the words of the tool");
    assert_eq!(
        form.runtime.as_ref().map(|runtime| runtime.name.as_str()),
        Some("cell1")
    );
    let fields: Vec<&str> = form
        .sections
        .iter()
        .flat_map(|section| &section.fields)
        .map(|field| field.id.as_str())
        .collect();
    assert_eq!(
        fields,
        ["broker"],
        "the catalog that the runtime serves, not the tool's own"
    );
    let test = form
        .buttons
        .iter()
        .find(|button| button.id == "test")
        .expect("the Test button of a protocol that supports it");
    assert!(test.enabled, "the runtime answers");
    assert_eq!(test.reason, None);
}

#[test]
fn form_open_offers_the_runtimes_that_can_take_the_connection() {
    // Specification 25 §5.14: the form names the runtime it writes to and offers the runtimes a
    // new connection can be saved to. A wrong implementation offers a runtime that neither
    // answers nor owns the project, which would refuse the save.
    let peer = FakeRuntime::start(Script::running());
    let silent = FakeRuntime::start(Script::running());
    let targets = vec![
        fx::answered(
            TargetOrigin::Configured,
            &peer.endpoint,
            Some("cell1"),
            fx::status("running", "admin"),
            topology_of("host:cell-node", "cell", "cell1"),
        ),
        silent_target(&silent.endpoint, "cell2"),
    ];
    let project = TempFolder::new("form-open-offers-the-run");
    let (mut panel, _view) = seen_in(&project, Some(configured_topology(false)), targets);
    let session = panel.session("dc-test", Instant::now());

    let reply = act(
        session,
        request(
            "form.open",
            json!({ "protocol": "modbus_tcp", "runtime": RUNTIME }),
        ),
    );

    assert!(reply.ok);
    let form = reply.form.expect("form.open answers the form");
    assert_eq!(
        form.runtime.as_ref().map(|runtime| runtime.name.as_str()),
        Some("line")
    );
    assert_eq!(
        form.runtime.as_ref().map(|runtime| runtime.id.as_str()),
        Some(RUNTIME)
    );
    let names: Vec<&str> = form
        .runtime_choices
        .iter()
        .map(|runtime| runtime.name.as_str())
        .collect();
    assert_eq!(
        names,
        ["line", "cell1"],
        "the open project's own runtime and the runtime that answers; never cell2"
    );
}

/// Specification 25 §5.13, "Test". Catches a device that can only be tested after the program was
/// started, and a test that reaches another address than the form says.
#[test]
fn a_device_of_a_project_here_is_tested_before_anything_runs() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a device");
    let address = listener.local_addr().expect("its address").to_string();
    let project = TempFolder::new("test-before-start");
    let (mut panel, _view) = seen_in(&project, Some(configured_topology(false)), Vec::new());
    let session = panel.session("dc-test", Instant::now());
    let opened = act(
        session,
        request(
            "form.open",
            json!({ "protocol": "modbus_tcp", "runtime": RUNTIME }),
        ),
    )
    .form
    .expect("form.open answers the form");
    let button = opened
        .buttons
        .iter()
        .find(|button| button.id == "test")
        .expect("the form offers Test");
    assert_eq!((button.enabled, button.reason.as_deref()), (true, None));

    let mut test = live_of(RUNTIME, "connection.test");
    test.values.insert("address".to_owned(), json!(address));
    let reached = act(session, test.clone());
    assert!(reached.ok, "{reached:?}");

    drop(listener);
    let refused = act(session, test);
    assert!(!refused.ok, "nothing listens there any more: {refused:?}");
}

/// Specification 25 §5.13, "Test". Catches a test made by this computer for a runtime elsewhere,
/// which may reach other devices.
#[test]
fn a_runtime_elsewhere_tests_only_while_it_answers() {
    let silent = FakeRuntime::start(Script::running());
    let (mut panel, view) = seen(None, vec![silent_target(&silent.endpoint, "cell1")]);
    let session = panel.session("dc-test", Instant::now());
    let cell = named(&view, "cell1").id.as_str().to_owned();

    let refused = act(session, live_of(&cell, "connection.test"));

    assert!(!refused.ok);
    assert_eq!(
        refused.notice.as_ref().map(|notice| notice.text.as_str()),
        Some("The runtime tests it from where it runs, and it does not answer now.")
    );
    assert_eq!(
        applied(&silent),
        Vec::<Value>::new(),
        "a runtime that does not answer is not reached"
    );

    // A runtime the session does not know: refused by name.
    let unknown = act(
        session,
        live_of("trust-fleet-v1:mystery", "connection.test"),
    );

    assert!(!unknown.ok);
    assert_eq!(
        unknown.notice.as_ref().map(|notice| notice.text.as_str()),
        Some("This runtime is not on the canvas any more. Open Devices & Connections again.")
    );
}

#[test]
fn opcua_test_failures_have_recovery_text() {
    // Specification 25 §5.10 "An unreachable OPC UA client test reports that the OPC UA server is
    // not reachable and MUST NOT expose raw backend status tokens such as `BadNotConnected`", with
    // the recovery texts the extension's `commTestMessage` already gives. A wrong implementation
    // shows the runtime's raw backend detail, or the wrong recovery text.
    for (code, expected) in [
        (
            "endpoint_unreachable",
            "The OPC UA server is not reachable. Check its address, and that it is running.",
        ),
        (
            "auth_required",
            "The server wants a login. Enter the user name and password, then test again.",
        ),
        (
            "cert_untrusted",
            "The certificate of this server is not trusted yet. Choose variables shows it, and Trust this server accepts it.",
        ),
        (
            "client_cert_refused",
            "The server does not accept truST yet. Accept truST's certificate in its settings, then test again.",
        ),
        (
            "unsupported_security_profile",
            "The server does not offer this kind of security. Choose another one in the settings, then test again.",
        ),
        (
            "browse_denied",
            "The server does not let this user in. Check the user's rights on the server.",
        ),
    ] {
        let failure = "OPC UA endpoint handshake failed: BadNotConnected";
        let runtime = FakeRuntime::start(
            script(topology_of("host:line-pc", "line", "line")).answer(
                "comm.test",
                Reply::Result(json!({
                    "schema_version": 1,
                    "protocol": "opcua_client",
                    "supported": true,
                    "ok": false,
                    "detail": failure,
                    "error": { "code": code, "message": failure },
                    "field_errors": [],
                })),
            ),
        );
        let (mut panel, view) = seen(
            Some(configured_topology(false)),
            vec![project_target(&runtime)],
        );
        let session = panel.session("dc-test", Instant::now());
        let item = named(&view, "line").id.as_str().to_owned();
        let mut test = request(
            "connection.test",
            json!({
                "form": format!("opcua_client@{item}"),
                "protocol": "opcua_client",
                "runtime": item,
            }),
        );
        test.values.insert("enabled".to_owned(), json!(true));
        test.host
            .tokens
            .insert(runtime.endpoint.clone(), Token::new(TOKEN));

        let reply = act(session, test);

        assert!(!reply.ok, "{code} fails the test");
        assert_eq!(
            reply.notice.as_ref().map(|notice| notice.tone),
            Some(Tone::Error),
            "{code}"
        );
        assert_eq!(
            reply.notice.as_ref().map(|notice| notice.text.as_str()),
            Some(expected),
            "{code} has its own recovery text"
        );
        assert!(
            !reply
                .notice
                .as_ref()
                .expect("a notice")
                .text
                .contains("BadNotConnected"),
            "{code} never exposes the raw backend token"
        );
    }
}

#[test]
fn secret_over_plain_remote_tcp_is_refused_by_the_server() {
    // Specification 11 §6.9.7 and decision O16: a secret over a remote plain-TCP control channel
    // is refused by the runtime itself, which stamps the channel, and shown as the notice. A wrong
    // implementation sends the secret anyway, shows success, or refuses it on the client, which
    // would also refuse it on the trusted same-host channel.
    let refusal = "Secret fields cannot be sent over an untrusted runtime control channel.";

    // The runtime sees an untrusted remote plain-TCP client: Save and Test are refused, and the
    // secret did reach the runtime, which refused it.
    let untrusted =
        FakeRuntime::start(script(topology_of("host:line-pc", "line", "line")).untrusted_channel());
    let (mut panel, view) = seen(
        Some(configured_topology(false)),
        vec![project_target(&untrusted)],
    );
    let session = panel.session("dc-test", Instant::now());
    let item = named(&view, "line").id.as_str().to_owned();
    let secret = |action: &str| {
        let mut live = request(
            action,
            json!({
                "form": format!("mqtt@{item}"),
                "protocol": "mqtt",
                "runtime": item,
            }),
        );
        live.values
            .insert("broker".to_owned(), json!("10.0.0.7:1883"));
        live.values.insert("password".to_owned(), json!("s3cret"));
        live.host
            .tokens
            .insert(untrusted.endpoint.clone(), Token::new(TOKEN));
        live
    };

    for action in ["connection.save", "connection.test"] {
        let reply = act(session, secret(action));

        assert!(!reply.ok, "{action}");
        assert_eq!(
            reply.notice.as_ref().map(|notice| notice.tone),
            Some(Tone::Error),
            "{action}"
        );
        assert_eq!(
            reply.notice.as_ref().map(|notice| notice.text.as_str()),
            Some(refusal),
            "{action}"
        );
        assert_eq!(
            reply
                .notice
                .as_ref()
                .map(|notice| notice.field_errors.clone()),
            Some(vec![FieldError {
                field: "password".to_owned(),
                message: refusal.to_owned(),
            }]),
            "{action} names the refused field"
        );
    }
    let applied_requests = applied(&untrusted);
    assert_eq!(applied_requests.len(), 1, "the save reached the runtime");
    assert_eq!(
        applied_requests[0]["params"]["params"]["password"],
        json!("s3cret"),
        "the secret reached the runtime, which refused it"
    );
    let tested: Vec<Value> = untrusted
        .requests()
        .into_iter()
        .filter(|request| request["type"] == "comm.test")
        .collect();
    assert_eq!(tested.len(), 1, "the test reached the runtime");
    assert_eq!(tested[0]["params"]["params"]["password"], json!("s3cret"));

    // The same secret over a trusted same-host channel is applied: the refusal is the server's
    // channel, not the panel's own rule.
    let trusted = FakeRuntime::start(script(topology_of("host:line-pc", "line", "line")));
    let (mut panel, view) = seen(
        Some(configured_topology(false)),
        vec![project_target(&trusted)],
    );
    let session = panel.session("dc-test", Instant::now());
    let item = named(&view, "line").id.as_str().to_owned();
    let mut live = request(
        "connection.save",
        json!({
            "form": format!("mqtt@{item}"),
            "protocol": "mqtt",
            "runtime": item,
        }),
    );
    live.values
        .insert("broker".to_owned(), json!("10.0.0.7:1883"));
    live.values.insert("password".to_owned(), json!("s3cret"));
    live.host
        .tokens
        .insert(trusted.endpoint.clone(), Token::new(TOKEN));

    let reply = act(session, live);

    assert!(reply.ok, "a trusted same-host channel applies the secret");
    assert_eq!(
        reply.notice.as_ref().map(|notice| notice.text.as_str()),
        Some("Saved in the runtime line.")
    );
}

#[test]
fn only_a_socket_block_of_a_running_program_is_diagnosed() {
    // Specification 25 §5.13. A wrong implementation claims a diagnosis of a connection that keeps
    // no link, or succeeds silently.
    let (mut panel, _view) = seen(Some(configured_topology(false)), Vec::new());
    let session = panel.session("dc-test", Instant::now());

    let reply = act(
        session,
        request(
            "connection.diagnose",
            json!({ "form": FORM, "protocol": "modbus_tcp", "runtime": RUNTIME, "connection": CONNECTION }),
        ),
    );

    assert!(!reply.ok);
    assert_eq!(
        reply.notice.as_ref().map(|notice| notice.pane.as_str()),
        Some(PANE)
    );
    assert_eq!(
        reply.notice.as_ref().map(|notice| notice.tone),
        Some(Tone::Error)
    );
    assert_eq!(
        reply.notice.as_ref().map(|notice| notice.text.as_str()),
        Some("Start the runtime first: its program opens this connection.")
    );
}

#[test]
fn choosing_another_runtime_reopens_the_form_with_the_typed_values() {
    // Specification 25 §5.14: the form names the runtime it writes to and offers the runtimes a new
    // connection can be saved to; choosing one reopens the form on it with the values typed so far
    // as its prefill. A wrong implementation draws the choice but decides nothing, reopens on the
    // original runtime, or loses the typed values.
    let peer = FakeRuntime::start(Script::running());
    let project = TempFolder::new("choosing-another-runtime");
    let (mut panel, view) = seen_in(
        &project,
        Some(configured_topology(false)),
        vec![fx::answered(
            TargetOrigin::Configured,
            &peer.endpoint,
            Some("cell1"),
            fx::status("running", "admin"),
            topology_of("host:cell-node", "cell", "cell1"),
        )],
    );
    let session = panel.session("dc-test", Instant::now());
    let cell = named(&view, "cell1").id.as_str().to_owned();

    let opened = act(
        session,
        request(
            "form.open",
            json!({ "protocol": "mqtt", "runtime": RUNTIME }),
        ),
    )
    .form
    .expect("form.open answers the form");
    assert_eq!(
        opened.runtime.as_ref().map(|runtime| runtime.name.as_str()),
        Some("line"),
        "the form starts on the runtime it names"
    );

    let choice = opened
        .runtime_choices
        .iter()
        .find(|choice| choice.action.id == cell)
        .unwrap_or_else(|| panic!("the choice of cell1"));
    assert_eq!(choice.name, "cell1", "the choice names the runtime");
    let Op::Rust { action, payload } = &choice.action.op else {
        panic!("a choice posts a Rust action");
    };
    assert_eq!(action, "form.open", "choosing reopens the form");
    assert_eq!(
        payload["runtime"],
        json!(cell),
        "the chosen runtime is the one it reopens on"
    );
    assert_eq!(
        payload["form"],
        json!(opened.id),
        "the action names the form it came from"
    );

    // The webview posts the chosen action with the values the user typed, which the reopened form
    // keeps as its values.
    let mut reopen = request("form.open", payload.clone());
    reopen
        .values
        .insert("broker".to_owned(), json!("10.0.0.9:1883"));
    reopen
        .values
        .insert("topic_in".to_owned(), json!("line/in"));

    let reopened = act(session, reopen).form.expect("the form reopens");

    assert_eq!(
        reopened.runtime.as_ref().map(|runtime| runtime.id.as_str()),
        Some(cell.as_str()),
        "the reopened form writes to the chosen runtime"
    );
    assert_eq!(
        reopened
            .runtime
            .as_ref()
            .map(|runtime| runtime.name.as_str()),
        Some("cell1")
    );
    assert_ne!(
        reopened.id, opened.id,
        "a form with different values is a different form"
    );
    let field = |id: &str| {
        reopened
            .sections
            .iter()
            .flat_map(|section| &section.fields)
            .find(|field| field.id == id)
            .unwrap_or_else(|| panic!("the field {id}"))
    };
    assert_eq!(field("broker").value, json!("10.0.0.9:1883"));
    assert_eq!(field("topic_in").value, json!("line/in"));
    assert_eq!(
        reopened
            .runtime_choices
            .iter()
            .map(|choice| choice.name.as_str())
            .collect::<Vec<&str>>(),
        ["line", "cell1"],
        "the reopened form still offers the runtimes"
    );
}
