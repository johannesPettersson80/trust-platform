//! The answers of the search field (specification 25 §5.5).

use std::collections::BTreeMap;

use serde_json::json;

use super::branches::plant_with_search;
use super::fixtures::endpoint;
use super::wiring::{modbus, runs, searched_canvas};
use crate::view::types::{Hit, Inspector};

fn answers(query: &str) -> Vec<Hit> {
    let mut meter = endpoint("line", "modbus_rtu", "Energy meter", "error");
    meter["address"] = json!("/dev/ttyUSB0");
    meter["detail"] = json!("No answer from unit 3.");
    let broker = endpoint("line", "mqtt", "Meter values", "connected");
    let drive = endpoint("line", "modbus_tcp", "Drive A", "connected");
    plant_with_search(vec![drive, broker, meter], query)
        .search
        .hits
}

fn names(query: &str) -> Vec<String> {
    answers(query).into_iter().map(|hit| hit.name).collect()
}

/// Specification 25 §5.14: "What does not match becomes pale", and what is listed under the field does match.
/// Every text that a name, a card or a panel shows is searched for. Catches an answer that stands pale on the
/// canvas, such as a device without a name of its own or a runtime that only its panel names.
#[test]
fn whatever_answers_the_search_is_lit() {
    let mut unnamed = endpoint("line", "modbus_tcp", "", "connected");
    unnamed["address"] = json!("192.168.1.50:502");
    let view = |query: &str| {
        let devices = [
            unnamed.clone(),
            endpoint("line", "mqtt", "Meter values", "error"),
            endpoint("line", "opcua_client", "Boiler house", "connected"),
        ];
        plant_with_search(devices.to_vec(), query)
    };
    let rows = |inspector: &Inspector| -> Vec<String> {
        let sections = inspector.sections.iter().flat_map(|section| &section.rows);
        sections
            .flat_map(|row| [row.label.clone(), row.value.clone()])
            .chain([inspector.title.clone()])
            .collect()
    };
    let mut shown = Vec::new();
    let everything = view("");
    for computer in &everything.computers {
        shown.extend(rows(&computer.inspector));
        for runtime in &computer.runtimes {
            shown.extend(rows(&runtime.inspector));
            let own = runtime.connections.iter();
            shown.extend(own.flat_map(|connection| rows(&connection.inspector)));
        }
    }
    let of_devices = everything.devices.iter();
    shown.extend(of_devices.flat_map(|device| rows(&device.inspector)));
    shown.sort_unstable();
    shown.dedup();
    let mut answered = 0;
    for text in shown.iter().filter(|text| !text.trim().is_empty()) {
        let view = view(text);
        let runtimes = || {
            view.computers
                .iter()
                .flat_map(|computer| &computer.runtimes)
        };
        let computers = view.computers.iter().map(|it| (&it.id, it.dimmed));
        let of_runtimes = runtimes().map(|it| (&it.id, it.dimmed));
        let connections = runtimes().flat_map(|runtime| &runtime.connections);
        let devices = view.devices.iter().map(|it| (&it.id, it.dimmed));
        let pale: BTreeMap<_, _> = computers
            .chain(of_runtimes)
            .chain(connections.map(|it| (&it.id, it.dimmed)))
            .chain(devices)
            .collect();
        for hit in &view.search.hits {
            answered += 1;
            assert!(!pale[&hit.item], "{} is pale for {text:?}", hit.name);
        }
    }
    assert!(answered > 10, "only {answered} answers");
}

/// A name that begins with the search answers before one that only contains it, whatever their
/// order in the project.
#[test]
fn the_best_answer_comes_first() {
    assert_eq!(names("meter"), ["Meter values", "Energy meter"]);
}

/// A user who reads an address on a device, or a reason on a card, finds the device by it and
/// sees why it answered.
#[test]
fn an_answer_says_what_matched_when_its_name_does_not() {
    let by_address = answers("ttyusb0");
    assert_eq!(by_address.len(), 1);
    assert_eq!(by_address[0].name, "Energy meter");
    assert_eq!(
        by_address[0].because.as_deref(),
        Some("Address: /dev/ttyUSB0")
    );
    assert_eq!(
        by_address[0].place,
        "Modbus RTU on the runtime Line controller"
    );
    assert_eq!(answers("energy")[0].because, None);
    assert_eq!(
        answers("unit 3")[0].because.as_deref(),
        Some("Error message: No answer from unit 3")
    );
}

/// "First those that have it in their name, then those whose own address has it, then the rest" (§5.14). Two
/// devices that read all inputs of the program name each other, with the address, in the row `Same inputs`.
/// Catches the device that only mentions the address as the first answer, which Enter then opens.
#[test]
fn the_device_at_an_address_answers_before_one_that_mentions_it() {
    let devices = [modbus("192.168.1.50:502", 1), modbus("192.168.1.51:502", 1)];
    let because = |query: &str| {
        let line = runs("Filling", "192.168.10.20", 9901, &devices);
        let hits = searched_canvas(vec![line], query).search.hits;
        hits.into_iter()
            .filter_map(|hit| hit.because)
            .collect::<Vec<_>>()
    };
    for (query, own) in [("1.51", "192.168.1.51:502"), ("1.50", "192.168.1.50:502")] {
        let found = because(query);
        assert_eq!(found.len(), 2, "both hold it: {found:?}");
        assert_eq!(found[0], format!("Address: {own}"));
        assert!(found[1].starts_with("Same inputs: "), "{found:?}");
    }
}

/// The runtime answers to its own name. Its devices are lit with it, but they are no answers.
#[test]
fn a_runtime_that_matches_does_not_bring_its_devices() {
    assert_eq!(names("line contr"), ["Line controller"]);
}

/// Nothing typed, nothing answered.
#[test]
fn an_empty_search_has_no_answers() {
    assert_eq!(answers("  ").len(), 0);
}
