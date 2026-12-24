//! The runtime actions of `act` (specification 25 §5.2 and §5.14), one test per requirement. Every
//! expected effect is written out. A new runtime on this computer is scaffolded behind a fake
//! [`Fleet`], so no process is started.

use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{json, Map, Value};

use crate::actions::runtimes::no_runtime;
use crate::actions::{act_with, Fleet};
use crate::fake_runtime::{FakeRuntime, Reply, Script};
use crate::panes::forms::DeviceAt;
use crate::request::{ActOp, ActRequest, HostFacts};
use crate::session::Sessions;
use crate::test_project::TempFolder;
use crate::view::types::{ActReply, FieldError, HostEffect, ItemId, Op, Refresh, SettingTarget};

/// The `trust-runtime` executable that the requests name.
const TRUST_RUNTIME: &str = "/opt/trust-runtime/trust-runtime";

/// A [`Fleet`] that gives `answer` instead of running a process.
struct FakeFleet {
    answer: Result<Value, String>,
}

impl Default for FakeFleet {
    fn default() -> Self {
        Self {
            answer: Err("the fake does not scaffold projects".to_owned()),
        }
    }
}

impl Fleet for FakeFleet {
    fn add(
        &self,
        _executable: &Path,
        _fleet_root: &Path,
        _name: &str,
        _template: &str,
    ) -> Result<Value, String> {
        self.answer.clone()
    }
}

/// A request that performs `action` with `payload`, no form values and no host facts.
fn request(action: &str, payload: Value) -> ActRequest {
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

/// The payload that adds a runtime without asking it, for addresses that no test may ask.
fn anyway() -> Value {
    json!({ "form": "runtime.add", "anyway": true })
}

#[test]
fn add_host_completes_a_typed_address_to_a_control_endpoint() {
    // Specification 25 §5.2 and specification 11, 6.8.0b: a machine's address becomes its control
    // endpoint, encrypted on another computer, `tcp://` on this one; an endpoint stays as typed.
    let cases: [(&str, Option<(&str, &str)>); 5] = [
        (
            "10.0.0.9:502",
            Some((
                "tls://10.0.0.9:502",
                "trust-fleet-v1:WyJydW50aW1lIiwicGFuZWwiLG51bGwsImF0OnRsczovLzEwLjAuMC45OjUwMiJd",
            )),
        ),
        (
            "[::1]:5680",
            Some((
                "tcp://[::1]:5680",
                "trust-fleet-v1:WyJydW50aW1lIiwicGFuZWwiLG51bGwsImF0OnRjcDovL1s6OjFdOjU2ODAiXQ",
            )),
        ),
        (
            "tcp://10.0.0.9:502",
            Some((
                "tcp://10.0.0.9:502",
                "trust-fleet-v1:WyJydW50aW1lIiwicGFuZWwiLG51bGwsImF0OnRjcDovLzEwLjAuMC45OjUwMiJd",
            )),
        ),
        (
            "unix:///tmp/trust.sock",
            Some((
                "unix:///tmp/trust.sock",
                "trust-fleet-v1:WyJydW50aW1lIiwicGFuZWwiLG51bGwsImF0OnVuaXg6Ly8vdG1wL3RydXN0LnNvY2siXQ",
            )),
        ),
        ("/not/an/address", None),
    ];
    for (typed, expected) in cases {
        let mut panel = Sessions::default();
        let session = panel.session("dc-test", Instant::now());
        let mut act_request = request("runtime.add", anyway());
        act_request
            .values
            .insert("endpoint".to_owned(), json!(typed));

        let reply = act_with(session, &act_request, &FakeFleet::default());

        if let Some((endpoint, runtime)) = expected {
            assert!(reply.ok, "{typed} is a runtime address");
            assert_eq!(
                reply.effects,
                vec![
                    HostEffect::WriteSetting {
                        key: "trust.runtime.fleetEndpoints".to_owned(),
                        value: json!([endpoint]),
                        target: SettingTarget::Workspace,
                    },
                    HostEffect::Select {
                        item: ItemId(runtime.to_owned()),
                    },
                ],
                "{typed}"
            );
        } else {
            assert!(!reply.ok, "{typed} is not a runtime address");
            assert_eq!(
                reply
                    .notice
                    .as_ref()
                    .map(|notice| notice.field_errors.clone()),
                Some(vec![FieldError {
                    field: "endpoint".to_owned(),
                    message: "Enter a name or an IP address, for example 192.168.0.20 or 192.168.0.20:9901."
                        .to_owned(),
                }]),
                "{typed}"
            );
        }
    }
}

/// Specifications 25 §5.2 and 11 §6.8.0b: an address with a scheme names its port, and is kept as it was
/// typed. Catches writing an incomplete address to the fleet or losing TLS or the IPv6 brackets.
#[test]
fn an_address_with_a_scheme_needs_a_host_and_a_port() {
    let mut panel = Sessions::default();
    let session = panel.session("dc-test", Instant::now());
    let mut add = |typed: &str| {
        let mut input = request("runtime.add", anyway());
        input.values.insert("endpoint".to_owned(), json!(typed));
        act_with(session, &input, &FakeFleet::default())
    };

    for typed in [
        "tls://",
        "tls://:9901",
        "tls://192.0.2.7",
        "tcp://192.0.2.7",
    ] {
        let reply = add(typed);
        assert!(!reply.ok, "{typed}");
        assert!(reply.effects.is_empty(), "{typed}");
    }
    for typed in ["tls://192.0.2.7:9901", "tls://[2001:db8::5]:9901"] {
        let reply = add(typed);
        assert!(reply.ok, "{typed}");
        assert!(reply.effects.contains(&HostEffect::WriteSetting {
            key: "trust.runtime.fleetEndpoints".to_owned(),
            value: json!([typed]),
            target: SettingTarget::Workspace,
        }));
    }
}

#[test]
fn add_host_stores_the_label_and_selects_the_runtime() {
    // Specification 25 §5.2: a label is stored against the normalised endpoint, and with no token
    // the new runtime is focused.
    let mut panel = Sessions::default();
    let session = panel.session("dc-test", Instant::now());
    let mut act_request = request(
        "runtime.add",
        json!({ "form": "runtime.add", "label": "Line 2", "endpoint": "10.0.0.5:9901", "anyway": true }),
    );
    act_request
        .values
        .insert("endpoint".to_owned(), json!("10.0.0.5:9901"));

    let reply = act_with(session, &act_request, &FakeFleet::default());

    assert!(reply.ok);
    assert_eq!(
        reply.effects,
        vec![
            HostEffect::StoreLabel {
                endpoint: "tls://10.0.0.5:9901".to_owned(),
                label: "Line 2".to_owned(),
            },
            HostEffect::WriteSetting {
                key: "trust.runtime.fleetEndpoints".to_owned(),
                value: json!(["tls://10.0.0.5:9901"]),
                target: SettingTarget::Workspace,
            },
            HostEffect::Select {
                item: ItemId(
                    "trust-fleet-v1:WyJydW50aW1lIiwicGFuZWwiLG51bGwsImF0OnRsczovLzEwLjAuMC41Ojk5MDEiXQ"
                        .to_owned()
                ),
            },
        ]
    );
}

/// Specification 25 §5.2: an address that is on the canvas already is shown there, and not written
/// a second time. Catches a second card for one runtime.
#[test]
fn an_address_that_is_shown_already_is_shown_again() {
    let mut panel = Sessions::default();
    let session = panel.session("dc-test", Instant::now());
    let mut act_request = request("runtime.add", json!({ "form": "runtime.add" }));
    act_request
        .values
        .insert("endpoint".to_owned(), json!("10.0.0.5:9901"));
    act_request.host.settings.additional_endpoints = vec!["tcp://10.0.0.5:9901".to_owned()];

    let reply = act_with(session, &act_request, &FakeFleet::default());

    assert!(reply.ok);
    assert_eq!(reply.refresh, Refresh::Now);
    assert_eq!(
        reply.notice.as_ref().map(|notice| notice.text.as_str()),
        Some("The runtime at 10.0.0.5:9901 is on the canvas already.")
    );
    assert!(matches!(
        reply.effects.as_slice(),
        [HostEffect::Select { .. }]
    ));
}

/// The form's request for the runtime at `endpoint`, with the token `token`.
fn connect_request(endpoint: &str, token: Option<&str>) -> ActRequest {
    let mut input = request("runtime.add", json!({ "form": "runtime.add" }));
    input.values.insert("endpoint".to_owned(), json!(endpoint));
    if let Some(token) = token {
        input.values.insert("token".to_owned(), json!(token));
    }
    input
}

/// Specification 25 §5.2 and §6.4: a runtime that asks for its token says so beside that field, and
/// a wrong token is named as one; nothing is stored before the runtime accepted it. The right one
/// adds the runtime and stores the token, which the answer never repeats. Catches a form that
/// closes on a runtime that then only reads "authentication failed".
#[test]
fn a_runtime_that_wants_its_token_says_so_in_the_form() {
    let runtime = FakeRuntime::start(Script::running().answer_in_turn(
        "status",
        vec![
            Reply::Refuse("missing_auth_token"),
            Reply::Refuse("invalid_auth_token"),
            Reply::Result(json!({ "state": "running" })),
        ],
    ));
    let mut panel = Sessions::default();
    let session = panel.session("dc-test", Instant::now());
    for (token, reason) in [
        (None, "This runtime asks for its access token."),
        (
            Some("wrong"),
            "The runtime does not accept this access token.",
        ),
    ] {
        let reply = act_with(
            session,
            &connect_request(&runtime.endpoint, token),
            &FakeFleet::default(),
        );
        assert!(!reply.ok, "{token:?}");
        assert!(!reply.close_pane, "{token:?}: the form stays open");
        assert_eq!(reply.effects, Vec::<HostEffect>::new(), "{token:?}");
        assert_eq!(
            reply.notice.expect("the reason").field_errors,
            [FieldError {
                field: "token".to_owned(),
                message: reason.to_owned(),
            }]
        );
    }

    let reply = act_with(
        session,
        &connect_request(&runtime.endpoint, Some("s3cr3t")),
        &FakeFleet::default(),
    );
    assert!(reply.ok && reply.close_pane);
    assert_eq!(
        reply.effects[0],
        HostEffect::StoreSecret {
            endpoint: runtime.endpoint.clone(),
            field: "token".to_owned(),
        }
    );
    let sent = serde_json::to_string(&reply).expect("the reply as JSON");
    assert!(!sent.contains("s3cr3t"), "{sent}");
}

/// Specification 25 §5.1, "Names": a runtime that is added without a name keeps the one that it reports
/// then, and a typed name goes before it. Catches a card that changes its name to the project's
/// resource, `MainRes`, once a Download has given the runtime one.
#[test]
fn a_runtime_that_is_added_without_a_name_keeps_the_one_that_it_reports() {
    let runtime = FakeRuntime::start(Script::running().answer(
        "status",
        Reply::Result(json!({ "state": "running", "resource": "Boiler" })),
    ));
    for (typed, name) in [("", "Boiler"), ("Boiler house", "Boiler house")] {
        let mut panel = Sessions::default();
        let session = panel.session("dc-test", Instant::now());
        let mut input = connect_request(&runtime.endpoint, None);
        input.values.insert("label".to_owned(), json!(typed));
        let reply = act_with(session, &input, &FakeFleet::default());
        assert!(reply.ok, "{typed}");
        assert_eq!(
            reply.effects[0],
            HostEffect::StoreLabel {
                endpoint: runtime.endpoint.clone(),
                label: name.to_owned(),
            },
            "{typed}"
        );
    }
}

/// Specification 25 §5.2: where nothing answers, the form stays open, says what to check and offers
/// to add the runtime anyway, as the machine may be off now; the offer then adds it. Catches a
/// typing error that becomes a dead card, and a machine that cannot be added before it is on.
#[test]
fn an_address_where_nothing_answers_can_be_added_anyway() {
    // Port 1 belongs to a service that no computer runs any more, so that nothing listens there.
    let closed = "tcp://127.0.0.1:1".to_owned();
    let mut panel = Sessions::default();
    let session = panel.session("dc-test", Instant::now());
    let input = connect_request(&closed, None);
    let reply = act_with(session, &input, &FakeFleet::default());
    assert!(!reply.ok && !reply.close_pane);
    assert_eq!(reply.effects, Vec::<HostEffect>::new());
    let notice = reply.notice.expect("the reason");
    assert_eq!(notice.pane, "form:runtime.add");
    let shown = closed.trim_start_matches("tcp://");
    assert_eq!(notice.text, format!("Nothing answers at {shown}."));
    assert_eq!(
        notice.detail.as_deref(),
        Some("Is the device switched on, is its runtime started, and is the port right?")
    );
    assert_eq!(notice.actions[0].label, "Add anyway");
    let Op::Rust { action, payload } = notice.actions[0].op.clone() else {
        panic!(
            "the offer is the same action again: {:?}",
            notice.actions[0].op
        );
    };

    let mut again = request(&action, payload);
    again.values = input.values;
    let reply = act_with(session, &again, &FakeFleet::default());
    assert!(reply.ok && reply.close_pane);
    assert!(reply.effects.contains(&HostEffect::WriteSetting {
        key: "trust.runtime.fleetEndpoints".to_owned(),
        value: json!([closed]),
        target: SettingTarget::Workspace,
    }));
}

/// Specification 25 §5.2: a runtime created on this computer is shown and offers its Start; when
/// the tool refuses, its own words say why. Catches "it may already exist, or needs a newer
/// trust-runtime", which guesses.
#[test]
fn a_created_runtime_is_shown_and_offers_its_start() {
    let mut panel = Sessions::default();
    let session = panel.session("dc-test", Instant::now());
    // The form in the frame of this computer asks for the name alone.
    let mut create = request(
        "runtime.add",
        json!({ "form": "runtime.add", "where": "here" }),
    );
    create.values.insert("name".to_owned(), json!("cell"));
    create.project = Some(PathBuf::from("/line"));
    create.host.runtime_executable = Some(PathBuf::from(TRUST_RUNTIME));

    let reply = act_with(
        session,
        &create,
        &FakeFleet {
            answer: Ok(json!({ "name": "cell", "path": "runtimes/cell" })),
        },
    );
    let item = "trust-fleet-v1:WyJydW50aW1lIiwicGFuZWwiLG51bGwsIm1hbmFnZWQ6Y2VsbCJd";
    assert_eq!(
        reply.effects,
        [HostEffect::Select {
            item: ItemId(item.to_owned()),
        }]
    );
    let notice = reply.notice.expect("what happened");
    assert_eq!(notice.pane, format!("inspector:{item}"));
    assert_eq!(
        notice.text,
        "The runtime cell is ready, with a small program of its own."
    );
    assert!(notice.actions.is_empty(), "there is nothing to open yet");

    let refused = act_with(
        session,
        &create,
        &FakeFleet {
            answer: Err("the folder runtimes/cell exists already".to_owned()),
        },
    );
    assert!(!refused.ok && !refused.close_pane);
    let notice = refused.notice.expect("the reason");
    assert_eq!(
        (notice.text.as_str(), notice.detail.as_deref()),
        (
            "The runtime cell was not created.",
            Some("the folder runtimes/cell exists already")
        )
    );
}

#[test]
fn add_local_refuses_a_name_the_fleet_refuses() {
    // The name rule is the fleet's own `validate_runtime_name`; a space is not a
    // folder name.
    let mut panel = Sessions::default();
    let session = panel.session("dc-test", Instant::now());
    let mut act_request = request("runtime.add", json!({ "form": "runtime.add" }));
    act_request.values.insert("where".to_owned(), json!("here"));
    act_request
        .values
        .insert("name".to_owned(), json!("cell one"));
    act_request.project = Some(PathBuf::from("/fleet"));
    act_request.host.runtime_executable = Some(PathBuf::from(TRUST_RUNTIME));

    let reply = act_with(session, &act_request, &FakeFleet::default());

    assert!(!reply.ok);
    assert_eq!(
        reply
            .notice
            .as_ref()
            .map(|notice| notice.field_errors.clone()),
        Some(vec![FieldError {
            field: "name".to_owned(),
            message: "Enter a name with letters, digits, - and _, for example cell_one.".to_owned(),
        }])
    );
}

#[test]
fn add_local_refuses_a_name_that_a_runtime_of_the_panel_has() {
    // Specification 25 §5.1: names are unique in Devices & Connections. Catches a second runtime
    // added under the name of one the panel shows, whatever the case of its letters, which the
    // picker and the panel could then not tell apart by name.
    use crate::request::RunMode;
    use crate::targets::TargetOrigin;
    use crate::view::tests::fixtures as fx;

    let report = fx::answered(
        TargetOrigin::Configured,
        "tcp://192.168.10.31:5680",
        None,
        fx::status("running", "admin"),
        fx::report(
            "host:cell",
            "cell",
            &["192.168.10.31"],
            vec![fx::runtime("line", "Line_3", "connected", Vec::new())],
        ),
    );
    let gathered = fx::gathered(fx::open_project(), vec![report]);
    let view = crate::view::project(
        &gathered,
        &fx::request(fx::host(RunMode::Online, "")),
        None,
        fx::NOW_MS,
    );
    let mut panel = Sessions::default();
    let session = panel.session("dc-test", Instant::now());
    session.remember(&gathered, &view);
    let mut act_request = request("runtime.add", json!({ "form": "runtime.add" }));
    act_request.values.insert("where".to_owned(), json!("here"));
    act_request
        .values
        .insert("name".to_owned(), json!("LINE_3"));
    act_request.project = Some(PathBuf::from("/fleet"));
    act_request.host.runtime_executable = Some(PathBuf::from(TRUST_RUNTIME));

    let reply = act_with(session, &act_request, &FakeFleet::default());

    assert!(!reply.ok);
    assert_eq!(
        reply
            .notice
            .as_ref()
            .map(|notice| notice.field_errors.clone()),
        Some(vec![FieldError {
            field: "name".to_owned(),
            message: "There is a runtime LINE_3 already. Enter another name.".to_owned(),
        }])
    );
}

/// What truST answers for the device at the typed `address` where no runtime runs, when its SSH server
/// says `identification`, and the address that it asked.
fn without_a_runtime(address: &str, identification: Option<&str>) -> (ActReply, Option<String>) {
    let mut panel = Sessions::default();
    let session = panel.session("dc-test", Instant::now());
    let mut input = request("runtime.add", json!({ "form": "runtime.add" }));
    input.project = Some(PathBuf::from("/line"));
    let at = DeviceAt {
        endpoint: address.to_owned(),
        ..DeviceAt::default()
    };
    let asked = std::cell::RefCell::new(None);
    let identify = |place: &str| {
        *asked.borrow_mut() = Some(place.to_owned());
        identification.map(str::to_owned)
    };
    let endpoint = format!("tcp://{address}");
    let reply = no_runtime(session, &input, &at, &endpoint, &identify);
    (reply, asked.take())
}

/// Specification 25 §5.2: a device that answers SSH gets the form that installs truST on it, also where
/// its SSH server has a port of its own. Catches a user who is told that nothing answers at a computer
/// that truST could set up.
#[test]
fn a_computer_without_a_runtime_gets_the_form_that_installs_one() {
    for (typed, computer) in [
        ("10.0.0.7", "10.0.0.7"),
        ("10.0.0.7:2222", "10.0.0.7:2222"),
        ("plant-pc.local", "plant-pc.local"),
    ] {
        let (reply, asked) = without_a_runtime(typed, Some("SSH-2.0-OpenSSH_9.2p1 Debian-2"));
        assert!(reply.ok, "{typed}");
        assert_eq!(asked.as_deref(), Some(typed));
        let form = reply.form.expect("the form that installs truST");
        assert_eq!(form.id, format!("computer.install@{computer}"), "{typed}");
        // The page takes the sign of the form from this name (§5.5): a computer, whichever it is.
        assert_eq!(form.protocol, "computer.install", "{typed}");
        let Op::Rust { action, payload } = &form.buttons[0].op else {
            panic!("the button of {typed} asks for no action");
        };
        assert_eq!(action, "computer.install");
        assert_eq!(payload["computer"], computer);
        let notice = reply.notice.expect("what truST found");
        assert_eq!(
            notice.text,
            format!("No truST runtime runs at {typed} yet.")
        );
        assert_eq!(
            notice.detail.as_deref(),
            Some("truST can install itself there.")
        );
    }
}

/// Specification 25 §5.2, "What cannot work says so": truST installs itself over SSH on Linux only
/// (specification 34 TARGET-11). Catches a password that is asked for in vain, and an answer without a
/// next step.
#[test]
fn a_windows_computer_says_how_trust_gets_there() {
    let (reply, _) = without_a_runtime("10.0.0.8", Some("SSH-2.0-OpenSSH_for_Windows_9.5"));
    assert!(!reply.ok && reply.form.is_none());
    let notice = reply.notice.expect("what is wrong");
    assert_eq!(notice.text, "No truST runtime runs at 10.0.0.8 yet.");
    assert_eq!(
        notice.detail.as_deref(),
        Some(
            "This is a Windows computer, and truST can install itself from here only on Linux. \
             Install truST on that computer itself and start your runtime there. Then add it here by \
             its address."
        )
    );
    let labels: Vec<&str> = notice
        .actions
        .iter()
        .map(|way| way.label.as_str())
        .collect();
    assert_eq!(labels, ["Open the guide"]);
}

/// Specification 25 §5.2: `Add runtime` on a computer whose runtime is on the canvas opens the form that installs
/// one more, and on Windows or macOS it says how the next one gets there. Catches a form that asks for a password
/// of a computer that truST cannot install itself on.
#[test]
fn one_more_runtime_is_installed_only_where_trust_can_do_it() {
    let one_more = |system: Option<&str>| {
        let mut panel = Sessions::default();
        let session = panel.session("dc-test", Instant::now());
        let mut asked = json!({ "endpoint": "10.0.0.5", "computer": "10.0.0.5" });
        if let Some(system) = system {
            asked["system"] = json!(system);
        }
        let mut input = request("runtime.add", asked);
        input.project = Some(PathBuf::from("/line"));
        input.host.settings.additional_endpoints = vec!["tls://10.0.0.5:9901".to_owned()];
        act_with(session, &input, &FakeFleet::default())
    };
    for system in [Some("linux"), None] {
        let reply = one_more(system);
        assert!(reply.ok, "{system:?}");
        let form = reply.form.expect("the form that installs truST");
        assert_eq!(form.id, "computer.install@10.0.0.5");
        assert_eq!(reply.notice, None, "nothing is wrong");
    }
    for (system, called) in [("windows", "a Windows computer"), ("macos", "a Mac")] {
        let reply = one_more(Some(system));
        assert!(!reply.ok, "{system}");
        let notice = reply.notice.expect("why not");
        assert_eq!(notice.text, "This computer gets no other runtime from here");
        let how = notice.detail.expect("how it gets one");
        assert!(how.contains(called), "{how}");
        assert_eq!(notice.actions[0].label, "Open the guide");
    }
}

/// Specification 25 §5.2: where nothing answers, the form says what to check for what was typed, and
/// lets the user go on. This computer itself is the other answer of the question before.
#[test]
fn an_address_without_an_answer_says_what_to_check() {
    for (typed, check) in [
        (
            "10.0.0.9",
            "Is the device switched on, and in the same network as this computer?",
        ),
        (
            "10.0.0.9:9950",
            "Is the device switched on, is its runtime started, and is the port right?",
        ),
        (
            "127.0.0.1:9950",
            "Is the device switched on, is its runtime started, and is the port right?",
        ),
    ] {
        let (reply, _) = without_a_runtime(typed, None);
        assert!(!reply.ok, "{typed}");
        let notice = reply.notice.expect("what to check");
        assert!(
            notice
                .detail
                .as_deref()
                .is_some_and(|detail| detail.starts_with(check)),
            "{typed}: {:?}",
            notice.detail
        );
        assert_eq!(notice.actions[0].label, "Add anyway");
    }
    let (reply, asked) = without_a_runtime("localhost", None);
    assert_eq!(asked, None, "this computer is not asked over SSH");
    assert_eq!(
        reply.notice.map(|notice| notice.field_errors),
        Some(vec![FieldError {
            field: "endpoint".to_owned(),
            message: "That is this computer. Choose This computer above.".to_owned(),
        }])
    );
}

/// Specification 25 §5.1: the user may give a runtime on another device a name, which no runtime of the
/// canvas has. Catches a name that is typed and thrown away, and one that two runtimes then share.
#[test]
fn a_runtime_on_another_device_gets_the_name_that_the_user_gives() {
    use crate::request::RunMode;
    use crate::view::tests::fixtures as fx;

    let gathered = fx::gathered(fx::open_project(), Vec::new());
    let view = crate::view::project(
        &gathered,
        &fx::request(fx::host(RunMode::Simulate, "")),
        None,
        fx::NOW_MS,
    );
    let mut panel = Sessions::default();
    let session = panel.session("dc-test", Instant::now());
    session.remember(&gathered, &view);
    let mut called = |name: &str| {
        let mut input = request(
            "runtime.add",
            json!({ "form": "runtime.add", "label": "raspberrypi", "endpoint": "10.0.0.5:9901", "anyway": true }),
        );
        input.values.insert("label".to_owned(), json!(name));
        act_with(session, &input, &FakeFleet::default())
    };

    let kept = |reply: &ActReply| {
        reply.effects.iter().find_map(|effect| match effect {
            HostEffect::StoreLabel { label, .. } => Some(label.clone()),
            _ => None,
        })
    };
    assert_eq!(kept(&called("Oven")).as_deref(), Some("Oven"));
    // An emptied field leaves the name that the runtime was found under.
    assert_eq!(kept(&called("")).as_deref(), Some("raspberrypi"));

    let refused = called("simulator");
    assert!(!refused.ok);
    assert_eq!(
        refused.notice.map(|notice| notice.field_errors),
        Some(vec![FieldError {
            field: "label".to_owned(),
            message: "There is a runtime simulator already. Enter another name.".to_owned(),
        }])
    );
}

#[test]
fn results_are_addressed_to_the_pane_that_started_them() {
    // Specification 25:890-891 "Results of an action started in the panel appear in the pane that
    // started it".
    let mut panel = Sessions::default();
    let session = panel.session("dc-test", Instant::now());

    let mut form = request("runtime.add", json!({ "form": "runtime.add" }));
    form.values
        .insert("endpoint".to_owned(), json!("/not/an/address"));
    let from_form = act_with(session, &form, &FakeFleet::default());
    assert_eq!(
        from_form.notice.as_ref().map(|notice| notice.pane.as_str()),
        Some("form:runtime.add")
    );

    let from_runtime = act_with(
        session,
        &request(
            "runtime.remove",
            json!({ "runtime": "trust-fleet-v1:cell", "endpoint": null }),
        ),
        &FakeFleet::default(),
    );
    assert_eq!(
        from_runtime
            .notice
            .as_ref()
            .map(|notice| notice.pane.as_str()),
        Some("inspector:trust-fleet-v1:cell")
    );
}

/// Specification 25 §5.2: the message of a new runtime leads to the program that it will run, which is not the one
/// that the user has open. Catches a message without that way, and one that opens the open project's program.
#[test]
fn a_created_runtime_leads_to_its_own_program() {
    let project = TempFolder::new("own-program");
    project.write("src/main.st", "PROGRAM Main\nEND_PROGRAM\n");
    let own = project.write("Packing/src/main.st", "PROGRAM Main\nEND_PROGRAM\n");
    let mut panel = Sessions::default();
    let session = panel.session("dc-test", Instant::now());
    let mut create = request(
        "runtime.add",
        json!({ "form": "runtime.add", "where": "here" }),
    );
    create.values.insert("name".to_owned(), json!("Packing"));
    create.project = Some(project.path.clone());
    create.host.runtime_executable = Some(PathBuf::from(TRUST_RUNTIME));
    let fleet = FakeFleet {
        answer: Ok(json!({ "name": "Packing", "path": "Packing" })),
    };
    let notice = act_with(session, &create, &fleet)
        .notice
        .expect("a message");
    let [open] = notice.actions.as_slice() else {
        panic!("one way on: {:?}", notice.actions);
    };
    assert_eq!(open.label, "Open program");
    assert_eq!(
        open.op,
        Op::Host {
            effect: HostEffect::OpenDocument {
                path: own.display().to_string(),
                line: None,
            }
        }
    );
}
