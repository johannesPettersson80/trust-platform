//! The `TIME`s that a CODESYS program measures count whole milliseconds (specification 02 §1; 07 §9,
//! "Runtime Clock Sources"; 08 §5). The scans run at task times between two milliseconds, given in
//! microseconds, and every expected value is worked out by hand from them.

use super::*;
use trust_runtime::value::Duration;

/// `source` under the rules of `profile`.
fn built(source: &str, profile: ConversionProfile) -> TestHarness {
    let session = CompileSession::from_source(source).with_conversion_profile(profile);
    TestHarness::from_session(session).expect("the program builds")
}

/// One scan of `harness` after `micros` more microseconds.
fn scan_after(harness: &mut TestHarness, micros: i64) {
    harness.advance_time(Duration::from_micros(micros));
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
}

// A traffic light as CODESYS programs write it: green up to T#4999ms, yellow from T#5000ms. The timer
// starts at 0. At 4,999.6 ms its ET is T#4999ms, so the light is still green, and at 5,000.2 ms it is
// T#5000ms. Under the IEC rules ET is 4,999.6 ms and neither lamp is on. Catches an ET between two
// milliseconds, which leaves the light dark for that scan.
#[test]
fn an_et_lies_on_one_side_of_two_neighbouring_milliseconds() {
    let source = "
PROGRAM Main
VAR
    phase : TON;
    green : BOOL;
    yellow : BOOL;
END_VAR
phase(IN := TRUE, PT := T#12s);
green := phase.ET <= T#4999ms;
yellow := phase.ET >= T#5000ms;
END_PROGRAM
";
    let lamps = |profile, micros| {
        let mut harness = built(source, profile);
        scan_after(&mut harness, 0);
        scan_after(&mut harness, micros);
        ["green", "yellow"].map(|lamp| harness.get_output(lamp) == Some(Value::Bool(true)))
    };
    assert_eq!(lamps(ConversionProfile::Codesys, 4_999_600), [true, false]);
    assert_eq!(lamps(ConversionProfile::Codesys, 5_000_200), [false, true]);
    assert_eq!(lamps(ConversionProfile::Iec, 4_999_600), [false, false]);
}

// The timers start at 10.9 ms and are read at 13.2 ms, so 2.3 ms pass. A CODESYS program reads whole
// milliseconds, 10 and 13: each ET is T#3ms, the TON with that PT has reached it, and TIME() is
// T#13ms, as is the AGE of a SERVICE_FRESH whose heartbeat has stood still since its first call at 0.
// TON_LTIME counts nanoseconds there too, and every block under the IEC rules. Catches a block left
// out, an LTIME cut to milliseconds, and the CODESYS rule applied to an IEC program.
#[test]
fn the_timers_and_time_read_whole_milliseconds() {
    let source = "
PROGRAM Main
VAR
    started : BOOL;
    delay : TON;
    hold : TOF;
    pulse : TP;
    long : TON_LTIME;
    silence : SERVICE_FRESH;
    clock : TIME;
    age : TIME;
    reached : BOOL;
    delayEt : TIME;
    holdEt : TIME;
    pulseEt : TIME;
    longEt : LTIME;
END_VAR
delay(IN := started, PT := T#3ms, Q => reached, ET => delayEt);
hold(IN := NOT started, PT := T#1s, ET => holdEt);
pulse(IN := started, PT := T#1s, ET => pulseEt);
long(IN := started, PT := LTIME#1s, ET => longEt);
silence(HEARTBEAT := 0, TIMEOUT := T#1s, AGE => age);
clock := TIME();
started := TRUE;
END_PROGRAM
";
    let exact = Duration::from_micros(2_300);
    for (profile, passed, clock, reached) in [
        (
            ConversionProfile::Codesys,
            Duration::from_millis(3),
            Duration::from_millis(13),
            true,
        ),
        (
            ConversionProfile::Iec,
            exact,
            Duration::from_micros(13_200),
            false,
        ),
    ] {
        let mut harness = built(source, profile);
        scan_after(&mut harness, 0);
        scan_after(&mut harness, 10_900);
        scan_after(&mut harness, 2_300);
        for (name, expected) in [
            ("delayEt", Value::Time(passed)),
            ("holdEt", Value::Time(passed)),
            ("pulseEt", Value::Time(passed)),
            ("longEt", Value::LTime(exact)),
            ("clock", Value::Time(clock)),
            ("age", Value::Time(clock)),
            ("reached", Value::Bool(reached)),
        ] {
            assert_eq!(
                harness.get_output(name),
                Some(expected),
                "{name} under {profile:?}"
            );
        }
    }
}

// A timer that a task runs on its own (IEC 61131-3 Ed.3 §6.8.2) starts at 10.9 ms, when its trigger
// rises, and runs again at 13.2 ms: 13 - 10 = 3 ms. Catches the task's own call of the timer, which
// is built apart from a program's, reading the exact time.
#[test]
fn a_timer_that_a_task_runs_reads_whole_milliseconds() {
    let source = "
PROGRAM Plant
VAR
    delay : TON := (IN := TRUE, PT := T#1s);
END_VAR
END_PROGRAM

CONFIGURATION Cell
RESOURCE Main ON CPU
VAR_GLOBAL
    trigger : BOOL;
END_VAR
TASK OnTrigger (SINGLE := trigger, INTERVAL := T#0ms, PRIORITY := 0);
PROGRAM Line WITH OnTrigger : Plant (delay WITH OnTrigger);
END_RESOURCE
END_CONFIGURATION
";
    let mut harness = built(source, ConversionProfile::Codesys);
    for (micros, trigger) in [(10_900, true), (1_000, false), (1_300, true)] {
        harness
            .runtime_mut()
            .write_variable("trigger", &Value::Bool(trigger))
            .expect("the trigger is a global");
        scan_after(&mut harness, micros);
    }
    assert_eq!(
        harness.runtime().read_variable("Line.delay.ET"),
        Ok(Value::Time(Duration::from_millis(3)))
    );
}
