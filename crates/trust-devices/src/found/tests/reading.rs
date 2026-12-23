//! How a search stands, as a runtime answers it and as the shelf says it (specification 11, "One search").

use serde_json::json;
use trust_runtime::search::{SearchState, SourceId, SourceState};

use super::super::samples::{device, mqtt};
use super::super::{Origin, Status};
use super::Scene;

/// Specification 34 TARGET-05: a runtime may be newer than this truST. What cannot be read is left out, noted,
/// and spoils nothing else. Catches one unknown kind of device that empties the whole shelf.
#[test]
fn a_newer_answer_is_read_as_far_as_it_is_known() {
    let known = mqtt("192.168.50.25:1883");
    let answer = json!({
        "search_id": "s-1", "state": "running", "elapsed_ms": 2_500, "deadline_ms": 10_000,
        "sources": [
            { "id": "mqtt", "state": "found", "count": 1 },
            { "id": "profinet", "state": "searching" },
            { "id": "gpio", "state": "skipped", "reason": "This runtime was built without GPIO." },
        ],
        "devices": [
            { "id": "dev:a", "addresses": ["192.168.50.25"], "last_seen_ms": 1, "finds": [known] },
            { "id": "dev:b", "last_seen_ms": 1, "finds": [{ "protocol": "profinet" }] },
        ],
    });
    let status = Status::read(&answer);
    assert_eq!(status.state, SearchState::Running);
    assert_eq!(status.progress(), Some(25));
    assert!(status.unknown);
    let ids: Vec<&str> = status
        .devices
        .iter()
        .map(|device| device.id.as_str())
        .collect();
    assert_eq!(ids, ["dev:a"]);
    let sources: Vec<(SourceId, SourceState)> = status
        .sources
        .iter()
        .map(|source| (source.id, source.state))
        .collect();
    assert_eq!(
        sources,
        [
            (SourceId::Mqtt, SourceState::Found),
            (SourceId::Gpio, SourceState::Skipped)
        ]
    );
    assert_eq!(
        status.searched(),
        [SourceId::Mqtt],
        "a skipped kind was not searched for"
    );

    let same = Status::read(&json!({ "state": "done", "sources": [], "devices": [] }));
    assert!(!same.unknown);
    assert_eq!(same.progress(), None, "one that has ended has no progress");
}

/// Specification 25 §2: while a search runs the shelf says so, counts what it has and can be stopped; when it
/// ends without a find it says what to check. Catches an empty strip that leaves the user guessing.
#[test]
fn the_shelf_says_how_the_search_stands() {
    let mut scene = Scene::with(Vec::new()).searched(Origin::Here, Vec::new());
    let set = |scene: &mut Scene, state: SearchState, error: Option<&str>| {
        let asked = scene.around.asked.as_mut().expect("a search");
        asked.status.state = state;
        asked.status.elapsed_ms = 4_000;
        asked.status.deadline_ms = 10_000;
        asked.error = error.map(str::to_owned);
    };
    set(&mut scene, SearchState::Running, None);
    let shelf = scene.drawn().shelf;
    assert_eq!(
        (
            shelf.open,
            shelf.summary.as_deref(),
            shelf.progress,
            shelf.empty_text
        ),
        (true, Some("Looking…"), Some(40), None)
    );
    assert_eq!(shelf.actions[0].label, "Cancel");

    set(&mut scene, SearchState::Done, None);
    let shelf = scene.drawn().shelf;
    let empty = shelf.empty_text.expect("what to check");
    assert!(
        empty.contains("switched on") && empty.contains("address"),
        "{empty}"
    );
    assert_eq!((shelf.summary, shelf.progress), (None, None));

    // The ticks that a project remembers may leave out what the user looks for.
    scene.around.choices.kinds = Some(vec!["ads".to_owned()]);
    let empty = scene.drawn().shelf.empty_text.expect("a reason");
    assert!(empty.contains("only for some kinds"), "{empty}");
    scene.around.choices.kinds = None;

    set(
        &mut scene,
        SearchState::Running,
        Some("Press line does not answer, so it cannot search."),
    );
    let shelf = scene.drawn().shelf;
    assert_eq!(
        shelf.error_text.as_deref(),
        Some("Press line does not answer, so it cannot search.")
    );
    assert_eq!(
        (shelf.summary, shelf.progress, shelf.empty_text),
        (None, None, None)
    );
    assert_eq!(shelf.actions[0].label, "Search again");
}

/// Specification 25 §2: what this computer hears by itself and what the search finds are one thing on one
/// card. Catches a runtime that stands on the shelf twice.
#[test]
fn a_thing_that_is_found_twice_is_one_card() {
    let broker = |id: &str| device(id, &["192.168.50.25"], &[mqtt("192.168.50.25:1883")]);
    let view = Scene::with(vec![broker("dev:ip:192.168.50.25")])
        .searched(Origin::Here, vec![broker("dev:ip:192.168.50.25")])
        .drawn();
    assert_eq!(view.shelf.cards.len(), 1);
    let elsewhere = Scene::with(vec![broker("dev:ip:192.168.50.25")])
        .searched(
            Origin::Runtime("gone".to_owned()),
            vec![broker("dev:other")],
        )
        .drawn();
    assert_eq!(elsewhere.shelf.cards.len(), 1);
}
