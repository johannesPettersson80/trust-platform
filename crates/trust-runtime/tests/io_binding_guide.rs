//! The examples of the I/O binding guide (`docs/guides/PLC_IO_BINDING_GUIDE.md`, "Addressing Basics") that a
//! reader can take as they stand: each compiles, runs, and leaves at its addresses what the guide says
//! (specification 03 §5).
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use trust_runtime::harness::TestHarness;
use trust_runtime::value::{Duration, Value};

const GUIDE: &str = include_str!("../../../docs/guides/PLC_IO_BINDING_GUIDE.md");

/// The guide's example under the heading `heading` after one scan.
fn example_after_a_scan(heading: &str) -> TestHarness {
    let section = GUIDE.split(heading).nth(1).expect("the guide's section");
    let example = section
        .split("```iecst")
        .nth(1)
        .and_then(|rest| rest.split("```").next())
        .expect("the section's example");
    let mut harness = TestHarness::from_source(example)
        .unwrap_or_else(|error| panic!("the example compiles: {error}\n{example}"));
    harness.advance_time(Duration::from_millis(10));
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    harness
}

/// The guide's comments: `Fault` is TRUE after 16#0009, and its FALSE leaves 16#0001 at `%QW4`. Catches an example
/// that no longer says what the program does.
#[test]
fn the_example_of_a_shared_address_does_what_the_guide_says() {
    let harness = example_after_a_scan("### Variables that share an address");
    harness.assert_eq("FaultSeen", Value::Bool(true));
    let status = harness.get_direct_output("%QW4").expect("the output word");
    assert_eq!(status, Value::Word(0x0001));
}

/// The second lamp alone is commanded on, and `VAR_CONFIG` puts it at `%QX0.2`. Catches an entry that the build
/// refuses, and two instances at one address.
#[test]
fn the_example_of_an_address_for_each_instance_does_what_the_guide_says() {
    let harness = example_after_a_scan("### Addresses in function blocks");
    let lit = |address: &str| harness.get_direct_output(address).expect("the output");
    assert_eq!(lit("%QX0.1"), Value::Bool(false));
    assert_eq!(lit("%QX0.2"), Value::Bool(true));
}
