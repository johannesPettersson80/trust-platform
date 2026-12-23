//! The adapter from a compiled program's symbols to the typed points of the `mqtt` driver
//! (specification 32 §5): it lowers each symbolic mapping to an input or an output point before the
//! driver starts, and again for the program of an online change, so that the driver, whose logic is
//! the shared exchange of every runtime, takes typed points only and never sees the program's
//! storage. The mappings themselves are read by the driver's shared rules (`tag`, `topic` and
//! `direction`, specification 32 §5); this module holds what needs the program: resolving each tag,
//! choosing its process-image address, the values that its variable can hold (§6), and the links that
//! copy an unbound variable at the scan's boundaries.

use std::collections::BTreeSet;

use smol_str::SmolStr;
use toml::Value as TomlValue;
use trust_runtime_core::io_image::IoValueCodec;
use trust_runtime_core::native::image::type_kind;
use trust_runtime_core::native::memory::TypeShape;
use trust_runtime_services::io_drivers::mqtt::{
    AcceptedValues, Mapping, MappingDirection, MqttParams,
};

use crate::error::RuntimeError;
use crate::memory::IoArea;
use crate::runtime::{NamedVariable, ProgramNames};

use super::{IoAddress, IoSize, MqttIoDriver};

/// Whether the I/O driver named `name` takes symbolic tag mappings, which its start resolves
/// against the program before it builds the driver (specification 32 §5): the `mqtt` driver,
/// under its canonical name or its alias.
#[must_use]
pub fn takes_tag_mappings(name: &str) -> bool {
    name.eq_ignore_ascii_case("mqtt") || name.eq_ignore_ascii_case("mqtt-tcp")
}

/// The process image a mapping of `direction` uses: a `read` mapping takes the broker's value into
/// the input image, a `write` mapping publishes the output image's value (specification 32 §5).
fn direction_area(direction: MappingDirection) -> IoArea {
    match direction {
        MappingDirection::Read => IoArea::Input,
        MappingDirection::Write => IoArea::Output,
    }
}

/// The list of the driver's parameters that the point of a mapping of `direction` joins.
fn points_key(direction: MappingDirection) -> &'static str {
    match direction {
        MappingDirection::Read => "input_points",
        MappingDirection::Write => "output_points",
    }
}

/// The refusal of the tag of mapping `index`, which names no program instance's variable by its
/// full name: a variable's name alone, which exactly one program instance declares, is told the
/// full name to write (specification 32 §5).
fn unresolved_tag(program: &ProgramNames<'_>, index: usize, tag: &str) -> RuntimeError {
    let reason = match program.program_variable_full_name(tag) {
        Some(full) => format!("leaves out its program instance: write '{full}'"),
        None => "names no variable of a program instance".to_owned(),
    };
    RuntimeError::InvalidConfig(format!("io.params.mappings[{index}].tag: '{tag}' {reason}").into())
}

#[derive(Debug, Clone)]
struct MqttScalarLayout {
    data_type: &'static str,
    io_size: IoSize,
    width: usize,
}

#[derive(Debug, Clone)]
struct PlannedMapping {
    mapping: Mapping,
    layout: MqttScalarLayout,
    address: IoAddress,
    /// The place that an earlier `read` mapping of the same variable fills, which this one fills
    /// too in place of `address`.
    shared: Option<IoAddress>,
    /// The values that the mapping's variable can hold.
    accepted: AcceptedValues,
    /// The variable's full name, when the program declares it at an input address and the mapping
    /// fills it.
    direct_input: Option<SmolStr>,
}

/// The process-image bytes that the next tag takes which the program does not bind: past the
/// program's own image and the outputs that the safe state names, and past the tags of the drivers
/// before, so that the tags of no two variables share a byte (specification 32 §5).
#[derive(Debug, Clone)]
pub struct TagStorage {
    /// The next byte of the input image.
    pub input: usize,
    /// The next byte of the output image.
    pub output: usize,
    /// The variables that `read` mappings fill, by their symbols, and the place of each.
    filled: Vec<(u32, IoAddress)>,
}

impl TagStorage {
    /// The bytes past the first `input` of the input image and the first `output` of the output
    /// image.
    #[must_use]
    pub fn past(input: usize, output: usize) -> Self {
        Self {
            input,
            output,
            filled: Vec::new(),
        }
    }

    /// The place that a `read` mapping before this one fills with the variable `symbol`.
    fn filled(&self, symbol: u32) -> Option<IoAddress> {
        self.filled
            .iter()
            .find(|(filled, _)| *filled == symbol)
            .map(|(_, address)| address.clone())
    }
}

/// An `mqtt` driver's configuration with its tag mappings resolved to points of a program.
#[derive(Debug, Clone)]
pub struct MqttTags {
    /// The driver's parameters with the point of each mapping, after the points they already name.
    pub params: TomlValue,
    /// These parameters as the driver reads them, each point of a `read` mapping with the values
    /// that its variable can hold (specification 32 §6).
    pub typed: MqttParams,
    /// The tags whose variables the program does not bind in its process image.
    pub links: Vec<MqttTagLink>,
    /// The variables that the program declares at an input address and a `read` mapping fills, by
    /// their full names, each with the number of its point among the driver's input points.
    pub(crate) direct_inputs: Vec<(usize, SmolStr)>,
    /// The variables that the program declares at an output address and a `write` mapping publishes, as
    /// they lie in the program's own output image.
    pub(crate) direct_outputs: Vec<MqttTagLink>,
}

/// An MQTT tag bound to a compiled program's variable at a process-image address that the program
/// does not bind (specification 44 §13.3): the computer copies it between the image and the
/// variable at the boundaries of the scan.
#[derive(Debug, Clone)]
pub struct MqttTagLink {
    /// The variable's declared full name.
    pub name: SmolStr,
    /// The address, past the program's own process image; a direct output's is its own.
    pub address: IoAddress,
    /// The variable's representation in the image.
    pub codec: IoValueCodec,
}

/// Bind the changed program once. On refusal keep every unfit mapping in configuration order,
/// including separate mappings of the same variable (specification 11 §6.7.1).
pub(crate) fn unfit_mqtt_tags(
    program: &ProgramNames<'_>,
    params: &TomlValue,
    storage: &mut TagStorage,
) -> Result<MqttTags, (RuntimeError, Vec<SmolStr>)> {
    let mut unfit = BTreeSet::new();
    resolve(program, params, storage, &mut unfit).map_err(|why| {
        let mappings = params.get("mappings").and_then(TomlValue::as_array);
        let tags = unfit
            .into_iter()
            .filter_map(|index| mappings?.get(index)?.get("tag")?.as_str().map(SmolStr::new))
            .collect();
        (why, tags)
    })
}

/// Resolves the tag mappings of an `mqtt` driver's `params` into typed point maps (specification 44
/// §13.3): each tag names a program instance's variable by its full name, `Instance.Variable`
/// (specification 32 §5), found through the program's symbol table. A variable the program binds at
/// a flat process-image address of the mapping's direction keeps that address; any other takes the
/// next address of `storage`, and its [`MqttTagLink`] copies it at the scan's boundaries. The `read`
/// mappings of one variable, of this driver and of those before it, fill one place.
///
/// # Errors
///
/// [`RuntimeError::InvalidConfig`] for a tag that names no variable of a program instance by its
/// full name (the refusal of a variable's name alone, which one program instance declares, names
/// the full name to write), a variable that is no supported MQTT scalar, a constant that a `read`
/// mapping would fill, or a variable bound at more than one address or at an address of another
/// width.
pub fn resolve_compiled_mqtt_tag_mappings(
    program: &ProgramNames<'_>,
    params: &TomlValue,
    storage: &mut TagStorage,
) -> Result<MqttTags, RuntimeError> {
    resolve(program, params, storage, &mut BTreeSet::new())
}

impl PlannedMapping {
    fn new(
        program: &ProgramNames<'_>,
        index: usize,
        mapping: Mapping,
        storage: &mut TagStorage,
        links: &mut Vec<MqttTagLink>,
        direct_outputs: &mut Vec<MqttTagLink>,
    ) -> Result<Self, RuntimeError> {
        let variable = program
            .program_variable(mapping.tag.as_str())
            .ok_or_else(|| unresolved_tag(program, index, mapping.tag.as_str()))?;
        let layout = compiled_scalar_layout(&variable.shape).ok_or_else(|| {
            RuntimeError::InvalidConfig(
                format!(
                    "io.params.mappings[{index}].tag '{}' is not a supported MQTT scalar",
                    mapping.tag
                )
                .into(),
            )
        })?;
        let reads = mapping.direction == MappingDirection::Read;
        if reads {
            variable.check_filled().map_err(|why| {
                RuntimeError::InvalidConfig(
                    format!("io.params.mappings[{index}].tag: {why}").into(),
                )
            })?;
        }
        let area = direction_area(mapping.direction);
        // A hierarchical address names a place beside the bytes that the drivers exchange.
        let bound = program
            .bound_addresses(variable.symbol)
            .into_iter()
            .filter(|address| address.area == area && address.path.len() <= 1)
            .collect::<Vec<_>>();
        if bound.len() > 1 {
            return Err(RuntimeError::InvalidConfig(
                "MQTT tag mapping target has multiple compatible process-image bindings".into(),
            ));
        }
        let direct = bound.into_iter().next();
        if direct
            .as_ref()
            .is_some_and(|address| address.size != layout.io_size)
        {
            return Err(RuntimeError::InvalidConfig(
                "MQTT tag mapping target has an incompatible process-image width".into(),
            ));
        }
        let shared = storage.filled(variable.symbol).filter(|_| reads);
        let is_direct = direct.is_some();
        let address = match direct {
            Some(address) if shared.is_none() => address,
            _ => {
                let next = match mapping.direction {
                    MappingDirection::Read => &mut storage.input,
                    MappingDirection::Write => &mut storage.output,
                };
                next_address(next, area, &layout)?
            }
        };
        let link = || MqttTagLink {
            name: variable.name.clone(),
            address: address.clone(),
            codec: program.io_codec(variable.symbol),
        };
        if !is_direct && shared.is_none() {
            links.push(link());
        } else if !reads {
            direct_outputs.push(link());
        }
        if reads && shared.is_none() {
            storage.filled.push((variable.symbol, address.clone()));
        }
        Ok(Self {
            accepted: accepted_values(program, &variable),
            direct_input: (reads && is_direct).then_some(variable.name),
            mapping,
            layout,
            address,
            shared,
        })
    }
}

fn resolve(
    program: &ProgramNames<'_>,
    params: &TomlValue,
    storage: &mut TagStorage,
    unfit: &mut BTreeSet<usize>,
) -> Result<MqttTags, RuntimeError> {
    let mappings = MqttIoDriver::read_params(params)?
        .mappings
        .unwrap_or_default();
    let mut planned = Vec::with_capacity(mappings.len());
    let (mut links, mut direct_outputs) = (Vec::new(), Vec::new());
    let mut lowered = params.clone();
    let mut first = None;
    for (index, mapping) in mappings.into_iter().enumerate() {
        match PlannedMapping::new(
            program,
            index,
            mapping,
            storage,
            &mut links,
            &mut direct_outputs,
        ) {
            Ok(plan) => {
                let point = append_point(&mut lowered, &plan)?;
                planned.push((index, point, plan));
            }
            Err(error) => {
                unfit.insert(index);
                first.get_or_insert((index, error));
            }
        }
    }
    // A mapping can fit alone but overlap another mapping or a driver's own point.
    let refused = |why: String| RuntimeError::InvalidConfig(format!("mqtt: {why}").into());
    let text = super::params_text(&lowered).map_err(refused)?;
    let mut overlaps = BTreeSet::new();
    let typed = MqttParams::from_json_with_overlaps(&text, &mut overlaps);
    for (index, point, plan) in &planned {
        if overlaps.contains(&(plan.mapping.direction, *point)) {
            unfit.insert(*index);
        }
    }
    let typed = typed.map_err(|why| refused(why.to_string()));
    let mut typed = match (first, typed) {
        // The refusal names the first mapping that does not fit, also when that one only overlaps.
        (Some((index, _)), Err(overlap)) if unfit.first() < Some(&index) => return Err(overlap),
        (Some((_, error)), _) => return Err(error),
        (None, typed) => typed?,
    };
    let mut direct_inputs = Vec::new();
    for (_, index, plan) in planned {
        if plan.mapping.direction != MappingDirection::Read {
            continue;
        }
        let point = &mut typed.input_points[index];
        point.accepted = plan.accepted;
        if let Some(shared) = plan.shared {
            point.image_offset = shared.byte;
            point.image_bit = point.image_bit.map(|_| shared.bit);
        }
        direct_inputs.extend(plan.direct_input.map(|name| (index, name)));
    }
    Ok(MqttTags {
        params: lowered,
        typed,
        links,
        direct_inputs,
        direct_outputs,
    })
}

/// The values that `variable` of `program` can hold beside its type's own bounds (specification 32
/// §6): a subrange's, and the numbers that an enumeration declares.
fn accepted_values(program: &ProgramNames<'_>, variable: &NamedVariable) -> AcceptedValues {
    if let Some((lower, upper)) = variable.bounds {
        return AcceptedValues::Range { lower, upper };
    }
    match program.io_codec(variable.symbol).enum_type {
        Some(enumeration) => AcceptedValues::Enumeration {
            name: enumeration.type_name,
            numbers: enumeration
                .variants
                .into_iter()
                .map(|(_, number)| number)
                .collect(),
        },
        None => AcceptedValues::Every,
    }
}

/// The address at `next` in `area` for a value of `layout`, and `next` moved past it.
fn next_address(
    next: &mut usize,
    area: IoArea,
    layout: &MqttScalarLayout,
) -> Result<IoAddress, RuntimeError> {
    let byte = u32::try_from(*next).map_err(|_| {
        RuntimeError::InvalidConfig("MQTT tag mapping process-image offset overflow".into())
    })?;
    *next = next.checked_add(layout.width).ok_or_else(|| {
        RuntimeError::InvalidConfig("MQTT tag mapping process-image size overflow".into())
    })?;
    Ok(IoAddress {
        area,
        size: layout.io_size,
        byte,
        bit: 0,
        path: vec![byte],
        wildcard: false,
    })
}

/// Adds the point of `plan` after the driver's own points and gives its index in that list.
fn append_point(params: &mut TomlValue, plan: &PlannedMapping) -> Result<usize, RuntimeError> {
    let table = params
        .as_table_mut()
        .ok_or_else(|| RuntimeError::InvalidConfig("io.params must be a table".into()))?;
    let key = points_key(plan.mapping.direction);
    let points = table
        .entry(key)
        .or_insert_with(|| TomlValue::Array(Vec::new()))
        .as_array_mut()
        .ok_or_else(|| {
            RuntimeError::InvalidConfig(format!("io.params.{key} must be an array").into())
        })?;
    let mut point = toml::map::Map::new();
    point.insert(
        "topic".to_string(),
        TomlValue::String(plan.mapping.topic.to_string()),
    );
    point.insert(
        "image_offset".to_string(),
        TomlValue::Integer(i64::from(plan.address.byte)),
    );
    if matches!(plan.layout.io_size, IoSize::Bit) {
        point.insert(
            "image_bit".to_string(),
            TomlValue::Integer(i64::from(plan.address.bit)),
        );
    }
    point.insert(
        "data_type".to_string(),
        TomlValue::String(plan.layout.data_type.to_string()),
    );
    let index = points.len();
    points.push(TomlValue::Table(point));
    Ok(index)
}

/// The layout of a compiled program's variable of `shape`: an elementary type's own, a subrange's
/// base type's, and an enumeration's by its size, as the type table names no base type (2 bytes as
/// `INT`, the default base).
fn compiled_scalar_layout(shape: &TypeShape) -> Option<MqttScalarLayout> {
    let kind = match shape {
        TypeShape::Elementary(kind) | TypeShape::Subrange(kind) => *kind,
        TypeShape::Enumeration { size: 2, .. } => type_kind::INT,
        TypeShape::Enumeration { size: 4, .. } => type_kind::DINT,
        _ => return None,
    };
    let (data_type, io_size, width) = match kind {
        type_kind::BOOL => ("bool", IoSize::Bit, 1),
        type_kind::UINT | type_kind::WORD => ("u16", IoSize::Word, 2),
        type_kind::INT => ("i16", IoSize::Word, 2),
        type_kind::UDINT | type_kind::DWORD => ("u32", IoSize::DWord, 4),
        type_kind::DINT => ("i32", IoSize::DWord, 4),
        type_kind::REAL => ("f32", IoSize::DWord, 4),
        _ => return None,
    };
    Some(MqttScalarLayout {
        data_type,
        io_size,
        width,
    })
}
