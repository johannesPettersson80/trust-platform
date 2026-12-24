//! The values of I/O devices as variables of the program (specification 11, "Values by name"): a value
//! of a Modbus device that has a name, and a chosen channel of an EtherCAT bus, is a global variable at
//! its place in the process image. Whoever changes an `io.toml` gives each value a place of its own here
//! and writes the declarations in the same change.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use trust_hir::{is_reserved_keyword, is_valid_identifier};
use trust_runtime_services::io_drivers::modbus::PointType;

use super::device_variables::{
    declare, globals_in, key, own_file, ClientFile, Device as Declared, FileChange, ProjectNames,
    Variable,
};
use crate::config::{place_io_values, ValuePlace};
use crate::io::{EthercatTerminal, IoAddress};
use crate::memory::IoArea;

mod devices;
mod places;

pub use devices::{
    bus_channels, file_devices, gains_values, has_no_value, modbus_values, with_any_place,
    DevicePlaces, DeviceValue, FileDevice,
};
use devices::{ethercat, modbus, Device, IoFile, Point};
use places::{extent, Place, Program, Taken};

/// Where the variables of the I/O devices are declared, seen from the project's folder.
pub const IO_DECLARATIONS: &str = "src/generated/io_devices.st";

/// What a change of an `io.toml` writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    /// The text of `io.toml`, in which every value has a place.
    pub text: String,
    /// The files with declarations that change.
    pub declared: Vec<FileChange>,
}

/// A value that the program cannot have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// Its device's place among the drivers of the file, the first at 0.
    pub driver: usize,
    /// The parameter that is wrong, such as `input_points[0].name`.
    pub key: String,
    /// What is wrong, for the user.
    pub message: String,
}

/// What a Modbus device without a value to read or write is refused with (specification 25 §5.14).
pub const ADD_A_VALUE: &str = "Add at least one value.";

/// What the project at `project` refuses of `text`, the new text of its `io.toml`, which holds `stored`
/// now: a device that has no value any more, a new name that no variable of the program can have, and a
/// type of another size for a value with a safe value or for one that is the program's own variable.
#[must_use]
pub fn refusals(project: &Path, stored: Option<&str>, text: &str) -> Vec<Refusal> {
    let Some(file) = IoFile::read(text) else {
        return Vec::new();
    };
    let before = Before::of(stored);
    let own = own_file(project, IO_DECLARATIONS);
    // The settings page asks this at each letter, and only a new name or a new type needs the program.
    let is_new = |value: &Point| {
        let name = value.name.as_deref();
        name.is_some_and(|name| !before.names.contains(&key(name)))
    };
    let names = if file.values().any(|(_, value)| is_new(value)) {
        ProjectNames::of(project, &own)
    } else {
        ProjectNames::default()
    };
    let at_a_place =
        |value: &Point| value.place.is_some() && (is_new(value) || before.has_another_size(value));
    let program = if file.values().any(|(_, value)| at_a_place(value)) {
        Program::of(project, &own)
    } else {
        Program::default()
    };
    refused(&file, &before, &names, &program)
}

/// `text`, the new text of the `io.toml` of `project`, which holds `stored` now, with a place for every
/// value, and the declarations that follow it. A text that is no TOML stays as it is, for its reader to
/// refuse.
///
/// # Errors
///
/// What [`refusals`] gives.
pub fn place(project: &Path, stored: Option<&str>, text: &str) -> Result<Placed, Vec<Refusal>> {
    let Some(mut file) = IoFile::read(text) else {
        return Ok(Placed {
            text: text.to_owned(),
            declared: Vec::new(),
        });
    };
    let own = own_file(project, IO_DECLARATIONS);
    let names = ProjectNames::of(project, &own);
    let before = Before::of(stored);
    let program = if file.has_variables() {
        Program::of(project, &own)
    } else {
        Program::default()
    };
    let refused = refused(&file, &before, &names, &program);
    if !refused.is_empty() {
        return Err(refused);
    }
    // While a device has a mistake, what is declared for it stays.
    let kept = if file.has_unreadable() {
        std::fs::read_to_string(project.join(&own)).unwrap_or_default()
    } else {
        String::new()
    };
    keep_places(&mut file, &before, &names, &program);
    if file.values().any(|(_, value)| value.place.is_none()) {
        let mut taken = taken(&file, &before);
        let kept = globals_in(&kept).into_iter().filter_map(|kept| kept.place);
        let kept = kept.filter_map(|place| extent(&place));
        for (area, bytes) in program.bytes.iter().cloned().chain(kept) {
            taken[side(area)].bytes(bytes);
        }
        find_places(&mut file, &before, &mut taken);
    }
    let text = place_io_values(
        text,
        &new_places(&file),
        &moved_safe_outputs(&file, &before),
    )
    .map_err(|error| {
        vec![Refusal {
            driver: 0,
            key: "params".to_owned(),
            message: error.to_string(),
        }]
    })?;
    Ok(Placed {
        text,
        declared: declarations(project, &file, &names, &program, &kept),
    })
}

/// What the program of `project` calls the values of the Modbus device with `params` that have no name in
/// the file, where it has a variable at their place: the key of the list, the place in it and the name.
#[must_use]
pub fn names_in_the_program(
    project: &Path,
    params: &toml::Value,
) -> Vec<(&'static str, usize, String)> {
    let device = modbus(params);
    let values = device.iter().flat_map(Device::values);
    let mut unnamed = values.filter(|value| value.name.is_none()).peekable();
    if unnamed.peek().is_none() {
        return Vec::new();
    }
    let program = Program::written(project, &own_file(project, IO_DECLARATIONS));
    unnamed
        .filter_map(|value| {
            let place = value.address()?;
            let theirs = program.at(&place).next()?;
            Some((value.list(), value.index, theirs.name.clone()))
        })
        .collect()
}

/// What the program of `project` calls the channels of the EtherCAT bus with `params`, each by its path: the
/// variable that it has at the channel's place, for an output also a larger one, or else the one that truST
/// declares there.
#[must_use]
pub fn channels_in_the_program(project: &Path, params: &toml::Value) -> BTreeMap<String, String> {
    let Some(Device::Ethercat { terminals, .. }) = ethercat(params) else {
        return BTreeMap::new();
    };
    let own = own_file(project, IO_DECLARATIONS);
    let program = Program::written(project, &own);
    let declared = std::fs::read_to_string(project.join(&own)).unwrap_or_default();
    let declared = globals_in(&declared);
    let called = |place: &IoAddress| {
        let larger = || {
            let sharing = program.sharing(place);
            sharing.filter(|_| place.area == IoArea::Output)
        };
        let theirs = program.at(place).next().or_else(larger);
        let own = || {
            declared
                .iter()
                .find(|own| own.place.as_ref() == Some(place))
        };
        theirs
            .map(|theirs| theirs.name.clone())
            .or_else(|| own().map(|own| own.name.clone()))
    };
    terminals
        .iter()
        .flat_map(|terminal| (0..terminal.channels).map(move |at| (terminal, at)))
        .filter_map(|(terminal, at)| {
            let name = called(&channel_place(terminal, at))?;
            Some((format!("ethercat.slot{}.channel{at}", terminal.slot), name))
        })
        .collect()
}

/// What the file holds before the change.
struct Before {
    file: IoFile,
    /// The names of its values, as they compare.
    names: BTreeSet<String>,
}

impl Before {
    fn of(stored: Option<&str>) -> Self {
        let file = stored.and_then(IoFile::read).unwrap_or_default();
        let names = file
            .values()
            .filter_map(|(_, value)| value.name.as_deref().map(key))
            .collect();
        Self { file, names }
    }

    /// The value that the file holds under the name and in the direction of `value`, with its place.
    fn value(&self, value: &Point) -> Option<(&Point, Place)> {
        let held = same_name(&self.file, value)?;
        Some((held, held.place?))
    }

    /// Whether the file holds `value` with a type of another size at the same place.
    fn has_another_size(&self, value: &Point) -> bool {
        self.value(value)
            .is_some_and(|(held, at)| value.place == Some(at) && !held.is_as_wide_as(value))
    }
}

/// The value of `file` with the name and in the direction of `value`.
fn same_name<'a>(file: &'a IoFile, value: &Point) -> Option<&'a Point> {
    let name = key(value.name.as_deref()?);
    file.values().map(|(_, other)| other).find(|other| {
        other.area == value.area
            && other
                .name
                .as_deref()
                .is_some_and(|other| key(other) == name)
    })
}

/// The names and the types of `file` that the program cannot have, and the devices without a value.
fn refused(
    file: &IoFile,
    before: &Before,
    names: &ProjectNames,
    program: &Program,
) -> Vec<Refusal> {
    let mut given = BTreeSet::new();
    let mut refused = Vec::new();
    for (driver, device) in file.devices.iter().enumerate() {
        let was_empty = matches!(before.file.devices.get(driver), Some(Device::Empty));
        if matches!(device, Device::Empty) && !was_empty {
            refused.push(Refusal {
                driver,
                key: "input_points".to_owned(),
                message: ADD_A_VALUE.to_owned(),
            });
        }
    }
    for (driver, value) in file.values() {
        let Some(name) = value.name.as_deref() else {
            continue;
        };
        let mut refuse = |field: &str, message: String| {
            refused.push(Refusal {
                driver,
                key: format!("{}[{}].{field}", value.list(), value.index),
                message,
            });
        };
        let first = given.insert(key(name));
        let is_new = !first || !before.names.contains(&key(name));
        let message = is_new.then(|| refused_name(value, name, first, names, program));
        if let Some(message) = message.flatten() {
            refuse("name", message);
        }
        if before.has_another_size(value)
            && !is_the_programs(value, program)
            && let Some((held, _)) = before.value(value)
            && is_the_programs(held, program)
        {
            let message = format!(
                "The program has {name} as {}. Change it there first.",
                held.type_name()
            );
            refuse("data_type", message);
        }
        let has_safe_value = |held: &Point, place: Place| {
            let mut safe = file.safe.iter().flatten();
            safe.any(|address| names_value(address, held, place))
        };
        if let Some((held, place)) = before.value(value)
            && !held.is_as_wide_as(value)
            && has_safe_value(held, place)
        {
            let message = format!(
                "A safe value is stored for {name} as {}. Remove it under Safe outputs in the settings \
                 of the runtime first.",
                held.type_name()
            );
            refuse("data_type", message);
        }
    }
    refused
}

/// Whether `address`, a safe output's, names `value` at `place` or a part of it.
fn names_value(address: &IoAddress, value: &Point, place: Place) -> bool {
    value.area == IoArea::Output
        && address.area == IoArea::Output
        && place.holds(value.data_type, address)
}

/// Whether `value` is a variable that the program itself has at its place, by the name of the value.
fn is_the_programs(value: &Point, program: &Program) -> bool {
    let (Some(name), Some(place)) = (&value.name, value.address()) else {
        return false;
    };
    program
        .at(&place)
        .any(|theirs| key(&theirs.name) == key(name))
}

/// Why `value` cannot have the new name `name`, `first` telling that no value before it has it.
fn refused_name(
    value: &Point,
    name: &str,
    first: bool,
    names: &ProjectNames,
    program: &Program,
) -> Option<String> {
    if is_the_programs(value, program) {
        return None;
    }
    // Two variables at one place do not share what the program sets.
    let place = value.address();
    if let Some(theirs) = place.as_ref().and_then(|place| program.at(place).next()) {
        return Some(format!(
            "The program calls this value {} already. Enter that name.",
            theirs.name
        ));
    }
    let output = place.filter(|place| place.area == IoArea::Output);
    if let Some(theirs) = output.and_then(|place| program.sharing(&place)) {
        return Some(format!(
            "The program writes this value with {} already. Remove it here and add it again, then it gets \
             a place of its own.",
            theirs.name
        ));
    }
    if !is_valid_identifier(name) {
        Some("Use letters, digits and _. The first one is a letter.".to_owned())
    } else if is_reserved_keyword(name) {
        Some(format!(
            "{name} is a word of the language. Enter another name."
        ))
    } else if !first || (names.has(name) && own_place(value, names).is_none()) {
        Some(format!(
            "The program has a variable {name} already. Enter another name."
        ))
    } else {
        None
    }
}

/// The place at which the program itself declares `value`, with its name and its type.
fn own_place(value: &Point, names: &ProjectNames) -> Option<Place> {
    let theirs = names.global(value.name.as_deref()?)?;
    let address = theirs.place.as_ref()?;
    let place = Place::of(address, value.data_type)?;
    let is_own = theirs.data_type.eq_ignore_ascii_case(value.type_name())
        && address.area == value.area
        && value.place.is_none_or(|given| given == place);
    is_own.then_some(place)
}

fn side(area: IoArea) -> usize {
    usize::from(area == IoArea::Output)
}

/// Takes the place of each value that cannot keep it: a named one in the bytes that an EtherCAT bus needs
/// since this change, or whose type has another size since. A value without a place that the program
/// declares itself gets that one, and one that is the program's variable stays with it.
fn keep_places(file: &mut IoFile, before: &Before, names: &ProjectNames, program: &Program) {
    let areas = [IoArea::Input, IoArea::Output];
    let bus = areas.map(|area| (before.file.bus_end(area), file.bus_end(area)));
    for value in file.values_mut() {
        let Some(place) = value.place else {
            value.place = own_place(value, names);
            continue;
        };
        let (bus_before, bus_now) = bus[side(value.area)];
        let bus_came = (bus_before..bus_now).contains(&place.byte);
        if value.name.is_some()
            && (before.has_another_size(value) || bus_came)
            && !is_the_programs(value, program)
        {
            value.place = None;
        }
    }
}

/// What has a place in each direction: the devices, the values that keep theirs, and the safe outputs
/// apart from those that follow a value.
fn taken(file: &IoFile, before: &Before) -> [Taken; 2] {
    let mut taken = [Taken::default(), Taken::default()];
    for device in &file.devices {
        for value in device.values() {
            if let Some(place) = value.place {
                taken[side(value.area)].value(place, value.data_type);
            }
        }
        for (area, bytes) in device.bytes() {
            taken[side(area)].bytes(bytes);
        }
    }
    for address in file.safe.iter().flatten() {
        if let Some((area, bytes)) = extent(address)
            && followed(file, before, address).is_none()
        {
            taken[side(area)].bytes(bytes);
        }
    }
    taken
}

/// The value of `file` that the safe output `address` belongs to, with what the file held of it.
fn followed<'a>(
    file: &'a IoFile,
    before: &'a Before,
    address: &IoAddress,
) -> Option<(&'a Point, &'a Point, Place)> {
    let (held, place) = before.file.values().find_map(|(_, held)| {
        let place = held.place.filter(|_| held.name.is_some())?;
        names_value(address, held, place).then_some((held, place))
    })?;
    Some((same_name(file, held)?, held, place))
}

/// Gives each value of `file` without a place the one that it had, while that is free, and then each
/// other one the next free place.
fn find_places(file: &mut IoFile, before: &Before, taken: &mut [Taken; 2]) {
    for value in file.values_mut().filter(|value| value.place.is_none()) {
        let taken = &mut taken[side(value.area)];
        let had = before
            .value(value)
            .filter(|(held, _)| held.is_as_wide_as(value))
            .map(|(_, place)| place)
            .filter(|place| taken.is_free(*place, value.data_type));
        if let Some(place) = had {
            taken.value(place, value.data_type);
            value.place = Some(place);
        }
    }
    for device in &mut file.devices {
        let mut last = [None, None];
        for value in device.values_mut() {
            let side = side(value.area);
            let place = value.place.unwrap_or_else(|| {
                let place = taken[side].next(value.data_type, last[side]);
                taken[side].value(place, value.data_type);
                place
            });
            value.place = Some(place);
            last[side] = (value.data_type == PointType::Bool).then_some(place);
        }
    }
}

/// The places that the text of the file does not hold yet.
fn new_places(file: &IoFile) -> Vec<ValuePlace> {
    file.values()
        .filter(|(_, value)| value.place != value.written)
        .filter_map(|(driver, value)| {
            let place = value.place?;
            Some(ValuePlace {
                driver,
                list: value.list(),
                index: value.index,
                byte: place.byte,
                bit: (value.data_type == PointType::Bool).then_some(place.bit),
            })
        })
        .collect()
}

/// The safe outputs of values that have a new place, each with its place in the file and its new address.
fn moved_safe_outputs(file: &IoFile, before: &Before) -> Vec<(usize, String)> {
    file.safe
        .iter()
        .enumerate()
        .filter_map(|(index, address)| {
            let address = address.as_ref()?;
            let (now, held, from) = followed(file, before, address)?;
            let to = now.place.filter(|to| *to != from)?;
            Some((index, from.moved(held.data_type, address, to).to_string()))
        })
        .collect()
}

/// A variable that is declared for a device.
struct Own {
    name: String,
    place: IoAddress,
    data_type: String,
    source: String,
}

/// Whether the variable `own` of a device is declared, though the program may have one at its place: it gets no
/// second one there, unless it uses that one by its name already.
fn is_declared(own: &Own, names: &ProjectNames, program: &Program) -> bool {
    let is_same = program
        .at(&own.place)
        .any(|theirs| key(&theirs.name) == key(&own.name));
    let has_the_place = program.at(&own.place).next().is_some()
        || (own.place.area == IoArea::Output && program.sharing(&own.place).is_some());
    !is_same && (!has_the_place || names.uses(&own.name))
}

/// The files with declarations that change once the project has the devices of `file`. `kept` is the text
/// of the file with the declarations of a device that has a mistake now.
fn declarations(
    project: &Path,
    file: &IoFile,
    names: &ProjectNames,
    program: &Program,
    kept: &str,
) -> Vec<FileChange> {
    let mut given: BTreeSet<String> = file
        .values()
        .filter_map(|(_, value)| value.name.as_deref().map(key))
        .collect();
    let mut groups: Vec<(&str, &str, Vec<Own>)> = Vec::new();
    for device in &file.devices {
        match device {
            Device::Modbus { address, values } => groups.push((
                "Modbus TCP",
                address,
                values.iter().filter_map(value_variable).collect(),
            )),
            Device::Ethercat {
                adapter,
                terminals,
                channels,
            } => {
                let variables = terminals
                    .iter()
                    .flat_map(|terminal| (0..terminal.channels).map(move |at| (terminal, at)))
                    .filter(|(terminal, at)| channels.contains(&(terminal.slot, *at)))
                    .map(|(terminal, at)| channel_variable(terminal, at, names, &mut given))
                    .collect();
                groups.push(("EtherCAT", adapter, variables));
            }
            Device::Other(_) | Device::Empty | Device::Unreadable => {}
        }
    }
    for (_, _, variables) in &mut groups {
        variables.retain(|own| is_declared(own, names, program));
    }
    let kept = globals_in(kept).into_iter().filter_map(|global| {
        Some(Own {
            place: global.place?,
            name: global.name,
            data_type: global.data_type,
            source: "as it was".to_owned(),
        })
    });
    groups.push((
        "A device whose settings have a mistake",
        "io.toml",
        kept.collect(),
    ));
    let devices: Vec<Declared<'_>> = groups
        .iter()
        .map(|(name, address, variables)| Declared {
            name,
            address,
            variables: variables
                .iter()
                .map(|variable| Variable {
                    name: &variable.name,
                    place: Some(variable.place.clone()),
                    data_type: variable.data_type.clone(),
                    source: &variable.source,
                })
                .collect(),
        })
        .collect();
    let file = ClientFile {
        path: IO_DECLARATIONS,
        client: "I/O devices exchange",
    };
    declare(project, file, &devices)
}

/// The variable of a Modbus device's value that has a name.
fn value_variable(value: &Point) -> Option<Own> {
    Some(Own {
        name: value.name.clone()?,
        place: value.address()?,
        data_type: value.type_name().to_owned(),
        source: value.register.clone(),
    })
}

/// The variable of the channel `at`, from 0, of `terminal`: the program's own one at that place, or one
/// with a name that is free.
fn channel_variable(
    terminal: &EthercatTerminal,
    at: u16,
    names: &ProjectNames,
    given: &mut BTreeSet<String>,
) -> Own {
    let place = channel_place(terminal, at);
    let number = u32::from(at) + 1;
    let wanted = format!("{}_{}_Channel_{number}", terminal.model, terminal.slot);
    let is_theirs = names.global(&wanted).is_some_and(|theirs| {
        theirs.place.as_ref() == Some(&place) && theirs.data_type.eq_ignore_ascii_case("BOOL")
    });
    let name = if is_theirs {
        wanted
    } else {
        names.free_name(&wanted, None, given)
    };
    given.insert(key(&name));
    Own {
        name,
        place,
        data_type: "BOOL".to_owned(),
        source: format!(
            "{} at place {}, channel {number}",
            terminal.model, terminal.slot
        ),
    }
}

/// The place of the channel `at`, from 0, of `terminal`.
fn channel_place(terminal: &EthercatTerminal, at: u16) -> IoAddress {
    let place = Place {
        byte: terminal.bytes.start + u32::from(at / 8),
        bit: (at % 8) as u8,
    };
    place.address(terminal.area, PointType::Bool)
}

#[cfg(test)]
#[path = "io_variables_tests.rs"]
mod tests;
