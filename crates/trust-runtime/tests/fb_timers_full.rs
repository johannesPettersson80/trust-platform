//! The tests need the toolchain of specification 44 §4.6 at TRUST_TOOLCHAIN.

use trust_runtime::harness::TestHarness;
use trust_runtime::value::{Duration, Value};

#[test]
fn timer_variants() {
    let source = r#"
        PROGRAM Test
        VAR
            ton : TON;
            tof : TOF;
            tp : TP;
            ton_t : TON_TIME;
            tof_t : TOF_TIME;
            tp_t : TP_TIME;
            ton_l : TON_LTIME;
            tof_l : TOF_LTIME;
            tp_l : TP_LTIME;
            in_ton : BOOL;
            in_tof : BOOL;
            in_tp : BOOL;
            in_ton_l : BOOL;
            in_tof_l : BOOL;
            in_tp_l : BOOL;
            pt : TIME := T#10ms;
            pt_l : LTIME := LTIME#10ms;
            q_ton : BOOL; et_ton : TIME;
            q_tof : BOOL; et_tof : TIME;
            q_tp : BOOL; et_tp : TIME;
            q_ton_t : BOOL; et_ton_t : TIME;
            q_tof_t : BOOL; et_tof_t : TIME;
            q_tp_t : BOOL; et_tp_t : TIME;
            q_ton_l : BOOL; et_ton_l : LTIME;
            q_tof_l : BOOL; et_tof_l : LTIME;
            q_tp_l : BOOL; et_tp_l : LTIME;
        END_VAR
        ton(IN := in_ton, PT := pt, Q => q_ton, ET => et_ton);
        tof(IN := in_tof, PT := pt, Q => q_tof, ET => et_tof);
        tp(IN := in_tp, PT := pt, Q => q_tp, ET => et_tp);
        ton_t(IN := in_ton, PT := pt, Q => q_ton_t, ET => et_ton_t);
        tof_t(IN := in_tof, PT := pt, Q => q_tof_t, ET => et_tof_t);
        tp_t(IN := in_tp, PT := pt, Q => q_tp_t, ET => et_tp_t);
        ton_l(IN := in_ton_l, PT := pt_l, Q => q_ton_l, ET => et_ton_l);
        tof_l(IN := in_tof_l, PT := pt_l, Q => q_tof_l, ET => et_tof_l);
        tp_l(IN := in_tp_l, PT := pt_l, Q => q_tp_l, ET => et_tp_l);
        END_PROGRAM
    "#;

    let mut harness = TestHarness::from_source(source).unwrap();

    harness.set_input("in_ton", false);
    harness.set_input("in_tof", false);
    harness.set_input("in_tp", false);
    harness.set_input("in_ton_l", false);
    harness.set_input("in_tof_l", false);
    harness.set_input("in_tp_l", false);
    harness.cycle();
    harness.assert_eq("q_ton", Value::Bool(false));
    harness.assert_eq("et_ton", Value::Time(Duration::ZERO));
    harness.assert_eq("q_tof", Value::Bool(false));
    harness.assert_eq("et_tof", Value::Time(Duration::ZERO));
    harness.assert_eq("q_tp", Value::Bool(false));
    harness.assert_eq("et_tp", Value::Time(Duration::ZERO));
    harness.assert_eq("q_ton_t", Value::Bool(false));
    harness.assert_eq("et_ton_t", Value::Time(Duration::ZERO));
    harness.assert_eq("q_tof_t", Value::Bool(false));
    harness.assert_eq("et_tof_t", Value::Time(Duration::ZERO));
    harness.assert_eq("q_tp_t", Value::Bool(false));
    harness.assert_eq("et_tp_t", Value::Time(Duration::ZERO));
    harness.assert_eq("q_ton_l", Value::Bool(false));
    harness.assert_eq("et_ton_l", Value::LTime(Duration::ZERO));
    harness.assert_eq("q_tof_l", Value::Bool(false));
    harness.assert_eq("et_tof_l", Value::LTime(Duration::ZERO));
    harness.assert_eq("q_tp_l", Value::Bool(false));
    harness.assert_eq("et_tp_l", Value::LTime(Duration::ZERO));

    harness.set_input("in_ton", true);
    harness.set_input("in_tof", true);
    harness.set_input("in_tp", true);
    harness.set_input("in_ton_l", true);
    harness.set_input("in_tof_l", true);
    harness.set_input("in_tp_l", true);
    // t = 5 ms, the rising edge: the edge call starts TON and TP at ET 0 (specification 08 §5).
    harness.advance_time(Duration::from_millis(5));
    harness.cycle();
    harness.assert_eq("q_ton", Value::Bool(false));
    harness.assert_eq("et_ton", Value::Time(Duration::ZERO));
    harness.assert_eq("q_tof", Value::Bool(true));
    harness.assert_eq("et_tof", Value::Time(Duration::ZERO));
    harness.assert_eq("q_tp", Value::Bool(true));
    harness.assert_eq("et_tp", Value::Time(Duration::ZERO));
    harness.assert_eq("q_ton_t", Value::Bool(false));
    harness.assert_eq("et_ton_t", Value::Time(Duration::ZERO));
    harness.assert_eq("q_tof_t", Value::Bool(true));
    harness.assert_eq("et_tof_t", Value::Time(Duration::ZERO));
    harness.assert_eq("q_tp_t", Value::Bool(true));
    harness.assert_eq("et_tp_t", Value::Time(Duration::ZERO));
    harness.assert_eq("q_ton_l", Value::Bool(false));
    harness.assert_eq("et_ton_l", Value::LTime(Duration::ZERO));
    harness.assert_eq("q_tof_l", Value::Bool(true));
    harness.assert_eq("et_tof_l", Value::LTime(Duration::ZERO));
    harness.assert_eq("q_tp_l", Value::Bool(true));
    harness.assert_eq("et_tp_l", Value::LTime(Duration::ZERO));

    // t = 10 ms, 5 ms since the edge: TON below PT, the TP pulse runs.
    harness.advance_time(Duration::from_millis(5));
    harness.cycle();
    harness.assert_eq("q_ton", Value::Bool(false));
    harness.assert_eq("et_ton", Value::Time(Duration::from_millis(5)));
    harness.assert_eq("q_tof", Value::Bool(true));
    harness.assert_eq("et_tof", Value::Time(Duration::ZERO));
    harness.assert_eq("q_tp", Value::Bool(true));
    harness.assert_eq("et_tp", Value::Time(Duration::from_millis(5)));
    harness.assert_eq("q_ton_t", Value::Bool(false));
    harness.assert_eq("et_ton_t", Value::Time(Duration::from_millis(5)));
    harness.assert_eq("q_tof_t", Value::Bool(true));
    harness.assert_eq("et_tof_t", Value::Time(Duration::ZERO));
    harness.assert_eq("q_tp_t", Value::Bool(true));
    harness.assert_eq("et_tp_t", Value::Time(Duration::from_millis(5)));
    harness.assert_eq("q_ton_l", Value::Bool(false));
    harness.assert_eq("et_ton_l", Value::LTime(Duration::from_millis(5)));
    harness.assert_eq("q_tof_l", Value::Bool(true));
    harness.assert_eq("et_tof_l", Value::LTime(Duration::ZERO));
    harness.assert_eq("q_tp_l", Value::Bool(true));
    harness.assert_eq("et_tp_l", Value::LTime(Duration::from_millis(5)));

    harness.set_input("in_ton", false);
    harness.set_input("in_tof", false);
    harness.set_input("in_tp", false);
    harness.set_input("in_ton_l", false);
    harness.set_input("in_tof_l", false);
    harness.set_input("in_tp_l", false);
    // t = 15 ms, the falling edge: TON resets, the TOF delay starts at ET 0, and the TP pulse ends
    // on this call, 10 ms after its edge, keeping ET at PT.
    harness.advance_time(Duration::from_millis(5));
    harness.cycle();
    harness.assert_eq("q_ton", Value::Bool(false));
    harness.assert_eq("et_ton", Value::Time(Duration::ZERO));
    harness.assert_eq("q_tof", Value::Bool(true));
    harness.assert_eq("et_tof", Value::Time(Duration::ZERO));
    harness.assert_eq("q_tp", Value::Bool(false));
    harness.assert_eq("et_tp", Value::Time(Duration::from_millis(10)));
    harness.assert_eq("q_ton_l", Value::Bool(false));
    harness.assert_eq("et_ton_l", Value::LTime(Duration::ZERO));
    harness.assert_eq("q_tof_l", Value::Bool(true));
    harness.assert_eq("et_tof_l", Value::LTime(Duration::ZERO));
    harness.assert_eq("q_tp_l", Value::Bool(false));
    harness.assert_eq("et_tp_l", Value::LTime(Duration::from_millis(10)));

    // t = 20 ms, 5 ms into the TOF delay.
    harness.advance_time(Duration::from_millis(5));
    harness.cycle();
    harness.assert_eq("q_tof", Value::Bool(true));
    harness.assert_eq("et_tof", Value::Time(Duration::from_millis(5)));
    harness.assert_eq("q_tof_l", Value::Bool(true));
    harness.assert_eq("et_tof_l", Value::LTime(Duration::from_millis(5)));

    // t = 25 ms, the TOF delay expires with ET at PT.
    harness.advance_time(Duration::from_millis(5));
    harness.cycle();
    harness.assert_eq("q_tof", Value::Bool(false));
    harness.assert_eq("et_tof", Value::Time(Duration::from_millis(10)));
    harness.assert_eq("q_tof_l", Value::Bool(false));
    harness.assert_eq("et_tof_l", Value::LTime(Duration::from_millis(10)));

    // t = 30 ms: the TOF's ET holds at PT, and a new TP edge starts a pulse at ET 0.
    harness.set_input("in_tp", true);
    harness.set_input("in_tp_l", true);
    harness.advance_time(Duration::from_millis(5));
    harness.cycle();
    harness.assert_eq("q_tof", Value::Bool(false));
    harness.assert_eq("et_tof", Value::Time(Duration::from_millis(10)));
    harness.assert_eq("q_tp", Value::Bool(true));
    harness.assert_eq("et_tp", Value::Time(Duration::ZERO));
    harness.assert_eq("q_tp_l", Value::Bool(true));
    harness.assert_eq("et_tp_l", Value::LTime(Duration::ZERO));
}

/// Specification 08, "Timer Variants": each explicit timer declares its `PT` and `ET` in the family that it
/// names, which the tools read and write (checklist G875). Worked by hand: a preset of 10 ms reads as a `TIME`
/// in `TON`, `TOF`, `TP` and their `_TIME` names, and as an `LTIME` in the `_LTIME` ones, and so does the
/// elapsed time, which is 0 while `IN` is FALSE. Catches the long timers' members given as `TIME`s.
#[test]
fn a_timers_preset_and_elapsed_time_have_the_type_that_it_names() {
    let mut harness = TestHarness::from_source(
        "
        PROGRAM Test
        VAR
            ton : TON; tof : TOF; tp : TP;
            ton_t : TON_TIME; tof_t : TOF_TIME; tp_t : TP_TIME;
            ton_l : TON_LTIME; tof_l : TOF_LTIME; tp_l : TP_LTIME;
        END_VAR
        ton(IN := FALSE, PT := T#10ms);
        tof(IN := FALSE, PT := T#10ms);
        tp(IN := FALSE, PT := T#10ms);
        ton_t(IN := FALSE, PT := T#10ms);
        tof_t(IN := FALSE, PT := T#10ms);
        tp_t(IN := FALSE, PT := T#10ms);
        ton_l(IN := FALSE, PT := LTIME#10ms);
        tof_l(IN := FALSE, PT := LTIME#10ms);
        tp_l(IN := FALSE, PT := LTIME#10ms);
        END_PROGRAM
        ",
    )
    .expect("the program builds");
    harness.cycle();
    let ms = Duration::from_millis;
    for timer in ["ton", "tof", "tp", "ton_t", "tof_t", "tp_t"] {
        harness.assert_eq(&format!("{timer}.PT"), Value::Time(ms(10)));
        harness.assert_eq(&format!("{timer}.ET"), Value::Time(ms(0)));
    }
    for timer in ["ton_l", "tof_l", "tp_l"] {
        harness.assert_eq(&format!("{timer}.PT"), Value::LTime(ms(10)));
        harness.assert_eq(&format!("{timer}.ET"), Value::LTime(ms(0)));
    }
}
