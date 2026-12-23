//! The tags of a `TwinCAT` controller (specification 25 §5.4 and §11.2; specification 11, "ADS
//! symbol-import apply and merge").

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};

use super::bench::{answering, answering_in_turn, node, then, Bench};
use crate::browse::{BrowseCache, Browsed};
use crate::fake_runtime::{Reply, Script};
use crate::view::types::{ActReply, HostEffect, Op, Pane};

fn found(ports: &[u16]) -> Value {
    json!({
        "source": {
            "found": "ads:1", "connection_name": "Press", "protocol": "ads",
            "target": {
                "host": "192.0.2.9", "target_net_id": "5.23.91.12.1.1",
                "responding_ads_ports": ports,
            },
        },
        "kind": "symbols",
    })
}

/// What the runtime answers for the tags `tags`, each with its type and whether it can be written.
fn tags(tags: &[(&str, &str, bool)]) -> Value {
    let tree: Vec<Value> = tags
        .iter()
        .map(|(path, data_type, writable)| {
            json!({
                "id": path, "name": path, "path": path, "type": data_type,
                "data_type": data_type, "writable": writable, "children": [],
            })
        })
        .collect();
    let symbols: Vec<Value> = tags
        .iter()
        .enumerate()
        .map(|(place, (path, data_type, writable))| {
            let flags: &[&str] = if *writable {
                &["read", "write"]
            } else {
                &["read"]
            };
            json!({
                "name": path, "data_type": { "source_name": data_type, "iec_type": data_type },
                "index_group": 0x4040, "index_offset": place * 8, "byte_size": 4, "flags": flags,
            })
        })
        .collect();
    json!({
        "schema_version": 1, "protocol": "ads", "kind": "symbols", "tree": tree,
        "ads_import": {
            "snapshot": { "schema_version": 1, "route_name": "browse", "symbols": symbols },
        },
    })
}

fn no_route() -> Value {
    json!({
        "schema_version": 1, "protocol": "ads", "kind": "symbols", "tree": [],
        "route": {
            "status": "missing", "detail": "no route",
            "route_plan": {
                "route_name": "trust-line",
                "target": { "ip": "192.0.2.9", "ams_net_id": "5.23.91.12.1.1", "ams_port": 851 },
                "local": { "ams_net_id": "192.0.2.1.1.1", "chosen_ip": "192.0.2.1" },
                "artifacts": [{
                    "kind": "powershell", "label": "PowerShell", "content": "# the route",
                }],
            },
        },
    })
}

/// A controller drops a computer's first connection when it opens a second one, so its ports are
/// read one after the other. Read together, every second port would be reported as unreachable.
#[test]
fn the_ports_of_a_controller_are_read_one_after_the_other() {
    let bench = Bench::new("tags-ports", "", &[], answering(tags(&[])));
    let reading = Arc::new(AtomicUsize::new(0));
    let most = Arc::new(AtomicUsize::new(0));
    let cache = BrowseCache::default();
    let _ = bench;
    for port in [851, 852, 853] {
        let resolved = super::resolved_port(port);
        let (reading, most) = (Arc::clone(&reading), Arc::clone(&most));
        cache.open(&resolved, 1, move || {
            most.fetch_max(reading.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(20));
            reading.fetch_sub(1, Ordering::SeqCst);
            Browsed::of(&json!({ "tree": [] }))
        });
    }
    while cache.asking() {
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(cache.answers(&super::resolved_port(851)).len(), 3);
    assert_eq!(most.load(Ordering::SeqCst), 1);
}

/// Catches a pane that says `Reading…` for ever after a defect in one reading, and the readings
/// that wait behind it and never get their turn.
#[test]
fn a_reading_that_breaks_off_ends_and_the_next_one_runs() {
    let cache = BrowseCache::default();
    cache.open(&super::resolved_port(851), 1, || panic!("a defect"));
    cache.open(
        &super::resolved_port(852),
        1,
        || Err("no answer".to_owned()),
    );
    while cache.asking() {
        thread::sleep(Duration::from_millis(5));
    }
    let answers = cache.answers(&super::resolved_port(851));
    let reasons: Vec<_> = answers
        .iter()
        .map(|(port, answer)| {
            (
                *port,
                answer.as_ref().and_then(|answer| answer.as_ref().err()),
            )
        })
        .collect();
    assert_eq!(
        reasons,
        [
            (851, Some(&crate::texts::browse::NOT_READ.to_owned())),
            (852, Some(&"no answer".to_owned())),
        ]
    );
}

/// Specification 25 §5.4: every port that answered the search is there, each with its own tags,
/// and a port that the user types joins them and stays.
#[test]
fn each_port_of_the_controller_has_its_own_tags() {
    let answers = vec![
        tags(&[("MAIN.Speed", "REAL", false)]),
        tags(&[("MAIN.Speed", "REAL", false), ("MAIN.Count", "DINT", false)]),
        tags(&[("Axis.Position", "LREAL", false)]),
    ];
    let mut bench = Bench::new("tags-each", "", &[], answering_in_turn(answers));
    let view = bench.choose(&found(&[851, 852]));
    let ports: Vec<Value> = bench
        .questions()
        .iter()
        .map(|question| question["target"]["ams_port"].clone())
        .collect();
    assert_eq!(ports, [json!(851), json!(852)]);
    let titles: Vec<(&str, usize)> = view
        .parts
        .iter()
        .map(|part| (part.id.as_str(), part.nodes.len()))
        .collect();
    assert_eq!(titles, [("851", 1), ("852", 2)]);

    let port = view.port.as_ref().expect("a field for another port");
    let refused = bench.press(&port.read, json!({ "port": "0" }));
    assert_eq!(
        refused.notice.expect("the refusal").field_errors[0].field,
        "port"
    );
    assert!(bench.press(&port.read, json!({ "port": "501" })).ok);
    bench.settle();
    let view = bench.ask(&found(&[851, 852]), 1);
    let ids: Vec<&str> = view.parts.iter().map(|part| part.id.as_str()).collect();
    assert_eq!(ids, ["501", "851", "852"]);
}

/// Specification 25 §5.4: a controller without a route to this computer gets one from the pane,
/// where its administrator signs in, or by hand with the file. The login goes out once and is
/// shown nowhere.
#[test]
fn a_missing_route_is_created_in_place() {
    let script = answering_in_turn(vec![no_route(), tags(&[("MAIN.Speed", "REAL", false)])])
        .answer("ads.route_add", Reply::Result(json!({ "added": true })));
    let mut bench = Bench::new("tags-route", "", &[], script);
    let view = bench.choose(&found(&[]));
    let route = view.parts[0].route.as_ref().expect("the way to the route");
    let fields: Vec<&str> = route.fields.iter().map(|field| field.id.as_str()).collect();
    assert_eq!(fields, ["username", "password"]);
    assert!(
        matches!(&route.files[0].op, Op::Host { effect: HostEffect::Copy { text } } if text == "# the route"),
        "{:?}",
        route.files
    );
    let create = route.create.as_ref().expect("Create route");

    let missing = bench.press(create, json!({ "username": "Administrator" }));
    assert!(!missing.ok);
    assert_eq!(bench.asked("ads.route_add").len(), 0);

    let reply = bench.press(
        create,
        json!({ "username": "Administrator", "password": "pw-9" }),
    );
    assert!(reply.ok, "{reply:?}");
    let told = reply.notice.as_ref().expect("what was done");
    assert_eq!(
        told.text,
        "The controller knows the computer of the runtime line now."
    );
    let sent = &bench.asked("ads.route_add")[0];
    assert_eq!(sent["route_name"], "trust-line");
    assert_eq!(sent["credentials"]["password"], "pw-9");
    let shown = serde_json::to_string(&reply).expect("JSON");
    assert!(!shown.contains("pw-9"), "{shown}");

    bench.ask(then(create), 2);
    bench.settle();
    let view = bench.ask(then(create), 2);
    assert!(node(&view.parts[0].nodes, "MAIN.Speed").selectable);
}

/// Specification 11, "ADS symbol-import apply and merge": the project gets the tags as the runtime
/// read them, a second choice adds to the first, and unticking takes one tag alone.
#[test]
fn chosen_tags_become_a_connection_and_variables() {
    let offered = tags(&[("MAIN.Speed", "REAL", true), ("MAIN.Count", "DINT", false)]);
    let mut bench = Bench::new("tags-pick", "", &[], answering(offered));
    let view = bench.choose(&found(&[]));
    let chosen = json!({ "add": ["851:MAIN.Speed"] });
    let asked = bench.save(&view, chosen.clone());
    let reply = bench.agree(&asked, &chosen);
    assert!(reply.ok && reply.close_pane, "{reply:?}");
    let ads = bench.file("ads.toml");
    for line in [
        "name = \"Press\"",
        "symbol = \"MAIN.Speed\"",
        "access = \"read\"",
    ] {
        assert!(ads.contains(line), "{line} in\n{ads}");
    }
    let declared = bench.file("src/generated/ads_generated.st");
    assert!(declared.contains(": REAL"), "{declared}");
    assert_eq!(
        bench.questions().len(),
        1,
        "nobody reads the controller again to save"
    );
}

/// Specification 25 §5.4: before the first tags of a controller on another computer are saved, the window
/// says that ADS has no encryption, and one button goes on with the same choice. A second choice asks
/// nothing. Catches values that cross a network openly without a word, and a question that comes every time.
#[test]
fn the_first_tags_of_a_controller_elsewhere_ask_about_the_encryption() {
    let offered = tags(&[("MAIN.Speed", "REAL", true), ("MAIN.Count", "DINT", false)]);
    let mut bench = Bench::new("tags-open", "", &[], answering(offered));
    let view = bench.choose(&found(&[]));
    let chosen = json!({ "add": ["851:MAIN.Speed"] });
    let asked = bench.save(&view, chosen.clone());

    assert!(!asked.ok && !asked.close_pane, "{asked:?}");
    let question = asked.notice.as_ref().expect("a question");
    assert_eq!(question.text, "This connection is not encrypted.");
    assert_eq!(
        question.detail.as_deref(),
        Some("The protocol of TwinCAT has no encryption. Others on the network can read and change these values.")
    );
    assert_eq!(question.actions[0].label, "Continue without encryption");
    assert!(
        !bench.project.join("ads.toml").exists(),
        "nothing is saved yet"
    );

    let saved = bench.agree(&asked, &chosen);
    assert!(saved.ok, "{saved:?}");
    bench.look();
    let known = bench.of_connection("ads");
    let again = bench.choose(&known);
    let more = bench.save(&again, json!({ "add": ["851:MAIN.Count"] }));
    assert!(
        more.ok,
        "the user has decided it for this controller: {more:?}"
    );
}

/// What `browse.server` asks for a controller at `address`, with the Net ID that the user typed.
fn typed(bench: &mut Bench, values: &Value) -> ActReply {
    let form = bench.form("ads", None);
    bench.submit(&form, "choose_variables", values)
}

/// Specification 25 §5.4: a controller that answers tells its AMS Net ID itself. For one that does not,
/// the field under `More settings` is filled in by hand, and then nobody is searched for. Catches a
/// controller behind a router that nobody can add, and a mistyped Net ID that only fails later.
#[test]
fn a_controller_that_does_not_tell_its_net_id_is_added_with_it() {
    let nobody =
        Script::running().answer("comm.discover", Reply::Result(json!({ "candidates": [] })));
    let mut bench = Bench::new("net-id", "", &[], nobody);

    let silent = typed(&mut bench, &json!({ "address": "192.0.2.9" }));
    let wrong = silent.notice.expect("the refusal").field_errors;
    let told: Vec<_> = wrong
        .iter()
        .map(|error| (error.field.as_str(), error.message.as_str()))
        .collect();
    assert_eq!(
        told,
        [
            (
                "address",
                "No TwinCAT controller answers at 192.0.2.9. Check the address and that it is switched on."
            ),
            (
                "ams_net_id",
                "If the address is right, the controller does not tell its AMS Net ID. Enter it here."
            ),
        ]
    );

    for mistake in ["5.23.91.12.1", "5.23.91.12.1.256", "192.0.2.9"] {
        let refused = typed(
            &mut bench,
            &json!({ "address": "192.0.2.9", "ams_net_id": mistake }),
        );
        let errors = refused.notice.expect("the refusal").field_errors;
        assert_eq!(errors.len(), 1, "{mistake}");
        assert_eq!(errors[0].field, "ams_net_id", "{mistake}");
    }

    let searched = bench.asked("comm.discover").len();
    let opened = typed(
        &mut bench,
        &json!({ "address": "192.0.2.9", "ams_net_id": " 5.23.91.12.1.1 " }),
    );
    assert!(opened.ok && opened.close_pane, "{opened:?}");
    assert_eq!(bench.asked("comm.discover").len(), searched);
    let Some(Pane::Browse { request }) = &opened.open else {
        panic!("the choice of its variables: {:?}", opened.open);
    };
    assert_eq!(
        request["source"]["target"],
        json!({ "host": "192.0.2.9", "target_net_id": "5.23.91.12.1.1" })
    );
}

fn asks_nobody() -> Script {
    Script::running()
}

/// A runtime that cannot answer leaves the pane with the reason and a way to try again, and never
/// with "Reading…" for good.
#[test]
fn a_failed_reading_can_be_repeated() {
    let mut bench = Bench::new("tags-failed", "", &[], asks_nobody());
    let view = bench.choose(&found(&[]));
    assert!(!view.loading);
    let error = view.parts[0].error.as_ref().expect("the reason");
    let again = error
        .actions
        .iter()
        .find(|action| action.id == "read_again");
    assert_eq!(then(again.expect("Read again"))["port"], json!(851));
}
