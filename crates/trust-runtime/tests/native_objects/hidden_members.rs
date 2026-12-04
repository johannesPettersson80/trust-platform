//! A derived class's variable named like a base's `PRIVATE` one (IEC 61131-3 Ed.3 §6.6.5.5.5 item 1;
//! specification 09 §5.1) is a variable of its own: the derived class's methods and its clients name
//! it, and only the base's own methods name the base's (specification 09 §5.4; specification 44
//! §6.4, the nearest declaration).

use trust_runtime::native::NoHooks;
use trust_runtime::value::{Duration, Value};

/// `Base` keeps a `PRIVATE` `x`; `Derived` declares an `x` of its own, and `Further` extends
/// `Derived` without one.
const HIDDEN: &str = "
CLASS Base
VAR PRIVATE
    x : INT := 1;
END_VAR
METHOD PUBLIC BaseX : INT
    BaseX := x;
END_METHOD
METHOD PUBLIC BumpBase
    x := x + 10;
END_METHOD
END_CLASS

CLASS Derived EXTENDS Base
VAR PUBLIC
    x : INT := 100;
END_VAR
METHOD PUBLIC OwnX : INT
    OwnX := x;
END_METHOD
METHOD PUBLIC BumpOwn
    x := x + 1000;
END_METHOD
END_CLASS

CLASS Further EXTENDS Derived
METHOD PUBLIC Read : INT
    Read := x;
END_METHOD
END_CLASS

PROGRAM Main
VAR
    d : Derived;
    f : Further;
    baseX : INT;
    ownX : INT;
    clientX : INT;
    furtherX : INT;
    furtherBaseX : INT;
END_VAR
d.BumpBase();
d.BumpOwn();
d.x := d.x + 5;
baseX := d.BaseX();
ownX := d.OwnX();
clientX := d.x;
f.BumpBase();
f.x := 7;
furtherX := f.Read();
furtherBaseX := f.BaseX();
END_PROGRAM
";

/// Worked by hand for one scan: `Base`'s `x` starts at 1 and `BumpBase` makes it 11; `Derived`'s
/// starts at 100, `BumpOwn` adds 1000 and the client's `d.x := d.x + 5` adds 5, so 1105, which
/// `OwnX` and `d.x` read, while `BaseX` reads 11. For `f`, `x` names `Derived`'s, the nearest, in
/// `Further`'s method and through the instance: 7, while `Base`'s is 11. Catches a name bound to
/// the first declaration of the flattened member list, the base's: every read gives 1016 for `d`
/// and `BaseX` gives 7 for `f`.
#[test]
fn a_derived_variable_named_like_a_base_private_one_is_its_own() {
    let mut program = super::program(HIDDEN);
    program
        .scan(Duration::from_millis(10), &mut NoHooks)
        .expect("the scan runs");
    for (variable, expected) in [
        ("MAIN.BASEX", 11),
        ("MAIN.OWNX", 1105),
        ("MAIN.CLIENTX", 1105),
        ("MAIN.FURTHERX", 7),
        ("MAIN.FURTHERBASEX", 11),
    ] {
        assert_eq!(
            program.value(variable),
            Some(Value::Int(expected)),
            "{variable}"
        );
    }
}
