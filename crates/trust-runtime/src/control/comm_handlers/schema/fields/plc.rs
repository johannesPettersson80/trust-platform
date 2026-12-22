//! The forms of a PLC of another vendor that the runtime reads and writes itself: a Siemens S7
//! (`s7.toml`, specification 51 §4) and a Logix controller over EtherNet/IP (`enip.toml`,
//! specification 50 §5). A form holds the settings of one PLC; those that nearly nobody changes
//! are advanced.

use serde_json::json;

use super::{advanced, asked, enum_field, field, number_field, CommFieldSchema};

const HOUR_MS: i64 = 3_600_000;

fn name() -> CommFieldSchema {
    asked(
        field(
            "name",
            "Name",
            "string",
            json!("plc"),
            true,
            "What you call this PLC. Use letters, digits, - and _.",
        ),
        "Press_1",
    )
}

fn host(help: &'static str) -> CommFieldSchema {
    asked(
        field("host", "Address", "string", json!("127.0.0.1"), true, help),
        "192.168.0.10",
    )
}

pub(in super::super) fn s7_fields() -> Vec<CommFieldSchema> {
    use crate::s7::{
        DEFAULT_CYCLE_MS, DEFAULT_PDU_SIZE, DEFAULT_PORT, DEFAULT_RETRY_MS, DEFAULT_TIMEOUT_MS,
        SHORTEST_RETRY_MS, SMALLEST_PDU_SIZE,
    };
    let ms = |value: u64| i64::try_from(value).unwrap_or(HOUR_MS);
    vec![
        name(),
        host(
            "The PLC's IP address. An S7-1200 or S7-1500 must permit PUT/GET access: in TIA Portal \
             under Protection & Security.",
        ),
        number_field(
            "slot",
            "Slot",
            1,
            0,
            31,
            "1 for an S7-1200 or S7-1500, 2 for an S7-300. The hardware configuration shows the \
             slot of an S7-400.",
        ),
        field(
            "points",
            "Variables",
            "json_array",
            json!([]),
            false,
            "Each one links a variable of your program to a value in the PLC. A data block must \
             have Optimized block access turned off.",
        ),
        advanced(number_field(
            "rack",
            "Rack",
            0,
            0,
            7,
            "It is 0 for nearly every PLC.",
        )),
        advanced(number_field(
            "port",
            "Port",
            i64::from(DEFAULT_PORT),
            1,
            65_535,
            "The TCP port of the PLC.",
        )),
        advanced(enum_field(
            "connection_type",
            "Connects as",
            "pg",
            vec!["pg", "op", "basic"],
            "A PLC keeps some connections free for each kind. Choose another kind when it has none \
             left.",
        )),
        advanced(number_field(
            "cycle_ms",
            "Reads every (ms)",
            ms(DEFAULT_CYCLE_MS),
            1,
            HOUR_MS,
            "How often the variables are read. A shorter time costs the PLC more work.",
        )),
        advanced(number_field(
            "timeout_ms",
            "Timeout (ms)",
            ms(DEFAULT_TIMEOUT_MS),
            1,
            HOUR_MS,
            "How long the runtime waits for an answer.",
        )),
        advanced(number_field(
            "retry_ms",
            "Tries again after (ms)",
            ms(DEFAULT_RETRY_MS),
            ms(SHORTEST_RETRY_MS),
            HOUR_MS,
            "How long the runtime waits after a failure before it connects again.",
        )),
        advanced(number_field(
            "pdu_size",
            "Largest message (bytes)",
            i64::from(DEFAULT_PDU_SIZE),
            i64::from(SMALLEST_PDU_SIZE),
            i64::from(DEFAULT_PDU_SIZE),
            "The PLC may answer with less.",
        )),
    ]
}

pub(in super::super) fn enip_fields() -> Vec<CommFieldSchema> {
    use crate::enip::{
        DEFAULT_CYCLE_MS, DEFAULT_PORT, DEFAULT_RETRY_MS, DEFAULT_TIMEOUT_MS, MIN_CYCLE_MS,
        MIN_RETRY_MS, MIN_TIMEOUT_MS,
    };
    let ms = |value: u64| i64::try_from(value).unwrap_or(HOUR_MS);
    vec![
        name(),
        host("The controller's IP address, or that of its Ethernet module."),
        field(
            "points",
            "Variables",
            "json_array",
            json!([]),
            false,
            "Each one links a variable of your program to a tag of the controller. Add at least one.",
        ),
        advanced(number_field(
            "slot",
            "Slot",
            0,
            0,
            255,
            "Where the controller is in the chassis. It is 0 for a CompactLogix.",
        )),
        advanced(number_field(
            "port",
            "Port",
            i64::from(DEFAULT_PORT),
            1,
            65_535,
            "The TCP port of the controller.",
        )),
        advanced(number_field(
            "cycle_ms",
            "Reads every (ms)",
            ms(DEFAULT_CYCLE_MS),
            ms(MIN_CYCLE_MS),
            HOUR_MS,
            "How often the variables are read. A shorter time costs the controller more work.",
        )),
        advanced(number_field(
            "timeout_ms",
            "Timeout (ms)",
            ms(DEFAULT_TIMEOUT_MS),
            ms(MIN_TIMEOUT_MS),
            HOUR_MS,
            "How long the runtime waits for an answer.",
        )),
        advanced(number_field(
            "retry_ms",
            "Tries again after (ms)",
            ms(DEFAULT_RETRY_MS),
            ms(MIN_RETRY_MS),
            HOUR_MS,
            "How long the runtime waits after a failure before it connects again.",
        )),
    ]
}
