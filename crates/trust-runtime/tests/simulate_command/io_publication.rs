use super::{json, project_with, Simulator};

/// Specification 11 §6.8.1. The first cycle is scan 0. Read without a
/// wall-clock delay after one and several cycles. A delayed handoff can
/// otherwise return a previous input, even when the program saw the new one.
#[test]
fn advance_publishes_the_last_completed_io_before_answering() {
    let project = project_with(
        "PROGRAM Main
VAR
    pulse AT %IX0.0 : BOOL;
    lamp AT %QX0.0 : BOOL;
END_VAR
lamp := NOT pulse;
END_PROGRAM",
    );
    let mut simulator = Simulator::start(&project);
    let mut completed = 0;
    for step in 0..128 {
        let id = step * 3 + 1;
        let high = step % 2 == 1;
        let cycles = if high { 1 } else { 4 };
        simulator.request(
            id,
            "io.write",
            json!({"address": "%IX0.0", "value": if high { "TRUE" } else { "FALSE" }}),
        );
        let advanced = simulator.advance(id + 1, cycles);
        assert_eq!(advanced["cycles"], cycles);
        completed += cycles;
        let answer = simulator.request(id + 2, "io.read", json!({}));
        let snapshot = &answer["snapshot"];
        assert_eq!(snapshot["scan"], completed - 1, "step {step}: {answer}");
        assert_eq!(snapshot["inputs"][0]["value"], format!("Bool({high})"));
        assert_eq!(snapshot["outputs"][0]["value"], format!("Bool({})", !high));
    }
}
