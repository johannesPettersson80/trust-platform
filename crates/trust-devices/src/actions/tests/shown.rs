//! A connection's form names the parameters that it shows of the connection in each of its
//! actions, and the runtime refuses an action once that connection has changed, so that an action
//! from a stale form never changes the connection that took its place (specification 25 §5.9;
//! specification 11, communication apply mutation; checklist G549).

use std::time::Instant;

use serde_json::{json, Map, Value};

use super::config::{
    applied, configured_topology, modbus, named, project_target, request, script, seen,
    topology_of, CONNECTION, RUNTIME, TOKEN,
};
use crate::actions::act;
use crate::fake_runtime::{FakeRuntime, Reply};
use crate::request::{ActRequest, Token};
use crate::session::Session;
use crate::test_project::TempFolder;
use crate::view::types::{FieldError, Form, Op};

/// The project's two Modbus TCP couplers: the first is the connection that the configured topology
/// shows (`10.0.0.5:502`, unit 2); the second takes its place in `io.toml` once it is removed.
const TWO_COUPLERS: &str = "[[io.drivers]]\nname = \"modbus-tcp\"\n\
    params = { address = \"10.0.0.5:502\", unit_id = 2 }\n\n\
    [[io.drivers]]\nname = \"modbus-tcp\"\n\
    params = { address = \"10.0.0.6:502\", unit_id = 3 }\n";

/// The refusal of an action about a connection that changed since its form showed it.
const CHANGED: &str = "This connection changed since it was shown; open it again.";

/// The edit form of the connection `connection` of `runtime`, as `form.open` answers it.
fn edit_form(session: &mut Session, runtime: &str, connection: &str) -> Form {
    let reply = act(
        session,
        request(
            "form.open",
            json!({ "protocol": "modbus_tcp", "runtime": runtime, "connection": connection }),
        ),
    );
    reply.form.expect("form.open answers the form")
}

/// The action of `form`'s button `id` as the panel sends it: the button's own action and payload,
/// with the values that the form shows.
fn press(form: &Form, id: &str) -> ActRequest {
    let button = form
        .buttons
        .iter()
        .find(|button| button.id == id)
        .unwrap_or_else(|| panic!("the form's {id} button"));
    let Op::Rust { action, payload } = &button.op else {
        panic!("the {id} button performs a Rust action");
    };
    let mut pressed = request(action, payload.clone());
    pressed.values = Map::from_iter([
        ("address".to_owned(), json!("10.0.0.5:502")),
        ("unit_id".to_owned(), json!(2)),
    ]);
    pressed
}

/// The addresses of the Modbus TCP couplers in the project's `io.toml`.
fn couplers(project: &TempFolder) -> Vec<String> {
    let io: toml::Table = std::fs::read_to_string(project.join("io.toml"))
        .expect("read io.toml")
        .parse()
        .expect("io.toml is TOML");
    io["io"]["drivers"]
        .as_array()
        .expect("the drivers")
        .iter()
        .map(|driver| {
            driver["params"]["address"]
                .as_str()
                .expect("an address")
                .to_owned()
        })
        .collect()
}

/// The edit form of the stopped project's first coupler removes it; that form's second Remove,
/// its Save and its Disable, which still name `modbus_tcp:0`, now the second coupler's place, are
/// refused with the reason beside no field of the form, and the second coupler stays as it is.
/// Wrong behaviour caught: a second Remove from the same form that removed the second coupler, and
/// a Save or Disable that changed it (until checklist G549).
#[test]
fn a_forms_actions_after_its_connection_was_removed_change_no_other_connection() {
    let project = TempFolder::new("stale-form-remove");
    project.write("io.toml", TWO_COUPLERS);
    let (mut panel, _view) = seen(Some(configured_topology(false)), Vec::new());
    let session = panel.session("dc-test", Instant::now());
    let form = edit_form(session, RUNTIME, CONNECTION);
    let on_project = |id: &str| {
        let mut pressed = press(&form, id);
        pressed.project = Some(project.path.clone());
        pressed
    };

    let removed = act(session, on_project("remove"));
    assert!(removed.ok, "{removed:?}");
    assert_eq!(couplers(&project), ["10.0.0.6:502"]);
    let stored = std::fs::read_to_string(project.join("io.toml")).expect("read io.toml");

    for id in ["remove", "save", "disable"] {
        let refused = act(session, on_project(id));
        assert!(!refused.ok, "{id}: {refused:?}");
        let notice = refused.notice.expect("the refusal's notice");
        assert_eq!(notice.text, CHANGED, "{id}");
        assert_eq!(
            notice.field_errors,
            [FieldError {
                field: "instance_id".to_owned(),
                message: CHANGED.to_owned(),
            }],
            "{id}"
        );
        assert_eq!(
            std::fs::read_to_string(project.join("io.toml")).expect("read io.toml"),
            stored,
            "the stale {id} wrote io.toml"
        );
    }
}

/// `Apply to running runtime` of a connection's form sends the runtime the parameters that the form
/// shows of the connection with its instance. Wrong behaviour caught: an Apply that names only the
/// instance, which the runtime applies to whichever connection holds its place.
#[test]
fn apply_to_the_running_runtime_names_the_parameters_that_the_form_shows() {
    let runtime = FakeRuntime::start(script(topology_of("host:line-pc", "line", "line")));
    let (mut panel, view) = seen(
        Some(configured_topology(false)),
        vec![project_target(&runtime)],
    );
    let session = panel.session("dc-test", Instant::now());
    let line = named(&view, "line");
    let form = edit_form(session, line.id.as_str(), modbus(line).id.as_str());
    let mut apply = press(&form, "apply_live");
    apply
        .host
        .tokens
        .insert(runtime.endpoint.clone(), Token::new(TOKEN));

    let reply = act(session, apply);

    assert!(reply.ok, "{reply:?}");
    let sent = applied(&runtime);
    let last: &Value = sent.last().expect("a comm.apply reached the runtime");
    assert_eq!(last["params"]["instance_id"], json!("modbus_tcp:0"));
    assert_eq!(
        last["params"]["expected_params"],
        json!({ "address": "10.0.0.5:502", "unit_id": 2 })
    );
}

/// Whether the project's first coupler in its `io.toml` is enabled, and its unit.
fn first_coupler(project: &TempFolder) -> (bool, i64) {
    let io: toml::Table = std::fs::read_to_string(project.join("io.toml"))
        .expect("read io.toml")
        .parse()
        .expect("io.toml is TOML");
    let driver = &io["io"]["drivers"][0];
    (
        driver
            .get("enabled")
            .and_then(toml::Value::as_bool)
            .unwrap_or(true),
        driver["params"]["unit_id"].as_integer().expect("a unit"),
    )
}

/// `Apply to running runtime` answers with the form of the connection opened again on the
/// parameters that the runtime says that it stored, and that form's Save names them. Wrong
/// behaviour caught: a form whose actions still name what it showed before its own Apply, which
/// the runtime refuses as a connection that changed since it was shown (checklist G549).
#[test]
fn after_its_own_apply_a_forms_save_names_what_the_runtime_stored() {
    let stored = json!({ "address": "10.0.0.7:502", "unit_id": 4, "timeout_ms": 500 });
    let runtime = FakeRuntime::start(script(topology_of("host:line-pc", "line", "line")).answer(
        "comm.apply",
        Reply::Result(json!({
            "schema_version": 1, "protocol": "modbus_tcp", "driver": "modbus-tcp",
            "action": "upsert", "applied": true, "lifecycle_effect": "restart_required",
            "message": "I/O configuration saved. Restart the runtime to apply it.",
            "instance_id": "modbus_tcp:0", "params": stored,
        })),
    ));
    let (mut panel, view) = seen(
        Some(configured_topology(false)),
        vec![project_target(&runtime)],
    );
    let session = panel.session("dc-test", Instant::now());
    let line = named(&view, "line");
    let form = edit_form(session, line.id.as_str(), modbus(line).id.as_str());
    let with_token = |mut pressed: ActRequest| {
        pressed
            .host
            .tokens
            .insert(runtime.endpoint.clone(), Token::new(TOKEN));
        pressed
    };

    let reply = act(session, with_token(press(&form, "apply_live")));

    assert!(reply.ok, "{reply:?}");
    let reopened = reply
        .form
        .expect("the form opened again on what the runtime stored");
    let saved = act(session, with_token(press(&reopened, "save")));
    assert!(saved.ok, "{saved:?}");
    let sent = applied(&runtime);
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert_eq!(sent[1]["params"]["expected_params"], stored);
}

/// The form of a stopped project's disabled coupler enables it with unit 3 in place of 2; the
/// answer opens the form again on the enabled coupler as written, which offers Disable, and that
/// Disable acts on it and opens the form again on the disabled coupler, which offers Enable. Wrong
/// behaviour caught: a form that names what it showed before its own Enable, so that its next
/// action is refused as a connection that changed since it was shown, and a form that offers
/// Enable for an enabled coupler or Disable for a disabled one (checklist G549).
#[test]
fn after_its_own_enable_a_forms_disable_acts_on_its_connection() {
    let project = TempFolder::new("own-enable");
    project.write(
        "io.toml",
        "[[io.drivers]]\nname = \"modbus-tcp\"\nenabled = false\n\
         params = { address = \"10.0.0.5:502\", unit_id = 2 }\n",
    );
    let (mut panel, _view) = seen(Some(configured_topology(true)), Vec::new());
    let session = panel.session("dc-test", Instant::now());
    let form = edit_form(session, RUNTIME, CONNECTION);
    let on_project = |form: &Form, id: &str| {
        let mut pressed = press(form, id);
        pressed.project = Some(project.path.clone());
        pressed
    };
    let mut enable = on_project(&form, "enable");
    enable.values.insert("unit_id".to_owned(), json!(3));

    let enabled = act(session, enable);

    assert!(enabled.ok, "{enabled:?}");
    assert_eq!(first_coupler(&project), (true, 3));
    let reopened = enabled
        .form
        .expect("the form opened again on the enabled coupler");
    let ids: Vec<&str> = reopened
        .buttons
        .iter()
        .map(|button| button.id.as_str())
        .collect();
    assert!(
        ids.contains(&"disable") && !ids.contains(&"enable"),
        "{ids:?}"
    );
    let disabled = act(session, on_project(&reopened, "disable"));
    assert!(disabled.ok, "{disabled:?}");
    assert_eq!(first_coupler(&project), (false, 3));
    let reopened = disabled
        .form
        .expect("the form opened again on the disabled coupler");
    let ids: Vec<&str> = reopened
        .buttons
        .iter()
        .map(|button| button.id.as_str())
        .collect();
    assert!(
        ids.contains(&"enable") && !ids.contains(&"disable"),
        "{ids:?}"
    );
}

/// A connection whose parameters the view did not give, as the drawn simulator shows one before
/// the project's configuration is read, has a form whose actions name none, so that its Remove acts
/// on its instance. Wrong behaviour caught: actions that name an empty object, which the runtime
/// refuses as another connection, so that no such connection could be saved, disabled or removed
/// (checklist G549).
#[test]
fn a_form_whose_parameters_the_view_did_not_give_names_none() {
    let project = TempFolder::new("unknown-params");
    project.write("io.toml", TWO_COUPLERS);
    let mut topology = configured_topology(false);
    topology["hosts"][0]["runtimes"][0]["endpoints"][0]
        .as_object_mut()
        .expect("the connection")
        .remove("params");
    let (mut panel, _view) = seen(Some(topology), Vec::new());
    let session = panel.session("dc-test", Instant::now());
    let form = edit_form(session, RUNTIME, CONNECTION);
    let mut remove = press(&form, "remove");
    assert_eq!(remove.op.payload.get("expected_params"), None);
    remove.project = Some(project.path.clone());

    let removed = act(session, remove);

    assert!(removed.ok, "{removed:?}");
    assert_eq!(couplers(&project), ["10.0.0.6:502"]);
}
