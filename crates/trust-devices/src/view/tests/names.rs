//! Specification 25 §5.1: names are unique in Devices & Connections, and two runtimes that report
//! one name each show where they run.

use serde_json::json;

use super::fixtures::{answered, host, report, runtime, status};
use super::runtimes::view;
use crate::request::RunMode;
use crate::targets::TargetOrigin;
use crate::view::types::Runtime;

fn cards(view: &crate::view::types::DevicesView) -> Vec<&Runtime> {
    view.computers
        .iter()
        .flat_map(|computer| computer.runtimes.iter())
        .collect()
}

#[test]
fn two_runtimes_that_report_one_name_each_show_where_they_run() {
    // Catches two cards both titled `Line 3`, a place given to a runtime whose name no other has,
    // and a card whose base name, which the bar and the Add form compare, keeps the place.
    let at = |id: &str, endpoint: &str, name: &str, ip: &str| {
        let mut card = runtime(id, name, "connected", Vec::new());
        card["control_endpoint"] = json!(endpoint);
        answered(
            TargetOrigin::Configured,
            endpoint,
            None,
            status("running", "admin"),
            report(&format!("host:{id}"), id, &[ip], vec![card]),
        )
    };
    let view = view(
        vec![
            at("a", "tcp://192.168.10.31:5680", "Line 3", "192.168.10.31"),
            at("b", "tcp://192.168.10.32:5680", "LINE 3", "192.168.10.32"),
            at("c", "tcp://192.168.10.33:5680", "Packer", "192.168.10.33"),
        ],
        host(RunMode::Online, ""),
    );
    let shown: Vec<(&str, &str, &str)> = cards(&view)
        .into_iter()
        .map(|card| {
            (
                card.name.as_str(),
                card.inspector.title.as_str(),
                card.base_name.as_str(),
            )
        })
        .collect();
    // The panel's own Simulator has a name that no other runtime has.
    assert_eq!(
        shown,
        [
            ("Simulator", "Simulator", "Simulator"),
            (
                "Line 3 (192.168.10.31:5680)",
                "Line 3 (192.168.10.31:5680)",
                "Line 3"
            ),
            (
                "LINE 3 (192.168.10.32:5680)",
                "LINE 3 (192.168.10.32:5680)",
                "LINE 3"
            ),
            ("Packer", "Packer", "Packer"),
        ]
    );
}
