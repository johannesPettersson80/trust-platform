//! An `ABSTRACT` method has no implementation: the classes and function blocks that derive from its
//! owner implement it (IEC 61131-3 Ed.3 §6.6.5.8.3). Under the IEC rules it need not assign its result
//! (specification 04, rule 2 of section 2), so a program whose abstract methods return values builds,
//! and a call on an instance reaches the implementation of the instance's own class or block
//! (checklist item G464).

use trust_runtime::harness::TestHarness;
use trust_runtime::value::Value;

/// Worked by hand: `Square`'s side is 3.0, so `Area` through a reference to `Shape` is 9.0; `Twice`,
/// which `Shape` implements by calling `Area`, is 18.0; and `Read` through a reference to the abstract
/// block `Meter` is `FlowMeter`'s 42. Catches the program refused with E206 (main before G464), and a
/// call that reaches the abstract method's empty body (0.0, 0.0 and 0).
#[test]
fn an_abstract_methods_result_comes_from_the_derived_implementation() {
    let source = r#"
CLASS ABSTRACT Shape
METHOD PUBLIC ABSTRACT Area : REAL
END_METHOD
METHOD PUBLIC Twice : REAL
Twice := 2.0 * Area();
END_METHOD
END_CLASS

CLASS Square EXTENDS Shape
VAR PUBLIC
    side : REAL := 3.0;
END_VAR
METHOD PUBLIC OVERRIDE Area : REAL
Area := side * side;
END_METHOD
END_CLASS

FUNCTION_BLOCK ABSTRACT Meter
METHOD PUBLIC ABSTRACT Read : INT
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FlowMeter EXTENDS Meter
METHOD PUBLIC OVERRIDE Read : INT
Read := INT#42;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    sq : Square;
    shape : REF_TO Shape;
    flow : FlowMeter;
    meter : REF_TO Meter;
    area : REAL;
    twice : REAL;
    reading : INT;
END_VAR
shape := REF(sq);
area := shape^.Area();
twice := shape^.Twice();
meter := REF(flow);
reading := meter^.Read();
END_PROGRAM
"#;

    let mut harness = TestHarness::from_source(source).unwrap();
    let result = harness.cycle();
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    harness.assert_eq("area", Value::Real(9.0));
    harness.assert_eq("twice", Value::Real(18.0));
    harness.assert_eq("reading", 42i16);
}
