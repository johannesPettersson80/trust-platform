//! Specification 44 §5.8 and specification 11 (`eval`): a property whose GET only returns one of its
//! block's variables is a name that reads and writes that variable, as CODESYS monitors such a
//! property (the CODESYS toolkit's B3: `ctl eval TankInst.fbPI.Kp` answered "unknown identifier"
//! while the backing field `_rKp` worked). Every expected value is worked out by hand from the program.
use trust_runtime::harness::{CompileSession, SourceFile, TestHarness};
use trust_runtime::value::{Duration, Value};
use trust_runtime::CompiledRuntime;
use trust_runtime_core::native::reflect::{resolve_for_write, PathError};

/// `Kp` reads and writes `_rKp`; `Ki` only reads `_rKi`, as it has no SET; `Gain`'s GET computes, so
/// it is no name.
const PROGRAM: &str = r"
FUNCTION_BLOCK FB_PI
VAR
    _rKp : REAL := 2.5;
    _rKi : REAL := 0.5;
    _rGain : REAL := 4.0;
    Scans : INT := 0;
END_VAR
Scans := Scans + 1;
PUBLIC PROPERTY Kp : REAL
GET
    Kp := _rKp;
END_GET
SET
    _rKp := Kp;
END_SET
END_PROPERTY
PUBLIC PROPERTY Ki : REAL
GET
    Ki := _rKi;
END_GET
END_PROPERTY
PUBLIC PROPERTY Gain : REAL
GET
    Gain := _rGain * 2.0;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    fbPI : FB_PI;
END_VAR
fbPI();
END_PROGRAM

CONFIGURATION Plant
RESOURCE Res ON PLC
    TASK Cycle (INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM TankInst WITH Cycle : Main;
END_RESOURCE
END_CONFIGURATION
";

/// `FB_PID` extends `FB_PI`: it inherits `Kp`, adds `Kd`, which only reads `_rKd`, and declares `Ki`
/// again with a GET that computes.
const DERIVED: &str = r"
FUNCTION_BLOCK FB_PI
VAR
    _rKp : REAL := 2.5;
    _rKi : REAL := 0.5;
END_VAR
PUBLIC PROPERTY Kp : REAL
GET
    Kp := _rKp;
END_GET
SET
    _rKp := Kp;
END_SET
END_PROPERTY
PUBLIC PROPERTY Ki : REAL
GET
    Ki := _rKi;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_PID EXTENDS FB_PI
VAR
    _rKd : REAL := 0.25;
END_VAR
PUBLIC PROPERTY Kd : REAL
GET
    Kd := _rKd;
END_GET
END_PROPERTY
PUBLIC PROPERTY Ki : REAL
GET
    Ki := _rKi * 2.0;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_PIDF EXTENDS FB_PID
PUBLIC PROPERTY Kp : REAL
SET
    _rKp := 10.0;
END_SET
END_PROPERTY
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    fbPID : FB_PID;
    fbClamped : FB_PIDF;
END_VAR
fbPID();
fbClamped.Kp := 20.0;
fbClamped();
END_PROGRAM

CONFIGURATION Plant
RESOURCE Res ON PLC
    TASK Cycle (INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM Loop WITH Cycle : Main;
END_RESOURCE
END_CONFIGURATION
";

/// `Base` keeps a `PRIVATE` `x` that its `BaseX` returns; `Derived` declares an `x` of its own, as
/// IEC 61131-3 Ed.3 §6.6.5.5.5 item 1 allows a derived class to, which its `OwnX` returns. A
/// function block may not (§6.6.7.2.9 item 3), so these are classes.
const HIDDEN: &str = r"
CLASS Base
VAR PRIVATE
    x : INT := 1;
END_VAR
PUBLIC PROPERTY BaseX : INT
GET
    BaseX := x;
END_GET
END_PROPERTY
END_CLASS

CLASS Derived EXTENDS Base
VAR
    x : INT := 100;
END_VAR
PUBLIC PROPERTY OwnX : INT
GET
    OwnX := x;
END_GET
END_PROPERTY
END_CLASS

PROGRAM Main
VAR
    d : Derived;
    scans : INT;
END_VAR
scans := scans + 1;
END_PROGRAM

CONFIGURATION Plant
RESOURCE Res ON PLC
    TASK Cycle (INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM Loop WITH Cycle : Main;
END_RESOURCE
END_CONFIGURATION
";

fn runtime(source: &str) -> CompiledRuntime {
    TestHarness::from_session(CompileSession::from_sources(vec![SourceFile::with_path(
        "src/Main.st",
        source,
    )]))
    .unwrap_or_else(|error| panic!("the program compiles: {error}"))
    .into_runtime()
}

fn cycle(runtime: &mut CompiledRuntime) {
    let now = runtime.current_time();
    runtime.set_current_time(Duration::from_nanos(
        now.as_nanos()
            .saturating_add(Duration::from_millis(100).as_nanos()),
    ));
    runtime.execute_cycle().expect("the cycle runs");
}

/// The value at `path`, as a name read finds it; `None` for a path that names nothing.
fn value(runtime: &mut CompiledRuntime, path: &str) -> Option<Value> {
    runtime.with_program(|program| program.value(path))
}

/// Worked from the program: `Kp` reads `_rKp`'s 2.5 and `Ki` reads `_rKi`'s 0.5; `Gain` is no name.
/// Writing 3.0 to `Kp` writes `_rKp`, which `Kp` then reads; `Ki`, without a SET, is constant to a
/// write. The block's own variable counts on (`Scans` 2 after two scans), so its layout is as before.
/// Wrong behaviour caught: "unknown identifier" for a property that only returns its field, a write
/// that bypasses a property without a SET, and a property whose GET computes read as if it did not.
#[test]
fn a_property_that_returns_a_field_reads_and_writes_that_field() {
    let mut runtime = runtime(PROGRAM);
    cycle(&mut runtime);
    assert_eq!(
        value(&mut runtime, "TankInst.fbPI.Kp"),
        Some(Value::Real(2.5))
    );
    assert_eq!(
        value(&mut runtime, "TankInst.fbPI.Ki"),
        Some(Value::Real(0.5))
    );
    assert_eq!(value(&mut runtime, "TankInst.fbPI.Gain"), None);

    runtime
        .with_program(|program| {
            let at = program.locate("TankInst.fbPI.Kp").expect("Kp is a name");
            program.write_at(&at, &Value::Real(3.0))
        })
        .expect("Kp's SET only assigns _rKp, so the write writes it");
    assert_eq!(
        value(&mut runtime, "TankInst.fbPI._rKp"),
        Some(Value::Real(3.0))
    );
    assert_eq!(
        value(&mut runtime, "TankInst.fbPI.Kp"),
        Some(Value::Real(3.0))
    );

    let read_only = runtime.with_program(|program| {
        resolve_for_write(&program.program_image(), "TankInst.fbPI.Ki", &|_| None)
    });
    assert!(
        matches!(read_only, Err(PathError::Constant(_))),
        "{read_only:?}"
    );

    cycle(&mut runtime);
    assert_eq!(
        value(&mut runtime, "TankInst.fbPI.Scans"),
        Some(Value::Int(2))
    );
}

/// Specification 44 §5.8: a block's properties include those it inherits, so an instance of
/// `FB_PID` reads `FB_PI`'s `Kp` as `_rKp`'s 2.5 and writes 4.0 to it through `Kp`; its own `Kd`
/// reads `_rKd`'s 0.25; and its own `Ki`, whose GET computes, hides `FB_PI`'s alias, so `Ki` is no
/// name. Wrong behaviour caught: "unknown identifier" for an inherited property (before G404),
/// and the base's alias read where the block's own GET computes (0.5 instead of no name).
#[test]
fn a_derived_block_reads_and_writes_the_properties_it_inherits() {
    let mut runtime = runtime(DERIVED);
    cycle(&mut runtime);
    assert_eq!(value(&mut runtime, "Loop.fbPID.Kp"), Some(Value::Real(2.5)));
    assert_eq!(
        value(&mut runtime, "Loop.fbPID.Kd"),
        Some(Value::Real(0.25))
    );
    assert_eq!(value(&mut runtime, "Loop.fbPID.Ki"), None);

    runtime
        .with_program(|program| {
            let at = program.locate("Loop.fbPID.Kp").expect("Kp is a name");
            program.write_at(&at, &Value::Real(4.0))
        })
        .expect("the inherited Kp's SET only assigns _rKp, so the write writes it");
    assert_eq!(
        value(&mut runtime, "Loop.fbPID._rKp"),
        Some(Value::Real(4.0))
    );
}

/// Specification 44 §5.8 and specification 39 §7 item 2: a call of a property's SET reaches the
/// nearest block that declares it. `FB_PIDF` declares only `Kp`'s SET again, which stores 10.0 in
/// `_rKp` whatever is written, so the program's `fbClamped.Kp := 20.0` stores 10.0, which `Kp`
/// reads through `FB_PI`'s GET; and a write of `Kp` from outside, which would store into `_rKp`
/// past that SET, is refused as a constant's. Wrong behaviour caught: a write from the HMI or `ctl` storing 20.0
/// into `_rKp` around the derived block's SET, as the base's alias allowed before.
#[test]
fn a_set_that_a_derived_block_declares_again_is_never_written_around() {
    let mut runtime = runtime(DERIVED);
    cycle(&mut runtime);
    assert_eq!(
        value(&mut runtime, "Loop.fbClamped.Kp"),
        Some(Value::Real(10.0))
    );
    let refused = runtime.with_program(|program| {
        resolve_for_write(&program.program_image(), "Loop.fbClamped.Kp", &|_| None)
    });
    assert!(
        matches!(refused, Err(PathError::Constant(_))),
        "{refused:?}"
    );
    assert_eq!(
        value(&mut runtime, "Loop.fbClamped._rKp"),
        Some(Value::Real(10.0))
    );
}

/// Specification 44 §5.8 and §6.4: an alias is the variable that its property's GET returns, as the
/// GET's own class names it. `Base`'s `BaseX` names `Base`'s `x`, so an instance of `Derived` reads
/// its starting value 1 through `BaseX`, while `Derived`'s own `OwnX` names `Derived`'s `x`, 100.
/// Wrong behaviour caught: the inherited alias bound to the derived class's `x`, the nearest member
/// as the instance's type sees it (100 for `BaseX`), and the class's own alias bound to the base's
/// `x`, the first member of the flattened list (1 for `OwnX`).
#[test]
fn an_inherited_property_reads_the_variable_its_own_class_names() {
    let mut runtime = runtime(HIDDEN);
    cycle(&mut runtime);
    assert_eq!(value(&mut runtime, "Loop.d.BaseX"), Some(Value::Int(1)));
    assert_eq!(value(&mut runtime, "Loop.d.OwnX"), Some(Value::Int(100)));
}
