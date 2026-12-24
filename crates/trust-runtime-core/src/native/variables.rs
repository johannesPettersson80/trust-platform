//! A compiled program's variables by the names a test gives them, and its process images by
//! address (specification 44 §14.2; specification 11 §6.8.1, "Stepped scans"): what the
//! conformance runner and a stepped scan write before a scan and read after it.

use alloc::format;
use alloc::vec;
use core::fmt;

use super::image::{Image, SymbolRecord, BIND_TIME_MILLIS, NONE, SYMBOL_PROGRAM};
use super::literal;
use super::memory::{
    member_symbol, read_place, read_place_bytes, retained_place, symbol_place, type_name,
    write_by_symbol, write_place, Place, ProgramMemory,
};
use super::program::{slot, whole_millis, Binding, ModuleCode, NativeProgram};
use super::reflect::{
    is_instance_type, path_of, resolve_for_write, resolve_path, symbol_constant, Located, PathError,
};
use super::values::{damaged, Types};
use smol_str::SmolStr;

use crate::error::RuntimeError;
use crate::io_address::IoAddress;
use crate::io_image::{read_flat_image, write_flat_image};
use crate::memory::IoArea;
use crate::value::Value;

/// Why a name reaches no single variable of a compiled program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    /// No variable has the name.
    Unknown,
    /// The name alone names a variable of several programs.
    Ambiguous,
}

impl fmt::Display for NameError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Unknown => "names no variable of the program",
            Self::Ambiguous => "names a variable of several programs",
        })
    }
}

impl Image<'_> {
    /// The symbol of the variable `name` names, as the test harness resolves a name: a global by its
    /// name, a qualified path such as `Program.variable` by its full name, and a program variable by
    /// its name alone when exactly one program declares it. Names compare as canonical names, without
    /// regard to case (IEC 61131-3 §6.1.2).
    ///
    /// # Errors
    ///
    /// [`NameError::Unknown`] when no variable has the name, and [`NameError::Ambiguous`] when the
    /// name alone names a variable of several programs.
    pub fn find_variable(&self, name: &str) -> Result<u32, NameError> {
        let canonical = name.to_ascii_uppercase();
        if let Some((index, symbol)) = self.find_symbol(&canonical)
            && symbol.flags & SYMBOL_PROGRAM == 0
        {
            return Ok(index);
        }
        let symbols = self
            .table::<SymbolRecord>()
            .map_err(|_| NameError::Unknown)?;
        let mut found = None;
        for program in symbols
            .iter()
            .filter(|symbol| symbol.flags & SYMBOL_PROGRAM != 0 && symbol.parent == NONE)
        {
            let program_name = self.string(program.canonical).unwrap_or("");
            if let Some((index, _)) = self.find_symbol(&format!("{program_name}.{canonical}"))
                && found.replace(index).is_some()
            {
                return Err(NameError::Ambiguous);
            }
        }
        found.ok_or(NameError::Unknown)
    }

    /// The number of the program instance `name` names, which its root symbol carries (§5.7) and
    /// its body's entry is found by; `None` for a name that names no program instance. The name
    /// compares as a canonical name.
    #[must_use]
    pub fn find_program_instance(&self, name: &str) -> Option<u32> {
        let (_, symbol) = self.find_symbol(&name.to_ascii_uppercase())?;
        (symbol.flags & SYMBOL_PROGRAM != 0 && symbol.parent == NONE && symbol.pou != NONE)
            .then_some(symbol.pou)
    }
}

impl<C: ModuleCode> NativeProgram<'_, C> {
    /// The value at process-image `address`: in the input image the next scan samples, the output
    /// image the last scan published, or the marker area; at a hierarchical address, the slot of
    /// the variable bound there (§5.6).
    ///
    /// # Errors
    ///
    /// The [`RuntimeError`] of an address that is no flat address of its image or a hierarchical
    /// address no variable binds.
    pub fn read_address(&self, address: &IoAddress) -> Result<Value, RuntimeError> {
        // A hierarchical address's value lies in the kernel's hierarchical image (§5.6).
        if address.path.len() > 1 {
            return self.read_hierarchical(address);
        }
        match address.area {
            IoArea::Input => read_flat_image(&self.inputs, address),
            IoArea::Output => read_flat_image(&self.outputs, address),
            IoArea::Memory => read_flat_image(&self.markers(), address),
        }
    }

    /// Writes `value` at process-image `address`: into the input image the next scan samples, or into
    /// the output image or the marker area and at once into the variables bound there. A write
    /// reaches the program's areas alone, which the scan samples and publishes: an address whose
    /// bytes lie past its area is refused and the image keeps its bytes, those past the area
    /// included that the drivers still exchange after an online change (specification 44 §12.2).
    ///
    /// # Errors
    ///
    /// The [`RuntimeError`] of an address that is no flat address of its image, of a value of another
    /// size than the address's, or of an address outside the program's input, output or marker
    /// area.
    pub fn write_address(&mut self, address: &IoAddress, value: Value) -> Result<(), RuntimeError> {
        if address.path.len() > 1 {
            return self.write_hierarchical(address, value);
        }
        match address.area {
            IoArea::Input => {
                let length = self.area_length(trust_plc_abi::AREA_INPUTS);
                within_area(address, length, "input")?;
                write_flat_image(&mut self.inputs, address, value)
            }
            IoArea::Output => {
                let length = self.area_length(trust_plc_abi::AREA_OUTPUTS);
                within_area(address, length, "output")?;
                write_flat_image(&mut self.outputs, address, value)?;
                self.take_write(address)
            }
            IoArea::Memory => {
                let mut markers = self.markers();
                write_flat_image(&mut markers, address, value)?;
                if self.write(trust_plc_abi::AREA_MARKERS, 0, &markers) {
                    self.take_write(address)
                } else {
                    Err(RuntimeError::IoAddress(
                        "the address lies outside the program's marker area".into(),
                    ))
                }
            }
        }
    }

    /// Writes the variable of type `type_index` at `place` out to each input or marker image that
    /// binds it, where the next sample reads it (specification 44 §5.6, §13.3): the input image the
    /// drivers fill, the marker area, or its slot of the hierarchical image, at every bound leaf of
    /// it, such as each backing byte of a `STRUCT OVERLAP` member, and of a `BOOL` member that takes
    /// one bit of its byte (§5.8) that bit alone, so that the other bits of the address keep what
    /// the variables bound there gave them. The sample, which copies such a
    /// variable in from its address before the tasks run, then hands the program the value a write
    /// or a force gave it, until a driver's input read replaces an input. While the outputs are
    /// held after the scan ([`ProgramMemory::hold_outputs`]), the variable is written out to each
    /// output and marker that binds it instead, and its inputs keep what the inputs and their
    /// forces gave the scan. A place that no such binding holds is left as it is.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::Overflow`] for a `TIME` bound to an input or a marker that whole unsigned
    /// 32-bit milliseconds cannot hold, whether the outputs are held or not: no binding is written
    /// out, and every such `TIME` the hold
    /// covers takes back the value its image holds, as the next sample would give it, so that the
    /// refused write leaves those variables as their addresses have them. A `TIME` bound to an
    /// output that they cannot hold is not written out, and its output keeps what the scan
    /// published.
    pub fn hold_bound(&mut self, place: Place, type_index: u32) -> Result<(), RuntimeError> {
        let Place::Area { area, offset } = place else {
            return Ok(());
        };
        let (size, bit) = bound_size(&self.image(), type_index)?;
        self.hold_leaves(area, offset, size, bit)
    }

    /// Writes the variables bound among the `length` bytes from `offset` of area `area` out to
    /// their input or marker images, and to their outputs while the outputs are held, as
    /// [`Self::hold_bound`] writes one variable's: each bound leaf
    /// that starts among them, such as each element of a located `ARRAY OF BYTE` (specification
    /// 49 §2 item 5).
    ///
    /// # Errors
    ///
    /// As [`Self::hold_bound`].
    pub fn hold_bound_bytes(
        &mut self,
        area: u8,
        offset: u32,
        length: u32,
    ) -> Result<(), RuntimeError> {
        self.hold_leaves(area, offset, length, None)
    }

    /// Writes the leaves bound among the `length` bytes from `offset` of area `area` out, as
    /// [`Self::hold_bound`] describes: of each, bit `bit` of its first byte alone when `bit` is
    /// given, the bit a `BOOL` member of a `STRUCT OVERLAP` takes, else the whole leaf.
    fn hold_leaves(
        &mut self,
        area: u8,
        offset: u32,
        length: u32,
        bit: Option<u8>,
    ) -> Result<(), RuntimeError> {
        let bytes = offset..offset.saturating_add(length);
        // A `TIME` at an input or a marker that its address cannot hold refuses the hold before
        // any binding is written out, whether the outputs are held or not. By index: holding
        // allocates nothing, as the sample does.
        let refused = self.bindings.iter().any(|binding| {
            binding.image != 2 && binding.covered_by(area, &bytes) && binding.exceeds_millis(self)
        });
        if refused {
            for index in 0..self.bindings.len() {
                let binding = self.bindings[index];
                if binding.image != 2
                    && binding.codec == BIND_TIME_MILLIS
                    && binding.covered_by(area, &bytes)
                {
                    self.resample_millis(binding);
                    self.take_back(index);
                }
            }
            return Err(RuntimeError::Overflow);
        }
        for index in 0..self.bindings.len() {
            let binding = self.bindings[index];
            // An output that cannot hold its `TIME` keeps what the scan published.
            if !self.holds(&binding, area, &bytes) || binding.exceeds_millis(self) {
                continue;
            }
            self.publish_binding(binding, bit)?;
            // A held output reaches the output image, which the scan has published.
            if binding.image == 2 && !binding.hierarchical {
                self.output_binding_to_image(&binding);
            }
        }
        Ok(())
    }

    /// Whether a hold of the bytes `bytes` of area `area` writes `binding` out: a binding of a leaf
    /// among them, an input or a marker, or, while the outputs are held after the scan, an output or
    /// a marker.
    fn holds(&self, binding: &Binding, area: u8, bytes: &core::ops::Range<u32>) -> bool {
        let image = match binding.image {
            1 => !self.holds_outputs,
            2 => self.holds_outputs,
            _ => true,
        };
        image && binding.covered_by(area, bytes)
    }

    /// Copies the whole milliseconds of the image of `binding` back into its `TIME` variable, as the
    /// sample does.
    fn resample_millis(&mut self, binding: Binding) {
        let Some(area) = slot(binding.area) else {
            return;
        };
        let mut millis = [0u8; 4];
        self.sampled_read(&binding, &mut millis);
        let nanos = i64::from(u32::from_le_bytes(millis)) * 1_000_000;
        self.areas[area].write(binding.offset as usize, &nanos.to_le_bytes());
    }

    /// A copy of the marker area.
    fn markers(&self) -> alloc::vec::Vec<u8> {
        let mut markers = vec![0u8; self.area_length(trust_plc_abi::AREA_MARKERS)];
        self.read(trust_plc_abi::AREA_MARKERS, 0, &mut markers);
        markers
    }
}

/// A bit of an overlay occupies one byte but only its own bit is written out.
pub(super) fn bound_size(
    image: &Image<'_>,
    type_index: u32,
) -> Result<(u32, Option<u8>), RuntimeError> {
    let types = Types::of(image)?;
    let record = types.get(type_index)?;
    Ok((record.size.max(1), types.bit(&record)?))
}

impl Binding {
    pub(super) fn covered_by(&self, area: u8, bytes: &core::ops::Range<u32>) -> bool {
        self.area == area && bytes.contains(&self.offset)
    }

    /// A hold must refuse an unrepresentable TIME before writing any of the bound leaves.
    pub(super) fn exceeds_millis(&self, memory: &impl ProgramMemory) -> bool {
        let mut nanos = [0u8; 8];
        self.codec == BIND_TIME_MILLIS
            && memory.read_area(self.area, self.offset as usize, &mut nanos)
            && whole_millis(i64::from_le_bytes(nanos)).is_none()
    }
}

/// Refuses a flat `address` whose bytes reach past `len`, the length of the program's `area`
/// image (specification 44 §5.6), so that a write leaves the image as long as the program's area.
fn within_area(address: &IoAddress, len: usize, area: &str) -> Result<(), RuntimeError> {
    let past = address
        .flat_byte_end()?
        .is_some_and(|end| !usize::try_from(end).is_ok_and(|end| end <= len));
    if past {
        return Err(RuntimeError::IoAddress(
            format!("the address lies outside the program's {area} area").into(),
        ));
    }
    Ok(())
}

/// A compiled program's variables and process images as the Live Values of a cycle boundary reach
/// them (specification 44 §13.3; specification 11, runtime control I/O and variable mutation
/// contract): a global, a qualified variable or a member or an element of either by its path
/// (`Main.Pumps[2].Speed`), a retained variable by its retain-map key, a variable of an instance by
/// the instance's symbol, which is the instance's identity, and the variable's name, and the
/// process images by address. Each write converts the value as [`NativeProgram::write_symbol`]
/// does and leaves the variable as it was when it is refused. The protocol clients of a computer
/// read a variable by its name too, at the same boundaries.
pub trait CompiledVariables {
    /// The value of the global, the qualified variable or the member or element that `name` names,
    /// a name the symbol table holds or else a path ([`resolve_path`]).
    ///
    /// # Errors
    ///
    /// [`RuntimeError::UndefinedVariable`] for a name that reaches no single variable, and the
    /// error of a variable that holds no value, an instance.
    fn read_named(&self, name: &str) -> Result<Value, RuntimeError>;

    /// The bytes of the variable `name` names, at its declared size, into the start of `out`, and
    /// its type's name: what a cycle trace records of a write from outside (specification 48
    /// RU-59). The default, a program without a symbol table, gives none.
    ///
    /// # Errors
    ///
    /// As [`CompiledVariables::read_named`], and [`RuntimeError::ControlError`] for a value longer
    /// than `out`.
    fn read_named_bytes(
        &self,
        name: &str,
        out: &mut [u8],
    ) -> Result<(usize, SmolStr), RuntimeError> {
        let _ = (name, out);
        Err(RuntimeError::ControlError(SmolStr::new_static(
            "this program gives no variable's bytes",
        )))
    }

    /// Copies the bytes of area `id` (specification 44 §7.1) from `offset` into `out`, as many as
    /// `out` holds: a cycle trace's start state (specification 48 RU-59). The default, a program
    /// without areas, copies nothing and gives false.
    fn read_area_bytes(&self, id: u8, offset: usize, out: &mut [u8]) -> bool {
        let _ = (id, offset, out);
        false
    }

    /// Samples hierarchical inputs into the start state's copy of area `id` before the cycle's
    /// writes (specification 48 Appendix C). A program without such inputs has nothing to do.
    fn sample_hierarchical_inputs(&self, _id: u8, _area: &mut [u8]) {}

    /// Writes `data` at `offset` of area `id` (specification 44 §7.1), all of it or, outside the
    /// area, none: the bytes a socket block received, into the buffer the block's in-out
    /// reference names once it passed a dereference's checks (specification 49 §2 item 5). A
    /// buffer located at an input or a marker address is held there too, where the sample reads
    /// it before the tasks run ([`ProgramMemory::hold_bound_bytes`]). The default, a program
    /// without areas, writes nothing and gives false.
    fn write_area_bytes(&mut self, id: u8, offset: usize, data: &[u8]) -> bool {
        let _ = (id, offset, data);
        false
    }

    /// The path the debugger names the variable `name` names by, whatever form `name` takes: the
    /// display name of the symbol whose variable holds it, then the names of the members and the
    /// indices of the elements down to it ([`path_of`]), so that `main.pumps[2].speed` is
    /// `Main.Pumps[2].Speed`. A cycle trace names each variable it records so (specification 48
    /// Appendix C, C.6). `None` for a name that reaches no variable, and the default, a program
    /// without a symbol table, names none.
    fn display_path(&self, name: &str) -> Option<alloc::string::String> {
        let _ = name;
        None
    }

    /// The input image that the drivers and Live Values fill (`%I`), which the program samples into
    /// its input area when its tasks run (specification 44 §13.3): a cycle trace records it as the
    /// scan sampled it (specification 48 RU-59). The default, a program without one, is empty.
    fn input_image(&self) -> &[u8] {
        &[]
    }

    /// Writes `value` to the global, the qualified variable or the member or element that `name`
    /// names, a name the symbol table holds or else a path ([`resolve_for_write`]). A constant, or
    /// a member or an element of one, is refused, and so is an instance, which holds no value of
    /// its own.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::UndefinedVariable`] for a name that reaches no single variable,
    /// [`RuntimeError::ControlError`] with a plain reason for a constant and an instance, and the
    /// error of a value the variable's type refuses.
    fn write_named(&mut self, name: &str, value: &Value) -> Result<(), RuntimeError>;

    /// Writes `value` to the retained variable whose retain-map key is `label`.
    ///
    /// # Errors
    ///
    /// As [`NativeProgram::write_retained`].
    fn write_retained(&mut self, label: &str, value: &Value) -> Result<(), RuntimeError>;

    /// Writes `value` to the variable `member` of the instance whose symbol is `instance`.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::UndefinedVariable`] for an instance symbol the program does not hold,
    /// [`RuntimeError::UndefinedField`] for a member the instance does not declare, and the error
    /// of a value the variable's type refuses.
    fn write_member(
        &mut self,
        instance: u32,
        member: &str,
        value: &Value,
    ) -> Result<(), RuntimeError>;

    /// Writes `value` at the process-image `address`.
    ///
    /// # Errors
    ///
    /// As [`NativeProgram::write_address`].
    fn write_image(&mut self, address: &IoAddress, value: Value) -> Result<(), RuntimeError>;

    /// The image of the program whose variables these are, whose tables a computer's service
    /// resolves a path with ([`resolve_path`]).
    fn program_image(&self) -> Image<'_>;

    /// The value of the variable, member or element at `at`.
    ///
    /// # Errors
    ///
    /// The error of a place that holds no value, an instance.
    fn read_located(&self, at: &Located) -> Result<Value, RuntimeError>;

    /// Writes `value` at `at`, a variable, member or element a path resolved, converted as a Live
    /// Values write converts it (specification 44 §13.3); the place keeps its value when the write
    /// is refused.
    ///
    /// # Errors
    ///
    /// The error of a value the place's type refuses.
    fn write_located(&mut self, at: &Located, value: &Value) -> Result<(), RuntimeError>;

    /// Holds the outputs while `hold` is true, as [`ProgramMemory::hold_outputs`] does: Live
    /// Values hold them while they apply the variable forces after the scan. The default, a program
    /// without outputs, holds nothing.
    fn hold_outputs(&mut self, hold: bool) {
        let _ = hold;
    }
}

/// The bytes that a write of `value` gives the flat process image at `address` (specification 48
/// Appendix C, C.6): `value` typed as the address and its bound variable take it, as a write types
/// it, and encoded as the image holds it ([`crate::io_image::flat_image_bytes`]). `None` for a
/// value that the address does not take.
#[must_use]
pub fn image_value_bytes(
    image: &Image<'_>,
    address: &IoAddress,
    value: &Value,
    out: &mut [u8],
) -> Option<usize> {
    let typed = literal::for_address(image, address, value.clone()).ok()?;
    crate::io_image::flat_image_bytes(address.size, &typed, out)
}

impl<C: ModuleCode> ProgramMemory for NativeProgram<'_, C> {
    fn image(&self) -> Image<'_> {
        NativeProgram::image(self)
    }

    fn read_area(&self, id: u8, offset: usize, out: &mut [u8]) -> bool {
        self.read(id, offset, out)
    }

    /// What is written goes on to the variables at the same addresses (specification 44 §7.7, §13.3).
    fn write_area(&mut self, id: u8, offset: usize, data: &[u8]) -> bool {
        let written = self.write(id, offset, data);
        if written {
            self.share(id, offset, data.len());
        }
        written
    }

    fn input_image(&self) -> &[u8] {
        &self.inputs
    }

    fn sample_inputs_into(&self, id: u8, area: &mut [u8]) {
        // A replay rebuilds each slot from its variable. Sample into the copy so that recording
        // changes nothing the program or its links read before the scan's own sample.
        for binding in &self.bindings {
            if !binding.hierarchical || binding.image != 1 || binding.area != id {
                continue;
            }
            let mut bytes = [0; 8];
            self.sampled_read(binding, &mut bytes[..binding.image_bytes()]);
            let (value, length) = binding.taken(bytes);
            let start = binding.offset as usize;
            if let Some(target) = area.get_mut(start..start + length) {
                target.copy_from_slice(&value[..length]);
            }
        }
    }

    fn write_image(&mut self, address: &IoAddress, value: Value) -> Result<(), RuntimeError> {
        self.write_address(address, value)
    }

    fn hold_bound(&mut self, place: Place, type_index: u32) -> Result<(), RuntimeError> {
        NativeProgram::hold_bound(self, place, type_index)
    }

    fn hold_bound_bytes(&mut self, area: u8, offset: u32, length: u32) -> Result<(), RuntimeError> {
        NativeProgram::hold_bound_bytes(self, area, offset, length)
    }

    fn hold_outputs(&mut self, hold: bool) {
        self.holds_outputs = hold;
    }
}

/// Every program memory takes Live Values' writes the same way: between scans, and while a
/// debugger holds a scan (specification 44 §13.2, §13.3).
/// An integer that Live Values writes is an untyped literal, which takes the declared type of its
/// variable or of the variable bound at its address (specification 11, "An admitted integer is an
/// untyped literal"; specification 44 §13.3). A write of a variable that the program binds to an
/// input or a marker address is written where the sample reads it as well
/// ([`ProgramMemory::hold_bound`]), since the sample copies the variable in from there before the
/// tasks run.
impl<M: ProgramMemory + ?Sized> CompiledVariables for M {
    fn read_named(&self, name: &str) -> Result<Value, RuntimeError> {
        let (place, type_index) = named_place(&self.image(), name)?;
        read_place(self, place, type_index)
    }

    fn read_named_bytes(
        &self,
        name: &str,
        out: &mut [u8],
    ) -> Result<(usize, SmolStr), RuntimeError> {
        let image = self.image();
        let (place, type_index) = named_place(&image, name)?;
        let len = read_place_bytes(self, place, type_index, out)?;
        Ok((len, type_name(&image, type_index)))
    }

    fn read_area_bytes(&self, id: u8, offset: usize, out: &mut [u8]) -> bool {
        self.read_area(id, offset, out)
    }

    fn sample_hierarchical_inputs(&self, id: u8, area: &mut [u8]) {
        self.sample_inputs_into(id, area);
    }

    fn write_area_bytes(&mut self, id: u8, offset: usize, data: &[u8]) -> bool {
        // A buffer's elements are bytes, whose hold cannot fail as a `TIME`'s can.
        let (Ok(start), Ok(length)) = (u32::try_from(offset), u32::try_from(data.len())) else {
            return false;
        };
        self.write_area(id, offset, data) && self.hold_bound_bytes(id, start, length).is_ok()
    }

    fn display_path(&self, name: &str) -> Option<alloc::string::String> {
        let image = self.image();
        let (place, type_index) = named_place(&image, name).ok()?;
        path_of(&image, &Located { place, type_index })
            .ok()
            .flatten()
    }

    fn input_image(&self) -> &[u8] {
        ProgramMemory::input_image(self)
    }

    fn write_named(&mut self, name: &str, value: &Value) -> Result<(), RuntimeError> {
        match writable(&self.image(), name)? {
            Writable::Symbol(index) => write_symbol_admitted(self, index, value),
            Writable::Located(at) => write_admitted(self, at.place, at.type_index, value),
        }
    }

    fn write_retained(&mut self, label: &str, value: &Value) -> Result<(), RuntimeError> {
        let (place, type_index) = retained_place(&self.image(), label)?;
        write_admitted(self, place, type_index, value)
    }

    fn write_member(
        &mut self,
        instance: u32,
        member: &str,
        value: &Value,
    ) -> Result<(), RuntimeError> {
        let index = member_symbol(&self.image(), instance, member)?;
        write_symbol_admitted(self, index, value)
    }

    fn write_image(&mut self, address: &IoAddress, value: Value) -> Result<(), RuntimeError> {
        let value = literal::for_address(&self.image(), address, value)?;
        ProgramMemory::write_image(self, address, value)
    }

    fn program_image(&self) -> Image<'_> {
        self.image()
    }

    fn read_located(&self, at: &Located) -> Result<Value, RuntimeError> {
        read_place(self, at.place, at.type_index)
    }

    fn write_located(&mut self, at: &Located, value: &Value) -> Result<(), RuntimeError> {
        write_admitted(self, at.place, at.type_index, value)
    }

    fn hold_outputs(&mut self, hold: bool) {
        ProgramMemory::hold_outputs(self, hold);
    }
}

/// What a named write reaches: a variable the symbol table names, which is written through its
/// symbol (a part of a `STRUCT OVERLAP` included), or a member or an element a path names.
enum Writable {
    Symbol(u32),
    Located(Located),
}

/// What `name` names for a write: a variable by its name in the symbol table, as
/// [`Image::find_variable`] resolves it, or else a member or an element by its path. A constant,
/// and a path that names an instance, are refused with a plain reason.
fn writable(image: &Image<'_>, name: &str) -> Result<Writable, RuntimeError> {
    let refusal = |reason: alloc::string::String| RuntimeError::ControlError(reason.into());
    match image.find_variable(name) {
        Ok(index) => {
            if symbol_constant(image, index).map_err(|_| damaged("symbol table"))? {
                return Err(refusal(format!("{name} is a constant")));
            }
            let (_, type_index) = symbol_place(image, index)?;
            if is_instance_type(image, type_index)? {
                return Err(refusal(format!(
                    "{name} is an instance, which holds no value"
                )));
            }
            Ok(Writable::Symbol(index))
        }
        Err(NameError::Ambiguous) => Err(RuntimeError::UndefinedVariable(name.into())),
        Err(NameError::Unknown) => match resolve_for_write(image, name, &|_| None) {
            Ok(at) => Ok(Writable::Located(at)),
            Err(error @ (PathError::Constant(_) | PathError::NoValue(_))) => {
                Err(refusal(format!("{error}")))
            }
            Err(PathError::Damaged) => Err(damaged("symbol table")),
            Err(_) => Err(RuntimeError::UndefinedVariable(name.into())),
        },
    }
}

/// Writes `value`, an integer literal typed for the variable first, into the variable of symbol
/// `index`, as [`write_by_symbol`] writes it, and holds its bound images as [`write_admitted`] does.
fn write_symbol_admitted<M: ProgramMemory + ?Sized>(
    memory: &mut M,
    index: u32,
    value: &Value,
) -> Result<(), RuntimeError> {
    let (place, type_index, typed) = {
        let image = memory.image();
        let (place, type_index) = symbol_place(&image, index)?;
        (
            place,
            type_index,
            literal::for_variable(&image, type_index, value)?,
        )
    };
    write_by_symbol(memory, index, typed.as_ref().unwrap_or(value))?;
    memory.hold_bound(place, type_index)
}

/// Writes `value`, an integer literal typed for the variable first, at `place`, and holds the
/// input and marker images that bind the place at it ([`ProgramMemory::hold_bound`]): the sample
/// copies such a variable in from its address before the tasks run, and would otherwise replace
/// what was written (specification 44 §13.3).
fn write_admitted<M: ProgramMemory + ?Sized>(
    memory: &mut M,
    place: Place,
    type_index: u32,
    value: &Value,
) -> Result<(), RuntimeError> {
    match literal::for_variable(&memory.image(), type_index, value)? {
        Some(typed) => write_place(memory, place, type_index, &typed)?,
        None => write_place(memory, place, type_index, value)?,
    }
    memory.hold_bound(place, type_index)
}

/// The boundaries of a compiled program's scan at which Live Values reach its variables
/// (specification 44 §13.3), as the engine's boundaries do (specification 13, Live Values mutation
/// lifetime).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompiledAccessPoint {
    /// The cycle start, before the program runs: the queued variable writes and the variable
    /// forces.
    CycleStart,
    /// After the drivers read the inputs, before the program samples them: the queued image writes,
    /// the variable forces again and the forces of the input and marker images, so that a forced
    /// input, and a forced variable that the program binds to an input or a marker address, hold
    /// over the physical input.
    AfterInputs,
    /// After the exchange point of the program's library code (specification 44 NX-26), before the
    /// tasks: what a computer's services write after the families, and the input image that a cycle
    /// trace keeps. A replay, which runs no library code, reaches it too.
    AfterExchange,
    /// After the scan, before the outputs reach the drivers and the snapshot: the variable forces
    /// again, with the outputs held ([`ProgramMemory::hold_outputs`]), so that a forced variable
    /// bound to an output reaches its output whatever the program wrote; then the forces of the
    /// marker and output images (specification 10 §4.7, step 6; specification 11 §6.9.2).
    BeforeOutputs,
    /// After the retained values of the scan are staged, before its outputs reach the drivers: what a
    /// computer's links send is read here, so that a scan which an earlier save's failure ends sends
    /// nothing (specification 10 §4.7, steps 5 and 6).
    LinkOutputs,
    /// A debugger's hold of the scan ends, before the held statement runs: the writes and forces of
    /// variables and of addresses that the hold brought (specification 44 §13.2).
    HoldEnd,
    /// A task starts, before its first program runs: what a computer's services commit at a task's
    /// boundary is written here, through the runtime's checks (specification 44 §13.3). The task's
    /// number among the resource's tasks; `None` for the programs outside every task.
    TaskStart(Option<usize>),
    /// The same task ended, after its last program, before any later task runs and before the
    /// outputs are written: what was committed at its start is confirmed or reverted here.
    TaskEnd(Option<usize>),
}

#[cfg(test)]
pub(crate) mod tests;

/// Where the variable `name` names lies, and its type: a name the symbol table holds, or else a
/// path ([`resolve_path`]).
fn named_place(image: &Image<'_>, name: &str) -> Result<(Place, u32), RuntimeError> {
    match image.find_variable(name) {
        Ok(index) => symbol_place(image, index),
        Err(NameError::Ambiguous) => Err(RuntimeError::UndefinedVariable(name.into())),
        Err(NameError::Unknown) => {
            let at = resolve_path(image, name).map_err(|error| match error {
                PathError::Damaged => damaged("symbol table"),
                _ => RuntimeError::UndefinedVariable(name.into()),
            })?;
            Ok((at.place, at.type_index))
        }
    }
}
