//! Simulated I/O on a chip (specification 11 §6.5; specification 34 TARGET-01 and §11.3): a new project runs
//! as it is, because its driver needs no hardware.

use alloc::vec;
use alloc::vec::Vec;

use trust_runtime_core::deployment::{Configuration, IoDriver};
use trust_runtime_core::memory::IoArea;

use super::{record_drivers, record_entry_bytes, DriverRequest};
use crate::io_drivers::EntryBytes;

/// A record with the drivers of `drivers`, each with its name, whether it is enabled, and its parameters.
fn record(drivers: &[(&str, bool, &str)]) -> Configuration {
    let io_drivers = drivers.iter().map(|&(name, enabled, params)| IoDriver {
        name: name.into(),
        enabled,
        inputs: Vec::new(),
        outputs: Vec::new(),
        params: Some(params.into()),
    });
    Configuration {
        io_drivers: io_drivers.collect(),
        ..Configuration::default()
    }
}

/// Every byte of the inputs and of the outputs.
fn both_images() -> Vec<EntryBytes> {
    [IoArea::Input, IoArea::Output]
        .map(|area| EntryBytes {
            area,
            bytes: 0..u32::MAX,
        })
        .into()
}

/// Wrong behaviour caught: the real ESP32-C6 of 24 December 2026, on which no new project started, because the
/// chip looked for a driver called `simulated`.
#[test]
fn simulated_io_needs_nothing_of_a_chip() {
    for (name, params) in [
        ("simulated", "{}"),
        ("simulated", r#"{"mode":"static"}"#),
        ("simulated", r#"{"input_count":8,"mode":" static "}"#),
        (" Simulated ", "{}"),
        ("sim", "{}"),
        ("noop", "{}"),
        ("none", "{}"),
    ] {
        let record = record(&[(name, true, params)]);
        assert_eq!(record_drivers(&record), Ok(vec![]), "{name} {params}");
        // An online change may bind any address, as on a computer.
        assert_eq!(record_entry_bytes(&record), Ok(both_images()), "{name}");
    }
}

/// Wrong behaviour caught: a chip that runs a program whose inputs should count or change by chance, with
/// inputs that stand still, and says nothing.
#[test]
fn simulated_io_that_makes_inputs_is_refused_with_its_mode() {
    for mode in ["counter", "random"] {
        let params = alloc::format!(r#"{{"mode":"{mode}"}}"#);
        let refusal = alloc::format!(
            "the installed application uses the simulated driver in the mode {mode}, which a chip does \
             not carry out"
        );
        let record = record(&[("simulated", true, &params)]);
        assert_eq!(record_drivers(&record), Err(refusal.clone()));
        assert_eq!(record_entry_bytes(&record), Err(refusal));
    }
}

/// Wrong behaviour caught: a `loopback` that is taken for simulated I/O, so that the inputs never get the
/// outputs; a driver beside simulated I/O that the chip no longer claims; and a disabled simulated driver that
/// makes every address of an online change count as wired.
#[test]
fn only_simulated_io_is_left_out() {
    let mixed = record(&[
        ("simulated", true, "{}"),
        ("loopback", true, "{}"),
        ("counter", true, r#"{"inputs":[]}"#),
    ]);
    let requests = record_drivers(&mixed).expect("the drivers");
    assert_eq!(
        requests,
        vec![
            DriverRequest {
                name: "loopback",
                params: "{}"
            },
            DriverRequest {
                name: "counter",
                params: r#"{"inputs":[]}"#
            },
        ]
    );
    let off = record(&[("simulated", false, "{}")]);
    assert_eq!(record_drivers(&off), Ok(vec![]));
    assert_eq!(record_entry_bytes(&off), Ok(vec![]));
}
