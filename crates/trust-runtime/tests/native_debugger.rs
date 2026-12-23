//! The debugger's view of a compiled program (specification 44 §5.7, §8.2, §13.2): a debug image
//! names its POUs and their frame variables in its symbol table, links a frame into the context on
//! every POU entry, and stops at an armed statement with the call stack and the frames' variables
//! readable and writable; a release image has none of this and never stops.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use trust_runtime::harness::SourceFile;
use trust_runtime::io::IoAddress;
use trust_runtime::native::{
    build, load, Device, HostCode, NativeProgram, Options, ScanHooks, Target, Toolchain,
};
use trust_runtime::value::{Duration, Value};
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::memory::Generation;
use trust_runtime_core::native::image::{Image, StmtRecord, SymbolRecord, NONE};
use trust_runtime_core::native::memory::{
    pou_symbol, read_place, symbol_place, write_place, Place, ProgramMemory, StopFrame,
};
use trust_runtime_core::native::stop::Stop;
use trust_runtime_services::live_values::{
    apply::compiled_hold_end, ForcedVarTarget, LiveValueQueues, PendingVarTarget, WriteSink,
};

/// `Main` calls the instance `c` of `Counter`, whose body calls the function `Twice`. In the first
/// scan `count` is 0, so `Twice(1)` doubles 1 into 2, `count` is 2 and `total` 2.
const SOURCE: &str = "
FUNCTION Twice : INT
VAR_INPUT
    n : INT;
END_VAR
VAR
    doubled : INT;
END_VAR
doubled := n * 2;
Twice := doubled;
END_FUNCTION

FUNCTION_BLOCK Counter
VAR_OUTPUT
    count : INT;
END_VAR
count := Twice(count + 1);
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    c : Counter;
    total : INT;
END_VAR
c();
total := c.count;
END_PROGRAM
";

fn program(source: &str, hooks: bool, name: &str) -> NativeProgram<'static, HostCode> {
    let toolchain =
        Toolchain::find().expect("TRUST_TOOLCHAIN names the toolchain of specification 44 §4.6");
    let host = Target::this_cpu().expect("a computer target");
    let work = trust_test_support::unique_temp_path(&format!("trust-native-{name}"));
    let built = build(
        &[SourceFile::new(source)],
        &Options {
            target: host,
            hooks,
        },
        &toolchain,
        &work,
    )
    .expect("the program compiles");
    let _ = std::fs::remove_dir_all(&work);
    let device = Device {
        target: host,
        program_memory: 1 << 20,
        task_stack: 1 << 20,
        max_statements: 1_000,
        trusted_keys: &[],
        components: &trust_runtime_core::components::Component::ALL,
        wall_clock: true,
    };
    let image: &'static [u8] = Box::leak(built.image.into_boxed_slice());
    let mut program = load(image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the cold start");
    program
}

/// The id of the statement that starts the source line that begins with `text`.
fn statement(image: &Image<'_>, text: &str) -> u32 {
    let line = SOURCE
        .lines()
        .position(|line| line.trim_start().starts_with(text))
        .expect("the line is in the source");
    let line = u32::try_from(line + 1).unwrap();
    let statements = image.table::<StmtRecord>().expect("the statement table");
    (0u32..)
        .zip(statements.iter())
        .find(|(_, record)| record.start_line == line)
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("no statement starts line {line}"))
}

/// The record of the symbol named `canonical`.
fn symbol(image: &Image<'_>, canonical: &str) -> (u32, SymbolRecord) {
    image
        .find_symbol(canonical)
        .unwrap_or_else(|| panic!("{canonical} has a symbol"))
}

/// What one stop saw.
#[derive(Debug)]
struct Seen {
    statement: u32,
    depth: u32,
    frames: Vec<StopFrame>,
    names: Vec<String>,
    n: Value,
    total: Value,
}

/// Hooks that record each stop, read `n` of the innermost frame and `MAIN.TOTAL`, and write
/// `n` := 5.
#[derive(Default)]
struct Recorder {
    seen: Vec<Seen>,
}

impl ScanHooks for Recorder {
    fn on_stop(&mut self, stop: &mut Stop<'_>) -> Result<(), RuntimeError> {
        let image = stop.image();
        let frames = stop.frames();
        let names = frames
            .iter()
            .map(|frame| {
                let (_, record) = pou_symbol(&image, frame.pou).expect("each POU has a symbol");
                image.string(record.display).unwrap_or("").to_string()
            })
            .collect();
        let (_, n) = symbol(&image, "@TWICE.N");
        let (place, type_index) = symbol_place(&image, symbol(&image, "MAIN.TOTAL").0)?;
        let total = read_place(&*stop, place, type_index)?;
        let n_place = Place::Frame {
            frame: 0,
            offset: n.offset,
        };
        let n_value = read_place(&*stop, n_place, n.type_index)?;
        write_place(stop, n_place, n.type_index, &Value::Int(5))?;
        self.seen.push(Seen {
            statement: stop.statement(),
            depth: stop.depth(),
            frames,
            names,
            n: n_value,
            total,
        });
        Ok(())
    }
}

/// Specification 44 §5.7: a debug image has a POU symbol `@<POU>` for each POU, area 0, its
/// type the instance's type (none for a function), and the frame variables of a function as
/// symbols `@<POU>.<VAR>` in area 7 under the POU symbol, with the POU's id. Catches a debug image
/// without them, a frame variable outside its frame, and a POU symbol a variable's lookup finds.
#[test]
fn a_debug_image_names_its_pous_and_their_frame_variables() {
    let program = program(SOURCE, true, "debugger-symbols");
    let image = program.image();
    let (twice_index, twice) = symbol(&image, "@TWICE");
    assert_eq!(twice.area, 0);
    assert_eq!(twice.type_index, NONE);
    assert!(twice.size >= 6, "the frame holds the result, n and doubled");
    for variable in ["@TWICE.N", "@TWICE.DOUBLED", "@TWICE.TWICE"] {
        let (_, record) = symbol(&image, variable);
        assert_eq!(record.area, 7, "{variable}");
        assert_eq!(record.parent, twice_index, "{variable}");
        assert_eq!(record.pou, twice.pou, "{variable}");
        assert!(record.offset + record.size <= twice.size, "{variable}");
    }
    let (_, counter) = symbol(&image, "@COUNTER");
    assert_eq!(counter.type_index, symbol(&image, "MAIN.C").1.type_index);
    let (_, main) = symbol(&image, "@MAIN");
    assert_eq!(main.type_index, symbol(&image, "MAIN").1.type_index);
    assert!(image.find_variable("TWICE").is_err());
}

/// Specification 44 §13.2, worked by hand for the first scan: the breakpoint on `doubled := n * 2`
/// stops once, at call depth 3, the frames innermost first `Twice` at the statement, `Counter`
/// at its call `count := Twice(count + 1)` and `Main` at `c();`; `Counter` runs on the instance
/// `MAIN.C` and `Main` on its program instance, `Twice` on none but with frame variables. The stop
/// reads `n` = 1 and `total` = 0, not yet written, and writes `n` := 5, so `doubled` is 10,
/// `count` 10 and `total` 10. Catches a stop at another statement, a depth or a frame missed, a
/// caller placed at the held statement, a frame variable read at the wrong offset, and a write at
/// a stop that the program does not see.
#[test]
fn a_breakpoint_holds_the_scan_with_its_call_stack_and_frame_variables() {
    let mut program = program(SOURCE, true, "debugger-stop");
    let image = program.image();
    let target = statement(&image, "doubled := n * 2;");
    let call = statement(&image, "count := Twice(count + 1);");
    let body = statement(&image, "c();");
    program.arm(false, &|id| id == target);
    let mut recorder = Recorder::default();
    program
        .scan(Duration::ZERO, &mut recorder)
        .expect("the scan runs");
    assert_eq!(recorder.seen.len(), 1, "{:?}", recorder.seen);
    let seen = &recorder.seen[0];
    assert_eq!(seen.statement, target);
    assert_eq!(seen.depth, 3);
    assert_eq!(seen.names, ["Twice", "Counter", "Main"]);
    let statements: Vec<u32> = seen.frames.iter().map(|frame| frame.stmt).collect();
    assert_eq!(statements, [target, call, body]);
    let (_, instance) = symbol(&program.image(), "MAIN.C");
    assert_eq!(
        seen.frames[1].instance,
        Some(Place::Area {
            area: instance.area,
            offset: instance.offset
        })
    );
    let (_, main) = symbol(&program.image(), "MAIN");
    assert_eq!(
        seen.frames[2].instance,
        Some(Place::Area {
            area: main.area,
            offset: main.offset
        })
    );
    assert_eq!(seen.frames[0].instance, None);
    assert!(seen.frames[0].locals);
    assert_eq!(seen.n, Value::Int(1));
    assert_eq!(seen.total, Value::Int(0));
    assert_eq!(program.value("MAIN.TOTAL"), Some(Value::Int(10)));
    assert_eq!(program.value("MAIN.C.COUNT"), Some(Value::Int(10)));
}

/// Specification 44 §13.2: a release image links no frames and has no statement hooks, so no
/// statement stops however the statements are armed, and it has no POU or frame variable symbol.
/// The scan computes as the debug image's would without a stop: `total` 2. Catches a release image
/// that stops or names its frames.
#[test]
fn a_release_image_never_stops_and_names_no_frames() {
    let mut program = program(SOURCE, false, "debugger-release");
    let image = program.image();
    assert!(image.header().is_release());
    assert!(image.find_symbol("@TWICE").is_none());
    assert!(image.find_symbol("@TWICE.N").is_none());
    program.arm(true, &|_| true);
    let mut recorder = Recorder::default();
    program
        .scan(Duration::ZERO, &mut recorder)
        .expect("the scan runs");
    assert!(recorder.seen.is_empty());
    assert_eq!(program.value("MAIN.TOTAL"), Some(Value::Int(2)));
}

/// Apply the requests at the first statement, as the runner does when the debugger resumes.
#[derive(Default)]
struct Hold {
    requests: LiveValueQueues,
    refused: Vec<RuntimeError>,
}

impl WriteSink for Hold {
    fn refused(&mut self, _: &str, error: &RuntimeError, _: Duration) {
        self.refused.push(error.clone());
    }
}

impl ScanHooks for Hold {
    fn on_stop(&mut self, stop: &mut Stop<'_>) -> Result<(), RuntimeError> {
        stop.arm(false, &|_| false);
        let mut requests = std::mem::take(&mut self.requests);
        compiled_hold_end(&mut requests, Generation::FIRST, stop, Duration::ZERO, self)
    }
}

fn address(text: &str) -> IoAddress {
    IoAddress::parse(text).expect("an address")
}

/// Specification 44 §5.6 and §13.2. The integer spells a NaN, changing just the top byte of
/// 1.0 makes infinity, and 2 names neither mode. Each refusal must leave the entire binding
/// unchanged and let the next request and the held statement run.
#[test]
fn a_hold_refuses_invalid_address_writes_without_faulting_the_scan() {
    let source = "
TYPE MODE : (Idle, Run); END_TYPE
PROGRAM Main
VAR
    Temp AT %ID1.2.3 : REAL;
    Flow AT %ID0 : REAL;
    State AT %MW4 : MODE;
    Ready AT %IX6.0 : BOOL;
    Good : BOOL;
END_VAR
Good := Temp = REAL#2.0 AND Flow = REAL#1.0 AND State = MODE#Idle AND Ready;
END_PROGRAM";
    let mut program = program(source, true, "held-address-checks");
    for (at, bits) in [("%ID1.2.3", 0x4000_0000), ("%ID0", 0x3f80_0000)] {
        program
            .write_address(&address(at), Value::DWord(bits))
            .unwrap();
    }
    let mut hold = Hold::default();
    for (at, value) in [
        ("%ID1.2.3", Value::LInt(2_143_289_345)),
        ("%IB3", Value::Byte(0x7f)),
        ("%MB4", Value::Byte(2)),
        ("%IX6.0", Value::Bool(true)),
    ] {
        hold.requests
            .try_enqueue_io_write(address(at), value)
            .unwrap();
    }
    program.arm(true, &|_| true);
    program.scan(Duration::ZERO, &mut hold).expect("resume");
    let finite = RuntimeError::IoDriver("typed REAL process-image value must be finite".into());
    assert_eq!(
        hold.refused,
        [
            finite.clone(),
            finite,
            RuntimeError::IoDriver("process-image value 2 is not declared by enum MODE".into()),
        ]
    );
    assert_eq!(program.value("MAIN.GOOD"), Some(Value::Bool(true)));
    assert_eq!(
        program.read_address(&address("%ID1.2.3")),
        Ok(Value::DWord(0x4000_0000))
    );
    assert_eq!(
        program.read_address(&address("%ID0")),
        Ok(Value::DWord(0x3f80_0000))
    );
    assert_eq!(program.read_address(&address("%MW4")), Ok(Value::Word(0)));
    program
        .scan(Duration::from_millis(10), &mut hold)
        .expect("next sample");
    assert_eq!(program.value("MAIN.GOOD"), Some(Value::Bool(true)));
}

/// Specification 44 §13.2 and §13.3. A named force beats a write of 3 to its address. Both
/// bytes of 16#1234 reach the input before forcing bit 0 of the high byte gives 16#1334. The next
/// sample must see the same inputs even with no forces applied again.
#[test]
fn a_held_write_or_force_reaches_the_input_area_and_the_next_sample() {
    let source = "
TYPE Halves : STRUCT OVERLAP
    whole AT %B0 : WORD;
    bytes AT %B0 : ARRAY[0..1] OF BYTE;
END_STRUCT
END_TYPE
PROGRAM Main
VAR
    Level AT %IB1 : USINT;
    Fed AT %IB4 : Halves;
    Delay AT %ID1.2.3 : TIME;
    Mark AT %MW0 : INT;
    Saw : USINT;
    WordSeen : WORD;
    Waited : TIME;
END_VAR
Saw := Level;
WordSeen := Fed.whole;
Waited := Delay;
END_PROGRAM";
    let mut program = program(source, true, "held-bound-inputs");
    let mut hold = Hold::default();
    let queues = &mut hold.requests;
    queues
        .try_enqueue_io_write(address("%IB1"), Value::Byte(3))
        .unwrap();
    let delay = Value::Time(Duration::from_millis(1_500));
    for (name, value) in [("Main.Delay", delay.clone()), ("Main.Mark", Value::Int(9))] {
        queues
            .try_upsert_var_write(PendingVarTarget::Global(name.into()), value)
            .unwrap();
    }
    for (name, value) in [
        ("Main.Level", Value::USInt(7)),
        ("Main.Fed.whole", Value::Word(0x1234)),
    ] {
        queues
            .try_upsert_forced_var(ForcedVarTarget::Global(name.into()), value)
            .unwrap();
    }
    queues
        .try_upsert_forced_io(address("%IX5.0"), Value::Bool(true))
        .unwrap();
    program.arm(true, &|_| true);
    for at in [0, 10] {
        program
            .scan(Duration::from_millis(at), &mut hold)
            .expect("the scan");
        assert!(hold.refused.is_empty(), "{:?}", hold.refused);
        assert_eq!(program.value("MAIN.SAW"), Some(Value::USInt(7)));
        assert_eq!(program.value("MAIN.WORDSEEN"), Some(Value::Word(0x1334)));
        assert_eq!(program.value("MAIN.WAITED"), Some(delay.clone()));
        assert_eq!(program.read_address(&address("%IB1")), Ok(Value::Byte(7)));
        assert_eq!(
            program.read_address(&address("%IW4")),
            Ok(Value::Word(0x1334))
        );
        assert_eq!(
            program.read_address(&address("%ID1.2.3")),
            Ok(Value::DWord(1_500))
        );
        assert_eq!(program.read_address(&address("%MW0")), Ok(Value::Word(9)));
        let mut inputs = [0; 6];
        assert!(program.read(trust_plc_abi::AREA_INPUTS, 0, &mut inputs));
        assert_eq!(inputs, [0, 7, 0, 0, 0x34, 0x13]);
    }
}
