//! The variables of an OPC UA server (specification 25 §5.4 and §11.2).

use serde_json::{json, Value};

use super::bench::{answering, answering_in_turn, node, then, Bench};
use crate::fake_runtime::{Reply, Script};
use crate::view::types::FieldError;

const ADDRESS: &str = "opc.tcp://192.0.2.5:4840";

/// A server that a search found and that no project uses.
fn found(more: &Value) -> Value {
    let mut target = json!({
        "endpoint_url": ADDRESS, "security_policy": "none", "security_mode": "none",
        "auth": "anonymous", "certificate_sha256": "ab12cd34",
    });
    for (key, value) in more.as_object().into_iter().flatten() {
        target[key] = value.clone();
    }
    json!({
        "source": {
            "found": "opcua:1", "connection_name": "Boiler house", "protocol": "opcua_client",
            "target": target,
        },
        "kind": "nodes",
    })
}

fn group(name: &str, path: &str, children: Value) -> Value {
    let mut group = json!({
        "id": path, "name": name, "path": path, "node_id": format!("ns=2;s={path}"),
        "data_type": "object",
    });
    group["children"] = children;
    group
}

fn variable(path: &str, data_type: &str, writable: bool) -> Value {
    let name = path.rsplit('/').next();
    json!({
        "id": path, "name": name, "path": path, "node_id": format!("ns=2;s={path}"),
        "data_type": data_type, "writable": writable, "children": [],
    })
}

fn tree(nodes: Value) -> Value {
    let mut answer = json!({ "schema_version": 1, "protocol": "opcua_client", "kind": "nodes" });
    answer["tree"] = nodes;
    answer
}

fn failure(code: &str) -> Value {
    json!({
        "schema_version": 1, "protocol": "opcua_client", "kind": "nodes", "tree": [],
        "error": { "code": code, "message": "BadSecurityChecksFailed" },
    })
}

fn boiler() -> Value {
    tree(json!([group(
        "Boiler",
        "Boiler",
        json!([
            variable("Boiler/Temperature", "float", false),
            variable("Boiler/Running", "bool", true),
            variable("Boiler/History", "unknown", false),
        ])
    )]))
}

/// Specification 25 §5.4: the pane is there at once and says what it waits for. A pane that waits
/// for the device first leaves the user before a dead button for as long as a slow server takes.
#[test]
fn the_pane_opens_at_once_and_fills_when_the_device_answers() {
    let mut bench = Bench::new("pane-first", "", &[], answering(boiler()));

    let first = bench.ask(&found(&json!({})), 1);

    assert_eq!(
        (first.title.as_str(), first.loading),
        ("Choose variables", true)
    );
    assert_eq!(first.subtitle, "Boiler house");
    assert_eq!(
        first.parts[0].empty_text.as_deref(),
        Some("Reading the variables of Boiler house…")
    );
    assert_eq!(first.save, None, "there is nothing to save yet");

    bench.settle();
    let view = bench.ask(&found(&json!({})), 1);

    assert!(!view.loading);
    let temperature = node(&view.parts[0].nodes, "Boiler/Temperature");
    assert_eq!(temperature.type_label.as_deref(), Some("REAL"));
    assert_eq!(temperature.access.as_deref(), Some("Read only"));
    assert_eq!((temperature.selectable, temperature.used), (true, false));
    let history = node(&view.parts[0].nodes, "Boiler/History");
    assert!(!history.selectable);
    assert_eq!(
        history.reason.as_deref(),
        Some("truST cannot read this type.")
    );
}

/// Specification 25 §5.4: the pane starts at the machine. A server lists its own state and
/// diagnostics first, and a pane that opens on closed groups called Server and Aliases makes the
/// user search for the one that they came for.
#[test]
fn the_pane_starts_at_the_machine_and_not_at_the_server() {
    let about = |name: &str, id: &str| {
        json!({
            "id": name, "name": name, "path": name, "node_id": id, "data_type": "object",
            "unread": true, "children": [],
        })
    };
    let areas = json!([
        group(
            "Boiler",
            "Plant/Boiler",
            json!([
                variable("Plant/Boiler/Temperature", "float", false),
                variable("Plant/Boiler/Setpoint", "float", true),
            ])
        ),
        group(
            "Pump",
            "Plant/Pump",
            json!([variable("Plant/Pump/Speed", "float", true)])
        ),
    ]);
    let answer = tree(json!([
        about("Aliases", "i=23470"),
        about("Server", "i=2253"),
        group("Plant", "Plant", areas),
    ]));
    let mut bench = Bench::new("pane-machine", "", &[], answering(answer));

    let view = bench.choose(&found(&json!({})));

    let nodes = &view.parts[0].nodes;
    let names: Vec<(&str, bool)> = nodes
        .iter()
        .chain(&nodes[0].children)
        .map(|node| (node.name.as_str(), node.unfolded))
        .collect();
    assert_eq!(
        names,
        [
            ("Plant", true),
            ("Aliases", false),
            ("Server", false),
            // The user sees at once what there is to tick.
            ("Boiler", true),
            ("Pump", false),
        ]
    );
    assert_eq!(
        node(nodes, "Plant/Boiler/Setpoint").access,
        None,
        "that a value can be written goes without saying"
    );
}

/// Specification 25 §5.4: a request reads the device once, however often the pane asks for its
/// answer, and an older one never takes over. Otherwise every poll would browse the server again,
/// or a late answer would replace the tree that the user is ticking.
#[test]
fn one_request_reads_the_device_once() {
    let mut bench = Bench::new("pane-once", "", &[], answering(boiler()));
    bench.ask(&found(&json!({})), 5);
    bench.settle();
    for seq in [5, 4, 5] {
        assert!(!bench.ask(&found(&json!({})), seq).loading, "{seq}");
    }
    assert_eq!(bench.questions().len(), 1);

    assert!(
        bench.ask(&found(&json!({})), 6).loading,
        "Read again reads again"
    );
    bench.settle();
    assert_eq!(bench.questions().len(), 2);
}

/// Specification 11, "Symbol browsing": the runtime refuses what it does not know. A fact of the
/// search that went along, such as the certificate's sum, would end every browse with an error.
#[test]
fn the_runtime_gets_the_way_to_the_server_and_nothing_else() {
    let mut bench = Bench::new("pane-target", "", &[], answering(boiler()));
    bench.choose(&found(&json!({ "username_supported": true })));
    assert_eq!(
        bench.questions(),
        [json!({
            "protocol": "opcua_client", "kind": "nodes",
            "target": {
                "endpoint_url": ADDRESS, "security_policy": "none", "security_mode": "none",
                "auth": "anonymous",
            },
        })]
    );
}

/// Specification 25 §5.4 and §6.4: the pane itself asks for the login of a server that lets nobody
/// in without one, keeps it for this server, and never shows it. A pane that sends the user to a
/// settings form loses the server that was just found.
#[test]
fn a_server_that_wants_a_login_gets_it_in_the_pane() {
    let script = answering_in_turn(vec![failure("auth_required"), boiler()]);
    let mut bench = Bench::new("pane-login", "", &[], script);
    let closed = found(&json!({ "auth": "username" }));

    let view = bench.choose(&closed);

    assert_eq!(bench.questions()[0]["target"]["auth"], "anonymous");
    let error = view.parts[0].error.as_ref().expect("what is missing");
    let fields: Vec<(&str, bool)> = error
        .fields
        .iter()
        .map(|field| (field.id.as_str(), field.secret))
        .collect();
    assert_eq!(fields, [("username", false), ("password", true)]);
    let sign_in = &error.actions[0];
    assert_eq!(sign_in.label, "Sign in");

    let refused = bench.press(sign_in, json!({ "username": "operator" }));
    let missing = refused.notice.expect("what is missing").field_errors;
    assert_eq!(
        missing,
        [FieldError {
            field: "password".to_owned(),
            message: "Enter the password.".to_owned(),
        }]
    );

    let reply = bench.press(
        sign_in,
        json!({ "username": "operator", "password": "pw-7" }),
    );
    assert!(reply.ok && !reply.close_pane, "{reply:?}");
    bench.ask(then(sign_in), 2);
    bench.settle();
    let view = bench.ask(then(sign_in), 2);
    assert!(view.parts[0].error.is_none(), "{view:?}");
    let target = &bench.questions()[1]["target"];
    assert_eq!(target["auth"], "username");
    assert_eq!(
        (&target["username"], &target["password"]),
        (&json!("operator"), &json!("pw-7"))
    );
    let shown = serde_json::to_string(&(&view, &reply)).expect("JSON");
    assert!(!shown.contains("pw-7"), "{shown}");
}

/// Specification 25 §5.4: the certificate is recorded first, by a request that signs in to
/// nothing, and the browse itself never asks to accept whatever the server shows. Otherwise the
/// password would go to a server that nobody trusts yet.
#[test]
fn trusting_a_server_records_its_certificate_before_the_login_goes_out() {
    let mut bench = Bench::new(
        "pane-trust",
        "",
        &[],
        answering_in_turn(vec![
            failure("cert_untrusted"),
            failure("auth_required"),
            boiler(),
        ]),
    );
    let open = found(&json!({}));
    let view = bench.choose(&open);
    let error = view.parts[0].error.as_ref().expect("the certificate");
    assert!(error.detail.contains("AB12 CD34"), "{}", error.detail);
    let trust = &error.actions[0];
    assert_eq!(then(trust)["trust_server_certificate"], json!(true));

    bench.ask(then(trust), 2);
    bench.settle();
    let view = bench.ask(then(trust), 2);

    assert!(view.parts[0].error.is_none(), "{view:?}");
    let asked: Vec<Value> = bench
        .questions()
        .iter()
        .map(|question| question["target"]["trust_server_certificate"].clone())
        .collect();
    assert_eq!(asked, [Value::Null, json!(true), Value::Null]);
}

/// Specification 11, "Communication discovery scope and symbol browsing": a server shows another
/// certificate than the one that is known. Catches a window that asks to trust it without the
/// fingerprint to compare, or with the old one.
#[test]
fn a_server_with_another_certificate_shows_the_new_one() {
    let mut other = failure("cert_untrusted");
    other["error"]["server_certificate_sha256"] = json!("ef56ab90");
    let mut bench = Bench::new("pane-other", "", &[], answering_in_turn(vec![other]));
    let view = bench.choose(&found(&json!({ "certificate_sha256": "ab12cd34" })));
    let error = view.parts[0].error.as_ref().expect("the certificate");
    assert!(
        error.detail.ends_with("Its certificate: EF56 AB90"),
        "{}",
        error.detail
    );
}

/// Specification 25 §5.4: a server that wants a login is asked for its certificate first. The other
/// way round the user types a password for a server that may be another one.
#[test]
fn the_certificate_comes_before_the_login() {
    let script = answering_in_turn(vec![
        failure("cert_untrusted"),
        failure("auth_required"),
        failure("auth_required"),
        boiler(),
    ]);
    let mut bench = Bench::new("pane-order", "", &[], script);
    let closed = found(&json!({ "auth": "username" }));

    let view = bench.choose(&closed);
    let error = view.parts[0].error.as_ref().expect("the certificate");
    assert_eq!(
        (error.actions[0].id.as_str(), error.fields.len()),
        ("trust_certificate", 0)
    );
    let trust = error.actions[0].clone();
    bench.ask(then(&trust), 2);
    bench.settle();
    let view = bench.ask(then(&trust), 2);

    let error = view.parts[0].error.as_ref().expect("the login");
    let sign_in = error.actions[0].clone();
    assert_eq!((sign_in.id.as_str(), error.fields.len()), ("sign_in", 2));
    let sent = Value::Array(bench.questions()).to_string();
    assert!(
        !sent.contains("username"),
        "nobody was asked for a login yet: {sent}"
    );
    bench.press(
        &sign_in,
        json!({ "username": "operator", "password": "pw-7" }),
    );
    bench.ask(then(&sign_in), 3);
    bench.settle();
    assert!(bench.ask(then(&sign_in), 3).parts[0].error.is_none());
}

/// Specification 11, "OPC UA client configuration, trust, and one-shot operation integrity": the
/// server keeps truST out until its administrator accepts truST's certificate. A pane that asks
/// for a login then, or says that the server cannot be reached, sends the user the wrong way.
#[test]
fn a_server_that_does_not_know_trust_yet_says_what_to_accept() {
    let mut refusal = failure("client_cert_refused");
    refusal["error"]["client_certificate"] = json!({
        "name": "truST OPC UA client", "thumbprint": "ab12cd34ef", "der": "MIIB",
    });
    let script = answering_in_turn(vec![failure("cert_untrusted"), refusal, boiler()]);
    let mut bench = Bench::new("pane-refused", "", &[], script);
    let view = bench.choose(&found(&json!({ "auth": "username" })));
    let trust = view.parts[0]
        .error
        .as_ref()
        .expect("the certificate")
        .actions[0]
        .clone();

    bench.ask(then(&trust), 2);
    bench.settle();
    let view = bench.ask(then(&trust), 2);

    assert_eq!(
        bench.questions().len(),
        2,
        "a refusal can take ten seconds: once is enough"
    );
    let error = view.parts[0].error.as_ref().expect("the refusal");
    assert_eq!(error.title, "Boiler house does not accept truST yet");
    assert_eq!(
        error.detail,
        "Accept truST's certificate in the server's settings. Most servers list it under rejected \
         certificates, some want it as a file. Its name is \u{201c}truST OPC UA client\u{201d}, \
         its thumbprint AB12 CD34 EF."
    );
    let labels: Vec<&str> = error
        .actions
        .iter()
        .map(|action| action.label.as_str())
        .collect();
    assert_eq!(labels, ["Read again", "Save the certificate"]);
    assert_eq!(
        serde_json::to_value(&error.actions[1].op).expect("JSON")["effect"],
        json!({
            "kind": "save_file", "title": "Save the certificate",
            "name": "trust-opcua-client.der", "base64": "MIIB",
        })
    );

    let again = then(&error.actions[0]).clone();
    bench.ask(&again, 3);
    bench.settle();
    assert!(
        bench.ask(&again, 3).parts[0].error.is_none(),
        "the administrator accepted it"
    );
}

/// Specification 11, "Symbol browsing": a server with more than one answer holds gives a closed
/// group, whose content is read when the user opens it. The variables below it get their whole
/// path, or two machines with the same inside could not be told apart.
#[test]
fn a_closed_group_is_read_when_the_user_opens_it() {
    let mut plant = group("Plant", "Plant", json!([]));
    plant["unread"] = json!(true);
    let mut server = group("Server", "Server", json!([]));
    server["node_id"] = json!("i=2253");
    server["unread"] = json!(true);
    let inside = tree(json!([group(
        "Pump1",
        "Pump1",
        json!([variable("Pump1/Speed", "double", false)])
    )]));
    let script = answering_in_turn(vec![tree(json!([plant, server])), inside, tree(json!([]))]);
    let mut bench = Bench::new("pane-groups", "", &[], script);
    let mut request = found(&json!({}));

    let view = bench.choose(&request);

    let plant = node(&view.parts[0].nodes, "Plant");
    let open = plant.open.clone().expect("a group that waits");
    assert_eq!((open.as_str(), &plant.note), ("ns=2;s=Plant", &None));
    let hint = view.parts[0].hint.as_deref().unwrap_or_default();
    assert!(hint.contains("read when you open them"), "{hint}");

    request["open"] = json!([open]);
    let reading = bench.ask(&request, 1);
    assert_eq!(
        node(&reading.parts[0].nodes, "Plant").note.as_deref(),
        Some("Reading…")
    );
    assert!(
        reading.loading,
        "the pane asks again until the group is there"
    );
    bench.settle();
    let view = bench.ask(&request, 1);

    assert_eq!(
        bench.questions()[1]["target"]["start_node_id"],
        "ns=2;s=Plant"
    );
    let speed = node(&view.parts[0].nodes, "Plant/Pump1/Speed");
    assert_eq!(speed.path, "Plant/Pump1/Speed");
    assert_eq!(node(&view.parts[0].nodes, "Plant").open, None);
    assert_eq!(
        view.parts[0].hint, None,
        "only what the server says about itself is closed now"
    );

    let reply = bench.save(&view, json!({ "add": ["ns=2;s=Pump1/Speed"] }));
    assert!(reply.ok, "{reply:?}");
    assert!(bench
        .file("opcua_client.toml")
        .contains("var = \"Pump1_Speed\""));
}

/// A group that the server does not let anybody see says so in its place, and the rest stays.
#[test]
fn a_group_that_cannot_be_read_says_why() {
    let mut plant = group("Plant", "Plant", json!([]));
    plant["unread"] = json!(true);
    let script = Script::running().answer_in_turn(
        "comm.browse_symbols",
        vec![
            Reply::Result(tree(json!([plant, variable("Hours", "uint32", false)]))),
            Reply::Result(failure("browse_denied")),
        ],
    );
    let mut bench = Bench::new("pane-denied", "", &[], script);
    let mut request = found(&json!({}));
    bench.choose(&request);
    request["open"] = json!(["ns=2;s=Plant"]);
    bench.ask(&request, 1);
    bench.settle();
    let view = bench.ask(&request, 1);
    let plant = node(&view.parts[0].nodes, "Plant");
    assert_eq!(
        (plant.open.as_deref(), plant.note.as_deref()),
        (None, Some("BadSecurityChecksFailed"))
    );
    assert!(node(&view.parts[0].nodes, "Hours").selectable);
}

/// Specification 11, "Communication apply mutation and security": the variables that the user
/// ticked are points of the server and variables of the program, in one save. A server that is
/// saved alone does not start, and a name that the program does not have stops the runtime.
#[test]
fn ticked_variables_become_the_servers_points_and_the_programs_variables() {
    let mut bench = Bench::new("pick-new", "", &[], answering(boiler()));
    let view = bench.choose(&found(&json!({})));

    let reply = bench.save(
        &view,
        json!({
            "add": ["ns=2;s=Boiler/Temperature", "ns=2;s=Boiler/Running"], "writable": true,
        }),
    );

    assert!(reply.ok && reply.close_pane, "{reply:?}");
    let client = bench.file("opcua_client.toml");
    for line in [
        "name = \"Boiler house\"",
        "endpoint_url = \"opc.tcp://192.0.2.5:4840\"",
        "var = \"Boiler_Temperature\"",
        "node_id = \"ns=2;s=Boiler/Temperature\"",
        "type = \"REAL\"",
        "access = \"read_write\"",
    ] {
        assert!(client.contains(line), "{line} in\n{client}");
    }
    assert_eq!(
        client.matches("access = \"read_write\"").count(),
        1,
        "the server lets nobody write the temperature:\n{client}"
    );
    assert!(!client.contains("ab12cd34"), "{client}");
    let declared = bench.file("src/generated/opcua_client.st");
    assert!(
        declared.contains("Boiler_Temperature : REAL;"),
        "{declared}"
    );
    assert!(declared.contains("Boiler_Running : BOOL;"), "{declared}");
    assert!(bench
        .file("runtime.toml")
        .contains("[runtime.opcua_client]"));
    let notice = reply.notice.expect("what was saved");
    assert_eq!(notice.text, "Added Boiler_Temperature and Boiler_Running.");
}

/// The names of the variables: the end of the server's path, and as much of it as tells them
/// apart. A whole path of a controller gives names that nobody can read in a program.
#[test]
fn a_variables_name_is_the_end_of_its_path() {
    let motor = |pump: &str| {
        let path = format!("Controller/Resources/Plc/{pump}/Motor");
        group(
            "Motor",
            &path,
            json!([variable(&format!("{path}/Speed"), "double", false)]),
        )
    };
    let answer = tree(json!([
        motor("Pump1"),
        motor("Pump2"),
        group(
            "Tank",
            "Controller/Resources/Plc/Tank",
            json!([variable(
                "Controller/Resources/Plc/Tank/Level",
                "float",
                false
            )])
        ),
        variable("Hours", "uint32", false),
    ]));
    let mut bench = Bench::new("pick-names", "", &[], answering(answer));
    let view = bench.choose(&found(&json!({})));
    let reply = bench.save(
        &view,
        json!({ "add": [
            "ns=2;s=Controller/Resources/Plc/Pump1/Motor/Speed",
            "ns=2;s=Controller/Resources/Plc/Pump2/Motor/Speed",
            "ns=2;s=Controller/Resources/Plc/Tank/Level",
            "ns=2;s=Hours",
        ] }),
    );
    assert!(reply.ok, "{reply:?}");
    let declared = bench.file("src/generated/opcua_client.st");
    for line in [
        "Pump1_Motor_Speed : LREAL;",
        "Pump2_Motor_Speed : LREAL;",
        "Tank_Level : REAL;",
        "Hours : UDINT;",
    ] {
        assert!(declared.contains(line), "{line} in\n{declared}");
    }
}

/// Values of one byte are part of what controllers offer (specification 11, OPC UA client points).
#[test]
fn a_value_of_one_byte_gets_a_type_of_one_byte() {
    let answer = tree(json!([
        variable("Mode", "byte", true),
        variable("Offset", "sbyte", true),
    ]));
    let mut bench = Bench::new("pick-bytes", "", &[], answering(answer));
    let view = bench.choose(&found(&json!({})));
    let reply = bench.save(&view, json!({ "add": ["ns=2;s=Mode", "ns=2;s=Offset"] }));
    assert!(reply.ok, "{reply:?}");
    let declared = bench.file("src/generated/opcua_client.st");
    assert!(declared.contains("Mode : USINT;"), "{declared}");
    assert!(declared.contains("Offset : SINT;"), "{declared}");
}

const CLIENT: &str =
    "[runtime.opcua_client]\nenabled = true\nconfig_path = \"opcua_client.toml\"\n";
const SAVED: &str = r#"# The boiler house, agreed with the supplier.
[[connections]]
name = "Boiler house"
endpoint_url = "opc.tcp://192.0.2.5:4840"

[[connections.points]]
var = "burner" # asked for by the operators
node_id = "ns=2;s=Boiler/Running"
type = "BOOL"
access = "read_write"

[[connections.points]]
var = "old_value"
node_id = "ns=2;s=Boiler/Old"
type = "BOOL"
access = "read"
"#;

fn saved(label: &str, script: Script) -> Bench {
    let declared = "(* The variables that this project's OPC UA client fills. *)\n\
        VAR_GLOBAL\n    burner : BOOL;\n    old_value : BOOL;\nEND_VAR\n";
    Bench::new(
        label,
        CLIENT,
        &[
            ("opcua_client.toml", SAVED),
            ("src/generated/opcua_client.st", declared),
        ],
        script,
    )
}

/// Specification 25 §5.4: what the program uses is ticked and shows the variable that it fills;
/// what the server no longer has stands apart, so that the user can give it up.
#[test]
fn what_the_program_uses_is_ticked() {
    let mut bench = saved("pick-used", answering(boiler()));
    let view = bench.choose(&bench.of_connection("opcua_client"));
    let running = node(&view.parts[0].nodes, "Boiler/Running");
    assert_eq!(
        (running.used, running.variable.as_deref()),
        (true, Some("burner"))
    );
    assert!(!node(&view.parts[0].nodes, "Boiler/Temperature").used);
    let gone = &node(&view.parts[0].nodes, "In use, but not found on the device").children[0];
    assert_eq!(gone.name, "ns=2;s=Boiler/Old");
    assert_eq!((gone.used, gone.selectable), (true, true));
}

/// Specification 25 §5.4: one save adds and removes, and leaves the rest of the file as the user
/// wrote it. A save that writes the connection anew would lose the name `burner`, its access and
/// the comments.
#[test]
fn one_save_adds_and_removes_and_leaves_the_rest_alone() {
    let mut bench = saved("pick-both", answering(boiler()));
    let view = bench.choose(&bench.of_connection("opcua_client"));

    let reply = bench.save(
        &view,
        json!({ "add": ["ns=2;s=Boiler/Temperature"], "remove": ["ns=2;s=Boiler/Old"] }),
    );

    assert!(reply.ok, "{reply:?}");
    let client = bench.file("opcua_client.toml");
    for kept in [
        "# The boiler house, agreed with the supplier.",
        "var = \"burner\" # asked for by the operators",
        "access = \"read_write\"",
        "var = \"Boiler_Temperature\"",
    ] {
        assert!(client.contains(kept), "{kept} in\n{client}");
    }
    assert!(!client.contains("Boiler/Old"), "{client}");
    let declared = bench.file("src/generated/opcua_client.st");
    assert!(!declared.contains("old_value"), "{declared}");
}

/// A server without a variable is refused by the runtime, so the last one goes with its server.
#[test]
fn the_last_variable_goes_with_the_device() {
    let mut bench = saved("pick-last", answering(boiler()));
    let view = bench.choose(&bench.of_connection("opcua_client"));
    let reply = bench.save(
        &view,
        json!({ "remove": ["ns=2;s=Boiler/Running", "ns=2;s=Boiler/Old"] }),
    );
    assert!(!reply.ok);
    let remove = &reply.notice.expect("what to do instead").actions[0];
    assert_eq!(remove.label, "Remove from the project");
    let question = &remove.confirm.as_ref().expect("a question").text;
    assert!(question.contains("Boiler house"), "{question}");
    assert_eq!(bench.file("opcua_client.toml"), SAVED);

    let reply = bench.press(remove, json!({}));
    assert!(reply.ok, "{reply:?}");
    assert!(!bench.project.join("opcua_client.toml").exists());
    assert!(!bench.file("runtime.toml").contains("opcua_client"));
}

/// Specification 11: a login that the project stores is used by the runtime, which knows it; the
/// panel does not. A refused login leads to the settings, where the user corrects it for good.
#[test]
fn a_saved_login_that_the_server_refuses_leads_to_the_settings() {
    let mut bench = saved("pick-saved-login", answering(failure("auth_required")));
    let request = bench.of_connection("opcua_client");
    let view = bench.choose(&request);
    assert_eq!(bench.questions()[0]["instance_id"], "opcua_client:0");
    let error = view.parts[0].error.as_ref().expect("the refusal");
    assert!(error.fields.is_empty(), "{error:?}");
    assert_eq!(error.actions[0].label, "Settings");
}
