//! `s7.toml` against specification 51 §4, with the refusals worded as §4 item 5 words them.

use super::*;
use trust_s7::Area;

/// The file of §4's example: the connection `press1` with a read point and a write point.
const PRESS1: &str = r#"
[[connections]]
name = "press1"
host = "10.0.1.7"
rack = 0
slot = 1

[[connections.points]]
var = "press1_speed"
address = "DB10.DBD4"
type = "REAL"

[[connections.points]]
var = "press1_setpoint"
address = "DB10.DBD8"
type = "REAL"
access = "write"
"#;

fn refusal(text: &str) -> String {
    parse_s7_toml(text).expect_err("the file is wrong").0
}

/// The example of §4 reads as written, with the defaults of §4 item 1 where it names none: port
/// 102, a PDU size of 960, a cycle of 100 ms, a timeout and a retry of 5,000 ms, and the TSAPs of
/// §10 item 3 for a PG connection to rack 0, slot 1: `01 00` and `01 01`. A default of another
/// value, or TSAPs for another slot, would reach no CPU or the wrong one.
#[test]
fn the_example_reads_with_the_defaults_of_the_table() {
    let config = parse_s7_toml(PRESS1).unwrap();
    let [press1] = &config.connections[..] else {
        panic!("one connection");
    };
    assert_eq!(press1.name, "press1");
    assert_eq!(press1.host, "10.0.1.7");
    assert_eq!(press1.port, 102);
    assert_eq!(
        press1.route,
        Route::RackSlot {
            rack: 0,
            slot: 1,
            kind: ConnectionType::Pg
        }
    );
    assert_eq!(
        press1.tsaps,
        Tsaps {
            local: 0x0100,
            remote: 0x0101
        }
    );
    assert_eq!(
        (
            press1.pdu_size,
            press1.cycle_ms,
            press1.timeout_ms,
            press1.retry_ms
        ),
        (960, 100, 5_000, 5_000)
    );
    assert_eq!(press1.route_text(), "rack 0, slot 1");
    let [speed, setpoint] = &press1.points[..] else {
        panic!("two points");
    };
    assert_eq!(speed.var, "press1_speed");
    assert_eq!(speed.ty, PointType::Real);
    assert_eq!(speed.access, Access::Read);
    assert_eq!(speed.address.area, Area::DataBlock(10));
    assert_eq!(speed.address.byte, 4);
    assert_eq!(setpoint.access, Access::Write);
    assert_eq!(setpoint.address.byte, 8);
}

/// A file with no connection is valid and opens none (§4 item 5); an empty file is such a file.
#[test]
fn a_file_without_a_connection_is_valid() {
    assert_eq!(parse_s7_toml("").unwrap().connections.len(), 0);
    assert_eq!(
        parse_s7_toml("# nothing yet\n").unwrap(),
        S7Config::default()
    );
}

/// §4 item 5's own example, word for word: a `REAL` at a word address. A refusal that left out the
/// connection, the point or the address to write would send the engineer searching.
#[test]
fn a_word_address_for_a_real_is_refused_as_the_specification_words_it() {
    let text = PRESS1.replace("DB10.DBD4", "DB10.DBW4");
    assert_eq!(
        refusal(&text),
        "s7.toml: connection 'press1': point 'press1_speed': address 'DB10.DBW4' is a word and \
         REAL takes a double word: write DB10.DBD4"
    );
}

/// Each type needs the width of §4 item 4: a `BOOL` a bit, an `LREAL` and a string the byte that
/// they start at. The refusal says what the type takes.
#[test]
fn the_width_of_each_type_is_checked_and_worded() {
    let point = |address: &str, ty: &str| {
        refusal(&format!(
            "[[connections]]\nname = \"a\"\nhost = \"h\"\nslot = 1\n[[connections.points]]\nvar = \"v\"\naddress = \"{address}\"\ntype = \"{ty}\"\n"
        ))
    };
    assert_eq!(
        point("MB10", "BOOL"),
        "s7.toml: connection 'a': point 'v': address 'MB10' is a byte and BOOL takes a bit: write M10.0"
    );
    assert_eq!(
        point("DB1.DBW0", "LREAL"),
        "s7.toml: connection 'a': point 'v': address 'DB1.DBW0' is a word and LREAL takes a byte address, the first of its 8 bytes: write DB1.DBB0"
    );
    assert_eq!(
        point("IW2", "STRING[8]"),
        "s7.toml: connection 'a': point 'v': address 'IW2' is a word and STRING[8] takes a byte address, the first of its 10 bytes: write IB2"
    );
    assert_eq!(
        point("QD4", "INT"),
        "s7.toml: connection 'a': point 'v': address 'QD4' is a double word and INT takes a word: write QW4"
    );
}

/// TSAPs in place of rack, slot and connection type, as a LOGO! needs them; hexadecimal numbers
/// are TOML's own. Giving both forms, or one TSAP, is refused, so that a connection never
/// reaches a CPU other than the one the file seems to name.
#[test]
fn tsaps_replace_rack_slot_and_type() {
    let tsaps = "[[connections]]\nname = \"logo\"\nhost = \"10.0.1.9\"\nlocal_tsap = 0x0100\nremote_tsap = 0x0200\n";
    let config = parse_s7_toml(tsaps).unwrap();
    assert_eq!(config.connections[0].route, Route::Tsaps);
    assert_eq!(
        config.connections[0].tsaps,
        Tsaps {
            local: 0x0100,
            remote: 0x0200
        }
    );
    assert_eq!(config.connections[0].route_text(), "TSAP 0x0100/0x0200");
    assert_eq!(
        refusal(&format!("{tsaps}slot = 1\n")),
        "s7.toml: connection 'logo': give rack, slot and connection_type, or both TSAPs, not both: the TSAPs replace them"
    );
    assert_eq!(
        refusal("[[connections]]\nname = \"logo\"\nhost = \"h\"\nlocal_tsap = 256\n"),
        "s7.toml: connection 'logo': local_tsap and remote_tsap come together: write both, or rack and slot"
    );
    assert_eq!(
        refusal("[[connections]]\nname = \"logo\"\nhost = \"h\"\nlocal_tsap = 256\nremote_tsap = 70000\n"),
        "s7.toml: connection 'logo': remote_tsap = 70000 is out of range: write 0 to 65535"
    );
}

/// The connection type changes the remote TSAP's high byte: `op` is `02`, `basic` is `03`, `pg`
/// `01` (§10 item 3); rack 1 and slot 2 make `1 × 32 + 2 = 34 = 0x22`.
#[test]
fn the_connection_type_and_the_rack_and_slot_make_the_remote_tsap() {
    let text = |extra: &str| {
        format!("[[connections]]\nname = \"c\"\nhost = \"h\"\nrack = 1\nslot = 2\n{extra}")
    };
    let remote = |extra: &str| {
        parse_s7_toml(&text(extra)).unwrap().connections[0]
            .tsaps
            .remote
    };
    assert_eq!(remote(""), 0x0122);
    assert_eq!(remote("connection_type = \"op\"\n"), 0x0222);
    assert_eq!(remote("connection_type = \"BASIC\"\n"), 0x0322);
    assert_eq!(
        refusal(&text("connection_type = \"hmi\"\n")),
        "s7.toml: connection 'c': connection_type 'hmi' is no kind of connection: write \"pg\", \"op\" or \"basic\""
    );
}

/// §4 item 1's ranges: the port 1 to 65,535, the rack 0 to 7, the slot 0 to 31, the PDU size 240
/// to 960, a cycle and a timeout of at least 1 ms and a retry of at least 100 ms. Each limit and
/// the value beside it, so that a boundary one off in either direction shows.
#[test]
fn each_number_has_the_range_of_the_table() {
    let with =
        |extra: &str| format!("[[connections]]\nname = \"c\"\nhost = \"h\"\nslot = 1\n{extra}");
    for ok in [
        "port = 1",
        "port = 65535",
        "rack = 7",
        "pdu_size = 240",
        "pdu_size = 960",
        "cycle_ms = 1",
        "timeout_ms = 1",
        "retry_ms = 100",
    ] {
        assert!(parse_s7_toml(&with(ok)).is_ok(), "{ok}");
    }
    for (bad, words) in [
        ("port = 0", "port = 0 is out of range: write 1 to 65535"),
        (
            "port = 65536",
            "port = 65536 is out of range: write 1 to 65535",
        ),
        ("rack = 8", "rack = 8 is out of range: write 0 to 7"),
        (
            "pdu_size = 239",
            "pdu_size = 239 is out of range: write 240 to 960",
        ),
        (
            "pdu_size = 961",
            "pdu_size = 961 is out of range: write 240 to 960",
        ),
        ("cycle_ms = 0", "cycle_ms = 0 is too small: write 1 or more"),
        (
            "timeout_ms = 0",
            "timeout_ms = 0 is too small: write 1 or more",
        ),
        (
            "retry_ms = 99",
            "retry_ms = 99 is too small: write 100 or more",
        ),
    ] {
        assert_eq!(
            refusal(&with(bad)),
            format!("s7.toml: connection 'c': {words}"),
            "{bad}"
        );
    }
    assert_eq!(
        refusal("[[connections]]\nname = \"c\"\nhost = \"h\"\nslot = 32\n"),
        "s7.toml: connection 'c': slot = 32 is out of range: write 0 to 31"
    );
}

/// A connection needs its name, its host and its slot (or its TSAPs), and says what is missing.
#[test]
fn a_connection_without_its_name_host_or_slot_is_refused() {
    assert_eq!(
        refusal("[[connections]]\nhost = \"h\"\nslot = 1\n"),
        "s7.toml: connection 1: name is required: the link is s7:<name>"
    );
    assert_eq!(
        refusal("[[connections]]\nname = \"c\"\nslot = 1\n"),
        "s7.toml: connection 'c': host is required: the CPU's IPv4 address or host name"
    );
    assert_eq!(
        refusal("[[connections]]\nname = \"c\"\nhost = \"h\"\n"),
        "s7.toml: connection 'c': slot is required: 1 for an S7-1200 or S7-1500, 2 for an S7-300; an S7-400's slot is in its hardware configuration"
    );
}

/// Names are 1 to 40 letters, digits, `_` and `-` and unique without regard to case; a host that
/// holds its port, or is no IPv4 address, is refused with what to write.
#[test]
fn names_and_hosts_are_checked() {
    assert_eq!(
        refusal("[[connections]]\nname = \"a b\"\nhost = \"h\"\nslot = 1\n"),
        "s7.toml: connection 'a b': the name is 1 to 40 letters, digits, _ and -"
    );
    let long = "n".repeat(41);
    assert!(refusal(&format!(
        "[[connections]]\nname = \"{long}\"\nhost = \"h\"\nslot = 1\n"
    ))
    .contains("1 to 40"));
    let forty = "n".repeat(40);
    assert!(parse_s7_toml(&format!(
        "[[connections]]\nname = \"{forty}\"\nhost = \"h\"\nslot = 1\n"
    ))
    .is_ok());
    assert_eq!(
        refusal(
            "[[connections]]\nname = \"Press\"\nhost = \"h\"\nslot = 1\n[[connections]]\nname = \"press\"\nhost = \"h\"\nslot = 1\n"
        ),
        "s7.toml: connection 'press': the name is used by another connection: names are unique in the file, without regard to case"
    );
    assert_eq!(
        refusal("[[connections]]\nname = \"c\"\nhost = \"10.0.1.7:102\"\nslot = 1\n"),
        "s7.toml: connection 'c': host '10.0.1.7:102' holds a port: write host = \"10.0.1.7\" and port = 102"
    );
    assert_eq!(
        refusal("[[connections]]\nname = \"c\"\nhost = \"10.0.1.300\"\nslot = 1\n"),
        "s7.toml: connection 'c': host '10.0.1.300' is no IPv4 address: write four numbers from 0 to 255 with dots, such as 10.0.1.7"
    );
    assert!(parse_s7_toml(
        "[[connections]]\nname = \"c\"\nhost = \"plc-1.example.net\"\nslot = 1\n"
    )
    .is_ok());
}

/// A global is bound once in the whole file (§4 item 2), also in another connection and in
/// another case: two points that write one global would fight over it.
#[test]
fn a_global_is_bound_once_in_the_whole_file() {
    let text = "[[connections]]\nname = \"a\"\nhost = \"h\"\nslot = 1\n[[connections.points]]\nvar = \"Speed\"\naddress = \"MD0\"\ntype = \"REAL\"\n[[connections]]\nname = \"b\"\nhost = \"h\"\nslot = 1\n[[connections.points]]\nvar = \"speed\"\naddress = \"MD4\"\ntype = \"REAL\"\n";
    assert_eq!(
        refusal(text),
        "s7.toml: connection 'b': point 'speed': the global is bound by another point: a global is bound once in the whole file"
    );
}

/// A point's keys are checked and worded: its address, its type and its access.
#[test]
fn a_points_address_type_and_access_are_refused_with_their_reasons() {
    let point = |lines: &str| {
        refusal(&format!(
            "[[connections]]\nname = \"a\"\nhost = \"h\"\nslot = 1\n[[connections.points]]\n{lines}"
        ))
    };
    assert_eq!(
        point("address = \"MD0\"\ntype = \"REAL\"\n"),
        "s7.toml: connection 'a': point 1: var is required: the name of the program's global"
    );
    assert_eq!(
        point("var = \"1x\"\naddress = \"MD0\"\ntype = \"REAL\"\n"),
        "s7.toml: connection 'a': point '1x': var '1x' is no name of a global: write letters, digits and _, not starting with a digit"
    );
    assert_eq!(
        point("var = \"v\"\ntype = \"REAL\"\n"),
        "s7.toml: connection 'a': point 'v': address is required: where the value lies in the CPU, such as DB10.DBD4"
    );
    assert_eq!(
        point("var = \"v\"\naddress = \"DB0.DBD0\"\ntype = \"REAL\"\n"),
        "s7.toml: connection 'a': point 'v': address 'DB0.DBD0': a data block's number is 1 to 65,535"
    );
    assert_eq!(
        point("var = \"v\"\naddress = \"MD0\"\n"),
        "s7.toml: connection 'a': point 'v': type is required: the global's IEC type, such as REAL"
    );
    assert!(point("var = \"v\"\naddress = \"MB0\"\ntype = \"STRING\"\n")
        .contains("type 'STRING': a STRING needs the length the CPU declares it with"));
    assert!(point("var = \"v\"\naddress = \"MB0\"\ntype = \"DATE\"\n")
        .contains("type 'DATE': it is no S7 type"));
    assert_eq!(
        point("var = \"v\"\naddress = \"MD0\"\ntype = \"REAL\"\naccess = \"readwrite\"\n"),
        "s7.toml: connection 'a': point 'v': access 'readwrite' is no access: write \"read\" or \"write\""
    );
}

/// A key that the file does not know, such as a misspelt `cycle_msec`, is refused rather than
/// ignored: the engineer would believe the cycle was set.
#[test]
fn an_unknown_key_is_refused() {
    let error = refusal("[[connections]]\nname = \"c\"\nhost = \"h\"\nslot = 1\ncycle_msec = 50\n");
    assert!(error.starts_with("s7.toml: "), "{error}");
    assert!(error.contains("cycle_msec"), "{error}");
    let error = refusal("[[connection]]\nname = \"c\"\n");
    assert!(error.contains("connection"), "{error}");
}

/// Every type of §4 item 4's table at its own width reads, and an 8-byte type or a string at a
/// byte address, whether the area is a data block, flags, inputs or outputs.
#[test]
fn every_type_reads_at_its_own_width() {
    let mut points = String::new();
    for (index, (address, ty)) in [
        ("DB1.DBX0.1", "BOOL"),
        ("DB1.DBB1", "BYTE"),
        ("DB1.DBB2", "sint"),
        ("DB1.DBB3", "USINT"),
        ("DB1.DBB4", "CHAR"),
        ("DB1.DBW6", "WORD"),
        ("DB1.DBW8", "INT"),
        ("DB1.DBW10", "UINT"),
        ("DB1.DBD12", "DWORD"),
        ("DB1.DBD16", "DINT"),
        ("DB1.DBD20", "UDINT"),
        ("%MD24", "REAL"),
        ("MD28", "TIME"),
        ("QB32", "LWORD"),
        ("IB40", "LINT"),
        ("EB48", "ULINT"),
        ("AB56", "LREAL"),
        ("MB64", "STRING[40]"),
    ]
    .into_iter()
    .enumerate()
    {
        points.push_str(&format!(
            "[[connections.points]]\nvar = \"v{index}\"\naddress = \"{address}\"\ntype = \"{ty}\"\n"
        ));
    }
    let text = format!("[[connections]]\nname = \"all\"\nhost = \"h\"\nslot = 1\n{points}");
    let config = parse_s7_toml(&text).unwrap();
    assert_eq!(config.connections[0].points.len(), 18);
    assert_eq!(config.connections[0].points[17].ty, PointType::String(40));
}
