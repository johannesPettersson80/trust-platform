//! The forms of the inputs and outputs of the runtime's own computer or board: analog, PWM,
//! counter and CAN (specification 11 §6.5, "Analog, PWM, counter and CAN drivers").

use serde_json::json;
use trust_runtime_services::io_drivers::can::BIT_RATES;

use super::{advanced, asked, field, number_field, on_error_field, optional, CommFieldSchema};

fn list(id: &'static str, label: &'static str, help: &'static str) -> CommFieldSchema {
    field(id, label, "json_array", json!([]), false, help)
}

pub(in super::super) fn analog_fields() -> Vec<CommFieldSchema> {
    vec![
        list(
            "inputs",
            "Inputs",
            "Each one reads the voltage at a line into your program, in millivolts.",
        ),
        list(
            "outputs",
            "Outputs",
            "Each one drives a line to the millivolts that your program sets.",
        ),
    ]
}

pub(in super::super) fn pwm_fields() -> Vec<CommFieldSchema> {
    vec![list(
        "outputs",
        "Outputs",
        "Each one switches a line on and off. Your program sets for how much of the time it is on: \
         5000 is half, 10000 is always.",
    )]
}

pub(in super::super) fn counter_fields() -> Vec<CommFieldSchema> {
    vec![list(
        "inputs",
        "Inputs",
        "Each one counts the pulses at a line, or the steps of an encoder.",
    )]
}

pub(in super::super) fn can_fields() -> Vec<CommFieldSchema> {
    let pin = |id, label, help| {
        advanced(asked(
            optional(field(id, label, "string", json!(""), false, help)),
            if id == "tx" { "GPIO10" } else { "GPIO11" },
        ))
    };
    let mut rate = number_field(
        "bitrate",
        "Bit rate",
        500_000,
        i64::from(BIT_RATES[0]),
        i64::from(BIT_RATES[BIT_RATES.len() - 1]),
        "Every device on the bus must use the same one.",
    );
    rate.options = Some(vec![
        "10000", "20000", "50000", "100000", "125000", "250000", "500000", "800000", "1000000",
    ]);
    vec![
        asked(
            field(
                "line",
                "Interface",
                "string",
                json!("can0"),
                true,
                "The CAN interface of the runtime's computer. Linux calls the first one can0, a chip \
                 TWAI0.",
            ),
            "can0",
        ),
        rate,
        list(
            "receive",
            "Messages to receive",
            "Each one copies the data of a message into inputs of your program.",
        ),
        list(
            "transmit",
            "Messages to send",
            "Each one sends outputs of your program again and again.",
        ),
        advanced(on_error_field(
            "What the program does when the bus fails or an expected message does not come.",
        )),
        pin(
            "tx",
            "Transmit pin",
            "For a chip only: the pin that goes to the transceiver's input.",
        ),
        pin(
            "rx",
            "Receive pin",
            "For a chip only: the pin that comes from the transceiver's output.",
        ),
    ]
}
