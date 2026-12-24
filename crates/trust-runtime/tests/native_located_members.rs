//! What is declared `AT` an address lies there, wherever the declaration stands (IEC 61131-3 §6.5.5.3,
//! §6.5.5.4, §6.4.4.8; specification 03 §5, "Symbolic Mapping with AT" and "Incomplete Address
//! Specification"): a variable of a function block or a class in every instance, a structure's component
//! in every variable of the type, a static variable, and a variable of a call. Each test reads the image
//! at the address after a scan.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use trust_hir::Dialect;
use trust_runtime::harness::{CompileSession, SourceFile, TestHarness};
use trust_runtime::native::{build, load, Device, NoHooks, Options, Target, Toolchain};
use trust_runtime::value::{Duration, Value};
use trust_runtime_core::native::live::io_bindings;
use trust_runtime_core::stdlib::conversions::ConversionType;

/// A lamp whose output lies at `%QX0.2`.
const LAMP: &str = "FUNCTION_BLOCK Lamp
VAR
    Lit AT %QX0.2 : BOOL;
END_VAR
METHOD PUBLIC Light
Lit := TRUE;
END_METHOD
Lit := TRUE;
END_FUNCTION_BLOCK
";

/// The program of `source`, before its first scan, or why it does not build.
fn built(source: &str) -> Result<TestHarness, String> {
    let session = CompileSession::from_source(source).with_language_profile(Dialect::Codesys);
    TestHarness::from_session(session).map_err(|error| error.to_string())
}

/// The program of `source` with the word `raw` at `%IW0`, after `scans` scans 10 ms apart.
fn run(source: &str, raw: u16, scans: usize) -> TestHarness {
    let mut harness = built(source).unwrap_or_else(|error| panic!("must build: {error}\n{source}"));
    harness
        .set_direct_input("%IW0", Value::Word(raw))
        .expect("an input address");
    for _ in 0..scans {
        harness.advance_time(Duration::from_millis(10));
        let cycle = harness.cycle();
        assert!(cycle.errors.is_empty(), "{:?}\n{source}", cycle.errors);
    }
    harness
}

/// The value of the output or the marker at `address`.
fn at(harness: &TestHarness, address: &str) -> Value {
    harness
        .get_direct_output(address)
        .unwrap_or_else(|error| panic!("{address}: {error}"))
}

/// The case `name` when the program of `source` leaves `%QX0.2` off in its first scan.
fn dark(name: &str, source: &str) -> Option<String> {
    let lit = at(&run(source, 0, 1), "%QX0.2");
    (lit != Value::Bool(true)).then(|| format!("{name}: {lit:?}"))
}

/// A program `Main` with the variables `variables` and the statements `body`. Its `Last` makes the
/// output image reach `%QX0.2` also where nothing else does, and `Marker` the marker image `%MW2`.
fn main(variables: &str, body: &str) -> String {
    format!(
        "PROGRAM Main
VAR
    Last AT %QX0.7 : BOOL;
    Marker AT %MW4 : WORD;
    Raw AT %IW0 : INT;
{variables}
END_VAR
{body}
END_PROGRAM
"
    )
}

fn global(variable: &str, ty: &str) -> String {
    format!("VAR_GLOBAL\n    {variable} : {ty};\nEND_VAR\n")
}

/// Catches an output that is dead where its block is not a variable of a program: every case but the
/// first and the last two was, without a word, until 24 December 2026.
#[test]
fn an_instances_located_variable_lies_at_its_address_wherever_the_instance_is() {
    let rack = "FUNCTION_BLOCK Rack
VAR
    Lamps : ARRAY[0..1] OF Lamp;
END_VAR
Lamps[1]();
END_FUNCTION_BLOCK
";
    let panel = "TYPE Panel : STRUCT
    Name : STRING[8];
    Front : Lamp;
END_STRUCT; END_TYPE
";
    let signal = "FUNCTION_BLOCK Signal EXTENDS Lamp
VAR
    Count : INT;
END_VAR
Light();
END_FUNCTION_BLOCK
";
    let beacon = "CLASS Beacon
VAR
    Lit AT %QX0.2 : BOOL;
END_VAR
METHOD PUBLIC Light
Lit := TRUE;
END_METHOD
END_CLASS
";
    let keeper = "FUNCTION_BLOCK Keeper
VAR RETAIN
    Lit AT %QX0.2 : BOOL;
END_VAR
Lit := TRUE;
END_FUNCTION_BLOCK
";
    let missing: Vec<String> = [
        ("a program's variable", "", "Shown : Lamp;", "Shown();"),
        (
            "an array's element",
            "",
            "Shown : ARRAY[1..3] OF Lamp;",
            "Shown[2]();",
        ),
        (
            "a structure's member",
            panel,
            "Shown : Panel;",
            "Shown.Front();",
        ),
        (
            "a structure's member in an array of two dimensions",
            panel,
            "Shown : ARRAY[0..1, 0..1] OF Panel;",
            "Shown[1, 0].Front();",
        ),
        (
            "a block's array in a block",
            rack,
            "Shown : Rack;",
            "Shown();",
        ),
        (
            "an inherited variable",
            signal,
            "Shown : Signal;",
            "Shown();",
        ),
        (
            "an inherited variable in an array",
            signal,
            "Shown : ARRAY[1..2] OF Signal;",
            "Shown[2]();",
        ),
        ("a class", beacon, "Shown : Beacon;", "Shown.Light();"),
        ("a retained variable", keeper, "Shown : Keeper;", "Shown();"),
    ]
    .into_iter()
    .map(|(name, types, variables, body)| (name, format!("{LAMP}{types}{}", main(variables, body))))
    .chain(
        [
            ("a global", "Lamp", "Shown();"),
            (
                "a global array's element",
                "ARRAY[1..3] OF Lamp",
                "Shown[3]();",
            ),
            (
                "a global structure's member",
                "Panel",
                "Shown.Front.Light();",
            ),
        ]
        .into_iter()
        .map(|(name, ty, body)| {
            (
                name,
                format!("{LAMP}{panel}{}{}", global("Shown", ty), main("", body)),
            )
        }),
    )
    .filter_map(|(name, source)| dark(name, &source))
    .collect();
    assert!(missing.is_empty(), "not at %QX0.2: {missing:#?}");
}

/// Catches a static variable, which no instance's declaration names, left out of the images.
#[test]
fn a_static_variable_of_a_function_or_a_method_lies_at_its_address() {
    let holder = "FUNCTION_BLOCK Holder
METHOD PUBLIC Light
VAR_STAT
    Lit AT %QX0.2 : BOOL;
END_VAR
Lit := TRUE;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION Shine : BOOL
VAR_STAT
    Lit AT %QX0.2 : BOOL;
END_VAR
Lit := TRUE;
Shine := TRUE;
END_FUNCTION
";
    let missing: Vec<String> = [
        ("a function", "Shine();"),
        ("a method", "Shown.Light();"),
        ("a method of an array's element", "Row[1].Light();"),
    ]
    .into_iter()
    .filter_map(|(name, body)| {
        let variables = "Shown : Holder; Row : ARRAY[0..1] OF Holder;";
        dark(name, &format!("{holder}{}", main(variables, body)))
    })
    .collect();
    assert!(missing.is_empty(), "not at %QX0.2: {missing:#?}");
}

/// A component `AT %QX0.2` of a structure and of a union, in a program, a global, an array and a block.
/// Catches a component whose address the build drops, as it did with every one.
#[test]
fn a_structures_component_lies_at_its_address_in_every_variable() {
    let types = "TYPE Panel : STRUCT
    Speed : INT;
    Lit AT %QX0.2 : BOOL;
END_STRUCT; END_TYPE
TYPE Either : UNION
    Code : INT;
    Lit AT %QX0.2 : BOOL;
END_UNION; END_TYPE
FUNCTION_BLOCK Desk
VAR
    Shown : Panel;
END_VAR
Shown.Lit := TRUE;
END_FUNCTION_BLOCK
";
    let missing: Vec<String> = [
        ("a program's variable", "Panel", "Shown.Lit := TRUE;"),
        (
            "an array's element",
            "ARRAY[1..2] OF Panel",
            "Shown[2].Lit := TRUE;",
        ),
        ("a union", "Either", "Shown.Lit := TRUE;"),
        ("a block's variable", "Desk", "Shown();"),
    ]
    .into_iter()
    .flat_map(|(name, ty, body)| {
        [
            (name.to_string(), main(&format!("Shown : {ty};"), body)),
            (
                format!("{name}, global"),
                format!("{}{}", global("Shown", ty), main("", body)),
            ),
        ]
    })
    .filter_map(|(name, program)| dark(&name, &format!("{types}{program}")))
    .collect();
    assert!(missing.is_empty(), "not at %QX0.2: {missing:#?}");
}

/// `First` opens `%QX0.2`, and `Second`, which never does, reads it open in the next statement; so does
/// the last element of an array whose first one opened it. The output stays on, although the instance
/// declared last never wrote it. Catches instances that each keep a value of their own.
#[test]
fn all_instances_of_a_block_share_its_address() {
    let valve = "FUNCTION_BLOCK Valve
VAR_INPUT
    Command : BOOL;
END_VAR
VAR_OUTPUT
    Opened AT %QX0.2 : BOOL;
END_VAR
IF Command THEN
    Opened := TRUE;
END_IF;
END_FUNCTION_BLOCK
";
    for (variables, body) in [
        (
            "First : Valve; Second : Valve; Seen : BOOL;",
            "First(Command := TRUE); Seen := Second.Opened;",
        ),
        (
            "Row : ARRAY[1..3] OF Valve; Seen : BOOL;",
            "Row[1](Command := TRUE); Seen := Row[3].Opened;",
        ),
    ] {
        let harness = run(&format!("{valve}{}", main(variables, body)), 0, 1);
        harness.assert_eq("Seen", Value::Bool(true));
        assert_eq!(at(&harness, "%QX0.2"), Value::Bool(true));
    }
}

/// The variables of a call, one of each area, in every section and every kind of body.
fn calls(section: &str, statements: &str) -> Vec<(&'static str, String)> {
    let declared = |keyword: &str| format!("{keyword}\n{section}\nEND_VAR\n");
    let program = |temps: &str, methods: &str, variables: &str, body: &str| {
        format!(
            "PROGRAM Main
VAR
    Low AT %QB0 : BYTE;
    Seen : BYTE;
{variables}
END_VAR
{temps}{methods}{body}
END_PROGRAM
"
        )
    };
    let method = |keyword: &str| {
        format!(
            "METHOD PUBLIC Advance\n{}{statements}\nEND_METHOD\n",
            declared(keyword)
        )
    };
    let function = |keyword: &str| {
        format!(
            "FUNCTION Advance : BOOL\n{}{statements}\nAdvance := TRUE;\nEND_FUNCTION\n{}",
            declared(keyword),
            program("", "", "", "Advance();")
        )
    };
    vec![
        ("a function's VAR", function("VAR")),
        ("a function's VAR_TEMP", function("VAR_TEMP")),
        (
            "a block's method",
            format!(
                "FUNCTION_BLOCK Counter\n{}END_FUNCTION_BLOCK\n{}",
                method("VAR"),
                program("", "", "Held : Counter;", "Held.Advance();")
            ),
        ),
        (
            "a class's method",
            format!(
                "CLASS Counter\n{}END_CLASS\n{}",
                method("VAR"),
                program("", "", "Held : Counter;", "Held.Advance();")
            ),
        ),
        (
            "a program's method",
            program("", &method("VAR"), "", "Advance();"),
        ),
        (
            "a block's VAR_TEMP",
            format!(
                "FUNCTION_BLOCK Counter\n{}{statements}\nEND_FUNCTION_BLOCK\n{}",
                declared("VAR_TEMP"),
                program("", "", "Held : Counter;", "Held();")
            ),
        ),
        (
            "a program's VAR_TEMP",
            program(&declared("VAR_TEMP"), "", "", statements),
        ),
    ]
}

/// Each call counts `%MW2` up by one and writes the count and the input 100 to `%QW0`: after three scans
/// 3 and 103. Catches a variable that starts at zero at each call (1), and one that reaches no image.
#[test]
fn a_call_finds_what_lies_at_its_variables_address() {
    let section = "    Count AT %MW2 : INT;
    Given AT %IW0 : INT;
    Shown AT %QW0 : INT;";
    for (name, source) in calls(section, "Count := Count + 1;\nShown := Given + Count;") {
        let harness = run(&source, 100, 3);
        assert_eq!(at(&harness, "%MW2"), Value::Word(3), "{name}\n{source}");
        assert_eq!(at(&harness, "%QW0"), Value::Word(103), "{name}\n{source}");
    }
}

/// `Shown : INT := 5` at `%QW0`: each call finds 5 there, copies it to `%MW2` and makes 9 of it, so `%MW2`
/// adds up to 10 in two scans and the output is 9. Catches an initial value that only the program's
/// start gives (5 + 9 = 14), and one that is left out (0 + 9 = 9).
#[test]
fn a_declared_initial_value_is_written_at_each_call() {
    let section = "    Shown AT %QW0 : INT := 5;
    Total AT %MW2 : INT;";
    for (name, source) in calls(section, "Total := Total + Shown;\nShown := 9;") {
        let harness = run(&source, 0, 2);
        assert_eq!(at(&harness, "%MW2"), Value::Word(10), "{name}\n{source}");
        assert_eq!(at(&harness, "%QW0"), Value::Word(9), "{name}\n{source}");
    }
}

/// The program's byte `Low` lies in the word that a call starts at 16#0105 = 261: it reads 5 right after the call,
/// which writes nothing itself. Catches an initial value that the variables at its address do not take.
#[test]
fn a_calls_initial_value_is_shared_with_what_overlaps_it() {
    let source = "FUNCTION Advance : BOOL
VAR
    Shown AT %QW0 : INT := 261;
END_VAR
Advance := TRUE;
END_FUNCTION
PROGRAM Main
VAR
    Low AT %QB0 : BYTE;
    Seen : BYTE;
END_VAR
Low := 1;
Advance();
Seen := Low;
END_PROGRAM
";
    let harness = run(source, 0, 1);
    harness.assert_eq("Seen", Value::Byte(5));
    assert_eq!(at(&harness, "%QW0"), Value::Word(261));
}

/// The same in a release image, whose calls hold their variables in registers: after three scans 3 at
/// `%MW2` and 4 at `%QW0`, the initial value and 3. Catches a variable of a call that only a debug
/// image binds.
#[test]
fn a_release_image_finds_them_too() {
    let source = "FUNCTION Advance : BOOL
VAR
    Count AT %MW2 : INT;
    Shown AT %QW0 : INT := 1;
END_VAR
Count := Count + 1;
Shown := Shown + Count;
Advance := TRUE;
END_FUNCTION
PROGRAM Main
VAR
    CountSeen AT %MW2 : INT;
    ShownSeen AT %QW0 : INT;
END_VAR
Advance();
END_PROGRAM
CONFIGURATION Cell
RESOURCE Station ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM M WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
";
    let toolchain =
        Toolchain::find().expect("TRUST_TOOLCHAIN names the toolchain of specification 44 §4.6");
    let target = Target::this_cpu().expect("a computer target");
    let work = trust_test_support::unique_temp_path("trust-located-members");
    let options = Options {
        target,
        hooks: false,
    };
    let sources = [SourceFile::with_path("src/main.st", source)];
    let built = build(&sources, &options, &toolchain, &work).expect("the program compiles");
    let device = Device {
        target,
        program_memory: 1 << 20,
        task_stack: 1 << 20,
        max_statements: 1_000,
        trusted_keys: &[],
        components: &trust_runtime_core::components::Component::ALL,
        wall_clock: true,
    };
    let mut program = load(&built.image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the cold start");
    for scan in 0..3 {
        program
            .scan(Duration::from_millis(10 * scan), &mut NoHooks)
            .expect("the scan runs");
    }
    assert_eq!(program.value("M.COUNTSEEN"), Some(Value::Int(3)));
    assert_eq!(program.value("M.SHOWNSEEN"), Some(Value::Int(4)));
}

/// Catches an instance whose output is dead because it lasts no longer than a call, built without a
/// word.
#[test]
fn a_call_holds_no_instance_with_a_variable_at_an_address() {
    let refused =
        "lasts no longer than the call and holds a variable at an address (AT): declare it \
                   in VAR_STAT, in a program, a function block or a class, or as a global";
    let program = |temps: &str, body: &str| {
        format!("{LAMP}PROGRAM Main\nVAR_TEMP\n{temps}\nEND_VAR\n{body}\nEND_PROGRAM\n")
    };
    let function = |variables: &str, body: &str| {
        format!(
            "{LAMP}FUNCTION Shine : BOOL\nVAR\n{variables}\nEND_VAR\n{body}\nShine := TRUE;\nEND_FUNCTION\n{}",
            main("", "Shine();")
        )
    };
    for source in [
        program("Shown : Lamp;", "Shown();"),
        function("Shown : Lamp;", "Shown();"),
        function("Shown : ARRAY[0..1] OF Lamp;", "Shown[1]();"),
    ] {
        let error = built(&source).err().unwrap_or_default();
        assert!(
            error.contains(&format!("Shown {refused}")),
            "{error}\n{source}"
        );
    }
}

/// A configuration with the program instance `P1` and the location entries `entries`.
fn configured(entries: &str) -> String {
    format!(
        "CONFIGURATION Cell
RESOURCE Station ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
END_RESOURCE
VAR_CONFIG
{entries}
END_VAR
END_CONFIGURATION
"
    )
}

/// Two lamps in an array, a global one and a structure's input, each completed by its own entry: the
/// second lamp is on at `%QX0.2`, the first off at `%QX0.1`, the global one on at `%QX0.4`, and the input
/// 40 is read as 80. Catches an entry with an index that is refused, and entries that reach one instance only.
#[test]
fn each_instance_takes_the_address_of_its_own_entry() {
    let source = format!(
        "FUNCTION_BLOCK Signal
VAR_INPUT
    Command : BOOL;
END_VAR
VAR
    Lit AT %Q* : BOOL;
END_VAR
Lit := Command;
END_FUNCTION_BLOCK
TYPE Channel : STRUCT
    Given AT %I* : INT;
    Scaled : INT;
END_STRUCT; END_TYPE
{}PROGRAM Main
VAR
    Row : ARRAY[1..2] OF Signal;
    Level : Channel;
END_VAR
Row[1](Command := FALSE);
Row[2](Command := TRUE);
Horn(Command := TRUE);
Level.Scaled := Level.Given * 2;
END_PROGRAM
{}",
        global("Horn", "Signal"),
        configured(
            "    P1.Row[1].Lit AT %QX0.1 : BOOL;
    P1.Row[2].Lit AT %QX0.2 : BOOL;
    Horn.Lit AT %QX0.4 : BOOL;
    P1.Level.Given AT %IW0 : INT;"
        )
    );
    let harness = run(&source, 40, 1);
    assert_eq!(at(&harness, "%QB0"), Value::Byte(0b1_0100));
    harness.assert_eq("Level.Scaled", Value::Int(80));
}

/// A drive, two in a block's array, and a structure of two words at one address: the list of the inputs and
/// outputs names each address by the variable that is declared there, with that variable's type. Catches a
/// list that names every drive of the array by the block, and that shows a drive's `INT` as raw bits.
#[test]
fn the_io_list_names_the_variable_that_is_declared_at_the_address() {
    let source = format!(
        "FUNCTION_BLOCK Drive
VAR
    Speed AT %Q* : INT;
    Lit AT %Q* : BOOL;
END_VAR
Speed := -2;
END_FUNCTION_BLOCK
FUNCTION_BLOCK Booth
VAR
    Row : ARRAY[1..2] OF Drive;
END_VAR
Row[2]();
END_FUNCTION_BLOCK
TYPE Pair : STRUCT
    First : INT;
    Second : INT;
END_STRUCT; END_TYPE
PROGRAM Main
VAR
    Alone : Drive;
    Held : Booth;
    Both AT %QW10 : Pair;
END_VAR
Alone();
Held();
END_PROGRAM
{}",
        configured(
            "    P1.Alone.Speed AT %QW0 : INT;
    P1.Alone.Lit AT %QX8.0 : BOOL;
    P1.Held.Row[1].Speed AT %QW2 : INT;
    P1.Held.Row[1].Lit AT %QX8.1 : BOOL;
    P1.Held.Row[2].Speed AT %QW4 : INT;
    P1.Held.Row[2].Lit AT %QX8.2 : BOOL;"
        )
    );
    let harness = run(&source, 0, 1);
    let (bindings, names) = harness
        .runtime()
        .with_program_view(|program| io_bindings(&program.program_image()))
        .expect("the bindings read");
    let listed: Vec<(String, &str, Option<ConversionType>)> = bindings
        .iter()
        .zip(&names)
        .map(|(binding, name)| {
            let name = name.as_deref().unwrap_or_default();
            (binding.address.to_string(), name, binding.codec.wire_type)
        })
        .collect();
    let (int, bit) = (Some(ConversionType::Int), Some(ConversionType::Bool));
    let expected = [
        ("%QW0", "P1.Alone.Speed", int),
        ("%QX8.0", "P1.Alone.Lit", bit),
        ("%QW2", "P1.Held.Row[1].Speed", int),
        ("%QX8.1", "P1.Held.Row[1].Lit", bit),
        ("%QW4", "P1.Held.Row[2].Speed", int),
        ("%QX8.2", "P1.Held.Row[2].Lit", bit),
        ("%QW10", "P1.Both", None),
        ("%QW12", "P1.Both", None),
    ]
    .map(|(address, name, ty)| (address.to_string(), name, ty));
    assert_eq!(listed, expected);
    assert_eq!(at(&harness, "%QW4"), Value::Word(0xFFFE));
}

/// Catches an instance that an entry leaves out and that lies nowhere, without a word, as every one but
/// the first did.
#[test]
fn an_instance_without_an_entry_of_its_own_is_refused() {
    let signal = "FUNCTION_BLOCK Signal
VAR
    Lit AT %Q* : BOOL;
END_VAR
Lit := TRUE;
END_FUNCTION_BLOCK
";
    let channel = "TYPE Channel : STRUCT
    Given AT %I* : INT;
END_STRUCT; END_TYPE
";
    let program = |variables: &str, body: &str| {
        format!("PROGRAM Main\nVAR\n{variables}\nEND_VAR\n{body}\nEND_PROGRAM\n")
    };
    let last = "Last AT %QX0.7 : BOOL;";
    for (types, variables, body, entries, missing) in [
        (
            signal,
            "First : Signal; Second : Signal;",
            "First(); Second();",
            "    P1.First.Lit AT %QX0.1 : BOOL;",
            "P1.Second.Lit",
        ),
        (
            signal,
            "Row : ARRAY[1..2] OF Signal;",
            "Row[1](); Row[2]();",
            "    P1.Row[1].Lit AT %QX0.1 : BOOL;",
            "P1.Row[2].Lit",
        ),
        (
            channel,
            "Free AT %Q* : BOOL; Level : Channel;",
            "Free := Level.Given > 0;",
            "    P1.Free AT %QX0.1 : BOOL;",
            "P1.Level.Given",
        ),
    ] {
        let source = format!(
            "{types}{}{}",
            program(&format!("{last} {variables}"), body),
            configured(entries)
        );
        let error = built(&source).err().unwrap_or_default();
        assert!(
            error.contains(&format!(
                "{missing} lies at an incomplete location that no VAR_CONFIG completes"
            )),
            "{error}\n{source}"
        );
    }
}
