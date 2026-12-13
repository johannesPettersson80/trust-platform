//! Lay out the seven kernel areas and the host's three process images in one bounded allocation.

use std::{collections::BTreeMap, fmt::Write as _};
use trust_plc_abi::{guest::Binding, AREA_COUNT, AREA_INPUTS, AREA_MARKERS, AREA_OUTPUTS};
use trust_runtime_core::{
    deployment::HOSTED_MAX_STATEMENTS,
    io_address::IoSize,
    memory::IoArea,
    native::image::{EntryKind, BIND_TIME_MILLIS, SYMBOL_OUTPUT},
};

use super::super::{
    init::StartingMemory,
    model::Model,
    prepare::Prepared,
    tables::Pending,
    types::{Kind, Ty},
};
use super::{Adapter, NativeError};

pub(super) struct Storage {
    pub areas: [(u32, u32); AREA_COUNT],
    pub images: [u32; 3],
    pub size: u32,
    bindings: Vec<Binding>,
    // The path of an AT binding names the root. The absolute typed offset
    // identifies its leaf, even when the image and the type have different strides.
    leaves: BTreeMap<u32, usize>,
    // Private offset to (public offset, byte count) for program outputs
    // that do not already publish through the process image.
    outputs: BTreeMap<u32, (u32, u32)>,
    // Wire offset to (last sampled image, widened OIP cell). Aliased
    // inputs share a wire offset even when their program instances differ.
    oip_times: BTreeMap<u32, (u32, u32)>,
}

fn invalid(text: impl Into<String>) -> NativeError {
    NativeError::Compile(text.into())
}

impl Storage {
    pub fn new(
        model: &Model<'_>,
        symbols: &[Pending],
        adapter: Adapter,
    ) -> Result<Self, NativeError> {
        let [i, q, m] = model.images;
        let mut size = 0u32;
        let mut allocate = |length: u32| {
            let at = size;
            size = size
                .checked_add(length)
                .filter(|n| *n <= 64 * 1024 * 1024)
                .ok_or_else(|| invalid("the WebAssembly controller exceeds 64 MiB"))?
                .next_multiple_of(8);
            Ok::<_, NativeError>(at)
        };
        let mut areas = [(0, 0); AREA_COUNT];
        for (area, len) in areas.iter_mut().zip([
            i,
            q,
            m,
            model.area_g.size,
            model.area_r.size,
            model.area_p.size,
            model.stack,
        ]) {
            *area = (allocate(len)?, len);
        }
        let images = [allocate(i)?, allocate(q)?, allocate(m)?];
        let mut storage = Self {
            areas,
            images,
            size: 0,
            bindings: Vec::new(),
            leaves: BTreeMap::new(),
            outputs: BTreeMap::new(),
            oip_times: BTreeMap::new(),
        };
        let mut writers = BTreeMap::new();
        for binding in &model.bindings {
            let name = binding.path.join(".").to_ascii_uppercase();
            let symbol = symbols
                .binary_search_by(|s| s.canonical.cmp(&name))
                .map(|idx| &symbols[idx])
                .map_err(|_| invalid(format!("the binding of {name} has no storage")))?;
            let address = &binding.address;
            let image = match address.area {
                IoArea::Input => AREA_INPUTS,
                IoArea::Output => AREA_OUTPUTS,
                IoArea::Memory => AREA_MARKERS,
            };
            let width = match address.size {
                IoSize::Bit => 0,
                IoSize::Byte => 1,
                IoSize::Word => 2,
                IoSize::DWord => 4,
                IoSize::LWord => 8,
                IoSize::Bytes(_) => {
                    return Err(NativeError::unsupported(format!(
                        "byte window at {address}"
                    )))
                }
            };
            let (start, len) = areas[usize::from(image - 1)];
            if !matches!(address.flat_byte_end(),Ok(Some(end)) if end <= len) {
                return Err(invalid(format!(
                    "{name}: {address} is outside the flat WebAssembly process image"
                )));
            }
            let millis = binding.codec == BIND_TIME_MILLIS;
            let bytes = if millis { 8 } else { u32::from(width.max(1)) };
            if binding
                .leaf
                .checked_add(bytes)
                .is_none_or(|end| end > symbol.size)
            {
                return Err(invalid(format!("binding {address} exceeds {name}")));
            }
            let variable = storage.position(symbol)? + binding.leaf;
            let byte = start + address.byte;
            if image == AREA_OUTPUTS {
                let first = byte * 8 + u32::from(address.bit);
                for bit in first..first + (u32::from(width) * 8).max(1) {
                    if let Some(other) = writers.insert(bit, name.clone()) {
                        return Err(invalid(format!(
                            "output {address} is written by both {other} and {name}"
                        )));
                    }
                }
            }
            if adapter == Adapter::Oip && millis {
                let wire = images[usize::from(image - 1)] + address.byte;
                storage.oip_times.entry(wire).or_insert((byte, 0));
            }
            storage
                .leaves
                .entry(variable)
                .or_insert(storage.bindings.len());
            storage.bindings.push(Binding {
                image,
                byte,
                variable,
                width,
                bit: address.bit,
                millis,
            });
        }
        // Allocate in wire order so TIME arrays keep their eight-byte stride
        // even if another tag declared one of their elements first.
        for (_, public) in storage.oip_times.values_mut() {
            *public = allocate(8)?;
        }
        for symbol in symbols {
            if symbol.hidden || symbol.flags & SYMBOL_OUTPUT == 0 {
                continue;
            }
            let info = model.types.info(Ty(symbol.type_index));
            if info.scalar().is_none()
                && !matches!(info.kind, Kind::Str(_) | Kind::WStr(_) | Kind::Array { .. })
            {
                continue;
            }
            let position = storage.position(symbol)?;
            if storage.leaves.contains_key(&position) {
                continue;
            }
            let public = allocate(symbol.size)?;
            storage.outputs.insert(position, (public, symbol.size));
        }
        storage.size = size;
        Ok(storage)
    }

    pub fn public_output(&self, position: u32) -> Option<u32> {
        // A structured array has one committed region and many field tags.
        // Preserve the typed stride and any padding between fields.
        let (&start, &(public, bytes)) = self.outputs.range(..=position).next_back()?;
        let offset = position - start;
        (offset < bytes).then_some(public + offset)
    }

    pub fn binding_at(&self, position: u32) -> Option<(usize, &Binding)> {
        let index = *self.leaves.get(&position)?;
        Some((index, &self.bindings[index]))
    }

    pub fn oip_time(&self, wire: u32) -> Option<u32> {
        self.oip_times.get(&wire).map(|&(_, public)| public)
    }

    pub fn position(&self, symbol: &Pending) -> Result<u32, NativeError> {
        let Some(&(base, length)) = self.areas.get(usize::from(symbol.area.wrapping_sub(1))) else {
            return Err(invalid(format!("unknown area for {}", symbol.display)));
        };
        if symbol
            .offset
            .checked_add(symbol.size)
            .is_none_or(|end| end > length)
        {
            return Err(invalid(format!(
                "{} exceeds its storage area",
                symbol.display
            )));
        }
        Ok(base + symbol.offset)
    }

    pub fn source(
        &self,
        prepared: &Prepared<'_>,
        initial: &StartingMemory,
        adapter: Adapter,
    ) -> Result<String, NativeError> {
        let mut text = String::from(include_str!("guest/kernel.rs"));
        let _ = writeln!(
            text,
            "const SIZE:usize={};\nconst AREAS:[(usize,u32);7]={:?};\nconst IMAGES:[usize;3]={:?};",
            self.size, self.areas, self.images
        );
        let _ = writeln!(
            text,
            "const BUDGET:u32={HOSTED_MAX_STATEMENTS};\nconst DEPTH:u32=256;"
        );
        for (name, skip) in [("INPUTS", AREA_OUTPUTS), ("OUTPUTS", AREA_INPUTS)] {
            let _ = writeln!(text, "const {name}:&[Binding]=&[");
            for b in self.bindings.iter().filter(|b| b.image != skip) {
                let _ = writeln!(
                    text,
                    "Binding{{image:{},byte:{},variable:{},width:{},bit:{},millis:{}}},",
                    b.image, b.byte, b.variable, b.width, b.bit, b.millis
                );
            }
            text.push_str("];\n");
        }
        if adapter == Adapter::Oip {
            text.push_str("const OIP_TIMES:&[(usize,usize,usize)]=&[");
            for (wire, (previous, public)) in &self.oip_times {
                let _ = writeln!(text, "({wire},{previous},{public}),");
            }
            text.push_str("];\n");
        }
        text.push_str("const OUTPUT_PORTS:&[(usize,usize,usize)]=&[");
        for (private, (public, bytes)) in &self.outputs {
            let _ = writeln!(text, "({private},{public},{bytes}),");
        }
        text.push_str("];\nfn initialize(data:&mut [u8]) {\n");
        for (area, bytes) in [
            &initial.markers,
            &initial.globals,
            &initial.retain,
            &initial.instances,
        ]
        .into_iter()
        .enumerate()
        {
            if bytes.iter().all(|b| *b == 0) {
                continue;
            }
            let (start, length) = self.areas[area + 2];
            if bytes.len() != length as usize {
                return Err(invalid("wrong size of starting memory"));
            }
            let _ = writeln!(
                text,
                "data[{start}..{}].copy_from_slice(&{bytes:?});",
                start + length
            );
        }
        text.push_str("}\nconst TASKS:&[(u32,i64,&[(u32,EntryFn)])]=&[\n");
        for (index, task) in prepared.model.tasks.iter().enumerate() {
            let index = if task.priority == u32::MAX {
                u32::MAX
            } else {
                u32::try_from(index).map_err(|_| invalid("too many WebAssembly tasks"))?
            };
            let _ = writeln!(text, "({index},{},&[", task.interval_ns);
            let entries = &prepared.generated.entries;
            let programs = task.programs.iter().map(|p| {
                entries
                    .iter()
                    .position(|e| e.kind == EntryKind::ProgramBody && e.index as usize == *p)
            });
            let blocks = task.blocks.iter().map(|b| {
                let symbol = format!("trust_entry_b{b}");
                entries.iter().position(|e| e.symbol == symbol)
            });
            for entry in programs.chain(blocks) {
                let id = entry
                    .ok_or_else(|| invalid(format!("missing entry for task {}", task.name)))?;
                let _ = writeln!(text, "({id},trust_module::{}),", entries[id].symbol);
            }
            text.push_str("]),\n");
        }
        text.push_str("];\n");
        text.push_str(match adapter {
            Adapter::Portable => include_str!("guest/portable.rs"),
            Adapter::Oip => concat!(
                include_str!("guest/imports.rs"),
                "\n",
                include_str!("guest/oip.rs")
            ),
        });
        Ok(text)
    }
}
