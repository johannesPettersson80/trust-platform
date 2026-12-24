//! VAR_STAT of functions and methods: kept from call to call, per instance for a method; the calls'
//! results show it.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use trust_runtime::harness::TestHarness;
use trust_runtime::value::Value;
use trust_runtime::RestartMode;

#[test]
fn function_var_stat_persists_across_calls() {
    let source = r#"
FUNCTION Counter : INT
VAR_STAT
Count : INT := 0;
END_VAR
Count := Count + INT#1;
Counter := Count;
END_FUNCTION

PROGRAM Main
VAR
    first : INT;
    second : INT;
    third : INT;
END_VAR
first := Counter();
second := Counter();
third := Counter();
END_PROGRAM
"#;

    let mut harness = TestHarness::from_source(source).unwrap();
    let result = harness.cycle();
    assert!(result.errors.is_empty(), "{:?}", result.errors);

    assert_eq!(harness.get_output("first"), Some(Value::Int(1)));
    assert_eq!(harness.get_output("second"), Some(Value::Int(2)));
    assert_eq!(harness.get_output("third"), Some(Value::Int(3)));
}

#[test]
fn method_var_stat_is_isolated_per_instance() {
    let source = r#"
CLASS Accumulator
METHOD PUBLIC Next : INT
VAR_STAT
Count : INT := 0;
END_VAR
Count := Count + INT#1;
Next := Count;
END_METHOD
END_CLASS

PROGRAM Main
VAR
    a : Accumulator;
    b : Accumulator;
    a_first : INT;
    a_second : INT;
    b_first : INT;
END_VAR
a_first := a.Next();
a_second := a.Next();
b_first := b.Next();
END_PROGRAM
"#;

    let mut harness = TestHarness::from_source(source).unwrap();
    let result = harness.cycle();
    assert!(result.errors.is_empty(), "{:?}", result.errors);

    assert_eq!(harness.get_output("a_first"), Some(Value::Int(1)));
    assert_eq!(harness.get_output("a_second"), Some(Value::Int(2)));
    assert_eq!(harness.get_output("b_first"), Some(Value::Int(1)));
}

// Specifications 11 §6.7 and 44 §5.7. Losing the converted count at the warm restart gives 8.
// The retained class keeps its tens digit, but NON_RETAIN starts the units digit again.
#[test]
fn a_warm_restart_keeps_retained_method_statics_after_an_online_change() {
    use trust_runtime_core::native::image::RetainRecord;

    let source = "
FUNCTION_BLOCK Machine
METHOD PUBLIC Next : DINT
VAR_STAT RETAIN
    Count : INT := 40;
END_VAR
Count := Count + 1;
Next := Count;
END_METHOD
END_FUNCTION_BLOCK

CLASS History
METHOD PUBLIC Next : INT
VAR_STAT
    Lifetime : INT;
END_VAR
VAR_STAT NON_RETAIN
    Session : INT;
END_VAR
Lifetime := Lifetime + 1;
Session := Session + 1;
Next := 10 * Lifetime + Session;
END_METHOD
END_CLASS

PROGRAM Main
VAR
    Press : Machine;
    Parts : DINT;
    Seen : INT;
END_VAR
Parts := Press.Next();
Seen := RecordScan();
METHOD RecordScan : INT
VAR_STAT RETAIN
    Logbook : History;
END_VAR
RecordScan := Logbook.Next();
END_METHOD
END_PROGRAM
";
    let mut harness = TestHarness::from_source(source).expect("build the counters");
    let scan = |harness: &mut TestHarness, parts, seen| {
        let cycle = harness.cycle();
        assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
        assert_eq!(harness.get_output("Parts"), Some(Value::DInt(parts)));
        assert_eq!(harness.get_output("Seen"), Some(Value::Int(seen)));
    };
    scan(&mut harness, 41, 11);
    scan(&mut harness, 42, 22);
    harness
        .reload_source(&source.replace("INT := 40", "DINT := 7"))
        .expect("widen Count");
    harness.runtime().with_program_view(|program| {
        let image = program.program_image();
        let retained = image.table::<RetainRecord>().expect("the retain map");
        let keys: Vec<_> = retained
            .iter()
            .map(|record| image.string(record.key).expect("a checkpoint key"))
            .collect();
        assert_eq!(
            keys,
            [
                "@program-instance/Main/Press/__STAT::Machine::Next::Count",
                "@program-instance/Main/__STAT::Main::RecordScan::Logbook/__STAT::History::Next::Lifetime",
            ]
        );
    });
    harness.restart(RestartMode::Warm).expect("warm restart");
    scan(&mut harness, 43, 31);
    harness.restart(RestartMode::Cold).expect("cold restart");
    scan(&mut harness, 8, 11);
}
