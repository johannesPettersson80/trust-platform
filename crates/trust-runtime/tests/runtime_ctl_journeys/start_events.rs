//! What a program's start records is in the event store and in the log, as what its scans record is
//! (specification 11, the event store).

use super::{parts_when, stop};
use crate::runtime_process::{ExampleRuntime, WAIT};

/// Specification 11 §6.7 and specification 44 §11: a warm start that finds a saved value of a
/// retained variable that the program no longer declares drops it and reports it by its key, as
/// `retain_orphan_dropped`. The example counts parts in `TotalParts` of the program `Main`, which a
/// stop saves; the next program declares `AllParts` in its place. Catches a start whose events stay
/// in the debug control's buffer, so that neither the event store nor the log says which value was
/// lost.
#[test]
fn a_warm_start_reports_the_retained_value_that_it_drops() {
    let mut runtime = ExampleRuntime::new("retain_counter").start();
    parts_when(&runtime, "a run", |(total, _)| total >= 1);
    stop(&mut runtime);
    runtime.edit_source("src/Main.st", "TotalParts", "AllParts");
    runtime.build();

    runtime.start_again(&["--restart", "warm"]);

    let key = "@program/Main/TotalParts";
    runtime.wait_until(WAIT, "the dropped value in the event store", || {
        let result = runtime.ctl_result(&["events", "--limit", "1000"]);
        let events = result["events"].as_array().expect("the events");
        events
            .iter()
            .any(|event| event["type"] == "retain_orphan_dropped" && event["name"] == key)
    });
    assert!(
        runtime
            .logged_events()
            .iter()
            .any(|line| line["event"] == "runtime_retain_orphan_dropped"
                && line["data"]["name"] == key),
        "the dropped value in the log:\n{}",
        runtime.diagnostics()
    );
}
