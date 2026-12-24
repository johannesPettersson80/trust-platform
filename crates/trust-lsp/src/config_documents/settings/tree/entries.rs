//! What the entries of a list are called whose settings are numbers: a register of a Modbus device by
//! its kind and number, a CAN message by its ID, each with the inputs or outputs that it belongs to.

use super::Node;
use trust_devices::texts::connections as texts;

/// The number of a CAN message as everybody writes it: `0x181`, not `385`.
pub(super) fn write_as_hexadecimal(node: &mut Node) {
    if let Ok(id) = node.value.parse::<u32>() {
        node.value = format!("0x{id:X}");
    }
}

/// Names each message by its ID, with the bytes of the program that it fills or sends.
pub(super) fn name_messages(nodes: &mut [Node]) {
    for list in nodes.iter_mut().filter(|node| node.kind == "list") {
        for entry in &mut list.nodes {
            let Some(id) = entry.shown_of("id") else {
                continue;
            };
            entry.label = id;
            entry.summary = entry.shown_of("address");
        }
    }
}

/// Calls each terminal of an `EtherCAT` bus as the panel does, `EL1008 · place 1`, with its channels beside it.
pub(super) fn name_terminals(nodes: &mut [Node]) {
    for list in nodes.iter_mut().filter(|node| node.is("modules")) {
        for (index, entry) in list.nodes.iter_mut().enumerate() {
            let Some(model) = entry.value_of("model") else {
                continue;
            };
            let place = entry.value_of("slot").unwrap_or_else(|| index.to_string());
            let channels = entry
                .value_of("channels")
                .and_then(|count| count.parse().ok());
            entry.label = texts::terminal(&model, &place, None);
            entry.summary = texts::terminal_channels(&model, channels);
        }
    }
}

/// Says beside each input and output which pin of the board it is.
pub(super) fn name_pins(nodes: &mut [Node]) {
    for list in nodes.iter_mut().filter(|node| node.kind == "list") {
        for entry in &mut list.nodes {
            let pin = entry.value_of("line").or_else(|| entry.value_of("pin"));
            let Some(pin) = pin.map(|pin| texts::pin(&pin)) else {
                continue;
            };
            entry.summary = Some(match entry.shown_of("debounce_ms") {
                Some(wait) => format!("{pin} · {wait}"),
                None => pin,
            });
        }
    }
}

/// Names each register or coil by its kind and number, with the address that it has in the program. `called` is
/// what the program calls those that have no name in the file.
pub(super) fn name_registers(nodes: &mut [Node], called: &[(&str, usize, String)]) {
    let device = |key: &str| {
        let node = nodes.iter().find(|node| node.is(key))?;
        Some(node.value.clone()).filter(|value| !value.is_empty())
    };
    let kinds = [
        (
            "input_points",
            'I',
            device("input_function").unwrap_or_else(|| "read_input_registers".to_owned()),
        ),
        (
            "output_points",
            'Q',
            device("output_function").unwrap_or_else(|| "write_multiple_registers".to_owned()),
        ),
    ];
    for ((list, area, of_device), everything) in kinds.into_iter().zip(texts::EVERYTHING) {
        for node in nodes.iter_mut().filter(|node| node.is(list)) {
            if node.nodes.is_empty() {
                let none = if node.present {
                    texts::NOTHING
                } else {
                    everything
                };
                node.summary = Some(none.to_owned());
            }
            for (index, entry) in node.nodes.iter_mut().enumerate() {
                let theirs = called
                    .iter()
                    .find(|(of, at, _)| (*of, *at) == (list, index));
                if let Some((.., name)) = theirs {
                    has_the_name(entry, name);
                }
                let function = entry.value_of("function").unwrap_or(of_device.clone());
                name_value(entry, index, area, &function);
            }
        }
    }
}

/// Gives `entry`, which has no name in the file, the name that the program has for it.
fn has_the_name(entry: &mut Node, name: &str) {
    name.clone_into(&mut entry.label);
    if let Some(part) = entry.nodes.iter_mut().find(|part| part.is("name")) {
        part.default = Some(name.to_owned());
    }
}

/// Calls a value of a Modbus device by its name, with where it is on the device beside it. One without a name
/// is called by that, with where the program finds it.
fn name_value(entry: &mut Node, index: usize, area: char, function: &str) {
    let register = entry
        .value_of("address")
        .map(|number| format!("{} {number}", kind(function)));
    let called = entry.nodes.iter().find(|part| part.is("name"));
    if called.is_some_and(|name| !name.value.is_empty() || name.default.is_some()) {
        let data_type = entry
            .shown_of("data_type")
            .or_else(|| Some("UINT".to_owned()));
        let data_type = data_type.filter(|_| !is_on_or_off(function));
        entry.summary = register.map(|register| match data_type {
            Some(data_type) => format!("{register} · {data_type}"),
            None => register,
        });
        return;
    }
    match register {
        Some(register) => {
            entry.label = register;
            entry.summary = image_address(entry, area, function);
        }
        None => entry.label = format!("Value {}", index + 1),
    }
}

/// Whether what a function of Modbus reads or writes is on or off, and no number.
pub(in super::super) fn is_on_or_off(function: &str) -> bool {
    matches!(kind(function), "Coil" | "Discrete input")
}

/// What a function of Modbus reads or writes one of.
fn kind(function: &str) -> &'static str {
    match function {
        "read_coils" | "write_single_coil" | "write_multiple_coils" => "Coil",
        "read_discrete_inputs" => "Discrete input",
        "read_holding_registers" | "write_single_register" | "write_multiple_registers" => {
            "Holding register"
        }
        _ => "Input register",
    }
}

/// Where the program finds the value of `entry`, such as `%IW2`.
fn image_address(entry: &Node, area: char, function: &str) -> Option<String> {
    let offset = entry.value_of("image_offset")?;
    let bits = is_on_or_off(function);
    let data_type = entry
        .value_of("data_type")
        .unwrap_or_else(|| if bits { "bool" } else { "u16" }.to_owned());
    Some(match data_type.as_str() {
        "bool" => {
            let bit = entry
                .value_of("image_bit")
                .unwrap_or_else(|| "0".to_owned());
            format!("%{area}X{offset}.{bit}")
        }
        "u16" | "i16" => format!("%{area}W{offset}"),
        _ => format!("%{area}D{offset}"),
    })
}
