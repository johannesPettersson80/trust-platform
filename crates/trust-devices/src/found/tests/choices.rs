//! The options of the search and the comparison with the project (specification 25 §2; specification 11,
//! "Compare with the project").

use serde_json::{json, Value};
use trust_runtime::search::{SearchState, SourceId, SourceProgress, SourceState};

use super::super::samples::{controller, device, modbus, mqtt};
use super::super::Origin;
use super::Scene;
use crate::view::tests::fixtures::{endpoint, runtime_named};
use crate::view::types::{Action, CompareList, DevicesView, KindChoice, Op, SearchOptions};

impl Scene {
    fn options(&mut self) -> SearchOptions {
        self.view.search_options = true;
        self.drawn().search_options.expect("the options are open")
    }
}

fn kind<'a>(options: &'a SearchOptions, label: &str) -> &'a KindChoice {
    options
        .groups
        .iter()
        .flat_map(|group| &group.kinds)
        .find(|kind| kind.label == label)
        .unwrap_or_else(|| panic!("a kind {label}"))
}

fn searches(action: &Action) -> &Value {
    match &action.op {
        Op::Search { request } => request,
        other => panic!("not a search: {other:?}"),
    }
}

/// The canvas with the press line's runtime, whose answer names the role `role`, and that runtime's identity.
fn press(role: &str) -> (Scene, String) {
    let mut scene = Scene::with(Vec::new()).beside_the_press(Vec::new());
    if let crate::gather::Reach::Probe(trust_runtime_client::TargetProbe::Reachable(status)) =
        &mut scene.targets[0].reach
    {
        status["access"]["role"] = json!(role);
    }
    let id = runtime_named(&scene.drawn(), "Press line")
        .id
        .as_str()
        .to_owned();
    (scene, id)
}

/// Specification 25 §2: the options are asked for, never in the way. From this computer everything but a
/// runtime's own hardware is ticked, and that says how it can be reached. Catches a tick that nothing would
/// ever search for.
#[test]
fn this_computer_looks_for_everything_but_a_runtimes_hardware() {
    let (mut scene, _) = press("admin");
    assert_eq!(scene.drawn().search_options, None);
    let options = scene.options();
    let ticked: Vec<&str> = options
        .groups
        .iter()
        .flat_map(|group| &group.kinds)
        .filter(|kind| kind.checked)
        .map(|kind| kind.label.as_str())
        .collect();
    assert_eq!(
        ticked,
        [
            "truST runtimes",
            "Computers",
            "TwinCAT controllers",
            "OPC UA servers",
            "MQTT brokers",
            "Modbus devices",
            "USB",
            "Serial ports",
        ]
    );
    let bus = kind(&options, "EtherCAT bus");
    assert_eq!(
        (bus.enabled, bus.note.as_deref()),
        (false, Some("Choose a runtime under Search from."))
    );
    assert_eq!(
        searches(&options.search),
        &json!({ "verb": "start", "origin": "this_host" })
    );
    let from: Vec<(&str, bool, bool)> = options
        .from
        .iter()
        .map(|from| (from.label.as_str(), from.enabled, from.selected))
        .collect();
    assert_eq!(
        from,
        [
            ("This computer", true, true),
            ("Simulator", false, false),
            ("Press line", true, false),
        ]
    );

    let mut alone = Scene::with(Vec::new());
    assert_eq!(
        kind(&alone.options(), "Pins").note.as_deref(),
        Some("Only a runtime reaches it. Start one first.")
    );
}

/// Specification 25 §2: a bus is read only after an own tick and a confirmation that names it, and only with
/// the role that may do it. Catches a scan of a running machine that nobody agreed to.
#[test]
fn a_bus_is_read_only_when_the_user_confirms_it() {
    let (mut scene, id) = press("engineer");
    let mut bus = endpoint("rt", "ethercat", "Press bus", "connected");
    bus["params"] = json!({ "adapter": "eth1" });
    scene = scene.beside_the_press(vec![bus]);
    scene.around.choices.origin = Origin::Runtime(id.clone());
    let options = scene.options();
    assert!(!kind(&options, "EtherCAT bus").checked, "never by itself");
    assert_eq!(options.search.confirm, None);
    assert!(kind(&options, "Pins").checked);
    assert_eq!(
        kind(&options, "Computers").note.as_deref(),
        Some("Only this computer looks for computers.")
    );

    scene.around.choices.kinds = Some(vec!["ethercat".to_owned()]);
    let options = scene.options();
    assert_eq!(
        searches(&options.search),
        &json!({
            "verb": "start", "origin": { "runtime": id }, "confirm_fieldbus_scan": true,
        })
    );
    let question = options.search.confirm.expect("a question first");
    assert!(question.text.contains("port eth1"), "{}", question.text);
    assert!(question.text.contains("disturb"), "{}", question.text);

    let (mut viewer, id) = press("viewer");
    viewer.around.choices.origin = Origin::Runtime(id);
    viewer.around.choices.kinds = Some(vec!["ethercat".to_owned()]);
    let options = viewer.options();
    let bus = kind(&options, "EtherCAT bus");
    assert_eq!((bus.enabled, bus.checked), (false, false));
    let reason = bus.note.as_deref().unwrap_or_default();
    assert!(
        reason.contains("Engineer role") && reason.contains("Viewer role"),
        "{reason}"
    );
    assert_eq!(
        (options.search.enabled, options.search.reason.as_deref()),
        (false, Some("Tick at least one kind of thing to look for."))
    );
}

/// Specification 25 §2: the options say how each kind of the last search ended, in words that lead on.
/// Catches a kind that reads "found" with nothing to see.
#[test]
fn the_options_say_how_each_kind_ended() {
    let mut scene = Scene::with(Vec::new()).searched(
        Origin::Here,
        vec![device(
            "dev:netid:5.23.91.12.1.1",
            &["192.168.50.24"],
            &[controller("CX-23A", "5.23.91.12.1.1", "192.168.50.24", &[])],
        )],
    );
    let source = |id: SourceId, state: SourceState, count: Option<u32>, reason: Option<&str>| {
        SourceProgress {
            id,
            state,
            count,
            reason: reason.map(str::to_owned),
            warnings: Vec::new(),
        }
    };
    let asked = scene.around.asked.as_mut().expect("a search");
    asked.status.unknown = true;
    asked.status.sources = vec![
        source(SourceId::Ads, SourceState::Found, Some(1), None),
        source(SourceId::Mqtt, SourceState::Found, Some(0), None),
        source(SourceId::ModbusTcp, SourceState::TimedOut, Some(0), None),
        source(
            SourceId::Gpio,
            SourceState::Skipped,
            None,
            Some("Not here."),
        ),
    ];
    let options = scene.options();
    let rows: Vec<(&str, &str, Option<&str>)> = options
        .results
        .iter()
        .map(|row| (row.label.as_str(), row.word.as_str(), row.reason.as_deref()))
        .collect();
    assert_eq!(
        rows,
        [
            (
                "TwinCAT controllers",
                "1 found",
                Some(
                    "None of the ports 301, 501, 851, 852, 853, 854 answers. TwinCAT does not know \
                     this computer yet, or no PLC program runs on it."
                )
            ),
            ("MQTT brokers", "None", None),
            ("Modbus devices", "Not finished in time", None),
            ("Pins", "Not searched", Some("Not here.")),
        ]
    );
    assert!(options
        .update_text
        .is_some_and(|text| text.contains("Update truST")));
}

/// Specification 11, "Compare with the project": after a search that has looked everywhere, the devices that
/// the project expects and the ones that were found are held against each other. Catches a device that is
/// called missing although nobody looked for it.
#[test]
fn a_finished_search_is_compared_with_the_project() {
    let mut there = endpoint("rt", "modbus_tcp", "Gateway", "connected");
    there["params"] = json!({ "address": "192.168.50.26:502", "unit_id": 1 });
    let mut lost = endpoint("rt", "modbus_tcp", "Dryer", "connected");
    lost["id"] = json!("endpoint:rt:modbus_tcp:1");
    lost["params"] = json!({ "address": "192.168.50.27:502", "unit_id": 1 });
    let mut unasked = endpoint("rt", "mqtt", "Broker", "connected");
    unasked["params"] = json!({ "broker": "192.168.50.28:1883" });
    let mut scene = Scene::with(Vec::new())
        .searched(
            Origin::Here,
            vec![
                device(
                    "dev:ip:192.168.50.26",
                    &["192.168.50.26"],
                    &[modbus("192.168.50.26:502", 1)],
                ),
                device(
                    "dev:ip:192.168.50.29",
                    &["192.168.50.29"],
                    &[modbus("192.168.50.29:502", 1)],
                ),
            ],
        )
        .beside_the_press(vec![there, lost, unasked]);
    let ran = SourceProgress {
        id: SourceId::ModbusTcp,
        state: SourceState::Found,
        count: Some(2),
        reason: None,
        warnings: Vec::new(),
    };
    scene
        .around
        .asked
        .as_mut()
        .expect("a search")
        .status
        .sources = vec![ran];
    let options = scene.options();
    assert_eq!(
        (options.compare_with.label.as_str(), options.compare),
        ("Compare with project", None)
    );

    scene.around.choices.compare = true;
    let options = scene.options();
    assert_eq!(options.compare_with.label, "Hide comparison");
    let lists = options.compare.expect("the comparison");
    let rows = |list: &CompareList| -> Vec<(String, String)> {
        list.rows
            .iter()
            .map(|row| (row.label.clone(), row.value.clone()))
            .collect()
    };
    let row = |label: &str, value: &str| vec![(label.to_owned(), value.to_owned())];
    assert_eq!(
        rows(&lists.missing),
        row("Modbus device", "192.168.50.27:502, unit 1")
    );
    assert_eq!(
        rows(&lists.unused),
        row("Wago 750-362", "Modbus device at 192.168.50.29")
    );
    assert_eq!(rows(&lists.differs), []);
    let skipped = rows(&lists.not_compared);
    assert_eq!(skipped.len(), 1);
    assert_eq!(skipped[0].0, "MQTT broker");
    assert!(
        skipped[0].1.starts_with("192.168.50.28:1883 ("),
        "{skipped:?}"
    );
}

/// Specification 11: only a search that has looked everywhere says that something is missing. Catches a
/// comparison with half a search.
#[test]
fn half_a_search_is_not_compared() {
    let reason = |scene: &mut Scene| {
        scene.around.choices.compare = true;
        let options = scene.options();
        assert_eq!(options.compare, None);
        options.compare_with.reason
    };
    let mut none = Scene::with(Vec::new());
    assert_eq!(reason(&mut none).as_deref(), Some("Search first."));
    let mut scene = Scene::with(Vec::new()).searched(
        Origin::Here,
        vec![device(
            "dev:x",
            &["192.168.50.25"],
            &[mqtt("192.168.50.25:1883")],
        )],
    );
    let state = |scene: &mut Scene, state: SearchState| {
        scene.around.asked.as_mut().expect("a search").status.state = state;
    };
    state(&mut scene, SearchState::Running);
    assert_eq!(
        reason(&mut scene).as_deref(),
        Some("Wait for the search to end.")
    );
    state(&mut scene, SearchState::Cancelled);
    assert!(reason(&mut scene).is_some_and(|reason| reason.contains("cancelled")));
}

/// The view of the options is not sent while they are closed. Catches a panel that computes a comparison
/// with every refresh.
#[test]
fn closed_options_are_left_out() {
    let view: DevicesView = Scene::with(Vec::new()).drawn();
    assert_eq!(view.search_options, None);
}
