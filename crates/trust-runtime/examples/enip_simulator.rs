//! A simulated Logix controller for the EtherNet/IP example (`examples/communication/ethernet_ip`).
//! It listens on 127.0.0.1, on port 44818 unless the first argument names another, and serves the
//! tags of the example's `enip.toml` and message block: `Line1_Speed` wanders around 1,200,
//! `Batch_Count` grows every 5 seconds, and every change of `Line1_Setpoint` is printed.
//!
//! ```text
//! cargo run -p trust-runtime --example enip_simulator
//! ```

#[path = "../src/host/enip/fake.rs"]
mod fake;

use std::thread;
use std::time::{Duration, Instant};

use trust_enip::logix::{code, DataType};

/// The `DINT` that `bytes` hold, 0 for a tag the simulator lacks.
fn dint_of(bytes: Option<Vec<u8>>) -> i32 {
    bytes
        .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
        .map_or(0, i32::from_le_bytes)
}

fn main() {
    let port = std::env::args().nth(1).map_or(44818, |text| {
        text.parse::<u16>()
            .unwrap_or_else(|_| panic!("'{text}' is not a port number"))
    });
    let controller = fake::Controller::start_on(0, port);
    let dint = DataType::Atomic(code::DINT);
    controller.add(
        "Line1_Speed",
        dint,
        4,
        1200_i32.to_le_bytes().to_vec(),
        false,
    );
    controller.add(
        "Line1_Setpoint",
        dint,
        4,
        100_i32.to_le_bytes().to_vec(),
        true,
    );
    controller.add("Batch_Count", dint, 4, 42_i32.to_le_bytes().to_vec(), false);
    println!(
        "A simulated Logix controller listens on 127.0.0.1:{} (slot 0).",
        controller.port()
    );
    println!(
        "Tags: Line1_Speed (DINT, read), Line1_Setpoint (DINT, write), Batch_Count (DINT, read)."
    );

    let started = Instant::now();
    let mut setpoint = dint_of(controller.bytes("Line1_Setpoint"));
    loop {
        let seconds = i32::try_from(started.elapsed().as_secs()).unwrap_or(i32::MAX);
        controller.set_bytes("Line1_Speed", (1200 + seconds % 40).to_le_bytes().to_vec());
        controller.set_bytes("Batch_Count", (42 + seconds / 5).to_le_bytes().to_vec());
        let now = dint_of(controller.bytes("Line1_Setpoint"));
        if now != setpoint {
            println!("Line1_Setpoint is now {now}.");
            setpoint = now;
        }
        thread::sleep(Duration::from_millis(200));
    }
}
