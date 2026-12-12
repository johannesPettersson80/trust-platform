//! An online change of a program whose function block takes an open array as an in-out
//! (specification 44 §5.8, §7.3 and §12.2): the block's reference to the array takes 16 + 16 ×
//! rank bytes, the change carries the block's other members by name, and the next call binds the
//! in-out again. In a module of its own beside the carry's tests.

use super::*;

/// A block that adds up the open array it is given, and the program that calls it with `data`
/// every scan.
const SUMMING: &str = "
FUNCTION_BLOCK Summer
VAR_IN_OUT
    values : ARRAY[*] OF INT;
END_VAR
VAR_OUTPUT
    total : INT;
    calls : INT;
END_VAR
calls := calls + 1;
total := values[1] + values[2] + values[3];
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    s : Summer;
    data : ARRAY[1..3] OF INT := [1, 2, 3];
END_VAR
s(values := data);
END_PROGRAM
";

/// Specification 44 §5.8 and §12.2, worked by hand: two scans leave `s.calls` 2 and `s.total` 6
/// (1 + 2 + 3). A changed program with one more variable takes them by name, `s.calls` 2, and its
/// first scan, whose call binds `values` to the carried `data`, counts on to 3 with `s.total` 6.
/// Catches a change refused as a damaged type table because the block's reference to its open
/// array takes 32 bytes, not 16, and a change that loses the block's members past that reference.
#[test]
fn an_online_change_keeps_a_block_whose_in_out_is_an_open_array() {
    let mut running = program(SUMMING, "change-open-running");
    running.cold_start(Duration::ZERO).expect("the cold start");
    for scan in 0..2 {
        running
            .scan(
                Duration::from_millis(10 * scan),
                &mut trust_runtime::native::NoHooks,
            )
            .expect("the scan runs");
    }
    assert_eq!(running.value("MAIN.S.CALLS"), Some(Value::Int(2)));
    assert_eq!(running.value("MAIN.S.TOTAL"), Some(Value::Int(6)));

    let changed_source = SUMMING.replace(
        "    data : ARRAY[1..3] OF INT := [1, 2, 3];",
        "    data : ARRAY[1..3] OF INT := [1, 2, 3];\n    added : INT;",
    );
    let mut changed = program(&changed_source, "change-open-new");
    changed
        .change_from(&mut running, Duration::from_millis(20))
        .expect("the change applies");
    assert_eq!(changed.value("MAIN.S.CALLS"), Some(Value::Int(2)));

    changed
        .scan(
            Duration::from_millis(30),
            &mut trust_runtime::native::NoHooks,
        )
        .expect("the changed program runs");
    assert_eq!(changed.value("MAIN.S.CALLS"), Some(Value::Int(3)));
    assert_eq!(changed.value("MAIN.S.TOTAL"), Some(Value::Int(6)));
}
