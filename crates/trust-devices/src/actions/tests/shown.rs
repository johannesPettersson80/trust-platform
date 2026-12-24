//! A connection's form names the parameters that it shows of the connection in each of its
//! actions, and the runtime refuses an action once that connection has changed, so that an action
//! from a stale form never changes the connection that took its place (specification 25 §5.9;
//! specification 11, communication apply mutation; checklist G549).

use std::time::Instant;

use serde_json::{json, Map, Value};

use super::config::{
    applied, configured_topology, modbus, named, project_target, request, script, seen, seen_in,
    topology_of, CONNECTION, RUNTIME, TOKEN,
};
use crate::actions::act;
use crate::fake_runtime::FakeRuntime;
use crate::request::{ActRequest, Token};
use crate::session::Session;
use crate::test_project::TempFolder;
use crate::view::types::{DevicesView, FieldError, Form, Op};

/// The project's two Modbus TCP couplers: the first is the connection that the configured topology
/// shows (`10.0.0.5:502`, unit 2); the second takes its place in `io.toml` once it is removed.
const TWO_COUPLERS: &str = "[[io.drivers]]\nname = \"modbus-tcp\"\n\
    params = { address = \"10.0.0.5:502\", unit_id = 2 }\n\n\
    [[io.drivers]]\nname = \"modbus-tcp\"\n\
    params = { address = \"10.0.0.6:502\", unit_id = 3 }\n";

/// The refusal of an action about a connection that changed since its form showed it.
const CHANGED: &str = "It changed since you opened it. Open it again.";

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
    let (mut panel, _view) = seen_in(&project, Some(configured_topology(false)), Vec::new());
    let session = panel.session("dc-test", Instant::now());
    let form = edit_form(session, RUNTIME, CONNECTION);
    let on_project = |id: &str| press(&form, id);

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

/// The panel and the menu of the first coupler are open while somebody removes it, and the view behind
/// them now has the second coupler in its place. Their buttons are refused, those of the new view are
/// not. Wrong behaviour caught: the question `Remove 10.0.0.5:502?` that removes `10.0.0.6:502`.
#[test]
fn a_panels_buttons_never_reach_the_connection_that_took_the_place() {
    let project = TempFolder::new("stale-panel-remove");
    project.write("io.toml", TWO_COUPLERS);
    let button = |view: &DevicesView, id: &str| {
        let secondary = &modbus(named(view, "line")).inspector.secondary;
        let button = secondary
            .iter()
            .find(|button| button.id == id)
            .expect("the button");
        match &button.op {
            Op::Rust { action, payload } => request(action, payload.clone()),
            other => panic!("{id} does {other:?}"),
        }
    };
    let (_, before) = seen_in(&project, Some(configured_topology(false)), Vec::new());
    let mut moved = configured_topology(false);
    let params = moved.pointer_mut("/hosts/0/runtimes/0/endpoints/0/params");
    *params.expect("the coupler's settings") = json!({ "address": "10.0.0.6:502", "unit_id": 3 });
    project.write(
        "io.toml",
        TWO_COUPLERS.split_once("\n\n").expect("two couplers").1,
    );
    let (mut panel, now) = seen_in(&project, Some(moved), Vec::new());
    let session = panel.session("dc-test", Instant::now());

    for id in ["remove", "disable"] {
        let refused = act(session, button(&before, id));
        assert_eq!(refused.notice.expect("a reason").text, CHANGED, "{id}");
        assert_eq!(couplers(&project), ["10.0.0.6:502"], "{id}");
    }
    let removed = act(session, button(&now, "remove"));
    assert!(removed.ok, "{removed:?}");
}

/// The user changed the unit of a coupler while the program runs, and goes on with it before the restart.
/// The project has unit 7 now, the program still uses unit 2 (specification 25 §5.6). Wrong behaviour
/// caught: a second change that the project refuses, however often its panel is opened again, because it
/// names what the program uses in place of what the user sees.
#[test]
fn a_connection_can_be_changed_again_before_the_restart() {
    let project = TempFolder::new("changed-again");
    project.write(
        "io.toml",
        &TWO_COUPLERS.replace("unit_id = 2", "unit_id = 7"),
    );
    let mut saved = configured_topology(false);
    let unit = saved.pointer_mut("/hosts/0/runtimes/0/endpoints/0/params/unit_id");
    *unit.expect("the coupler's unit") = json!(7);
    let runtime = FakeRuntime::start(script(topology_of("host:line-pc", "line", "line")));
    let (mut panel, view) = seen_in(&project, Some(saved), vec![project_target(&runtime)]);
    let session = panel.session("dc-test", Instant::now());

    let secondary = &modbus(named(&view, "line")).inspector.secondary;
    let button = secondary.iter().find(|button| button.id == "disable");
    let Op::Rust { action, payload } = &button.expect("Turn off").op else {
        panic!("Turn off performs a Rust action");
    };
    let reply = act(session, request(action, payload.clone()));

    assert!(reply.ok, "{reply:?}");
    assert_eq!(first_coupler(&project), (false, 7));
}

/// Save of a connection's form sends a runtime whose project is not here the parameters that the
/// form shows of the connection with its instance. Wrong behaviour caught: a Save that names only
/// the instance, which the runtime applies to whichever connection holds its place.
#[test]
fn save_to_a_running_runtime_names_the_parameters_that_the_form_shows() {
    let runtime = FakeRuntime::start(script(topology_of("host:line-pc", "line", "line")));
    let (mut panel, view) = seen(
        Some(configured_topology(false)),
        vec![project_target(&runtime)],
    );
    let session = panel.session("dc-test", Instant::now());
    let line = named(&view, "line");
    let form = edit_form(session, line.id.as_str(), modbus(line).id.as_str());
    let mut save = press(&form, "save");
    save.host
        .tokens
        .insert(runtime.endpoint.clone(), Token::new(TOKEN));

    let reply = act(session, save);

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
    let (mut panel, _view) = seen_in(&project, Some(configured_topology(true)), Vec::new());
    let session = panel.session("dc-test", Instant::now());
    let form = edit_form(session, RUNTIME, CONNECTION);
    let mut enable = press(&form, "enable");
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
    let disabled = act(session, press(&reopened, "disable"));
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
    let (mut panel, _view) = seen_in(&project, Some(topology), Vec::new());
    let session = panel.session("dc-test", Instant::now());
    let form = edit_form(session, RUNTIME, CONNECTION);
    let remove = press(&form, "remove");
    assert_eq!(remove.op.payload.get("expected_params"), None);

    let removed = act(session, remove);

    assert!(removed.ok, "{removed:?}");
    assert_eq!(couplers(&project), ["10.0.0.6:502"]);
}
