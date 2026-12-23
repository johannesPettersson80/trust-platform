//! A compiled program's memory as the tools read and write it (specification 44 §13.2, §13.3): the
//! areas between scans, and while a debugger holds a scan, the areas and the frames of the scan's
//! call stack. Live Values, the debugger and a stepped scan reach a variable through the symbol
//! table, the retain map or a frame, and read and write it through the type table.

use alloc::boxed::Box;
use alloc::format;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use smol_str::{SmolStr, SmolStrBuilder};

use super::image::{
    Image, RetainRecord, SymbolRecord, TypeRecord, MEMBER_HIDDEN, NONE, SYMBOL_INSTANCE,
    SYMBOL_PROGRAM,
};
use super::values::{damaged, holds_non_finite, read_value, Types, Writer, MAX_TYPE_NESTING};
use crate::error::RuntimeError;
use crate::io_address::IoAddress;
use crate::value::{EnumValue, Value};

/// Where a variable lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// At `offset` of area `area` (specification 44 §7.1).
    Area {
        /// The area's id, 1 to 7.
        area: u8,
        /// The offset in the area.
        offset: u32,
    },
    /// At `offset` of the variables of frame `frame` of a held scan's call stack, innermost first.
    Frame {
        /// The frame's position in the call stack, 0 for the innermost.
        frame: usize,
        /// The offset in the frame.
        offset: u32,
    },
}

impl Place {
    /// The place `bytes` further on.
    #[must_use]
    pub fn at(self, bytes: u32) -> Self {
        match self {
            Self::Area { area, offset } => Self::Area {
                area,
                offset: offset.saturating_add(bytes),
            },
            Self::Frame { frame, offset } => Self::Frame {
                frame,
                offset: offset.saturating_add(bytes),
            },
        }
    }
}

/// One frame of a held scan's call stack (specification 44 §13.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopFrame {
    /// The POU's id (§5.7).
    pub pou: u32,
    /// The statement the frame stands at: the held one for the innermost frame, the call for each
    /// caller.
    pub stmt: u32,
    /// The instance the POU runs on, in its area; `None` for a function.
    pub instance: Option<Place>,
    /// Whether the frame has frame variables.
    pub locals: bool,
}

/// A compiled program's memory: its areas, and while a debugger holds its scan the frames of the
/// scan's call stack.
pub trait ProgramMemory {
    /// The program's image.
    fn image(&self) -> Image<'_>;

    /// Copies the bytes at `offset` of area `id` into `out`; `false` outside the area.
    fn read_area(&self, id: u8, offset: usize, out: &mut [u8]) -> bool;

    /// Writes `data` at `offset` of area `id`; `false` outside the area.
    fn write_area(&mut self, id: u8, offset: usize, data: &[u8]) -> bool;

    /// The input image that the drivers and Live Values fill (`%I`), which the program copies into
    /// its input area when its tasks run; empty for memory without one.
    fn input_image(&self) -> &[u8] {
        &[]
    }

    /// Samples the hierarchical inputs into a recording's copy of area `id`. Memory without
    /// hierarchical inputs leaves the copy as it is.
    fn sample_inputs_into(&self, _id: u8, _area: &mut [u8]) {}

    /// The frames of the held scan's call stack, innermost first; none between scans.
    fn frames(&self) -> Vec<StopFrame> {
        Vec::new()
    }

    /// Copies the bytes at `offset` of the variables of frame `frame` into `out`; `false` outside
    /// the frame, and between scans.
    fn read_frame(&self, _frame: usize, _offset: usize, _out: &mut [u8]) -> bool {
        false
    }

    /// Writes `data` at `offset` of the variables of frame `frame`; `false` outside the frame, and
    /// between scans.
    fn write_frame(&mut self, _frame: usize, _offset: usize, _data: &[u8]) -> bool {
        false
    }

    /// Writes `value` at the process-image `address`, which gives it to the variables bound there: a
    /// marker's or an output's at once, an input's at the next sample, and in a held scan every one at
    /// once, an input's address also where the next scan samples it (specification 44 §13.2, §13.3).
    ///
    /// # Errors
    ///
    /// The [`RuntimeError`] of an address that is no flat address of its image, or of a value of
    /// another size than the address's.
    fn write_image(&mut self, address: &IoAddress, value: Value) -> Result<(), RuntimeError>;

    /// Writes the variable of type `type_index` at `place` out to each input or marker image that
    /// binds it, where the next sample reads it, so that a write or a force of the variable
    /// reaches the program, and to its outputs while they are held ([`Self::hold_outputs`];
    /// specification 44 §5.6, §13.3; [`NativeProgram::hold_bound`]). The default holds nothing
    /// for a memory without a process image.
    ///
    /// # Errors
    ///
    /// As [`NativeProgram::hold_bound`].
    ///
    /// [`NativeProgram::hold_bound`]: super::program::NativeProgram::hold_bound
    fn hold_bound(&mut self, _place: Place, _type_index: u32) -> Result<(), RuntimeError> {
        Ok(())
    }

    /// Writes the variables bound among the `length` bytes from `offset` of area `area` out to
    /// their input or marker images, as [`hold_bound`](Self::hold_bound) writes one variable's: the
    /// bytes a socket block received into a located buffer, which the sample would otherwise
    /// replace before the program runs (specification 49 §2 item 5). The default holds nothing.
    ///
    /// # Errors
    ///
    /// As [`hold_bound`](Self::hold_bound).
    fn hold_bound_bytes(
        &mut self,
        _area: u8,
        _offset: u32,
        _length: u32,
    ) -> Result<(), RuntimeError> {
        Ok(())
    }

    /// Holds the outputs while `hold` is true: a write of a variable bound to an output then also
    /// writes its value out to that output, its area and the output image the drivers take, or its
    /// slot of the hierarchical image, and a variable bound to an input is not written out to it
    /// ([`hold_bound`](Self::hold_bound)). Live Values hold them while they apply the variable
    /// forces after the scan, which has published its outputs, so that a forced variable bound to
    /// an output reaches the output whatever the program wrote (specification 10 §4.7, step 6;
    /// specification 11 §6.9.2), while the input image keeps what the inputs and their forces gave
    /// the scan. Between scans and while the program runs they are not held, so that the output
    /// image holds what the last scan published. The default holds nothing.
    fn hold_outputs(&mut self, _hold: bool) {}
}

fn read_bytes<M: ProgramMemory + ?Sized>(memory: &M, place: Place, out: &mut [u8]) -> bool {
    match place {
        Place::Area { area, offset } => memory.read_area(area, offset as usize, out),
        Place::Frame { frame, offset } => memory.read_frame(frame, offset as usize, out),
    }
}

/// The bytes of the variable of type `type_index` at `place`, at its declared size, into the start
/// of `out`, and how many: what a cycle trace records of a write from outside (specification 48
/// RU-59). It allocates nothing.
///
/// # Errors
///
/// [`RuntimeError::InvalidBundle`] for a type the type table does not hold or a place outside its
/// area or frame, and [`RuntimeError::ControlError`] for a value longer than `out`.
pub fn read_place_bytes<M: ProgramMemory + ?Sized>(
    memory: &M,
    place: Place,
    type_index: u32,
    out: &mut [u8],
) -> Result<usize, RuntimeError> {
    let image = memory.image();
    let types = Types::of(&image)?;
    let size = types.get(type_index)?.size as usize;
    let Some(out) = out.get_mut(..size) else {
        return Err(RuntimeError::ControlError(SmolStr::new_static(
            "the value is longer than the room for it",
        )));
    };
    if !read_bytes(memory, place, out) {
        return Err(damaged("symbol table"));
    }
    Ok(size)
}

fn write_bytes<M: ProgramMemory + ?Sized>(memory: &mut M, place: Place, data: &[u8]) -> bool {
    match place {
        Place::Area { area, offset } => memory.write_area(area, offset as usize, data),
        Place::Frame { frame, offset } => memory.write_frame(frame, offset as usize, data),
    }
}

/// The value of type `type_index` at `place`, read as the interpreter holds it (specification 44
/// §5.8).
///
/// # Errors
///
/// [`RuntimeError::TypeMismatch`] for a type that holds no value (a function block, a program) or
/// bytes that are no value of the type, and [`RuntimeError::InvalidBundle`] for a place outside
/// its area or frame or a type the type table does not hold.
pub fn read_place<M: ProgramMemory + ?Sized>(
    memory: &M,
    place: Place,
    type_index: u32,
) -> Result<Value, RuntimeError> {
    let image = memory.image();
    let types = Types::of(&image)?;
    let size = types.get(type_index)?.size as usize;
    let mut bytes = vec![0u8; size];
    if !read_bytes(memory, place, &mut bytes) {
        return Err(damaged("symbol table"));
    }
    read_value(&types, bytes.as_slice(), 0, type_index)
}

/// Writes `value` into the variable of type `type_index` at `place` with the conversions of the
/// type table (specification 11 §6.7): a number widened within its family, a text cut to its
/// capacity, an enumeration of the same type and value, a structure member by member. The variable
/// keeps its value when the write is refused.
///
/// # Errors
///
/// [`RuntimeError::TypeMismatch`] for a value the type refuses, [`RuntimeError::SubrangeViolation`]
/// for a number outside its subrange, the errors of [`write_by_symbol`] for a `STRUCT OVERLAP`,
/// and [`RuntimeError::InvalidBundle`] for a place outside its area or frame.
pub fn write_place<M: ProgramMemory + ?Sized>(
    memory: &mut M,
    place: Place,
    type_index: u32,
    value: &Value,
) -> Result<(), RuntimeError> {
    stage(memory, place, type_index, 0, type_index, value)
}

/// Writes `value` into the variable of symbol `index` as [`write_place`] writes it. A variable that
/// lies in a `STRUCT OVERLAP` is written as a part of the outermost such structure that holds it:
/// the write is staged on the structure's bytes, and each member of the structure is read back from
/// them before a byte changes, so that a write that would leave a member a value it cannot hold, a
/// `REAL` NaN or infinity or an undeclared enumeration value, is refused and the structure keeps
/// its value (specification 02 §3.6; specification 34 §4.3.1).
///
/// # Errors
///
/// The errors of [`write_place`], [`RuntimeError::NonFiniteValue`] for a write that would leave a
/// `REAL` or `LREAL` member of a `STRUCT OVERLAP` a NaN or an infinity, and
/// [`RuntimeError::TypeMismatch`] for a symbol that names no variable.
pub fn write_by_symbol<M: ProgramMemory + ?Sized>(
    memory: &mut M,
    index: u32,
    value: &Value,
) -> Result<(), RuntimeError> {
    let (place, type_index, holder) = {
        let image = memory.image();
        let (place, type_index) = symbol_place(&image, index)?;
        (place, type_index, overlap_holder(&image, index)?)
    };
    match holder {
        Some((holder, holder_type, relative)) => {
            stage(memory, holder, holder_type, relative, type_index, value)
        }
        None => write_place(memory, place, type_index, value),
    }
}

/// The place, the type and the offset of symbol `index` in the outermost `STRUCT OVERLAP` that
/// holds the variable of the symbol, the symbol's own included; `None` when no such structure holds
/// it. The search stops at an instance, whose members are variables of their own.
fn overlap_holder(
    image: &Image<'_>,
    index: u32,
) -> Result<Option<(Place, u32, usize)>, RuntimeError> {
    let symbols = image
        .table::<SymbolRecord>()
        .map_err(|_| damaged("symbol table"))?;
    let types = Types::of(image)?;
    let start = symbols.get(index).ok_or_else(|| damaged("symbol table"))?;
    let mut holder = None;
    let mut current = start;
    for _ in 0..=MAX_TYPE_NESTING {
        if current.flags & (SYMBOL_PROGRAM | SYMBOL_INSTANCE) != 0 || current.type_index == NONE {
            break;
        }
        if types.overlapping(current.type_index)? {
            holder = Some(current);
        }
        if current.parent == NONE {
            break;
        }
        current = symbols
            .get(current.parent)
            .ok_or_else(|| damaged("symbol table"))?;
    }
    let Some(holder) = holder else {
        return Ok(None);
    };
    let relative = start
        .offset
        .checked_sub(holder.offset)
        .ok_or_else(|| damaged("symbol table"))?;
    Ok(Some((
        Place::Area {
            area: holder.area,
            offset: holder.offset,
        },
        holder.type_index,
        usize::try_from(relative).map_err(|_| RuntimeError::Overflow)?,
    )))
}

/// Writes `value` as a value of type `type_index` at `relative` into the bytes of the variable of
/// type `holder_type` at `place`, staged first: the variable keeps its bytes when the write is
/// refused. A variable whose members share bytes is read back from the staged bytes, and a member
/// that holds no value of its type, or a NaN or an infinity, refuses the write (specification 02
/// §3.6; specification 34 §4.3.1).
fn stage<M: ProgramMemory + ?Sized>(
    memory: &mut M,
    place: Place,
    holder_type: u32,
    relative: usize,
    type_index: u32,
    value: &Value,
) -> Result<(), RuntimeError> {
    let staged = {
        let image = memory.image();
        let types = Types::of(&image)?;
        let size =
            usize::try_from(types.get(holder_type)?.size).map_err(|_| RuntimeError::Overflow)?;
        let mut current = vec![0u8; size];
        if !read_bytes(memory, place, &mut current) {
            return Err(damaged("symbol table"));
        }
        let mut staged = current.clone();
        Writer {
            types: &types,
            staged: &mut staged,
            starting: &current,
        }
        .write(type_index, relative, value, 0)?;
        if types.overlapping(holder_type)?
            && holds_non_finite(&read_value(&types, staged.as_slice(), 0, holder_type)?)
        {
            return Err(RuntimeError::NonFiniteValue);
        }
        staged
    };
    if write_bytes(memory, place, &staged) {
        Ok(())
    } else {
        Err(damaged("symbol table"))
    }
}

/// The place and the type of the variable of symbol `index`: a variable of an area. A program, a
/// POU and a frame variable hold no value of their own in an area.
///
/// # Errors
///
/// [`RuntimeError::TypeMismatch`] for a symbol that names no variable of an area, and
/// [`RuntimeError::InvalidBundle`] for an index outside the symbol table.
pub fn symbol_place(image: &Image<'_>, index: u32) -> Result<(Place, u32), RuntimeError> {
    let symbol = image
        .table::<SymbolRecord>()
        .ok()
        .and_then(|symbols| symbols.get(index))
        .ok_or_else(|| damaged("symbol table"))?;
    if symbol.flags & SYMBOL_PROGRAM != 0
        || !(1..=6).contains(&symbol.area)
        || symbol.type_index == NONE
    {
        return Err(RuntimeError::TypeMismatch);
    }
    Ok((
        Place::Area {
            area: symbol.area,
            offset: symbol.offset,
        },
        symbol.type_index,
    ))
}

/// The place and the type of the retained variable whose retain-map key is `label`, compared
/// without regard to case (specification 44 §5.10).
///
/// # Errors
///
/// [`RuntimeError::UndefinedVariable`] for a key the retain map does not hold.
pub fn retained_place(image: &Image<'_>, label: &str) -> Result<(Place, u32), RuntimeError> {
    let records = image
        .table::<RetainRecord>()
        .map_err(|_| damaged("retain map"))?;
    let record = records
        .iter()
        .find(|record| {
            image
                .string(record.key)
                .is_some_and(|key| key.eq_ignore_ascii_case(label))
        })
        .ok_or_else(|| RuntimeError::UndefinedVariable(SmolStr::new(label)))?;
    let area = u8::try_from(record.area)
        .ok()
        .filter(|area| (1..=6).contains(area))
        .ok_or_else(|| damaged("retain map"))?;
    Ok((
        Place::Area {
            area,
            offset: record.offset,
        },
        record.type_index,
    ))
}

/// The place and the type of member `member` of the instance whose symbol is `instance`: the
/// member's symbol, `<instance>.<MEMBER>`.
///
/// # Errors
///
/// [`RuntimeError::UndefinedVariable`] for an instance symbol the image does not hold, and
/// [`RuntimeError::UndefinedField`] for a member it does not declare.
pub fn member_place(
    image: &Image<'_>,
    instance: u32,
    member: &str,
) -> Result<(Place, u32), RuntimeError> {
    symbol_place(image, member_symbol(image, instance, member)?)
}

/// The symbol of member `member` of the instance whose symbol is `instance`:
/// `<instance>.<MEMBER>`.
///
/// # Errors
///
/// [`RuntimeError::UndefinedVariable`] for an instance symbol the image does not hold, and
/// [`RuntimeError::UndefinedField`] for a member it does not declare.
pub fn member_symbol(image: &Image<'_>, instance: u32, member: &str) -> Result<u32, RuntimeError> {
    let path = image
        .table::<SymbolRecord>()
        .ok()
        .and_then(|symbols| symbols.get(instance))
        .and_then(|symbol| image.string(symbol.canonical))
        .map(|owner| format!("{owner}.{}", member.to_ascii_uppercase()))
        .ok_or_else(|| RuntimeError::UndefinedVariable(format!("{instance}").into()))?;
    let (index, _) = image
        .find_symbol(&path)
        .ok_or_else(|| RuntimeError::UndefinedField(member.into()))?;
    Ok(index)
}

/// The path the debugger names member `member` of instance `instance` by: the display name of the
/// member's symbol (specification 48 Appendix C, C.6), found without building the qualified name,
/// as [`member_symbol`] finds the symbol.
#[must_use]
pub fn member_display_path<'i>(image: &Image<'i>, instance: u32, member: &str) -> Option<&'i str> {
    let symbols = image.table::<SymbolRecord>().ok()?;
    let owner = image.string(symbols.get(instance)?.canonical)?;
    symbols.iter().find_map(|symbol| {
        let rest = image
            .string(symbol.canonical)?
            .strip_prefix(owner)?
            .strip_prefix('.')?;
        if rest.eq_ignore_ascii_case(member) {
            image.string(symbol.display)
        } else {
            None
        }
    })
}

/// The index and the record of the POU symbol of POU `pou` (specification 44 §5.7): a debug image
/// has one for each POU, named `@` and the POU's canonical name.
#[must_use]
pub fn pou_symbol(image: &Image<'_>, pou: u32) -> Option<(u32, SymbolRecord)> {
    let symbols = image.table::<SymbolRecord>().ok()?;
    (0u32..).zip(symbols.iter()).find(|(_, symbol)| {
        symbol.area == 0
            && symbol.pou == pou
            && symbol.flags & SYMBOL_PROGRAM == 0
            && image
                .string(symbol.canonical)
                .is_some_and(|name| name.starts_with('@'))
    })
}

/// One member of an instance's type, as the type table lists it (specification 44 §5.8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// The member's declared name.
    pub name: SmolStr,
    /// The member's type.
    pub type_index: u32,
    /// Its offset in the instance.
    pub offset: u32,
    /// Marked `{attribute 'hide'}`, or a `VAR` local of a type marked `{attribute
    /// 'hide_all_locals'}` (§5.8): a list of members leaves it out.
    pub hidden: bool,
}

/// What a variable of a type is to a reader that browses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Layout {
    /// A value the type table decodes: an elementary value, a text, an enumeration, a structure
    /// or an array of those.
    Value,
    /// A function block, class or program instance, browsed by its members; a library block's own
    /// state, which no program declares, is not among them (§5.7).
    Instance(Vec<Member>),
    /// An array of instances: its element type, its dimensions and the bytes between two elements.
    Instances {
        /// The element type.
        element: u32,
        /// Each dimension's bounds.
        dimensions: Vec<(i64, i64)>,
        /// The bytes between two elements.
        stride: u32,
    },
}

/// The layout of type `type_index`; an alias has its base type's.
///
/// # Errors
///
/// [`RuntimeError::InvalidBundle`] for a type the type table does not hold.
pub fn layout(image: &Image<'_>, type_index: u32) -> Result<Layout, RuntimeError> {
    use super::image::type_kind as kind;
    let types = Types::of(image)?;
    let (_, ty) = unaliased(&types, type_index)?;
    match ty.kind {
        kind::FUNCTION_BLOCK | kind::CLASS | kind::PROGRAM => {
            let mut members = Vec::new();
            for member in types.members(&ty)? {
                let name = types.string(member.name)?;
                if name.starts_with("__") {
                    continue;
                }
                members.push(Member {
                    name: SmolStr::new(name),
                    type_index: member.type_index,
                    offset: member.offset,
                    hidden: member.flags & MEMBER_HIDDEN != 0,
                });
            }
            Ok(Layout::Instance(members))
        }
        kind::ARRAY => {
            let (element, dimensions) = types.array(&ty)?;
            let element_kind = types.get(element)?.kind;
            if matches!(element_kind, kind::FUNCTION_BLOCK | kind::CLASS) {
                let (_, stride) = types.layout(element, dimensions.clone())?;
                Ok(Layout::Instances {
                    element,
                    dimensions: dimensions.collect(),
                    stride: u32::try_from(stride).map_err(|_| RuntimeError::Overflow)?,
                })
            } else {
                Ok(Layout::Value)
            }
        }
        _ => Ok(Layout::Value),
    }
}

/// The IEC name of type `type_index`: its declared name, and for an anonymous array its
/// declaration, `ARRAY[1..3, 0..1] OF INT` (IEC 61131-3 Table 11); empty for another anonymous
/// type.
#[must_use]
pub fn type_name(image: &Image<'_>, type_index: u32) -> SmolStr {
    let mut name = SmolStrBuilder::new();
    // A text in memory takes every write.
    let _ = write_type_name(image, type_index, &mut name);
    name.finish()
}

/// Writes the name that [`type_name`] gives type `type_index`.
pub(crate) fn write_type_name(
    image: &Image<'_>,
    type_index: u32,
    to: &mut dyn fmt::Write,
) -> fmt::Result {
    Types::of(image).map_or(Ok(()), |types| write_named(&types, type_index, 0, to))
}

/// Writes the name of type `type_index` at the array nesting `depth`, which a damaged table cannot
/// make endless.
fn write_named(
    types: &Types<'_>,
    type_index: u32,
    depth: u8,
    to: &mut dyn fmt::Write,
) -> fmt::Result {
    use super::image::type_kind as kind;
    let Some(ty) = types.find(type_index) else {
        return Ok(());
    };
    let name = types.find_string(ty.name).unwrap_or("");
    if !name.is_empty() || ty.kind != kind::ARRAY || depth >= 8 {
        return to.write_str(name);
    }
    let Some((element, dimensions)) = types.find_array(&ty) else {
        return Ok(());
    };
    to.write_str("ARRAY[")?;
    for (number, (lower, upper)) in dimensions.enumerate() {
        let comma = if number == 0 { "" } else { ", " };
        write!(to, "{comma}{lower}..{upper}")?;
    }
    to.write_str("] OF ")?;
    write_named(types, element, depth + 1, to)
}

/// What a type of the type table is, as a tool compares it with its own description of a variable,
/// a protocol client's point (specification 44 §5.8, §13.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeShape {
    /// An elementary type, by its `type_kind` (`type_kind::INT`, ...).
    Elementary(u32),
    /// `STRING[n]`, or `WSTRING[n]` when `wide`.
    Text {
        /// Whether the text is a `WSTRING`.
        wide: bool,
        /// The capacity `n` in characters.
        capacity: u32,
    },
    /// An enumeration, by its declared name. The type table holds the bytes of its integer base,
    /// not the base's name.
    Enumeration {
        /// The declared name.
        name: SmolStr,
        /// The bytes of a value.
        size: u32,
    },
    /// A subrange of an elementary integer type, by that type's `type_kind`.
    Subrange(u32),
    /// An array of `element`, with each dimension's bounds.
    Array {
        /// The shape of an element.
        element: Box<TypeShape>,
        /// Each dimension's lower and upper bound.
        dimensions: Vec<(i64, i64)>,
    },
    /// Any other type: a structure, a union, an instance, a reference or an interface.
    Other,
}

/// The shape of type `type_index`; an alias has its base type's.
///
/// # Errors
///
/// [`RuntimeError::InvalidBundle`] for a type the type table does not hold or whose detail does not
/// read.
pub fn type_shape(image: &Image<'_>, type_index: u32) -> Result<TypeShape, RuntimeError> {
    shape_of(&Types::of(image)?, type_index, 0)
}

/// The declared bounds of type `type_index`, a subrange or an alias of one, lower first; none for any
/// other type.
///
/// # Errors
///
/// [`RuntimeError::InvalidBundle`] as [`type_shape`].
pub fn subrange_bounds(
    image: &Image<'_>,
    type_index: u32,
) -> Result<Option<(i64, i64)>, RuntimeError> {
    let types = Types::of(image)?;
    let (_, ty) = unaliased(&types, type_index)?;
    if ty.kind != super::image::type_kind::SUBRANGE {
        return Ok(None);
    }
    types
        .subrange(&ty)
        .map(|(_, lower, upper)| Some((lower, upper)))
}

/// The type that type `type_index` is through its aliases (specification 44 §5.8): an alias's
/// base type, and the type itself for a type that is no alias.
///
/// # Errors
///
/// [`RuntimeError::InvalidBundle`] for a type the type table does not hold, an alias whose detail
/// does not read, and aliases nested deeper than a declaration nests them.
pub fn unaliased_type(image: &Image<'_>, type_index: u32) -> Result<u32, RuntimeError> {
    unaliased(&Types::of(image)?, type_index).map(|(index, _)| index)
}

/// Type `type_index` through its aliases, with its record.
fn unaliased(types: &Types<'_>, type_index: u32) -> Result<(u32, TypeRecord), RuntimeError> {
    types
        .resolved(type_index)
        .ok_or_else(|| damaged("type table"))
}

/// The base type that the alias `ty` names in its detail.
fn alias_base(types: &Types<'_>, ty: &TypeRecord) -> Result<u32, RuntimeError> {
    types
        .detail(ty, 4)?
        .first_chunk::<4>()
        .map(|word| u32::from_le_bytes(*word))
        .ok_or_else(|| damaged("type table"))
}

/// The shape of type `type_index` at the nesting `depth`, which a damaged table cannot make endless.
fn shape_of(types: &Types<'_>, type_index: u32, depth: u8) -> Result<TypeShape, RuntimeError> {
    use super::image::type_kind as kind;
    if depth >= 8 {
        return Err(damaged("type table"));
    }
    let ty = types.get(type_index)?;
    Ok(match ty.kind {
        kind::STRING | kind::WSTRING => TypeShape::Text {
            wide: ty.kind == kind::WSTRING,
            capacity: ty.count,
        },
        kind::ENUM => TypeShape::Enumeration {
            name: SmolStr::new(types.string(ty.name)?),
            size: ty.size,
        },
        kind::SUBRANGE => TypeShape::Subrange(types.subrange(&ty)?.0),
        kind::ARRAY => {
            let (element, dimensions) = types.array(&ty)?;
            TypeShape::Array {
                element: Box::new(shape_of(types, element, depth + 1)?),
                dimensions: dimensions.collect(),
            }
        }
        kind::ALIAS => shape_of(types, alias_base(types, &ty)?, depth + 1)?,
        elementary if elementary < kind::ENUM => TypeShape::Elementary(elementary),
        _ => TypeShape::Other,
    })
}

/// The value `value` of the enumeration named `type_name`, with the names and the number the
/// program declares, both names compared without regard to case; `None` when the program declares
/// no such enumeration or no such value of it (a debug expression's enumeration literal,
/// specification 11 §6.13.2).
#[must_use]
pub fn enum_value(image: &Image<'_>, type_name: &str, value: &str) -> Option<Value> {
    use super::image::type_kind as kind;
    let types = Types::of(image).ok()?;
    (0..types.len()).find_map(|index| {
        let ty = types.get(index).ok()?;
        let declared = types.string(ty.name).ok()?;
        if ty.kind != kind::ENUM || !declared.eq_ignore_ascii_case(type_name) {
            return None;
        }
        types.variants(&ty).ok()?.find_map(|(name, number)| {
            let name = types.string(name).ok()?;
            name.eq_ignore_ascii_case(value).then(|| {
                Value::Enum(Box::new(EnumValue::from_canonical_parts(
                    SmolStr::new(declared),
                    SmolStr::new(name),
                    number,
                )))
            })
        })
    })
}

/// The names of the values of the enumeration `type_index`, in their declared order; empty for a
/// type that is no enumeration.
#[must_use]
pub fn enum_values(image: &Image<'_>, type_index: u32) -> Vec<SmolStr> {
    use super::image::type_kind as kind;
    let Ok(types) = Types::of(image) else {
        return Vec::new();
    };
    let Ok(ty) = types.get(type_index) else {
        return Vec::new();
    };
    if ty.kind != kind::ENUM {
        return Vec::new();
    }
    types
        .variants(&ty)
        .map(|values| {
            values
                .filter_map(|(name, _)| types.string(name).ok().map(SmolStr::new))
                .collect()
        })
        .unwrap_or_default()
}
