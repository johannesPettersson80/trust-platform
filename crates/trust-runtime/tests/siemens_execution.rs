//! Specification 11 §6.8.1. Compare complete truST activations on the
//! built simulator. The reference does not require TIA Portal or a device.
#![cfg(feature = "full")]

#[path = "support/project_copy.rs"]
mod project_copy;
#[path = "support/siemens_trace.rs"]
mod siemens_trace;
mod simulator_support;

use serde_json::{json, Value};
use siemens_trace::{Control, Project};
use simulator_support::Simulator;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

// Each pair gives sampled inputs and independently worked out rising-edge totals.
const EDGES: [([bool; 2], [u64; 2]); 5] = [
    ([false, false], [0, 0]),
    ([true, false], [1, 0]),
    ([true, true], [1, 1]),
    ([false, true], [1, 1]),
    ([true, true], [2, 1]),
];

struct Trace {
    simulator: Simulator,
    elapsed: u64,
}

impl Trace {
    fn sample(&mut self, input: [bool; 2], scan: u64, totals: [u64; 2]) -> (u64, u64) {
        let id = self.elapsed * 6 + 1;
        // After restart the process image still holds the last sample. No
        // queued write is needed to establish that first pair of inputs.
        if scan != 0 || self.elapsed == 0 {
            for (bit, value) in input.iter().enumerate() {
                self.simulator.request(id + bit as u64, "io.write", json!({
                    "address": format!("%IX0.{bit}"), "value": if *value { "TRUE" } else { "FALSE" }
                }));
            }
        }
        let advanced = self.simulator.advance(id + 2, 1);
        assert_eq!(advanced["cycles"], 1);
        assert_eq!(advanced["time_ns"], self.elapsed * 50_000_000);
        let variables = self.simulator.request(id + 3, "variables.read", json!({"paths": [
            "Zeta.Calls",
            "P1.Calls", "P1.Seen", "P1.Pulse", "P1.Total", "P1.CountNonZero",
            "P1.Counter.NestedCalls", "P1.Counter.Enable", "P1.Counter.LastEnable", "P1.Counter.Count",
            "P2.Calls", "P2.Seen", "P2.Pulse", "P2.Total", "P2.CountNonZero",
            "P2.Counter.NestedCalls", "P2.Counter.Enable", "P2.Counter.LastEnable", "P2.Counter.Count"
        ]}));
        let io = self.simulator.request(id + 4, "io.read", json!({}));
        let snapshot = &io["snapshot"];
        assert_eq!(variables["quality"], "good");
        assert_eq!(variables["time_ns"], advanced["time_ns"]);
        assert_eq!(variables["scan"], scan);
        assert_eq!(snapshot["scan"], scan);
        let values = &variables["values"];
        let value = |name: &str| -> &Value {
            let entry = values
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["path"] == name)
                .unwrap_or_else(|| panic!("no {name} in {variables}"));
            &entry["value"]
        };
        assert_eq!(value("Zeta.Calls"), scan + 1);
        assert_eq!(value("P2.Seen"), 7);
        for (bit, root) in ["P1", "P2"].iter().enumerate() {
            let field = |key: &str| value(&format!("{root}.{key}"));
            let high = input[bit];
            let output = totals[bit] > 0;
            assert_eq!(field("Calls"), scan + 1);
            assert_eq!(field("Pulse"), high);
            assert_eq!(field("Counter.Enable"), high);
            assert_eq!(field("Counter.LastEnable"), high);
            assert_eq!(field("Counter.Count"), totals[bit]);
            assert_eq!(field("Total"), totals[bit]);
            assert_eq!(field("CountNonZero"), output);
            for (area, address, expected) in [
                ("inputs", format!("%IX0.{bit}"), high),
                ("outputs", format!("%QX0.{bit}"), output),
            ] {
                let point = snapshot[area]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|entry| entry["address"] == address)
                    .unwrap_or_else(|| panic!("no {address} in {snapshot}"));
                assert_eq!(point["forced"], false);
                assert_eq!(
                    point["value"],
                    format!("Bool({expected})"),
                    "{address} scan {scan}"
                );
            }
        }
        let nested = value("P1.Counter.NestedCalls");
        assert_eq!(nested, value("P2.Counter.NestedCalls"));
        self.elapsed += 1;
        // Pace the next stimulus only after the two immediate reads.
        std::thread::sleep(Duration::from_millis(50));
        (value("P1.Seen").as_u64().unwrap(), nested.as_u64().unwrap())
    }

    fn restart(&mut self) {
        let reply = self
            .simulator
            .request(self.elapsed * 6, "restart", json!({"mode": "warm"}));
        assert_eq!(reply["status"], "restart queued");
    }
}

fn run(control: Control, check: impl FnOnce(&mut Trace)) {
    let retained: &[&str] = match control {
        Control::Retained => &["Enable", "Count", "NestedCalls", "LastEnable"],
        Control::CountOnly => &["Count"],
        Control::EdgeOnly => &["LastEnable"],
        Control::Ordinary | Control::Reversed | Control::Doubled => &[],
    };
    let project = Project::new(control);
    let mut trace = Trace {
        simulator: project.start(retained),
        elapsed: 0,
    };
    check(&mut trace);
    drop(trace.simulator.input.take());
    assert!(trace.simulator.child.wait().unwrap().success());
}

fn five_scans(trace: &mut Trace, first_read: u64, nested: [u64; 5]) {
    for (index, (input, totals)) in EDGES.into_iter().enumerate() {
        let seen = if index == 0 { first_read } else { 7 };
        assert_eq!(
            trace.sample(input, index as u64, totals),
            (seen, nested[index])
        );
    }
}

#[test]
fn reversed_call_reads_zero() {
    run(Control::Reversed, |trace| {
        five_scans(trace, 0, [1, 2, 3, 4, 5])
    });
}

#[test]
fn double_nested_call_is_visible_even_with_unchanged_totals() {
    run(Control::Doubled, |trace| {
        five_scans(trace, 7, [2, 4, 6, 8, 10])
    });
}

#[test]
fn restart_distinguishes_count_edge_and_whole_instance_retention() {
    for (control, p1, p2, entries) in [
        (Control::Ordinary, [1, 1, 2], 1, [1, 2, 3]),
        (Control::Retained, [2, 2, 3], 1, [6, 7, 8]),
        (Control::CountOnly, [3, 3, 4], 2, [1, 2, 3]),
        (Control::EdgeOnly, [0, 0, 1], 0, [1, 2, 3]),
    ] {
        run(control, |trace| {
            five_scans(trace, 7, [1, 2, 3, 4, 5]);
            trace.restart();
            for (i, input) in [[true, true], [false, false], [true, false]]
                .into_iter()
                .enumerate()
            {
                assert_eq!(trace.sample(input, i as u64, [p1[i], p2]), (7, entries[i]));
            }
        });
    }
}

#[test]
fn both_outputs_clear_on_restart_after_a_low_sample() {
    run(Control::Ordinary, |trace| {
        five_scans(trace, 7, [1, 2, 3, 4, 5]);
        assert_eq!(trace.sample([false; 2], 5, [2, 1]), (7, 6));
        trace.restart();
        assert_eq!(trace.sample([false; 2], 0, [0; 2]), (7, 1));
    });
}
