//! Building and starting a compiled program in the kernel (specification 44 §8, §10.2, §11): the
//! program of an admitted image with its areas, bindings and tasks, its cold and warm restarts, and
//! the retained values a warm restart keeps or restores. It runs once per install or restart, so a
//! device keeps it out of the RAM it holds for the scan path (specification 44 §10.3).

use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::Cell;

use smol_str::SmolStr;
use trust_plc_abi::{Cx, KernelApi, RustTime};

use super::admission::{Device, Refusal};
use super::image::{
    AreaRecord, EntryKind, EntryRecord, Image, ImageError, IoBindRecord, MemoryFigure,
    RustPouRecord, SectionId, Shape, SymbolRecord, TaskRecord, TypeRecord, AREA_HAS_INIT,
    BACKGROUND_PRIORITY, BIND_OFFSET_SHIFT, NONE,
};
use super::layout::{self, Counts};
use super::program::{
    process_image, slot, AdmittedImage, Binding, HierarchicalKey, ImageBytes, Memory, ModuleCode,
    NativeProgram, NativeTask, HIERARCHICAL_SLOT,
};
use super::retain;
use super::tables::{RunVec, Tables};
use super::values::Types;
use crate::error::RuntimeError;
use crate::retain::{RetainApplyEvent, RetainSnapshot};
use crate::task::TaskState;
use crate::value::Duration;

impl<C: ModuleCode> NativeProgram<'static, C> {
    /// The program of the admitted `image`, which it keeps, with its module at `code`, its areas
    /// allocated and zero, as a computer runs it (specification 44 §8.8). The program starts with
    /// [`Self::cold_start`] or [`Self::warm_start`].
    ///
    /// # Errors
    ///
    /// As [`Self::new`].
    pub fn keeping(
        image: Arc<AdmittedImage>,
        code: C,
        device: &Device,
        api: &'static KernelApi,
    ) -> Result<Self, Refusal> {
        let shape = image.shape;
        Self::built(ImageBytes::Kept(image), shape, code, device, api)
    }
}

impl<'i, C: ModuleCode> NativeProgram<'i, C> {
    /// The program of the admitted `image` with its module at `code`, its areas allocated and zero.
    /// The program starts with [`Self::cold_start`] or [`Self::warm_start`].
    ///
    /// # Errors
    ///
    /// [`Refusal::Entry`] for an entry point the platform cannot reach; [`Refusal::Image`] for a
    /// table that does not read.
    pub fn new(
        image: Image<'i>,
        code: C,
        device: &Device,
        api: &'static KernelApi,
    ) -> Result<Self, Refusal> {
        Self::built(
            ImageBytes::Mapped(image.bytes()),
            image.shape(),
            code,
            device,
            api,
        )
    }

    /// The program of the image in `bytes`, as `shape` describes it, with its module at `code`: its
    /// tables in a run of exactly its figure (specification 34 MEM-15, stage 1, "Construction").
    fn built(
        bytes: ImageBytes<'i>,
        shape: Shape,
        code: C,
        device: &Device,
        api: &'static KernelApi,
    ) -> Result<Self, Refusal> {
        let image = Image::over(bytes.as_slice(), &shape);
        let table_error = Refusal::Image;
        let counts = Counts::of(&image).map_err(table_error)?;
        let figure = layout::figure(&counts, &layout::NATIVE)
            .ok_or(Refusal::Fault("the program's figure is past 64 bits"))?;
        let run = Tables::new(figure)?;
        let mut entries = run.table(counts.entries)?;
        let mut cold = None;
        let mut warm = None;
        let mut exit = None;
        for (index, entry) in image
            .table::<EntryRecord>()
            .map_err(table_error)?
            .iter()
            .enumerate()
        {
            let Some(function) = code.entry(entry.code_offset) else {
                return Err(Refusal::Entry(entry.code_offset));
            };
            if entry.kind == EntryKind::ColdInit as u32 {
                cold = Some(index);
            } else if entry.kind == EntryKind::WarmInit as u32 {
                warm = Some(index);
            } else if entry.kind == EntryKind::Exit as u32 {
                exit = Some(index);
            }
            Tables::push(&mut entries, function)?;
        }
        Tables::holds(&entries, counts.entries);
        let [a1, a2, a3, a4, a5, a6, a7] = counts.areas.map(|len| Memory::new(len, &run));
        let areas = [a1?, a2?, a3?, a4?, a5?, a6?, a7?];
        let symbols = image.table::<SymbolRecord>().map_err(table_error)?;
        let types =
            Types::of(&image).map_err(|_| Refusal::Image(ImageError::Table(SectionId::Types)))?;
        let mut bindings = run.table(counts.bindings)?;
        let mut enum_values = run.table(counts.enum_values)?;
        let mut hierarchical_keys = run.table(counts.hierarchical)?;
        let mut hierarchical_paths = run.table(counts.hierarchical_path)?;
        for binding in image.table::<IoBindRecord>().map_err(table_error)?.iter() {
            let Some(symbol) = symbols.get(binding.symbol) else {
                continue;
            };
            // A hierarchical address takes the next slot of the hierarchical image.
            let (byte, bit) = if binding.is_hierarchical() {
                let address = image
                    .binding_address(&binding)
                    .ok_or(Refusal::Image(ImageError::Table(SectionId::IoBind)))?;
                let slot = place(hierarchical_keys.len().saturating_mul(HIERARCHICAL_SLOT))?;
                let first = place(hierarchical_paths.len())?;
                for component in &address.path {
                    Tables::push(&mut hierarchical_paths, *component)?;
                }
                let key = HierarchicalKey {
                    area: address.area,
                    size: address.size,
                    bit: address.bit,
                    path: (first, place(hierarchical_paths.len())? - first),
                };
                Tables::push(&mut hierarchical_keys, key)?;
                (slot, 0)
            } else {
                (binding.byte, binding.bit)
            };
            let declared = match declared_enum(&types, &symbol, &binding) {
                Some(ty) => declared_values(&types, &ty, &mut enum_values)?,
                None => None,
            };
            let bound = Binding {
                image: binding.area,
                width: if binding.size == 0 {
                    0
                } else {
                    binding.width()
                },
                byte,
                bit,
                area: symbol.area,
                offset: symbol
                    .offset
                    .saturating_add(binding.flags >> BIND_OFFSET_SHIFT),
                codec: binding.flags & 0xFF,
                hierarchical: binding.is_hierarchical(),
                declared,
                float: bound_float(&types, &symbol, &binding),
            };
            Tables::push(&mut bindings, bound)?;
        }
        Tables::holds(&bindings, counts.bindings);
        Tables::holds(&enum_values, counts.enum_values);
        Tables::holds(&hierarchical_keys, counts.hierarchical);
        Tables::holds(&hierarchical_paths, counts.hierarchical_path);
        let hierarchical = run.filled(counts.hierarchical * HIERARCHICAL_SLOT, 0)?;
        let mut tasks = run.table(counts.tasks)?;
        let mut task_programs = run.table(counts.task_programs)?;
        for task in image.table::<TaskRecord>().map_err(table_error)?.iter() {
            let single = (task.single != NONE)
                .then(|| symbols.get(task.single))
                .flatten()
                .map(|symbol| (symbol.area, symbol.offset));
            let interval =
                Duration::from_nanos(i64::try_from(task.interval_ns).unwrap_or(i64::MAX));
            let first = place(task_programs.len())?;
            for entry in image.task_programs(&task) {
                Tables::push(&mut task_programs, entry)?;
            }
            let native = NativeTask {
                name: task.name,
                interval,
                priority: task.priority,
                single,
                programs: (first, place(task_programs.len())? - first),
                state: TaskState::new(Duration::ZERO, interval),
            };
            Tables::push(&mut tasks, native)?;
        }
        Tables::holds(&tasks, counts.tasks);
        Tables::holds(&task_programs, counts.task_programs);
        let inputs = vec![0; counts.areas[0]];
        let outputs = vec![0; counts.areas[1]];
        let depth = call_depth(device, &image.memory_figure());
        let breakpoints = run.filled(counts.statements.div_ceil(8), Cell::new(0))?;
        // A debug image's Rust POUs, each with its budget and no call yet (specification 44 §5.13),
        // and the record of the runner's last report, the same until its first (specification 48
        // RU-49).
        let mut rust_times = run.table(counts.rust_pous)?;
        let mut rust_reported = run.table(counts.rust_pous)?;
        if counts.rust_pous > 0 {
            for pou in image.table::<RustPouRecord>().map_err(table_error)?.iter() {
                let time = RustTime::new(i64::try_from(pou.budget_ns).unwrap_or(i64::MAX));
                Tables::push(&mut rust_times, time)?;
                Tables::push(&mut rust_reported, time)?;
            }
        }
        Tables::holds(&rust_times, counts.rust_pous);
        Tables::holds(&rust_reported, counts.rust_pous);
        let ready = run.table(counts.timed_tasks)?;
        debug_assert_eq!(
            ready.capacity(),
            tasks
                .iter()
                .filter(|task| task.priority != BACKGROUND_PRIORITY)
                .count(),
            "the ready list has room for every task that can be due (specification 34 MEM-15)"
        );
        run.finish();
        let mut program = Self {
            bytes,
            shape,
            code,
            areas,
            entries,
            cold,
            warm,
            exit,
            tasks,
            task_programs,
            live: false,
            bindings,
            ready,
            cx: Cx::new(api),
            budget: device.max_statements,
            depth,
            breakpoints,
            armed: false,
            scanning: false,
            rust_times,
            rust_reported,
            rust_reported_once: false,
            inputs,
            outputs,
            hierarchical,
            hierarchical_keys,
            hierarchical_paths,
            enum_values,
            started: false,
            ran: false,
            cycle_interval: Duration::ZERO,
        };
        // The module keeps the records through every activation's context; their buffer never
        // moves, as the records are never added to (specification 44 §8.2).
        program.cx.rust_times = program.rust_times.as_mut_ptr();
        program.cx.rust_pous = u32::try_from(program.rust_times.len()).unwrap_or(0);
        // The process images take their starting memory once; a restart carries them over
        // (specification 11 §6.7, "Directly represented variables at restart").
        program
            .start_memory(process_image)
            .map_err(|_| Refusal::Image(ImageError::Table(SectionId::Areas)))?;
        Ok(program)
    }

    /// Copies the starting memory into the areas `starts` selects by their id (specification 44
    /// §6.7, §7.4).
    pub(super) fn start_memory(
        &mut self,
        starts: impl Fn(u32) -> bool,
    ) -> Result<(), RuntimeError> {
        // The image is read from its own fields, so that the areas can be written meanwhile.
        let image = Image::over(self.bytes.as_slice(), &self.shape);
        let init = image.section_bytes(SectionId::Init);
        let areas = image.table::<AreaRecord>().map_err(|error| {
            RuntimeError::InvalidBundle(SmolStr::new(alloc::format!("{error}")))
        })?;
        for area in areas.iter() {
            let Some(index) = u8::try_from(area.id).ok().and_then(slot) else {
                continue;
            };
            if !starts(area.id) {
                continue;
            }
            let memory = &mut self.areas[index];
            memory.clear();
            if area.flags & AREA_HAS_INIT != 0 {
                let start = area.init_offset as usize;
                let bytes = init.get(start..start + memory.len).unwrap_or(&[]);
                memory.write(0, bytes);
            }
        }
        Ok(())
    }

    /// A cold restart: every variable takes its starting memory, the retained ones too, the
    /// cold-start initialization runs, the task timing starts again at `now`
    /// ([`Self::reset_task_timing`]), and the variables located at `%M` are published into the
    /// marker image (specification 44 §6.7; IEC §6.5.6.2; specification 11 §6.7). The process
    /// images are carried over.
    ///
    /// # Errors
    ///
    /// The fault of the initialization.
    pub fn cold_start(&mut self, now: Duration) -> Result<(), RuntimeError> {
        self.exit(now)?;
        let uninitialized = self.noinit_bytes()?;
        self.start_memory(|id| !process_image(id))?;
        if let Some(entry) = self.cold {
            self.call(entry, u32::MAX, now, None)?;
        }
        self.keep(&uninitialized)?;
        self.started = true;
        // After the initialization, so that a registration samples the event inputs' starting
        // values.
        self.reset_task_timing(now);
        self.publish_markers()
    }

    /// A warm restart: every retained variable the retain map names keeps what it holds, and every
    /// other variable takes its starting memory, an instance or a reference in the retain area too,
    /// which is never retained (specification 10); the warm-start initialization runs, the task
    /// timing starts again at `now` ([`Self::reset_task_timing`]), and the variables located at
    /// `%M` are published into the marker image (IEC §6.5.6.1; specification 11 §6.7; specification
    /// 44 §6.7). The process images are carried over.
    ///
    /// # Errors
    ///
    /// The fault of the initialization.
    pub fn warm_start(&mut self, now: Duration) -> Result<(), RuntimeError> {
        self.exit(now)?;
        self.restart_warm(now)
    }

    /// The warm restart of [`Self::warm_start`] once the instances have left.
    fn restart_warm(&mut self, now: Duration) -> Result<(), RuntimeError> {
        let kept = retain::retained_bytes(&self.image(), |id| {
            slot(id).and_then(|index| self.areas.get(index))
        })?;
        let uninitialized = self.noinit_bytes()?;
        self.start_memory(|id| !process_image(id))?;
        self.keep(&kept)?;
        if let Some(entry) = self.warm {
            self.call(entry, u32::MAX, now, None)?;
        }
        self.keep(&uninitialized)?;
        self.started = true;
        // After the initialization, so that a registration samples the event inputs' retained or
        // starting values.
        self.reset_task_timing(now);
        self.publish_markers()
    }

    /// A warm restart from the checkpoint `snapshot`: the checkpoint is restored into the retained
    /// variables by name, each value checked against the variable's type before any of them
    /// changes, and then the warm restart runs (specification 44 §11; specification 11 §6.7). A
    /// retained variable the checkpoint does not name keeps what it holds, which after a power-on
    /// is its starting value. Returns the events of the restore.
    ///
    /// # Errors
    ///
    /// The refusal of a value, which changes nothing, or the fault of the initialization.
    pub fn warm_start_from(
        &mut self,
        now: Duration,
        snapshot: &RetainSnapshot,
    ) -> Result<Vec<RetainApplyEvent>, RuntimeError> {
        self.exit(now)?;
        let current: Vec<(u8, Vec<u8>)> = [
            trust_plc_abi::AREA_GLOBALS,
            trust_plc_abi::AREA_RETAIN,
            trust_plc_abi::AREA_INSTANCES,
        ]
        .into_iter()
        .filter_map(|id| Some((id, self.areas.get(slot(id)?)?.bytes())))
        .collect();
        let (staged, events) = retain::stage(&self.image(), snapshot, |id| {
            current
                .iter()
                .find(|(area, _)| *area == id)
                .map(|(_, bytes)| bytes.as_slice())
        })?;
        self.keep(&staged)?;
        self.restart_warm(now)?;
        Ok(events)
    }

    /// Runs the exit entry when the instances have lived: each instance's `FB_exit` before the
    /// memory is started again or replaced (specification 44 §6.7; specification 10 §4.8). Every
    /// restart calls it first; a download calls it on the program it replaces. The starts that
    /// bring a program up, before its first scan, leave nothing, as no instance has run.
    ///
    /// # Errors
    ///
    /// The fault of the exit: a restart fails with it; a download records it and replaces the
    /// program all the same.
    pub fn exit(&mut self, now: Duration) -> Result<(), RuntimeError> {
        match self.exit {
            Some(entry) if self.ran => self.call(entry, u32::MAX, now, None),
            _ => Ok(()),
        }
    }

    /// The bytes of every variable marked `noinit` (§5.7) that a restart starts again, which it
    /// gives back after the initialization (specification 44 §6.7; specification 10 §4.8): none
    /// before the program's first start, whose variables take their starting memory.
    fn noinit_bytes(&self) -> Result<Vec<retain::Kept>, RuntimeError> {
        if !self.started {
            return Ok(Vec::new());
        }
        let image = self.image();
        let symbols = image
            .table::<SymbolRecord>()
            .map_err(|_| super::values::damaged("symbol table"))?;
        let mut kept = Vec::new();
        for symbol in symbols.iter().filter(|symbol| symbol.noinit) {
            // The process images keep their bytes at a restart anyway, and a frame variable is none
            // a restart starts.
            if process_image(u32::from(symbol.area)) || symbol.area == trust_plc_abi::AREA_STACK {
                continue;
            }
            let Some(memory) = slot(symbol.area).and_then(|index| self.areas.get(index)) else {
                continue;
            };
            let offset = usize::try_from(symbol.offset).map_err(|_| RuntimeError::Overflow)?;
            let size = usize::try_from(symbol.size).map_err(|_| RuntimeError::Overflow)?;
            let mut bytes = vec![0u8; size];
            if !super::values::AreaBytes::read(memory, offset, &mut bytes) {
                return Err(super::values::damaged("symbol table"));
            }
            kept.push(retain::Kept {
                area: symbol.area,
                offset,
                bytes,
            });
        }
        Ok(kept)
    }

    /// Writes the bytes of retained variables back where they lie.
    fn keep(&mut self, kept: &[retain::Kept]) -> Result<(), RuntimeError> {
        for variable in kept {
            let written = slot(variable.area)
                .and_then(|index| self.areas.get_mut(index))
                .is_some_and(|area| area.write(variable.offset, &variable.bytes));
            if !written {
                return Err(super::values::damaged("retain map"));
            }
        }
        Ok(())
    }

    /// The most bytes [`Self::capture_retain`] writes, which a capture reserves (specification 34
    /// MEM-09).
    ///
    /// # Errors
    ///
    /// The error of [`retain::payload_bound`].
    pub fn retain_payload_bound(&self) -> Result<usize, RuntimeError> {
        retain::payload_bound(&self.image())
    }
}

/// The enumeration of the variable that `symbol` is, when `binding` binds it whole, at a byte, a
/// word, a double word or a long word: the program keeps its declared values, against which the
/// sample checks the bound input; `None` for a variable of any other type, a leaf of an aggregate
/// and a bit.
pub(super) fn declared_enum(
    types: &Types<'_>,
    symbol: &SymbolRecord,
    binding: &IoBindRecord,
) -> Option<TypeRecord> {
    if binding.flags >> BIND_OFFSET_SHIFT != 0 || binding.size == 0 {
        return None;
    }
    let ty = types.get(symbol.type_index).ok()?;
    (ty.kind == super::image::type_kind::ENUM).then_some(ty)
}

/// The declared values of enumeration `ty`, added to `values`: the first and the count, with the
/// enumeration's name; `None` when its variants do not read.
fn declared_values(
    types: &Types<'_>,
    ty: &TypeRecord,
    values: &mut RunVec<i64>,
) -> Result<Option<(u32, u32, u32)>, Refusal> {
    let Ok(variants) = types.variants(ty) else {
        return Ok(None);
    };
    let first = place(values.len())?;
    for (_, value) in variants {
        Tables::push(values, value)?;
    }
    Ok(Some((first, place(values.len())? - first, ty.name)))
}

/// The place `at` in one of the generation's tables, as its records keep it: [`Counts::of`]
/// refuses a program whose tables reach past `u32::MAX` records before its run is reserved, so a
/// place past it is a fault of this runtime.
fn place(at: usize) -> Result<u32, Refusal> {
    u32::try_from(at).map_err(|_| Refusal::Fault("a place in the program's tables is past 32 bits"))
}

/// The bytes of the `REAL` (4) or `LREAL` (8) that `binding` binds, its leaf found through the
/// variable's arrays and structures by the leaf's offset; 0 for any other type. The sample refuses
/// such an input's bits when they are no finite number (specification 11, "Floating-point boundary
/// admission policy").
fn bound_float(types: &Types<'_>, symbol: &SymbolRecord, binding: &IoBindRecord) -> u8 {
    use super::image::type_kind as kind;
    let Ok(mut ty) = types.get(symbol.type_index) else {
        return 0;
    };
    let mut offset = binding.flags >> BIND_OFFSET_SHIFT;
    // A type nests a bounded number of levels; the bound only guards a damaged table.
    for _ in 0..64 {
        match ty.kind {
            kind::REAL if offset == 0 => return 4,
            kind::LREAL if offset == 0 => return 8,
            kind::ARRAY => {
                let Some(element) = types
                    .array(&ty)
                    .ok()
                    .and_then(|(element, _)| types.get(element).ok())
                    .filter(|element| element.size > 0)
                else {
                    return 0;
                };
                offset %= element.size;
                ty = element;
            }
            kind::STRUCT => {
                let Some((member, member_type)) =
                    types.members(&ty).ok().and_then(|mut members| {
                        members.find_map(|member| {
                            let member_type = types.get(member.type_index).ok()?;
                            (offset >= member.offset
                                && offset - member.offset < member_type.size.max(1))
                            .then_some((member, member_type))
                        })
                    })
                else {
                    return 0;
                };
                offset -= member.offset;
                ty = member_type;
            }
            _ => return 0,
        }
    }
    0
}

/// The recursive calls an activation of a program with memory figure `figure` may make on `device`:
/// the task stack beyond the stack bound, in call levels (specification 44 §8.5). A program without
/// a recursion makes no recursive call, and its depth is never taken.
fn call_depth(device: &Device, figure: &MemoryFigure) -> u32 {
    if figure.call_level == 0 {
        return u32::MAX;
    }
    let spare = device.task_stack.saturating_sub(figure.stack);
    u32::try_from(spare / figure.call_level).unwrap_or(u32::MAX)
}
