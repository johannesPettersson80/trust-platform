//! Which accessor a property's use reaches in a compiled program (specification 04, "truST
//! PROPERTY access extension"; specification 44 §6.4): a write-only property's `SET` uses the value
//! written, and a block that declares a base's property again with one accessor keeps the other.

use trust_runtime::native::NoHooks;
use trust_runtime::value::{Duration, Value};

use super::program;

/// `Valve.Trim` has only a `SET`, which limits the value written to 0..100. `Limited` declares
/// `Controller.Kp` again with only a `SET`, which limits to 0..10, and keeps the base's `GET`;
/// `Scaled` declares it again with only a `GET`, a hundred times the gain, and keeps the base's
/// `SET`.
const ACCESSORS: &str = "
FUNCTION_BLOCK Valve
VAR
    stored : REAL;
END_VAR
PUBLIC PROPERTY Trim : REAL
SET
    stored := LIMIT(0.0, Trim, 100.0);
END_SET
END_PROPERTY
END_FUNCTION_BLOCK

FUNCTION_BLOCK Controller
VAR
    _kp : REAL := 1.0;
END_VAR
PUBLIC PROPERTY Kp : REAL
GET
    Kp := _kp;
END_GET
SET
    _kp := Kp;
END_SET
END_PROPERTY
END_FUNCTION_BLOCK

FUNCTION_BLOCK Limited EXTENDS Controller
PUBLIC PROPERTY Kp : REAL
SET
    _kp := LIMIT(0.0, Kp, 10.0);
END_SET
END_PROPERTY
END_FUNCTION_BLOCK

FUNCTION_BLOCK Scaled EXTENDS Controller
PUBLIC PROPERTY Kp : REAL
GET
    Kp := 100.0 * _kp;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    V : Valve;
    L : Limited;
    S : Scaled;
    LimitedGain : REAL;
    ScaledGain : REAL;
END_VAR
V.Trim := 150.0;
L.Kp := 25.0;
LimitedGain := L.Kp;
S.Kp := 0.5;
ScaledGain := S.Kp;
END_PROGRAM
";

/// Worked by hand: writing 150 to `V.Trim` stores `LIMIT(0, 150, 100)`, 100. Writing 25 to `L.Kp`
/// runs `Limited`'s `SET`, which stores 10, and reading `L.Kp` runs `Controller`'s `GET`, 10.
/// Writing 0.5 to `S.Kp` runs `Controller`'s `SET`, which stores 0.5, and reading it runs `Scaled`'s
/// `GET`, 50. Wrong behaviour caught: the program refused (a write-only property unable to use its
/// input, or a declaration that hides the inherited accessor); `Trim` in its `SET` read as anything
/// but the value written (`stored` 0); the base's `SET` run for `L` (25 and 25); the write to `S`
/// lost (`_kp` 1 and `ScaledGain` 100).
#[test]
fn a_property_use_reaches_the_nearest_accessor_and_a_set_uses_the_value_written() {
    let mut program = program(ACCESSORS);
    program
        .scan(Duration::from_millis(10), &mut NoHooks)
        .expect("the scan runs");
    for (variable, expected) in [
        ("MAIN.V.STORED", Value::Real(100.0)),
        ("MAIN.L._KP", Value::Real(10.0)),
        ("MAIN.LIMITEDGAIN", Value::Real(10.0)),
        ("MAIN.S._KP", Value::Real(0.5)),
        ("MAIN.SCALEDGAIN", Value::Real(50.0)),
    ] {
        assert_eq!(program.value(variable), Some(expected), "{variable}");
    }
}
