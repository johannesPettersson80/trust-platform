//! What a replay of a cycle trace needs from the trace and from the build that replays it
//! (specification 48 RU-60): the recorded tasks' names, whether the build lays its memory out as
//! the recorded program did, the recorded program's image and memory that another build carries
//! its values from, a recorded fault of library code as the build raises it again, and the located
//! outputs whose bytes differ after a cycle.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use smol_str::SmolStr;

use super::{section, CycleFault, CycleFaultSite, ImageTables, IoArea, Located, Trace, TraceError};
use crate::error::RuntimeError;
use crate::io_address::IoAddress;
use crate::native::change::{kept_value, same_shape};
use crate::native::fault_place::{recorded_library_fault, RaisedFault};
use crate::native::image::{
    type_kind as kind, EntryRecord, FileRecord, Image, ImageWriter, MemoryFigure, Record,
    RetainRecord, SectionId, StmtRecord, Target, TaskRecord, TABLE_PREFIX_BYTES,
};
use crate::native::memory::{type_name, unaliased_type, Place, ProgramMemory};
use crate::native::reflect::resolve_path;
use crate::native::{read_value, Types};
use crate::value::{StructValue, Value};

/// The names of the recorded image's tasks, in the order of its task table, which a cycle's
/// activations index (Appendix C, C.6): the build's tasks of the same names run them.
///
/// # Errors
///
/// [`TraceError::Malformed`] for a task table its records do not fit, or a task whose name the
/// trace's string pool does not hold.
pub fn task_names(tables: &ImageTables) -> Result<Vec<String>, TraceError> {
    let malformed = |reason| super::read::malformed(section::IMAGE_TASKS, reason);
    let count = tables
        .tasks
        .first_chunk::<4>()
        .map(|count| u32::from_le_bytes(*count))
        .ok_or(malformed("it has no record count"))?;
    let count = usize::try_from(count).map_err(|_| malformed("its record count is too large"))?;
    (0..count)
        .map(|index| {
            let start = index
                .checked_mul(TaskRecord::BYTES)
                .and_then(|offset| offset.checked_add(TABLE_PREFIX_BYTES))
                .ok_or(malformed("its record count is too large"))?;
            let record = tables
                .tasks
                .get(start..start + TaskRecord::BYTES)
                .ok_or(malformed("its records do not fit it"))?;
            let name = TaskRecord::read(record).name;
            pooled(&tables.strings, name).ok_or(malformed("a task's name is not in the pool"))
        })
        .collect()
}

/// The tables name variables and enumeration values by offsets, so the string pool must agree too
/// before a replay takes the recorded memory byte for byte (RU-60, "The start").
#[must_use]
pub fn same_layout(tables: &ImageTables, image: &Image<'_>) -> bool {
    tables.areas == image.section_bytes(SectionId::Areas)
        && tables.symbols == image.section_bytes(SectionId::Symbols)
        && tables.types == image.section_bytes(SectionId::Types)
        && tables.strings == image.section_bytes(SectionId::Strings)
}

/// A fault of library code that ended a recorded cycle, as the build that replays the cycle raises it
/// again (RU-60, "A cycle that a library fault ended").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayedFault {
    /// The error that ends the cycle.
    pub error: RuntimeError,
    /// The fault in the build's own records: its code and its place by the build's tables, or none when
    /// they number the library code otherwise.
    pub raised: RaisedFault,
}

/// The fault `fault` of a recorded cycle, when library code raised it, for the build of `image`: it has
/// a place there when the build's tables of library code, with the types and the names that they refer
/// to, equal the trace's, `tables`, byte for byte.
#[must_use]
pub fn replayed_fault(
    fault: &CycleFault,
    tables: &ImageTables,
    image: &Image<'_>,
) -> Option<ReplayedFault> {
    let CycleFaultSite::Library {
        part,
        family,
        instance,
    } = fault.site
    else {
        return None;
    };
    let same = |recorded: &[u8], id| recorded == image.section_bytes(id);
    let same_library = tables.library.as_ref().is_some_and(|library| {
        same(&library.families, SectionId::Families)
            && same(&library.kinds, SectionId::Kinds)
            && same(&library.instances, SectionId::Instances)
            && same(&tables.types, SectionId::Types)
            && same(&tables.strings, SectionId::Strings)
    });
    Some(ReplayedFault {
        error: recorded_library_fault(fault.code),
        raised: if same_library {
            RaisedFault::Library {
                code: fault.code,
                part,
                family,
                instance: (instance != u32::MAX).then_some(instance),
            }
        } else {
            RaisedFault::None
        },
    })
}

/// The recorded program's image, put together from the trace's tables (Appendix C, C.2): its area,
/// task, I/O binding, symbol and type tables, its string pool and, in a trace of version 2, the tables
/// of its library code, by which a library fault is named, with no module, and empty entry,
/// statement, retain and file tables, no starting memory and an empty memory figure, which an image
/// must hold (specification 44 §5.3) and which reading the memory does not use. A replay reads the
/// recorded memory by it, and a build whose memory is laid out otherwise carries its values from
/// it as an online change carries a running program's (RU-60, "The start"; specification 44 §12.2).
///
/// # Errors
///
/// [`TraceError::Malformed`] for a target no build has, and for tables that do not lay out as an
/// image.
pub fn recorded_image(trace: &Trace) -> Result<Vec<u8>, TraceError> {
    let malformed = |reason| super::read::malformed(section::META, reason);
    let target = Target::from_raw(trace.meta.target).ok_or(malformed("it names no target"))?;
    let interface = u16::try_from(trust_plc_abi::INTERFACE_VERSION).unwrap_or(u16::MAX);
    let mut writer = ImageWriter::new(target, interface);
    let tables = &trace.image;
    for (id, bytes) in [
        (SectionId::Areas, &tables.areas),
        (SectionId::Tasks, &tables.tasks),
        (SectionId::IoBind, &tables.iobind),
        (SectionId::Symbols, &tables.symbols),
        (SectionId::Types, &tables.types),
        (SectionId::Strings, &tables.strings),
    ] {
        writer.section(id, bytes.clone());
    }
    if let Some(library) = &tables.library {
        writer.section(SectionId::Families, library.families.clone());
        writer.section(SectionId::Kinds, library.kinds.clone());
        writer.section(SectionId::Instances, library.instances.clone());
    }
    writer.table::<EntryRecord>(&[], &[]);
    writer.section(SectionId::Init, Vec::new());
    writer.table::<StmtRecord>(&[], &[]);
    writer.table::<RetainRecord>(&[], &[]);
    writer.table::<FileRecord>(&[], &[]);
    writer.section(SectionId::MemFig, MemoryFigure::default().bytes().to_vec());
    writer
        .finish()
        .map_err(|_| super::read::malformed(section::IMAGE_AREAS, "its tables do not lay out"))
}

/// The recorded program's memory at the trace's start, read by its image ([`recorded_image`]):
/// what a build whose memory is laid out otherwise carries its values from, as an online change
/// carries a running program's (RU-60, "The start"; specification 44 §12.2). It is only read.
pub struct RecordedMemory<'t> {
    image: Image<'t>,
    areas: &'t [(u32, Vec<u8>)],
}

impl<'t> RecordedMemory<'t> {
    /// The memory of the recorded program of `image`, whose areas the trace's start state holds,
    /// each with its id.
    #[must_use]
    pub fn new(image: Image<'t>, areas: &'t [(u32, Vec<u8>)]) -> Self {
        Self { image, areas }
    }
}

impl ProgramMemory for RecordedMemory<'_> {
    fn image(&self) -> Image<'_> {
        self.image
    }

    fn read_area(&self, id: u8, offset: usize, out: &mut [u8]) -> bool {
        let held = self
            .areas
            .iter()
            .find(|(area, _)| *area == u32::from(id))
            .and_then(|(_, bytes)| {
                offset
                    .checked_add(out.len())
                    .and_then(|end| bytes.get(offset..end))
            });
        match held {
            Some(bytes) => {
                out.copy_from_slice(bytes);
                true
            }
            None => false,
        }
    }

    fn write_area(&mut self, _id: u8, _offset: usize, _data: &[u8]) -> bool {
        false
    }

    fn write_image(&mut self, _address: &IoAddress, _value: Value) -> Result<(), RuntimeError> {
        Err(RuntimeError::ControlError(SmolStr::new_static(
            "a trace's recorded memory is only read",
        )))
    }
}

/// Whether `image` names the variable `path`, as a debugger's path names it (RU-60, "Each cycle":
/// a change of a variable the build lacks is skipped).
#[must_use]
pub fn names_variable(image: &Image<'_>, path: &str) -> bool {
    resolve_path(image, path).is_ok()
}

/// Why a build does not take a recorded write of part of a variable (Appendix C, C.6 kind 8;
/// RU-60, "Each cycle").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartRefusal {
    /// The build has no variable of the path.
    Lacks,
    /// The build declares the variable with another type, whose name this is.
    OtherType(SmolStr),
    /// The bytes written reach past the variable's end.
    PastEnd,
}

/// Where the build whose image is `image` takes a recorded write of `len` bytes from `offset`
/// within the variable `path` of the type `traced_type` (specification 49 §11; RU-60, "Each
/// cycle"): the area and the offset in it of the first byte written. The build takes it when it
/// declares the variable with that type, its name compared without case, and the bytes lie within
/// the variable.
///
/// # Errors
///
/// The [`PartRefusal`] that says why the build does not take it.
pub fn part_place(
    image: &Image<'_>,
    path: &str,
    traced_type: &str,
    offset: u32,
    len: usize,
) -> Result<(u8, usize), PartRefusal> {
    let located = resolve_path(image, path).map_err(|_| PartRefusal::Lacks)?;
    let declared = type_name(image, located.type_index);
    if !declared.eq_ignore_ascii_case(traced_type) {
        return Err(PartRefusal::OtherType(declared));
    }
    // A path names a variable of an area; a place in a call frame is a held scan's.
    let Place::Area {
        area,
        offset: start,
    } = located.place
    else {
        return Err(PartRefusal::Lacks);
    };
    let size = unaliased_type(image, located.type_index)
        .and_then(|base| Types::of(image)?.get(base))
        .map_or(0, |record| record.size as usize);
    match (offset as usize).checked_add(len) {
        Some(end) if end <= size => Ok((area, start as usize + offset as usize)),
        _ => Err(PartRefusal::PastEnd),
    }
}

/// Where the build whose image is `image` takes the `len` bytes that a link or library code wrote to
/// the whole variable `path` of the recorded program, whose image is `traced`, as they are (RU-60, "Each
/// cycle"), so that a `NaN` and a text of any bytes come back: the area and the offset in it. `None` when
/// the checked write converts the value instead: for a variable that the build lacks, and for one whose
/// type has another shape there, as when an enumeration's values got other numbers.
#[must_use]
pub fn whole_place(
    image: &Image<'_>,
    traced: &Image<'_>,
    path: &str,
    len: usize,
) -> Option<(u8, usize)> {
    let recorded = resolve_path(traced, path).ok()?.type_index;
    let declared = resolve_path(image, path).ok()?.type_index;
    let types = Types::of(image).ok()?;
    let same = same_shape(&Types::of(traced).ok()?, recorded, &types, declared).ok()?;
    let size = types.resolved(declared)?.1.size;
    (same && usize::try_from(size) == Ok(len))
        .then(|| part_place(image, path, &type_name(image, declared), 0, len).ok())
        .flatten()
}

/// The recorded write or force of `path` as the build takes it (RU-60). Convert the whole value
/// before the checked write so that one member that does not fit leaves the variable unchanged.
#[must_use]
pub fn replay_value(
    traced: &Image<'_>,
    image: &Image<'_>,
    path: &str,
    value: Value,
) -> Option<Value> {
    let old = resolve_path(traced, path).ok()?.type_index;
    let new = resolve_path(image, path).ok()?.type_index;
    converted(traced, old, image, new, value)
}

fn converted(
    traced: &Image<'_>,
    old: u32,
    image: &Image<'_>,
    new: u32,
    value: Value,
) -> Option<Value> {
    let from = Types::of(traced).ok()?;
    let to = Types::of(image).ok()?;
    let (_, source) = from.resolved(old)?;
    let (_, target) = to.resolved(new)?;
    match value {
        Value::Array(mut array) if target.kind == kind::ARRAY => {
            let (old_element, _) = from.find_array(&source)?;
            let (new_element, bounds) = to.find_array(&target)?;
            if !array.dimensions().iter().copied().eq(bounds) {
                return None;
            }
            for element in array.elements_mut() {
                let held = core::mem::replace(element, Value::Null);
                *element = converted(traced, old_element, image, new_element, held)?;
            }
            Some(Value::Array(array))
        }
        Value::Struct(structure) if target.kind == kind::STRUCT => {
            let mut fields = crate::collections::OrderedMap::default();
            for member in to.members(&target).ok()? {
                let name = to.find_string(member.name)?;
                let Some(previous) = from.members(&source).ok()?.find(|field| {
                    from.find_string(field.name)
                        .is_some_and(|old| old.eq_ignore_ascii_case(name))
                }) else {
                    continue;
                };
                let field = structure.field(from.find_string(previous.name)?)?;
                let value = converted(
                    traced,
                    previous.type_index,
                    image,
                    member.type_index,
                    field.clone(),
                )?;
                fields.insert(SmolStr::new(name), value);
            }
            Some(Value::Struct(
                StructValue::from_canonical_parts(type_name(image, new), fields).into(),
            ))
        }
        Value::Bool(_) if target.kind == kind::BOOL => Some(value),
        _ => kept_value(traced, old, image, new, &value)
            .ok()?
            .or_else(|| integer_in_real(&value, target.kind)),
    }
}

/// An integer literal can also name an exact real (RU-60). Compare in a wider integer so the
/// rounded values just past LINT and ULINT cannot saturate back to their maxima.
pub(super) fn integer_in_real(value: &Value, target: u32) -> Option<Value> {
    let number = match value {
        Value::ULInt(value) => i128::from(*value),
        _ => i128::from(crate::numeric::to_i64(value).ok()?),
    };
    match target {
        kind::REAL if number as f32 as i128 == number => Some(Value::Real(number as f32)),
        kind::LREAL if number as f64 as i128 == number => Some(Value::LReal(number as f64)),
        _ => None,
    }
}

/// The located output variables whose bytes differ between the trace's output image of a cycle
/// and the build's after the same cycle, in the order of `located`: a variable of one bit by that
/// bit, every other by its bytes (RU-60, "Each cycle"). A variable that one image does not hold
/// differs.
#[must_use]
pub fn differing_outputs<'l>(
    located: &'l [Located],
    trace: &[u8],
    build: &[u8],
) -> Vec<&'l Located> {
    located
        .iter()
        .filter(|variable| variable.area == IoArea::Output)
        .filter(|variable| located_bytes(variable, trace) != located_bytes(variable, build))
        .collect()
}

/// The bytes of `variable` in the process image `image`, its bit alone, 0 or 1, for a variable of
/// one bit; `None` where the image does not hold it.
#[must_use]
pub fn located_bytes(variable: &Located, image: &[u8]) -> Option<Vec<u8>> {
    let start = usize::try_from(variable.offset).ok()?;
    match variable.bit {
        Some(bit) => image
            .get(start)
            .map(|byte| alloc::vec![byte >> (bit & 7) & 1]),
        None => {
            let end = start.checked_add(usize::try_from(variable.size).ok()?)?;
            image.get(start..end).map(<[u8]>::to_vec)
        }
    }
}

/// The string at `offset` of the image's string pool `pool`, without its NUL; `None` past the pool
/// or for one that is not UTF-8.
fn pooled(pool: &[u8], offset: u32) -> Option<String> {
    let rest = pool.get(usize::try_from(offset).ok()?..)?;
    let end = rest.iter().position(|byte| *byte == 0)?;
    core::str::from_utf8(rest.get(..end)?)
        .ok()
        .map(ToString::to_string)
}

/// The value that `bytes`, the bytes of `variable` that [`located_bytes`] gives, hold as the
/// variable of the same path in `image` holds a value, for a replay's report (RU-60, "The
/// result"); `None` for a path the image does not name or bytes that are no value of its type.
#[must_use]
pub fn located_value(image: &Image<'_>, variable: &Located, bytes: &[u8]) -> Option<Value> {
    if variable.bit.is_some() {
        return bytes.first().map(|bit| Value::Bool(*bit == 1));
    }
    path_value(image, &variable.path, bytes)
}

/// The value that `bytes`, a variable's bytes at its declared size as a trace records a write or a
/// force (Appendix C, C.6), hold as the variable `path` of `image` holds a value: what a replay
/// writes into the build (RU-60). `None` for a path the image does not name or bytes that are no
/// value of its type.
#[must_use]
pub fn path_value(image: &Image<'_>, path: &str, bytes: &[u8]) -> Option<Value> {
    let at = resolve_path(image, path).ok()?;
    let types = Types::of(image).ok()?;
    read_value(&types, bytes, 0, at.type_index).ok()
}

/// The address of `variable` as IEC 61131-3 writes one (§6.5.5.2): `%QX0.1`, `%IW4`, `%MB9`.
#[must_use]
pub fn located_address(variable: &Located) -> String {
    let area = match variable.area {
        IoArea::Input => 'I',
        IoArea::Output => 'Q',
        IoArea::Memory => 'M',
    };
    match variable.bit {
        Some(bit) => format!("%{area}X{}.{bit}", variable.offset),
        None => {
            let size = match variable.size {
                2 => 'W',
                4 => 'D',
                8 => 'L',
                _ => 'B',
            };
            format!("%{area}{size}{}", variable.offset)
        }
    }
}
