//! What the I/O devices of a runtime exchange with its program (specification 25 §5.14): which of them fill
//! the same inputs, and which exchange every input or every output, so that they get new values too.

use std::collections::BTreeSet;
use std::ops::Range;

use serde_json::Value;
use trust_runtime::bundle_builder::io_variables::{file_devices, gains_values, modbus_values};
use trust_runtime::io::{link_protocol, params_toml, IoDriverRegistry};

use crate::texts::{buttons, cards, connections as texts};
use crate::view::types::Confirm;

/// The protocol of the devices that exchange a direction whole when their file names no values for it.
pub const MODBUS: &str = "modbus_tcp";
/// The settings of such a device that name its values: those it reads, and those it gets.
pub(crate) const VALUES: [&str; 2] = ["input_points", "output_points"];

/// Whether the Modbus device with `params` exchanges every input and every output of the program;
/// `None` where its settings have a mistake.
#[must_use]
pub fn exchanges_whole(params: &toml::Value) -> Option<[bool; 2]> {
    modbus_values(params).map(|values| values.map(|values| values.is_none()))
}

/// Whether the program gets more inputs, and whether more outputs, when the device `protocol` gets the settings
/// `new` in place of `old`, or as a new device.
#[must_use]
pub(crate) fn gains(protocol: &str, old: Option<&Value>, new: &Value) -> [bool; 2] {
    let old = old.and_then(params_toml);
    params_toml(new).map_or([false; 2], |new| gains_values(protocol, old.as_ref(), &new))
}

/// The question before `text` becomes the `io.toml` that holds `stored` now: it brings the program new inputs
/// or outputs while a Modbus device exchanges every one of them. `None` where nobody has to be asked.
#[must_use]
pub fn question(stored: &str, text: &str) -> Option<Confirm> {
    let before = file_devices(stored);
    let now = file_devices(text);
    let mut gains = [false; 2];
    for (at, device) in now.iter().enumerate() {
        let old = before.get(at).filter(|old| old.driver == device.driver);
        let more = gains_values(&device.driver, old.map(|old| &old.params), &device.params);
        gains = [gains[0] || more[0], gains[1] || more[1]];
    }
    let modbus = now
        .iter()
        .filter(|device| device.enabled && link_protocol(&device.driver) == Some(MODBUS));
    let devices: Vec<(String, [bool; 2])> = modbus
        .filter_map(|device| {
            let address = device.params.get("address").and_then(toml::Value::as_str);
            let name = cards::named_elsewhere("", MODBUS, address);
            Some((name, exchanges_whole(&device.params)?))
        })
        .collect();
    Some(Confirm {
        text: texts::goes_to_others_too(&devices, gains)?,
        confirm: buttons::CONTINUE.to_owned(),
        cancel: buttons::CANCEL.to_owned(),
    })
}

/// The bytes of the program's inputs that the device `protocol` with `params` fills.
#[must_use]
pub(crate) fn filled_inputs(protocol: &str, params: &Value) -> Vec<Range<usize>> {
    params_toml(params)
        .map(|params| IoDriverRegistry::default_registry().filled_inputs(protocol, &params))
        .unwrap_or_default()
}

/// The devices of a runtime that fill some of the inputs of one of them too.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SameInputs {
    /// Which ones, by their place among the devices.
    pub(crate) others: BTreeSet<usize>,
    /// Those whose values the program gets there; the device itself can be among them.
    pub(crate) wins: BTreeSet<usize>,
}

/// For each of `devices`, the bytes that it fills, in the order of their file: which others fill some of them
/// too. A runtime reads its devices in that order, so the program gets what the last of them read.
#[must_use]
pub(crate) fn same_inputs(devices: &[Vec<Range<usize>>]) -> Vec<SameInputs> {
    let mut same = vec![SameInputs::default(); devices.len()];
    // From one edge to the next the same devices fill every byte, so the first one stands for all of them.
    let edges: BTreeSet<usize> = devices
        .iter()
        .flatten()
        .flat_map(|bytes| [bytes.start, bytes.end])
        .collect();
    for edge in edges {
        let fills = |bytes: &Vec<Range<usize>>| bytes.iter().any(|bytes| bytes.contains(&edge));
        let together: Vec<usize> = (0..devices.len())
            .filter(|&device| fills(&devices[device]))
            .collect();
        let [_, .., last] = together[..] else {
            continue;
        };
        for &device in &together {
            let others = together.iter().filter(|&&other| other != device);
            same[device].others.extend(others);
            same[device].wins.insert(last);
        }
    }
    same
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn set(places: &[usize]) -> BTreeSet<usize> {
        places.iter().copied().collect()
    }

    /// The inputs of a device that fills one range of bytes.
    fn one(bytes: Range<usize>) -> Vec<Range<usize>> {
        vec![bytes]
    }

    /// Specification 25 §5.14: when a device's inputs are also filled by another one, both say so, and the
    /// program gets the values of the later one in the file. Worked out by hand: the first device fills bytes 0
    /// to 7, the second 2 and 3, the third 6 to 9 and the fourth 20. Catches a device that is told of one that
    /// only stands beside it, and the earlier one named as the one that counts.
    #[test]
    fn the_later_device_counts_where_two_fill_the_same_inputs() {
        let same = same_inputs(&[0..8, 2..4, 6..10, 20..21].map(one));
        let told = |others: &[usize], wins: &[usize]| SameInputs {
            others: set(others),
            wins: set(wins),
        };
        assert_eq!(
            same,
            [
                told(&[1, 2], &[1, 2]),
                told(&[0], &[1]),
                told(&[0], &[2]),
                told(&[], &[])
            ]
        );
    }

    /// Specification 25 §5.14: the settings of a device ask before its new value goes to another one that
    /// writes every output of the program. Worked out by hand from the text there. Catches a save that writes to
    /// registers without a word, a question about a value that is only renamed, and one that names a device that
    /// is turned off or that has values of its own.
    #[test]
    fn a_new_value_that_another_device_gets_too_is_asked_about() {
        let file = |outputs: &str, meter: &str| {
            format!(
                "[[io.drivers]]\nname = 'modbus-tcp'\n[io.drivers.params]\naddress = '192.168.1.51:502'\n\
                 input_points = []\noutput_points = [{outputs}]\n\
                 [[io.drivers]]\nname = 'modbus-tcp'\n{meter}\n"
            )
        };
        let valve = "{ name = 'Valve', function = 'write_multiple_coils', address = 1 }";
        let pump = "{ name = 'Pump', function = 'write_multiple_coils', address = 1 }";
        let old = "[io.drivers.params]\naddress = '192.168.1.50:502'";
        let asked = |stored: &str, text: &str, meter: &str| {
            question(&file(stored, meter), &file(text, meter)).map(|question| question.text)
        };
        assert_eq!(
            asked("", valve, old).as_deref(),
            Some(
                "Modbus device at 192.168.1.50:502 exchanges all outputs of the program, so the new values go to \
                 it too. That can write to registers that it did not write to before."
            )
        );
        assert_eq!(asked(valve, pump, old), None);
        assert_eq!(asked(valve, "", old), None);
        assert_eq!(asked("", valve, &format!("enabled = false\n{old}")), None);
        assert_eq!(
            asked("", valve, &format!("{old}\noutput_points = []")),
            None
        );
    }

    /// Two devices whose bytes follow each other share none. Catches the end of a range counted as one of its
    /// bytes.
    #[test]
    fn devices_side_by_side_fill_no_input_together() {
        assert_eq!(
            same_inputs(&[0..2, 2..4].map(one)),
            [SameInputs::default(), SameInputs::default()]
        );
    }

    /// A Modbus device without lists reads every input, one with lists its values. A setting that the page has as
    /// nothing is not in the file. Catches a device whose settings cannot be read because one of them is empty.
    #[test]
    fn a_device_without_lists_exchanges_everything() {
        let old = json!({ "address": "192.168.1.50:502", "unit_id": null });
        let old = params_toml(&old).expect("settings");
        assert_eq!(exchanges_whole(&old), Some([true, true]));
        let reads = json!({
            "address": "192.168.1.50:502",
            "input_points": [
                { "name": "Level", "function": "read_holding_registers", "address": 4, "data_type": "i16",
                  "image_offset": 6 }
            ],
            "output_points": [],
        });
        assert_eq!(filled_inputs(MODBUS, &reads), one(6..8));
        let reads = params_toml(&reads).expect("settings");
        assert_eq!(exchanges_whole(&reads), Some([false, false]));
    }
}
