//! Native tests of the hand-over: a request that leaves gives a later answer back to its job. Each
//! expected value is the literal that the test hands over.

use std::time::Duration;

use super::Handoff;

#[test]
fn a_wait_that_runs_out_gives_the_later_answer_back_to_the_job() {
    // Design §1.5: an action whose request left without its answer delivers that answer in a later view, so the
    // hand-over gives it back to the job. A wrong implementation keeps it in the hand-over, where nobody takes it.
    let handoff = Handoff::open();
    assert_eq!(
        handoff.wait(Duration::from_millis(1)),
        None,
        "nothing has answered yet"
    );
    assert_eq!(handoff.finish(7), Err(7), "the answer goes back to the job");
}
