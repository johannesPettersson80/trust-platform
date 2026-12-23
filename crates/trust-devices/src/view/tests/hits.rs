//! The answers of the search field (specification 25 §5.5).

use serde_json::json;

use super::branches::plant_with_search;
use super::fixtures::endpoint;
use super::wiring::{modbus, runs, searched_canvas};
use crate::view::types::Hit;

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
