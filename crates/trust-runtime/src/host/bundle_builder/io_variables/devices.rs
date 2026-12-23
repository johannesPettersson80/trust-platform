//! The I/O devices of an `io.toml` as far as their values have places in the process image
//! (specification 11, "Values by name").

use std::collections::BTreeSet;
use std::ops::Range;

use toml::{Table, Value};
use trust_runtime_services::io_drivers::modbus::{
    InputFunction, ModbusTcpParams, OutputFunction, PointType,
};
use trust_runtime_services::io_drivers::{entry_bytes, EntryBytes};

use super::places::{extent, Place};
use crate::io::{ethercat_terminals, params_text, EthercatTerminal, IoAddress, IoDriverRegistry};
use crate::memory::IoArea;

/// The lists of a Modbus device's values, each with the area that it exchanges.
pub(super) const LISTS: [(&str, IoArea); 2] = [
    ("input_points", IoArea::Input),
    ("output_points", IoArea::Output),
];

/// The place of the list of `area` in [`LISTS`].
fn side(area: IoArea) -> usize {
    usize::from(area == IoArea::Output)
}

/// The devices and the safe outputs of a file.
#[derive(Debug, Default)]
pub(super) struct IoFile {
    /// The devices in the order of the file, the turned-off ones too.
    pub(super) devices: Vec<Device>,
    /// The address of each safe output, where it can be read.
    pub(super) safe: Vec<Option<IoAddress>>,
}

/// A device.
#[derive(Debug)]
pub(super) enum Device {
    /// A Modbus device: where it is and its values.
    Modbus { address: String, values: Vec<Point> },
    /// An EtherCAT bus.
    Ethercat {
        /// Its network port.
        adapter: String,
        /// Its input and output terminals in chain order.
        terminals: Vec<EthercatTerminal>,
        /// The chosen channels: the place of the terminal and the channel, from 0.
        channels: BTreeSet<(u16, u16)>,
    },
    /// Another one: the bytes that it exchanges.
    Other(Vec<(IoArea, Range<u32>)>),
    /// A Modbus device whose two lists of values are there and empty.
    Empty,
    /// A Modbus device or an EtherCAT bus whose settings have a mistake.
    Unreadable,
}

/// A value of a Modbus device.
#[derive(Debug, Clone)]
pub(super) struct Point {
    /// Whether the program reads or writes it.
    pub(super) area: IoArea,
    /// Its place in the list of its direction.
    pub(super) index: usize,
    /// Its variable in the program.
    pub(super) name: Option<String>,
    /// Its type.
    pub(super) data_type: PointType,
    /// Where it is on the device, in words, such as `holding register 4`.
    pub(super) register: String,
    /// Its place in the process image as the file has it.
    pub(super) written: Option<Place>,
    /// The place that it gets.
    pub(super) place: Option<Place>,
}

impl Device {
    /// The values of a Modbus device.
    pub(super) fn values(&self) -> &[Point] {
        match self {
            Self::Modbus { values, .. } => values,
            _ => &[],
        }
    }

    /// As [`Self::values`], to change them.
    pub(super) fn values_mut(&mut self) -> &mut [Point] {
        match self {
            Self::Modbus { values, .. } => values,
            _ => &mut [],
        }
    }

    /// The bytes that a device takes whole.
    pub(super) fn bytes(&self) -> Vec<(IoArea, Range<u32>)> {
        match self {
            Self::Ethercat { terminals, .. } => terminals
                .iter()
                .map(|terminal| (terminal.area, terminal.bytes.clone()))
                .collect(),
            Self::Other(bytes) => bytes.clone(),
            Self::Modbus { .. } | Self::Empty | Self::Unreadable => Vec::new(),
        }
    }
}

impl Point {
    /// The key of its list in the device's parameters.
    pub(super) fn list(&self) -> &'static str {
        LISTS[side(self.area)].0
    }

    /// Its type in Structured Text.
    pub(super) fn type_name(&self) -> &'static str {
        match self.data_type {
            PointType::Bool => "BOOL",
            PointType::U16 => "UINT",
            PointType::I16 => "INT",
            PointType::U32 => "UDINT",
            PointType::I32 => "DINT",
            PointType::F32 => "REAL",
        }
    }

    /// The address that it has in the program, such as `%IW4`.
    pub(super) fn address(&self) -> Option<IoAddress> {
        Some(self.place?.address(self.area, self.data_type))
    }

    /// Whether `other` takes as many bytes, and like this value one bit or whole bytes.
    pub(super) fn is_as_wide_as(&self, other: &Self) -> bool {
        self.data_type.image_bytes() == other.data_type.image_bytes()
    }
}

impl IoFile {
    /// The devices of `text`, an `io.toml`; `None` where it is no TOML.
    pub(super) fn read(text: &str) -> Option<Self> {
        let table: Table = text.parse().ok()?;
        let Some(io) = table.get("io").and_then(Value::as_table) else {
            return Some(Self::default());
        };
        // A driver has other names too, such as `ecat`.
        let registry = IoDriverRegistry::default_registry();
        let devices = drivers(io)
            .iter()
            .map(|entry| {
                let name = registry.canonical_name(&entry.driver);
                device(&name.unwrap_or_default(), &entry.params)
            })
            .collect();
        let safe = tables(io.get("safe_state"))
            .map(|entry| address_of(entry))
            .collect();
        Some(Self { devices, safe })
    }

    /// The values of the Modbus devices, each with the place of its device in the file.
    pub(super) fn values(&self) -> impl Iterator<Item = (usize, &Point)> {
        self.devices
            .iter()
            .enumerate()
            .flat_map(|(at, device)| device.values().iter().map(move |value| (at, value)))
    }

    /// The values of the Modbus devices, to change them.
    pub(super) fn values_mut(&mut self) -> impl Iterator<Item = &mut Point> {
        self.devices.iter_mut().flat_map(Device::values_mut)
    }

    /// Whether a Modbus device or a bus has a mistake.
    pub(super) fn has_unreadable(&self) -> bool {
        self.devices
            .iter()
            .any(|device| matches!(device, Device::Unreadable))
    }

    /// Whether the program gets a variable for one of its values or channels, or a value needs a place.
    pub(super) fn has_variables(&self) -> bool {
        self.values()
            .any(|(_, value)| value.name.is_some() || value.place.is_none())
            || self.devices.iter().any(|device| {
                matches!(device, Device::Ethercat { channels, .. } if !channels.is_empty())
            })
    }

    /// Where the EtherCAT bus ends in `area`; 0 without one.
    pub(super) fn bus_end(&self, area: IoArea) -> u32 {
        self.devices
            .iter()
            .filter_map(|device| match device {
                Device::Ethercat { terminals, .. } => Some(terminals),
                _ => None,
            })
            .flatten()
            .filter(|terminal| terminal.area == area)
            .map(|terminal| terminal.bytes.end)
            .max()
            .unwrap_or(0)
    }
}

/// A device of an `io.toml` as the file has it.
#[derive(Debug, Clone, PartialEq)]
pub struct FileDevice {
    /// Its driver, by the name that the file uses.
    pub driver: String,
    /// Its settings.
    pub params: Value,
    /// Whether it is turned on.
    pub enabled: bool,
}

/// The devices of `text`, an `io.toml`, in their order; none where it is no TOML.
#[must_use]
pub fn file_devices(text: &str) -> Vec<FileDevice> {
    let table: Table = text.parse().unwrap_or_default();
    let io = table.get("io").and_then(Value::as_table);
    io.map(drivers).unwrap_or_default()
}

/// The devices of `io`, the section of an `io.toml`: its one driver, or its list of them.
fn drivers(io: &Table) -> Vec<FileDevice> {
    let entry = |name: Option<&Value>, table: &Table| FileDevice {
        driver: name.and_then(Value::as_str).unwrap_or_default().to_owned(),
        params: table
            .get("params")
            .cloned()
            .unwrap_or_else(|| Value::Table(Table::new())),
        enabled: table.get("enabled").and_then(Value::as_bool) != Some(false),
    };
    match io.get("driver").filter(|name| name.is_str()) {
        Some(name) => vec![entry(Some(name), io)],
        None => tables(io.get("drivers"))
            .map(|driver| entry(driver.get("name").or_else(|| driver.get("driver")), driver))
            .collect(),
    }
}

/// The tables of the list `value`.
fn tables(value: Option<&Value>) -> impl Iterator<Item = &Table> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_table)
}

fn address_of(entry: &Table) -> Option<IoAddress> {
    IoAddress::parse(entry.get("address")?.as_str()?).ok()
}

/// The device of the driver `name`, as the registry calls it.
fn device(name: &str, params: &Value) -> Device {
    match name {
        "modbus-tcp" if has_no_value(params) => Device::Empty,
        "modbus-tcp" => modbus(params).unwrap_or(Device::Unreadable),
        "ethercat" => ethercat(params).unwrap_or(Device::Unreadable),
        "gpio" => Device::Other(pins(params)),
        name => Device::Other(other(name, params)),
    }
}

/// Whether both lists of values of the Modbus device with `params` are there and empty, so that it has
/// nothing to do.
#[must_use]
pub fn has_no_value(params: &Value) -> bool {
    let is_empty = |list: &str| {
        let values = params.get(list).and_then(Value::as_array);
        values.is_some_and(Vec::is_empty)
    };
    LISTS.iter().all(|(list, _)| is_empty(list))
}

/// The Modbus device with `params`; `None` where they have a mistake.
pub(super) fn modbus(params: &Value) -> Option<Device> {
    let driver = modbus_driver(params)?;
    let mut values = Vec::new();
    for (index, point) in driver.input_points.iter().enumerate() {
        let what = match point.function {
            InputFunction::Coils => "coil",
            InputFunction::DiscreteInputs => "discrete input",
            InputFunction::HoldingRegisters => "holding register",
            InputFunction::InputRegisters => "input register",
        };
        let place = (point.image_offset, point.image_bit);
        let register = format!("{what} {}", point.address);
        values.push(value(
            params,
            IoArea::Input,
            index,
            point.data_type,
            register,
            place,
        ));
    }
    for (index, point) in driver.output_points.iter().enumerate() {
        let what = match point.function {
            OutputFunction::SingleCoil | OutputFunction::MultipleCoils => "coil",
            OutputFunction::SingleRegister | OutputFunction::MultipleRegisters => {
                "holding register"
            }
        };
        let place = (point.image_offset, point.image_bit);
        let register = format!("{what} {}", point.address);
        values.push(value(
            params,
            IoArea::Output,
            index,
            point.data_type,
            register,
            place,
        ));
    }
    let address = params.get("address").and_then(Value::as_str)?.to_owned();
    Some(Device::Modbus {
        address: match driver.unit_id {
            1 => address,
            unit => format!("{address}, unit {unit}"),
        },
        values,
    })
}

/// The settings that the driver of the Modbus device with `params` reads; `None` with a mistake.
fn modbus_driver(params: &Value) -> Option<ModbusTcpParams> {
    let text = params_text(&with_any_place(params)).ok()?;
    ModbusTcpParams::from_json(&text).ok()
}

/// A value of a Modbus device, for the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceValue {
    /// What the program calls it: its name, or else its place, such as `%IW4`.
    pub called: String,
    /// Where it is on the device, such as `holding register 4`.
    pub register: String,
    /// Its type in Structured Text.
    pub data_type: &'static str,
}

/// The values that the program reads from the Modbus device with `params`, and those that it writes
/// there; `None` for a direction that the device exchanges whole. `None` too where the settings have a
/// mistake.
#[must_use]
pub fn modbus_values(params: &Value) -> Option<[Option<Vec<DeviceValue>>; 2]> {
    let driver = modbus_driver(params)?;
    let device = modbus(params)?;
    let of = |whole: bool, area: IoArea| {
        let values = device.values().iter().filter(|value| value.area == area);
        (!whole).then(|| values.map(DeviceValue::of).collect())
    };
    Some([
        of(driver.whole_input, IoArea::Input),
        of(driver.whole_output, IoArea::Output),
    ])
}

impl DeviceValue {
    fn of(value: &Point) -> Self {
        let place = || {
            value.written.map_or_else(String::new, |place| {
                place.address(value.area, value.data_type).to_string()
            })
        };
        Self {
            called: value.name.clone().unwrap_or_else(place),
            register: value.register.clone(),
            data_type: value.type_name(),
        }
    }
}

/// How many channels of the EtherCAT bus with `params` the program gets, and how many the bus has;
/// `None` where the settings have a mistake.
#[must_use]
pub fn bus_channels(params: &Value) -> Option<(usize, usize)> {
    let Device::Ethercat {
        terminals,
        channels,
        ..
    } = ethercat(params)?
    else {
        return None;
    };
    let every = terminals
        .iter()
        .map(|terminal| usize::from(terminal.channels));
    let chosen = terminals.iter().map(|terminal| chosen(&channels, terminal));
    Some((chosen.sum(), every.sum()))
}

/// How many channels of `terminal` are among the chosen ones of its bus.
fn chosen(channels: &BTreeSet<(u16, u16)>, terminal: &EthercatTerminal) -> usize {
    let of_it =
        |(slot, channel): &&(u16, u16)| *slot == terminal.slot && *channel < terminal.channels;
    channels.iter().filter(of_it).count()
}

/// Where a device exchanges values with the program: which inputs it fills, and which outputs it takes.
#[derive(Debug)]
pub struct DevicePlaces {
    device: Device,
    /// Whether it exchanges every input, and whether every output.
    whole: [bool; 2],
}

impl DevicePlaces {
    /// Those of the I/O device `driver` with `params`; none where the settings have a mistake.
    #[must_use]
    pub fn of(driver: &str, params: &Value) -> Self {
        let registry = IoDriverRegistry::default_registry();
        let name = registry.canonical_name(driver).unwrap_or_default();
        let whole = match name.as_str() {
            "simulated" | "loopback" => [true; 2],
            "modbus-tcp" => modbus_driver(params).map_or([false; 2], |driver| {
                [driver.whole_input, driver.whole_output]
            }),
            name => {
                let entries = entries(name, params);
                [IoArea::Input, IoArea::Output].map(|area| {
                    let mut own = entries.iter().filter(|entry| entry.area == area);
                    own.any(|entry| entry.bytes.end == u32::MAX)
                })
            }
        };
        Self {
            device: device(&name, params),
            whole,
        }
    }

    /// Whether the device exchanges the value at `address` with the program.
    #[must_use]
    pub fn hold(&self, address: &IoAddress) -> bool {
        let Some((area, bytes)) = extent(address) else {
            return false;
        };
        let names = |value: &Point| {
            let place = value.place.filter(|_| value.area == area);
            place.is_some_and(|place| place.holds(value.data_type, address))
        };
        let takes = |(own, taken): &(IoArea, Range<u32>)| {
            *own == area && taken.start <= bytes.start && bytes.end <= taken.end
        };
        self.whole[side(area)]
            || self.device.values().iter().any(names)
            || self.device.bytes().iter().any(takes)
    }
}

/// Whether the program gets more inputs, and whether more outputs, when the I/O device `driver` gets the
/// parameters `new`: from the lists of a Modbus device and the chosen channels of an EtherCAT bus, which
/// are all of them for a new bus that names none. `old` is `None` for a new device.
#[must_use]
pub fn gains_values(driver: &str, old: Option<&Value>, new: &Value) -> [bool; 2] {
    let registry = IoDriverRegistry::default_registry();
    let name = registry.canonical_name(driver).unwrap_or_default();
    let before = old.map_or([0; 2], |old| size(&name, old, false));
    let after = size(&name, new, old.is_none());
    [after[0] > before[0], after[1] > before[1]]
}

/// How many bits the values of the device `name` take in the inputs and in the outputs of the program.
fn size(name: &str, params: &Value, is_new: bool) -> [usize; 2] {
    let mut size = [0; 2];
    match device(name, params) {
        Device::Modbus { values, .. } => {
            for value in &values {
                size[side(value.area)] += match value.data_type {
                    PointType::Bool => 1,
                    number => 8 * number.image_bytes() as usize,
                };
            }
        }
        Device::Ethercat {
            terminals,
            channels,
            ..
        } => {
            let every = is_new && params.get("selected_channels").is_none();
            for terminal in &terminals {
                size[side(terminal.area)] += if every {
                    usize::from(terminal.channels)
                } else {
                    chosen(&channels, terminal)
                };
            }
        }
        Device::Other(_) | Device::Empty | Device::Unreadable => {}
    }
    size
}

/// The value at `index` of its list, which the driver reads at `place`, with what only the file says of
/// it: its name, and whether it has that place already.
fn value(
    params: &Value,
    area: IoArea,
    index: usize,
    data_type: PointType,
    register: String,
    (byte, bit): (u32, u8),
) -> Point {
    let (list, _) = LISTS[side(area)];
    let entry = params.get(list).and_then(|list| list.get(index));
    let name = entry
        .and_then(|entry| entry.get("name")?.as_str())
        .map(|name| name.trim().to_owned());
    let written = entry
        .is_some_and(|entry| entry.get("image_offset").is_some())
        .then_some(Place { byte, bit });
    Point {
        area,
        index,
        name,
        data_type,
        register,
        written,
        place: written,
    }
}

/// `params` of a Modbus device in which each value without a place has one that no other value has, so
/// that the driver's rules can be checked before the places are chosen.
#[must_use]
pub fn with_any_place(params: &Value) -> Value {
    let mut params = params.clone();
    for (list, _) in LISTS {
        let Some(points) = params.get_mut(list).and_then(Value::as_array_mut) else {
            continue;
        };
        let mut next = points
            .iter()
            .filter_map(|point| point.get("image_offset")?.as_integer())
            .filter(|offset| *offset >= 0)
            .max()
            .map_or(0, |last| last.saturating_add(8) / 4 * 4);
        for point in points.iter_mut().filter_map(Value::as_table_mut) {
            if !point.contains_key("image_offset") {
                point.insert("image_offset".to_owned(), Value::Integer(next));
                next = next.saturating_add(4);
            }
        }
    }
    params
}

/// The EtherCAT bus with `params`; `None` where they have a mistake.
pub(super) fn ethercat(params: &Value) -> Option<Device> {
    let terminals = ethercat_terminals(params).ok()?;
    let channels = params
        .get("selected_channels")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|path| channel(path.as_str()?))
        .collect();
    let adapter = params.get("adapter").and_then(Value::as_str);
    Some(Device::Ethercat {
        adapter: adapter.unwrap_or("mock").to_owned(),
        terminals,
        channels,
    })
}

/// The terminal and the channel of a path such as `ethercat.slot1.channel0`.
fn channel(path: &str) -> Option<(u16, u16)> {
    let (slot, channel) = path.strip_prefix("ethercat.slot")?.split_once(".channel")?;
    Some((slot.parse().ok()?, channel.parse().ok()?))
}

fn pins(params: &Value) -> Vec<(IoArea, Range<u32>)> {
    ["inputs", "outputs"]
        .into_iter()
        .flat_map(|list| tables(params.get(list)))
        .filter_map(address_of)
        .filter_map(|address| extent(&address))
        .collect()
}

/// The bytes of a device of another kind. One that exchanges a whole direction has no place there, and
/// neither has one with a mistake.
fn other(name: &str, params: &Value) -> Vec<(IoArea, Range<u32>)> {
    entries(name, params)
        .into_iter()
        .filter(|entry| entry.bytes.end != u32::MAX)
        .map(|EntryBytes { area, bytes }| (area, bytes))
        .collect()
}

/// What a device of another kind exchanges by its settings; nothing with a mistake.
fn entries(name: &str, params: &Value) -> Vec<EntryBytes> {
    // The mappings of an MQTT broker name variables of the program, whose places the program gives.
    let mut params = params.clone();
    if let Some(params) = params.as_table_mut() {
        params.remove("mappings");
    }
    params_text(&params)
        .ok()
        .and_then(|text| entry_bytes(name, &text)?.ok())
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "devices_tests.rs"]
mod tests;
