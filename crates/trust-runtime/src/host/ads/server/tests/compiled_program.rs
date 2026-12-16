//! The ADS server of a compiled program (specification 44 §13.3): its symbols, reads and writes
//! reach the program's globals by their declared names through its symbol table.

use trust_ads_core::{AdsDataTypeDescriptor, ArrayDimension};
use trust_runtime_core::native::image::type_kind;
use trust_runtime_core::native::memory::TypeShape;

use super::*;
use crate::harness::TestHarness;
use crate::runtime::CompiledVariable;

use super::super::descriptor_for_shape;
use super::super::publisher::read_symbol_bytes;
use super::super::symbols::build_compiled_symbol_snapshot;

/// The declared type `INT`, as the type table gives it.
const INT: Option<TypeShape> = Some(TypeShape::Elementary(type_kind::INT));

/// A compiled program's variable as its symbol table lists it: `Program.var` for a program
/// instance's own variable, a bare name for a global.
fn compiled_variable(symbol: u32, name: &str, type_name: &str, instance: bool) -> CompiledVariable {
    let (program, member) = match name.split_once('.') {
        Some((program, member)) => (Some(SmolStr::new(program)), member),
        None => (None, name),
    };
    CompiledVariable {
        symbol,
        name: SmolStr::new(name),
        program,
        member: SmolStr::new(member),
        type_name: SmolStr::new(type_name),
        retained: false,
        constant: false,
        instance,
        hidden: false,
    }
}

/// Specification 44 §13.3 with specification 11's ADS server runtime publication: a compiled
/// program publishes its globals as an interpreted program does, `global.Speed` as an `INT` of 2
/// bytes, writable by the glob `Speed`. Catches a compiled program that publishes its program
/// variables, which an interpreted one does not, or an instance.
#[test]
fn compiled_symbols_publish_the_globals_as_an_interpreted_program_does() {
    let mut config = config(true);
    config.writable = vec![SmolStr::new("Speed")];
    // In the symbol table's order: the program instance's own variables, then the globals.
    let variables = [
        compiled_variable(1, "Vat.RegState", "INT", false),
        compiled_variable(2, "Vat.Delay", "TON", true),
        compiled_variable(3, "Speed", "INT", false),
    ];

    // The stand-in gives the instance a type too, so that only its instance flag leaves it out.
    let symbols =
        build_compiled_symbol_snapshot(&config, &variables, |_| INT).expect("symbol snapshot");

    let published = symbols
        .symbols
        .iter()
        .map(|symbol| {
            (
                symbol.name.as_str(),
                symbol.data_type.iec_type,
                symbol.byte_size,
                symbol.flags.contains(&SymbolFlag::Write),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        published,
        vec![("global.Speed", IecDataType::Int, 2, true)],
        "a global publishes by its name, a program variable and an instance never"
    );
}

/// Specification 44 §13.3: an ADS read of a compiled program's global asks the program for the
/// global's declared name, and reads `INT` -300 as its two little-endian bytes. Catches a read by
/// the ADS symbol's name, fabricated bytes for a missing variable, and a foreign namespace stripped
/// to reach the program.
#[test]
fn compiled_read_takes_the_value_by_the_variable_name() {
    let config = config(false);
    let variables = [compiled_variable(1, "Speed", "INT", false)];
    let symbol = build_compiled_symbol_snapshot(&config, &variables, |_| INT)
        .expect("symbol snapshot")
        .symbols
        .into_iter()
        .next()
        .expect("Speed symbol");
    let mut asked = Vec::new();

    let bytes = read_symbol_bytes(&config, &symbol, |name| {
        asked.push(name.to_string());
        Some(Value::Int(-300))
    })
    .expect("read");

    assert_eq!(
        asked,
        ["Speed"],
        "the value must be asked by the declared name, not by the ADS symbol name"
    );
    assert_eq!(
        bytes,
        [0xD4_u8, 0xFE],
        "INT -300 must read as its two little-endian bytes"
    );

    let missing = read_symbol_bytes(&config, &symbol, |_| None::<Value>)
        .expect_err("a variable the program does not hold");
    assert_eq!(
        missing.code(),
        AdsErrorCode::NotFound,
        "a missing variable must be NotFound, never fabricated bytes"
    );

    let mut foreign = symbol;
    foreign.name = "line_2.global.Speed".to_string();
    let foreign_error = read_symbol_bytes(&config, &foreign, |_| Some(Value::Int(1)))
        .expect_err("a foreign namespace");
    assert_eq!(
        foreign_error.code(),
        AdsErrorCode::NotFound,
        "a foreign namespace must not be stripped to reach the program's variable"
    );
}

/// Specification 44 §13.3: an ADS write to a compiled program's global queues the value by the
/// global's declared name, which the program resolves through its symbol table at the next cycle
/// start. Catches a write queued by the ADS symbol's name.
#[test]
fn compiled_write_queues_the_global_by_its_name() {
    let mut config = config(true);
    config.writable = vec![SmolStr::new("Speed")];
    let variables = [compiled_variable(1, "Speed", "INT", false)];
    let symbol = build_compiled_symbol_snapshot(&config, &variables, |_| INT)
        .expect("symbol snapshot")
        .symbols
        .into_iter()
        .next()
        .expect("Speed symbol");
    let policy = AdsServerClientPolicy::new(&config);
    let debug = DebugControl::new();
    let write_port =
        AdsServerRuntimeWritePort::new(config, policy, debug.clone(), resource_control())
            .expect("write port");

    // INT 42 as its two little-endian bytes.
    write_port
        .write(&symbol, &[42, 0], &allowed_client())
        .expect("write");

    let pending = debug.drain_var_writes();
    assert_eq!(pending.len(), 1);
    assert_eq!(
        pending[0].target,
        PendingVarTarget::Global(SmolStr::new("Speed")),
        "the write must be queued by the declared name, which the program resolves through its \
         symbol table, not by the ADS symbol name"
    );
    assert_eq!(pending[0].value, Value::Int(42));
}

/// A descriptor's type name, its bytes and its array bounds.
type Described = (String, usize, Vec<(i64, i64)>);

/// The name, the bytes and the bounds of `descriptor`, or none.
fn described(descriptor: Option<AdsDataTypeDescriptor>) -> Option<Described> {
    descriptor.map(|descriptor| {
        (
            descriptor.source_name.clone(),
            descriptor.byte_len().expect("byte length"),
            descriptor
                .dimensions
                .iter()
                .map(|ArrayDimension { lower, upper }| (*lower, *upper))
                .collect(),
        )
    })
}

/// Specification 11, "ADS server runtime publication and lifecycle": a compiled program's global is
/// described by its declared type, named and sized as TwinCAT does, each worked out by hand:
/// `STRING[255]` as `STRING(255)` of 255 + 1 = 256 bytes, the text and its zero byte; a `STRING` of
/// the default limit, 4,096 characters, as 4,097 bytes, one of 4,097 characters not at all;
/// `ARRAY[1..2] OF STRING[20]` as `ARRAY [1..2] OF STRING(20)` of 2 × 21 = 42 bytes; `ARRAY[0..1,
/// 1..2] OF DINT` as `ARRAY [0..1,1..2] OF DINT` of 4 × 4 = 16 bytes; a subrange of `INT` as an
/// `INT` of 2 bytes. An array of arrays, a `WSTRING`, a `CHAR`, a `TIME`, an enumeration and a
/// structure have none. Catches a `STRING` sized by anything but its declared length, a name that
/// two lengths or two arrays' bounds share, which the data type table keeps once
/// (`trust-ads-server` lists a data type once by its name), a `STRING` over the limit cut to it,
/// and an array of arrays sized as its outer array.
#[test]
fn a_descriptor_names_and_sizes_the_declared_type() {
    let limit = crate::ads::server::DEFAULT_ADS_SERVER_MAX_STRING_BYTES;
    let text = |capacity| TypeShape::Text {
        wide: false,
        capacity,
    };
    let array = |element: TypeShape, dimensions: Vec<(i64, i64)>| TypeShape::Array {
        element: Box::new(element),
        dimensions,
    };
    let of = |shape: &TypeShape| described(descriptor_for_shape(shape, limit));
    let named =
        |name: &str, bytes: usize, bounds: Vec<(i64, i64)>| Some((name.to_owned(), bytes, bounds));

    assert_eq!(of(&text(255)), named("STRING(255)", 256, vec![]));
    assert_eq!(of(&text(4096)), named("STRING(4096)", 4097, vec![]));
    assert_eq!(of(&text(4097)), None, "a STRING over the limit");
    assert_eq!(
        of(&array(text(20), vec![(1, 2)])),
        named("ARRAY [1..2] OF STRING(20)", 42, vec![(1, 2)])
    );
    assert_eq!(
        of(&array(
            TypeShape::Elementary(type_kind::DINT),
            vec![(0, 1), (1, 2)]
        )),
        named("ARRAY [0..1,1..2] OF DINT", 16, vec![(0, 1), (1, 2)])
    );
    assert_eq!(
        of(&TypeShape::Subrange(type_kind::INT)),
        named("INT", 2, vec![])
    );
    let none = [
        (
            "ARRAY[1..2] OF ARRAY[1..3] OF INT",
            array(
                array(TypeShape::Elementary(type_kind::INT), vec![(1, 3)]),
                vec![(1, 2)],
            ),
        ),
        (
            "WSTRING[10]",
            TypeShape::Text {
                wide: true,
                capacity: 10,
            },
        ),
        ("CHAR", TypeShape::Elementary(type_kind::CHAR)),
        ("TIME", TypeShape::Elementary(type_kind::TIME)),
        (
            "an enumeration",
            TypeShape::Enumeration {
                name: SmolStr::new("Mode"),
                size: 2,
            },
        ),
        ("a structure", TypeShape::Other),
    ];
    for (written, shape) in none {
        assert_eq!(of(&shape), None, "{written}");
    }
}

/// A program whose globals the ADS server describes by their declarations: `Msg` holds `ok` and
/// then, from the second scan, `long`.
fn declared_types_source(long: &str) -> String {
    format!(
        "VAR_GLOBAL
    Msg : STRING[255] := 'ok';
    Names : ARRAY[1..2] OF STRING[20];
    Plain : STRING;
    Log : STRING[5000];
    Scans : INT;
END_VAR
PROGRAM Main
    Scans := Scans + 1;
    IF Scans = 1 THEN
        Names[1] := 'a';
        Names[2] := 'twelve chars';
    ELSIF Scans = 2 THEN
        Msg := '{long}';
    END_IF;
END_PROGRAM
"
    )
}

/// Specification 11, "ADS server runtime publication and lifecycle", with a compiled program: a
/// `STRING` global is published with its declared length whatever text it holds, each size worked
/// out by hand: `Msg : STRING[255]` holding `ok` as `STRING(255)` of 256 bytes, `Names :
/// ARRAY[1..2] OF STRING[20]`, whose texts have 1 and 12 characters, as `ARRAY [1..2] OF
/// STRING(20)` of 2 × 21 = 42 bytes, `Plain : STRING` as `STRING(80)` of 81 bytes, `Scans` as an
/// `INT` of 2 bytes; `Log : STRING[5000]`, longer than the default limit of 4,096 characters, is
/// left out. Once `Msg` holds 100 characters the table is the same, and a read of `Msg` gives those
/// 100 bytes and 156 zero bytes. Catches the old sizing by the text held, which published `Msg` as
/// a `STRING` of 81 bytes that its 100 characters no longer fit, an array of texts of different
/// lengths left out, and `Log` published cut to the limit.
#[test]
fn a_compiled_programs_strings_take_their_declared_lengths() {
    let long = "0123456789".repeat(10);
    let mut harness =
        TestHarness::from_source(&declared_types_source(&long)).expect("the program compiles");
    let config = config(false);
    let table = |harness: &TestHarness| {
        let state = Arc::new(harness.runtime().snapshot().expect("the program's state"));
        let snapshot = crate::debug::DebugSnapshot {
            storage: VariableStorage::new(),
            now: Duration::ZERO,
            compiled: Some(Arc::clone(&state)),
        };
        let symbols = build_runtime_symbol_snapshot(&config, &snapshot).expect("symbol table");
        (symbols, state)
    };

    harness.cycle();
    let (first, _) = table(&harness);
    let published = first
        .symbols
        .iter()
        .map(|symbol| {
            (
                symbol.name.as_str(),
                symbol.data_type.source_name.as_str(),
                symbol.byte_size,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        published,
        vec![
            ("global.Msg", "STRING(255)", 256),
            ("global.Names", "ARRAY [1..2] OF STRING(20)", 42),
            ("global.Plain", "STRING(80)", 81),
            ("global.Scans", "INT", 2),
        ],
        "each global as its declared type gives it, and Log, over the limit, left out"
    );

    harness.cycle();
    let (second, state) = table(&harness);
    assert_eq!(
        second, first,
        "the table must not change with the text that a STRING holds"
    );
    let msg = second
        .symbols
        .iter()
        .find(|symbol| symbol.name == "global.Msg")
        .expect("Msg");
    let bytes = read_symbol_bytes(&config, msg, |name| state.value(name)).expect("read Msg");
    let mut expected = long.into_bytes();
    expected.resize(256, 0);
    assert_eq!(
        bytes, expected,
        "Msg reads as its 100 characters and 156 zero bytes"
    );
}
