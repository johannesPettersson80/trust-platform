//! The points of an OPC UA and an ADS client connection on globals of the types that the protocol
//! has no type of its own for (specification 11, "OPC UA client configuration, trust, and one-shot
//! operation integrity" and "ADS client configuration and activation").

use trust_ads_core::ArrayDimension;

use super::*;
use crate::value::{ArrayValue, EnumValue};

/// The program of a test: its enumeration, a type derived from it and a type with named values.
const TYPES: &str = "TYPE Mode : (Idle := 1, Running := 2, Stopped := -3); END_TYPE\n\
     TYPE Derived : Mode; END_TYPE\nTYPE Amount : UINT (Low := 5, High := 40000); END_TYPE\n";

/// The harness of a program with `globals`, which gives them `values` once `go` is TRUE.
fn rig(globals: &str, values: &str) -> Linked {
    let body = format!("IF go THEN {values} END_IF;");
    let globals = format!("go : BOOL; {globals}");
    let source = format!("{TYPES}{}", program(&globals, &body));
    Linked {
        harness: TestHarness::from_source(&source).expect("the program builds"),
        libraries: &[],
        give: Box::new(|_| ()),
        taken: Box::new(|| None),
    }
}

/// The value `name` of the enumeration `Mode`, whose number is `number`.
fn mode(name: &str, number: i64) -> Value {
    Value::Enum(Box::new(EnumValue::from_canonical_parts(
        "Mode".into(),
        name.into(),
        number,
    )))
}

/// Whether `held` is `expected`; two values of an enumeration by their names and numbers.
fn same(held: &Value, expected: &Value) -> bool {
    match (held, expected) {
        (Value::Enum(held), Value::Enum(expected)) => {
            held.numeric_value() == expected.numeric_value()
                && held
                    .variant_name()
                    .eq_ignore_ascii_case(expected.variant_name())
        }
        (Value::Array(held), Value::Array(expected)) => {
            held.dimensions() == expected.dimensions()
                && held
                    .elements()
                    .iter()
                    .zip(expected.elements())
                    .all(|(held, expected)| same(held, expected))
        }
        _ => held == expected,
    }
}

/// A global, its type, its point's type, a sample of the node, what the global then holds, what the program sets, and
/// what the node then gets.
type Row = (
    &'static str,
    &'static str,
    &'static str,
    Value,
    Value,
    &'static str,
    OpcUaVariant,
);

/// The types of the server's projection (specification 11), worked out from it by hand.
fn projected() -> [Row; 17] {
    let text = |text: &str| Value::String(text.into());
    let string = |text: &str| OpcUaVariant::String(text.into());
    [
        (
            "tiny",
            "SINT",
            "int",
            Value::Int(-128),
            Value::SInt(-128),
            "SINT#100",
            OpcUaVariant::Int16(100),
        ),
        (
            "small",
            "USINT",
            "uint",
            Value::UInt(255),
            Value::USInt(255),
            "USINT#200",
            OpcUaVariant::UInt16(200),
        ),
        (
            "pins",
            "BYTE",
            "uint",
            Value::UInt(0x81),
            Value::Byte(0x81),
            "BYTE#16#F0",
            OpcUaVariant::UInt16(0xF0),
        ),
        (
            "tiny8",
            "SINT",
            "sint",
            Value::SInt(-128),
            Value::SInt(-128),
            "SINT#100",
            OpcUaVariant::SByte(100),
        ),
        (
            "small8",
            "USINT",
            "usint",
            Value::USInt(255),
            Value::USInt(255),
            "USINT#200",
            OpcUaVariant::Byte(200),
        ),
        (
            "pins8",
            "BYTE",
            "byte",
            Value::USInt(0x81),
            Value::Byte(0x81),
            "BYTE#16#F0",
            OpcUaVariant::Byte(0xF0),
        ),
        (
            "bits16",
            "WORD",
            "uint",
            Value::UInt(0xFFFE),
            Value::Word(0xFFFE),
            "WORD#16#8001",
            OpcUaVariant::UInt16(0x8001),
        ),
        (
            "bits32",
            "DWORD",
            "udint",
            Value::UDInt(0xFFFF_FFFE),
            Value::DWord(0xFFFF_FFFE),
            "DWORD#16#80000001",
            OpcUaVariant::UInt32(0x8000_0001),
        ),
        (
            "bits64",
            "LWORD",
            "ulint",
            Value::ULInt(u64::MAX),
            Value::LWord(u64::MAX),
            "LWORD#16#8000000000000001",
            OpcUaVariant::UInt64(0x8000_0000_0000_0001),
        ),
        (
            "label",
            "WSTRING[10]",
            "string",
            text("Öl 5"),
            Value::WString("Öl 5".into()),
            "WSTRING#\"leer\"",
            string("leer"),
        ),
        (
            "letter",
            "CHAR",
            "string",
            text("é"),
            Value::Char(0xE9),
            "CHAR#'Z'",
            string("Z"),
        ),
        (
            "sign",
            "WCHAR",
            "string",
            text("Ω"),
            Value::WChar(0x03A9),
            "WCHAR#\"A\"",
            string("A"),
        ),
        (
            "state",
            "Mode",
            "string",
            text("running"),
            mode("Running", 2),
            "Mode#Stopped",
            string("Stopped"),
        ),
        (
            "other",
            "Derived",
            "string",
            text("Stopped"),
            mode("Stopped", -3),
            "Mode#Idle",
            string("Idle"),
        ),
        (
            "short",
            "STRING[5]",
            "string",
            text("abcdefgh"),
            text("abcde"),
            "'xyz'",
            string("xyz"),
        ),
        (
            "ranged",
            "INT (0..20)",
            "int",
            Value::Int(20),
            Value::Int(20),
            "INT#3",
            OpcUaVariant::Int16(3),
        ),
        (
            "quantity",
            "Amount",
            "uint",
            Value::UInt(7),
            Value::UInt(7),
            "Amount#High",
            OpcUaVariant::UInt16(40000),
        ),
    ]
}

/// Specification 11: a point fills a global of every type that the server's projection gives the
/// point's type, and the program's value goes back to the node. A text of 8 characters fills a
/// `STRING[5]` with the first 5, and no value that came from the server goes back to it. Catches
/// checklist G909: a point whose global stays at its initial value although the server reports, and a
/// cut text that overwrites the server's.
#[test]
fn an_opc_ua_point_fills_a_global_of_each_type_of_the_projection() {
    let rows = projected();
    let globals: String = rows
        .iter()
        .map(|row| format!("{} : {}; ", row.0, row.1))
        .collect();
    let sets: String = rows
        .iter()
        .map(|row| format!("{} := {}; ", row.0, row.5))
        .collect();
    let mut points: Vec<_> = (3..)
        .zip(&rows)
        .map(|(node, row)| (row.0, node, row.2, "read_write"))
        .collect();
    points.push(("go", 2, "bool", "read"));
    let server = Arc::new(OpcUaNodes::default());
    let mut rig = rig(&globals, &sets);
    connect_opcua(&mut rig.harness, &server, &points);
    // Each point first gives the server its global's initial value.
    rig.scan_until("the initial values", |_| {
        server.held.lock().expect("the nodes").len() == rows.len()
    });
    server.held.lock().expect("the nodes").clear();

    let give = |var: &str, value: &Value| {
        server
            .samples
            .lock()
            .expect("the values")
            .insert(var.into(), value.clone())
    };
    for row in &rows {
        give(row.0, &row.3);
    }
    for row in &rows {
        rig.scan_until(&format!("{:?} in {} : {}", row.4, row.0, row.1), |rig| {
            same(&rig.global(row.0), &row.4)
        });
    }
    for _ in 0..20 {
        rig.scan();
    }
    assert_eq!(*server.held.lock().expect("the nodes"), BTreeMap::new());

    give("go", &Value::Bool(true));
    for row in &rows {
        rig.scan_until(&format!("{:?} from {} : {}", row.6, row.0, row.1), |_| {
            server.held.lock().expect("the nodes").get(row.0) == Some(&row.6)
        });
    }
}

/// Specification 11: a global of another width or sign than the point's type refuses the start, with
/// both named. Of the points of 8 bits a `sint` one binds a `SINT` alone, a `usint` one a `USINT` or a
/// `BYTE`. Catches a point that starts and faults at the first value it exchanges.
#[test]
fn an_opc_ua_point_refuses_a_global_of_another_width_or_sign() {
    for (global, point, expects) in [
        ("INT", "sint", "SINT"),
        ("USINT", "sbyte", "SINT"),
        ("SINT", "usint", "USINT"),
        ("WORD", "byte", "USINT"),
        ("USINT", "int", "INT"),
        ("SINT", "uint", "UINT"),
        ("Mode", "int", "INT"),
    ] {
        let mut rig = rig(&format!("held : {global};"), ";");
        let config = opcua_config(&[("held", 1, point, "read")]);
        let config = parse_opcua_client_toml(&config).expect("an opcua_client.toml");
        let refused = rig.harness.runtime_mut().start_opcua_client_connection(
            &config.connections[0],
            OpcUaServer(Arc::default()),
            Duration::from_millis(1),
        );
        let refused = refused.expect_err(point).to_string();
        let why = format!("global 'held' is {global}, but point expects {expects}");
        assert!(refused.contains(&why), "{refused}");
    }
}

/// Specification 11 §6.7.1: after an online change a point fills its global as the changed program
/// declares it. The change gives `Mode` the value `Paused` = 7 and `label` 8 characters in place of 5,
/// so the server's "Paused" and "abcdefgh" fill them whole. Catches a point that goes on with the types
/// of the program before the change: "Paused" would fault it, and the text would stay cut.
#[test]
fn an_opc_ua_point_goes_on_with_the_changed_type_of_its_global() {
    let server = Arc::new(OpcUaNodes::default());
    let mut rig = rig("state : Mode; label : STRING[5];", ";");
    connect_opcua(
        &mut rig.harness,
        &server,
        &[
            ("state", 1, "string", "read"),
            ("label", 2, "string", "read"),
        ],
    );
    let report = |state: &str| {
        let mut samples = server.samples.lock().expect("the values");
        for (var, text) in [("state", state), ("label", "abcdefgh")] {
            samples.insert(var.into(), Value::String(text.into()));
        }
    };
    let holds = |rig: &Linked, state: &Value, label: &str| {
        same(&rig.global("state"), state) && rig.global("label") == Value::String(label.into())
    };
    report("Running");
    rig.scan_until("the values of the first program", |rig| {
        holds(rig, &mode("Running", 2), "abcde")
    });
    let types = TYPES.replace("Stopped := -3", "Stopped := -3, Paused := 7");
    let changed = program("go : BOOL; state : Mode; label : STRING[8];", ";");
    rig.harness
        .reload_source(&format!("{types}{changed}"))
        .expect("the change fits the points");
    report("Paused");
    rig.scan_until("the values of the changed program", |rig| {
        holds(rig, &mode("Paused", 7), "abcdefgh")
    });
}

/// Specification 11: an ADS point on an enumeration exchanges the number of the enumeration's value,
/// also in the elements of an array, with the same bits for a signed and an unsigned type. The
/// device's `INT` 2 is `Running`; the `UINT` 65533 has the bits of -3 and is `Stopped`; the array
/// 1, 2, -3 is `Idle`, `Running`, `Stopped`. The program's `Stopped` goes out as -3 and as 65533.
/// Catches checklist G908: a point that starts and never exchanges a value.
#[test]
fn an_ads_point_exchanges_the_number_of_an_enumerations_value() {
    let array = |elements: Vec<Value>| {
        Value::Array(Box::new(ArrayValue::from_canonical_parts(
            elements,
            vec![(1, 3)],
        )))
    };
    let (idle, running, stopped) = (mode("Idle", 1), mode("Running", 2), mode("Stopped", -3));
    let ints = |numbers: [i16; 3]| array(numbers.map(Value::Int).to_vec());
    let rows = [
        (
            "state",
            "Mode",
            "INT",
            2,
            Value::Int(2),
            running.clone(),
            "Mode#Stopped",
            Value::Int(-3),
        ),
        (
            "bits",
            "Derived",
            "UINT",
            2,
            Value::UInt(65533),
            stopped.clone(),
            "Mode#Idle",
            Value::UInt(1),
        ),
        (
            "back",
            "Mode",
            "UINT",
            2,
            Value::UInt(1),
            idle.clone(),
            "Mode#Stopped",
            Value::UInt(65533),
        ),
        (
            "states",
            "ARRAY[1..3] OF Mode",
            "INT",
            6,
            ints([1, 2, -3]),
            array(vec![idle.clone(), running, stopped.clone()]),
            "wanted",
            ints([-3, 1, -3]),
        ),
    ];
    let globals: String = rows
        .iter()
        .map(|row| format!("{} : {}; ", row.0, row.1))
        .collect();
    let globals =
        globals + "wanted : ARRAY[1..3] OF Mode := [Mode#Stopped, Mode#Idle, Mode#Stopped]; ";
    let sets: String = rows
        .iter()
        .map(|row| format!("{} := {}; ", row.0, row.6))
        .collect();
    let mut config = "[[connections]]\nname = \"line1\"\ntarget_net_id = \"5.23.91.12.1.1\"\n\
         host = \"192.168.10.5\"\nams_port = 851\ntransport = \"plain\"\n\
         insecure_transport = true\n\
         [[connections.points]]\nsymbol = \"MAIN.go\"\nvar = \"go\"\ntype = \"BOOL\"\n"
        .to_owned();
    let symbol = |name: &str, data_type, size| {
        SymbolDescriptor::new(format!("MAIN.{name}"), data_type, 0x4020, 0, size)
            .with_flag(SymbolFlag::Read)
            .with_flag(SymbolFlag::Write)
    };
    let mut symbols = vec![symbol(
        "go",
        AdsDataTypeDescriptor::scalar("BOOL", IecDataType::Bool),
        1,
    )];
    for row in &rows {
        config += &format!(
            "[[connections.points]]\nsymbol = \"MAIN.{0}\"\nvar = \"{0}\"\ntype = \"{1}\"\n\
             access = \"read_write\"\n",
            row.0, row.2
        );
        let unsigned = row.2 == "UINT";
        let scalar = if unsigned {
            IecDataType::Uint
        } else {
            IecDataType::Int
        };
        let mut data_type = AdsDataTypeDescriptor::scalar(row.2, scalar);
        if row.3 == 6 {
            config += "dimensions = [{ lower = 1, upper = 3 }]\n";
            data_type = data_type.with_dimensions(vec![ArrayDimension { lower: 1, upper: 3 }]);
        }
        symbols.push(symbol(row.0, data_type, row.3));
    }
    let (values, given) = (Values::default(), Values::default());
    let device = AdsDevice {
        mock: MockAdsTransport::new(symbols),
        values: Arc::clone(&values),
        given: Arc::clone(&given),
    };
    let config = parse_ads_toml(&config).expect("an ads.toml");
    let mut rig = rig(&globals, &sets);
    rig.harness
        .runtime_mut()
        .start_ads_connection(&config.connections[0], device, Duration::from_millis(1))
        .expect("the points bind the globals");

    let give = |point: &str, value: &Value| {
        values
            .lock()
            .expect("the values")
            .insert(point.into(), value.clone())
    };
    // Each point first gives the device its global's initial value.
    rig.scan_until("the initial values", |_| {
        given.lock().expect("the values").len() == rows.len()
    });
    given.lock().expect("the values").clear();
    for row in &rows {
        give(row.0, &row.4);
    }
    for row in &rows {
        rig.scan_until(&format!("{:?} in {} : {}", row.5, row.0, row.1), |rig| {
            same(&rig.global(row.0), &row.5)
        });
    }
    for _ in 0..20 {
        rig.scan();
    }
    assert_eq!(*given.lock().expect("the values"), BTreeMap::new());

    give("go", &Value::Bool(true));
    for row in &rows {
        rig.scan_until(&format!("{:?} from {} : {}", row.7, row.0, row.1), |_| {
            given.lock().expect("the values").get(row.0) == Some(&row.7)
        });
    }
}
