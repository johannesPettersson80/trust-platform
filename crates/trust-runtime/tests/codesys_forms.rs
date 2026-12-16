//! CODESYS's language forms that the owner admitted on 11 December 2026, so that existing CODESYS
//! code compiles and runs unchanged: the standard blocks named through the library namespace
//! `Standard` (specification 08 §1), a pointer compared with or assigned `0` and a pointer indexed
//! (specification 02 §4.2), an array's address as a `POINTER TO BYTE` (specification 02 §4.4,
//! docs/IEC_DEVIATIONS.md DEV-039) and the integers as wide as an address (specification 02 §1).
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use trust_runtime::harness::TestHarness;
use trust_runtime::value::{Duration, Value};

/// `Standard.TON` is the standard `TON`, timed as specification 08 §5 times it: the call that samples
/// the starting edge gives `ET` 0 and each later call, here 5 ms on, adds 5 ms (IEC 61131-3 Ed.3
/// Table 46), so `Q` rises on the third call, when `ET` reaches `PT` = 10 ms. Catches a build that
/// refused the qualified name (an unknown type), or one that bound it to a block that does not time.
#[test]
fn standard_ton_times_as_ton_does() {
    let source = r#"
        PROGRAM Main
        VAR
            fbDelay : Standard.TON;
            start : BOOL;
            done : BOOL;
            elapsed : TIME;
        END_VAR
        fbDelay(IN := start, PT := T#10ms);
        done := fbDelay.Q;
        elapsed := fbDelay.ET;
        END_PROGRAM
    "#;
    let mut harness = TestHarness::from_source(source).expect("Standard.TON builds");

    harness.set_input("start", false);
    harness.cycle();
    harness.assert_eq("done", Value::Bool(false));

    // The call that samples the rising edge: ET 0.
    harness.set_input("start", true);
    harness.advance_time(Duration::from_millis(5));
    harness.cycle();
    harness.assert_eq("done", Value::Bool(false));
    harness.assert_eq("elapsed", Value::Time(Duration::ZERO));

    // 5 ms after the edge: ET 5 ms, below PT.
    harness.advance_time(Duration::from_millis(5));
    harness.cycle();
    harness.assert_eq("done", Value::Bool(false));
    harness.assert_eq("elapsed", Value::Time(Duration::from_millis(5)));

    // 10 ms after the edge: ET reaches PT, and Q rises.
    harness.advance_time(Duration::from_millis(5));
    harness.cycle();
    harness.assert_eq("done", Value::Bool(true));
    harness.assert_eq("elapsed", Value::Time(Duration::from_millis(10)));
}

/// Every spelling of the library's name and every block a program may name through it: the counters
/// and the edge detector count and detect as `CTU` and `R_TRIG` do. Catches a name matched by case
/// (`standard`, `STANDARD`), a block missing from the namespace, or an array of the blocks refused.
#[test]
fn standard_namespace_names_counters_and_edges_in_any_case() {
    let source = r#"
        PROGRAM Main
        VAR
            edge : standard.r_trig;
            counter : STANDARD.CTU;
            pulses : ARRAY[0..1] OF Standard.TP;
            level : BOOL;
            count : INT;
        END_VAR
        edge(CLK := level);
        counter(CU := edge.Q, R := FALSE, PV := 10);
        count := counter.CV;
        END_PROGRAM
    "#;
    let mut harness = TestHarness::from_source(source).expect("Standard.* builds");
    // Two rising edges of `level`, so two counts: the counter counts only on a rising edge of CU.
    for value in [false, true, false, true] {
        harness.set_input("level", value);
        harness.cycle();
    }
    harness.assert_eq("count", 2i16);
}
