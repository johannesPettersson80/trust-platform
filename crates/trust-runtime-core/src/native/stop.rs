//! A stop of a debug image's scan (specification 44 §13.2): the module waits in the kernel's `stop`
//! at a statement whose breakpoint bit is set, and the scan's hooks decide there, with the
//! statement, its call frames and the program's memory as the scan left it. While the hooks hold
//! the scan they read and write the memory through [`Stop`], which is the program's memory then,
//! and a hold writes a debugger's writes through the shared reference it lends to the reads.

use alloc::vec::Vec;
use core::cell::Cell;

use trust_plc_abi::kernel::{self as abi_kernel, CallSink};
use trust_plc_abi::{Cx, FaultCode};

use super::image::{Image, StmtRecord, BIND_TIME_MILLIS};
use super::memory::{pou_symbol, Place, ProgramMemory, StopFrame};
use super::program::bound::{written_slot, FlatWrite, HeldImages};
use super::program::{Binding, ScanHooks};
use super::variables::bound_size;
use crate::error::RuntimeError;
use crate::io_address::IoAddress;
use crate::io_image::{hierarchical_slot, write_flat_image};
use crate::memory::IoArea;
use crate::value::Value;

/// A held statement of a debug image's scan: the statement, its call frames and the program's
/// memory, valid while the module waits in the stop.
pub struct Stop<'s> {
    cx: &'s mut Cx,
    image: Image<'s>,
    bits: &'s [Cell<u8>],
    images: HeldImages<'s>,
}

impl<'s> Stop<'s> {
    pub(super) fn new(
        cx: &'s mut Cx,
        image: Image<'s>,
        bits: &'s [Cell<u8>],
        images: HeldImages<'s>,
    ) -> Self {
        Self {
            cx,
            image,
            bits,
            images,
        }
    }

    /// The id of the held statement (specification 44 §5.9).
    #[must_use]
    pub fn statement(&self) -> u32 {
        self.cx.stmt
    }

    /// The statement table's record of the held statement.
    #[must_use]
    pub fn record(&self) -> Option<StmtRecord> {
        self.image
            .table::<StmtRecord>()
            .ok()
            .and_then(|statements| statements.get(self.cx.stmt))
    }

    /// The call depth of the held statement: the frames the module linked (specification 44
    /// §13.2), which a step compares with the depth it started at.
    #[must_use]
    pub fn depth(&self) -> u32 {
        u32::try_from(abi_kernel::frames(self.cx).count()).unwrap_or(u32::MAX)
    }

    /// The task the held statement runs in, `u32::MAX` for none.
    #[must_use]
    pub fn task(&self) -> u32 {
        self.cx.task
    }

    /// Arms the statements the scan stops at from here: every one when `every` is set, otherwise
    /// those `wanted` takes (specification 44 §13.2).
    pub fn arm(&mut self, every: bool, wanted: &dyn Fn(u32) -> bool) {
        let armed = arm_bits(self.bits, every, wanted);
        self.cx.armed = u32::from(armed);
    }

    /// The place in its area of the instance at `address`, found by the areas' bases.
    fn place_of(&self, address: usize) -> Option<Place> {
        (1..=7u8).find_map(|area| {
            let (base, len) = abi_kernel::area_address(self.cx, area)?;
            let offset = address.checked_sub(base).filter(|offset| *offset < len)?;
            Some(Place::Area {
                area,
                offset: u32::try_from(offset).ok()?,
            })
        })
    }

    /// The size of the frame of POU `pou`: its POU symbol's size.
    fn frame_size(&self, pou: u32) -> Option<usize> {
        pou_symbol(&self.image, pou).map(|(_, symbol)| symbol.size as usize)
    }
}

impl Stop<'_> {
    /// The call frames of the held statement, innermost first.
    fn held_frames(&self) -> Vec<StopFrame> {
        let mut frames = Vec::new();
        let mut stmt = self.cx.stmt;
        for frame in abi_kernel::frames(self.cx) {
            frames.push(StopFrame {
                pou: frame.pou,
                stmt,
                instance: frame
                    .instance_address()
                    .and_then(|address| self.place_of(address)),
                locals: frame.has_locals(),
            });
            stmt = frame.call_stmt;
        }
        frames
    }

    fn read_held_frame(&self, frame: usize, offset: usize, out: &mut [u8]) -> bool {
        abi_kernel::frames(self.cx).nth(frame).is_some_and(|view| {
            self.frame_size(view.pou)
                .is_some_and(|size| view.read(size, offset, out))
        })
    }

    /// Writes `data` into area `id` at `offset`, and the variables at the addresses of the variables
    /// there take what they share with them (specification 44 §7.7).
    ///
    /// The kernel's areas and frames are cells, so a write needs only a shared reference to the
    /// context (`abi_kernel::write_area`); the module waits in the stop meanwhile, on this thread.
    fn write_held_area(&self, id: u8, offset: usize, data: &[u8]) -> bool {
        let written = abi_kernel::write_area(self.cx, id, offset, data);
        if written {
            let offset = u32::try_from(offset).unwrap_or(u32::MAX);
            let length = u32::try_from(data.len()).unwrap_or(u32::MAX);
            let overlaps = self.images.overlaps;
            overlaps.written(&mut &*self.cx, id, offset, length);
        }
        written
    }

    fn write_held_frame(&self, frame: usize, offset: usize, data: &[u8]) -> bool {
        abi_kernel::frames(self.cx).nth(frame).is_some_and(|view| {
            self.frame_size(view.pou)
                .is_some_and(|size| view.write(size, offset, data))
        })
    }

    /// Writes `value` at the process-image `address` of the held scan, whose images are the areas
    /// that it sampled its inputs into (`%I`), publishes its outputs from (`%Q`) and shares (`%M`):
    /// into its area, an input also where the next scan samples it, and what it wrote into every
    /// variable bound there, so that the statements after the hold read it (specification 44 §13.2).
    fn write_held_image(&self, address: &IoAddress, value: Value) -> Result<(), RuntimeError> {
        let Some(write) = FlatWrite::at(address)? else {
            return self.write_held_slot(address, value);
        };
        let area = match address.area {
            IoArea::Input => trust_plc_abi::AREA_INPUTS,
            IoArea::Output => trust_plc_abi::AREA_OUTPUTS,
            IoArea::Memory => trust_plc_abi::AREA_MARKERS,
        };
        let outside =
            || RuntimeError::IoAddress("the address lies outside the program's image".into());
        let len = abi_kernel::area_address(self.cx, area).map_or(0, |(_, len)| len);
        let mut bytes = alloc::vec![0u8; len];
        if !abi_kernel::read_area(self.cx, area, 0, &mut bytes) {
            return Err(outside());
        }
        write_flat_image(&mut bytes, address, value)?;
        let given = |binding: &Binding| {
            let mut image = [0; 8];
            let held = bytes.get(binding.byte as usize..).unwrap_or(&[]);
            for (byte, held) in image.iter_mut().zip(held).take(binding.image_bytes()) {
                *byte = *held;
            }
            image
        };
        for binding in self.images.overlaps.bindings {
            if write.reaches(binding) {
                let image = given(binding);
                let (start, bytes, mask) = write.given(binding, &image);
                if let Some(taken) = binding.with_bits(&&*self.cx, start, bytes, mask) {
                    self.check_held(binding, &taken)?;
                }
            }
        }
        if !abi_kernel::write_area(self.cx, area, 0, &bytes) {
            return Err(outside());
        }
        if address.area == IoArea::Input {
            for index in write.bytes.clone() {
                if let Some((sampled, byte)) = self.images.inputs.get(index).zip(bytes.get(index)) {
                    sampled.set(*byte);
                }
            }
        }
        for binding in self.images.overlaps.bindings {
            if write.reaches(binding) {
                let image = given(binding);
                let (start, bytes, mask) = write.given(binding, &image);
                binding.take_bits(&mut &*self.cx, start, bytes, mask);
            }
        }
        Ok(())
    }

    /// Writes `value` at the hierarchical `address`: into its slot, which the next scan samples an
    /// input from, and into the variables bound there.
    fn write_held_slot(&self, address: &IoAddress, value: Value) -> Result<(), RuntimeError> {
        let slot = hierarchical_slot(self.images.hierarchical_keys, address)?;
        let start = slot.start;
        let cells = self.images.hierarchical.get(slot).unwrap_or(&[]);
        let held: Vec<u8> = cells.iter().map(Cell::get).collect();
        let written = written_slot(&held, address, value)?;
        for binding in self.images.overlaps.bindings {
            if binding.hierarchical && binding.byte as usize == start {
                self.check_held(binding, &written)?;
            }
        }
        for (cell, byte) in cells.iter().zip(written) {
            cell.set(byte);
        }
        for binding in self.images.overlaps.bindings {
            if binding.hierarchical && binding.byte as usize == start {
                self.sample_held(binding, &written);
            }
        }
        Ok(())
    }

    /// A refusal must leave the image and every variable as the held statement found them.
    fn check_held(&self, binding: &Binding, bytes: &[u8]) -> Result<(), RuntimeError> {
        if binding.image != 2 {
            binding.check_declared(self, self.images.enum_values, bytes)?;
        }
        if binding.image == 1 {
            binding.check_finite(bytes)?;
        }
        Ok(())
    }

    /// Gives the variable of `binding` the value that the first bytes of `image` hold, as a scan's
    /// sample does.
    fn sample_held(&self, binding: &Binding, image: &[u8]) {
        let mut bytes = [0u8; 8];
        let count = binding.image_bytes().min(image.len());
        bytes[..count].copy_from_slice(&image[..count]);
        let (value, length) = binding.taken(bytes);
        // Every binding's variable lies in its area, which the program's admission checked.
        let offset = binding.offset as usize;
        let _ = abi_kernel::write_area(self.cx, binding.area, offset, &value[..length]);
    }

    /// What the next scan samples, including the bits beside a written bit of an overlay.
    fn held_bytes(&self, binding: &Binding) -> [u8; 8] {
        let start = binding.byte as usize;
        let mut bytes = [0; 8];
        let out = &mut bytes[..binding.image_bytes()];
        let cells = if binding.hierarchical {
            self.images.hierarchical
        } else if binding.image == 1 {
            self.images.inputs
        } else {
            self.read_area(binding.image, start, out);
            return bytes;
        };
        if let Some(held) = cells.get(start..start + out.len()) {
            for (byte, cell) in out.iter_mut().zip(held) {
                *byte = cell.get();
            }
        }
        bytes
    }

    /// A named write at a stop must reach both the held statement and the next input sample.
    fn publish_held(&self, place: Place, type_index: u32) -> Result<(), RuntimeError> {
        let Place::Area { area, offset } = place else {
            return Ok(());
        };
        let (size, bit) = bound_size(&self.image, type_index)?;
        let bytes = offset..offset.saturating_add(size);
        let bound = self
            .images
            .overlaps
            .bindings
            .iter()
            .filter(|binding| binding.image != 2 && binding.covered_by(area, &bytes));
        if bound.clone().any(|binding| binding.exceeds_millis(self)) {
            for binding in bound.filter(|binding| binding.codec == BIND_TIME_MILLIS) {
                self.sample_held(binding, &self.held_bytes(binding));
                let overlaps = self.images.overlaps;
                overlaps.take_back(&mut &*self.cx, binding);
            }
            return Err(RuntimeError::Overflow);
        }
        for binding in bound {
            let previous = if binding.width == 0 || bit.is_some() {
                self.held_bytes(binding)[0]
            } else {
                0
            };
            let (value, length) = binding.encoded(&&*self.cx, previous, bit)?;
            let start = binding.byte as usize;
            let cells = if binding.hierarchical {
                self.images.hierarchical
            } else {
                // Every binding's address lies in its image, as its variable lies in its area.
                let _ = abi_kernel::write_area(self.cx, binding.image, start, &value[..length]);
                if binding.image != 1 {
                    continue;
                }
                self.images.inputs
            };
            if let Some(held) = cells.get(start..start + length) {
                for (cell, byte) in held.iter().zip(value) {
                    cell.set(byte);
                }
            }
        }
        Ok(())
    }
}

impl ProgramMemory for Stop<'_> {
    fn image(&self) -> Image<'_> {
        self.image
    }

    fn read_area(&self, id: u8, offset: usize, out: &mut [u8]) -> bool {
        abi_kernel::read_area(self.cx, id, offset, out)
    }

    fn write_area(&mut self, id: u8, offset: usize, data: &[u8]) -> bool {
        self.write_held_area(id, offset, data)
    }

    fn frames(&self) -> Vec<StopFrame> {
        self.held_frames()
    }

    fn read_frame(&self, frame: usize, offset: usize, out: &mut [u8]) -> bool {
        self.read_held_frame(frame, offset, out)
    }

    fn write_frame(&mut self, frame: usize, offset: usize, data: &[u8]) -> bool {
        self.write_held_frame(frame, offset, data)
    }

    fn write_image(&mut self, address: &IoAddress, value: Value) -> Result<(), RuntimeError> {
        self.write_held_image(address, value)
    }

    fn hold_bound(&mut self, place: Place, type_index: u32) -> Result<(), RuntimeError> {
        self.publish_held(place, type_index)
    }
}

/// The held scan's memory through a shared reference to its stop (specification 44 §13.2): a hold
/// that lends the stop to the debugger's reads writes the debugger's writes through the same
/// reference, because the kernel's areas and frames are cells. Every such write is made on the scan
/// thread, which waits in the stop: a computer's request thread hands its write to the scan thread
/// and never touches the stop, and a device's loop serves its requests on the scan's own thread.
impl ProgramMemory for &Stop<'_> {
    fn image(&self) -> Image<'_> {
        self.image
    }

    fn read_area(&self, id: u8, offset: usize, out: &mut [u8]) -> bool {
        abi_kernel::read_area(self.cx, id, offset, out)
    }

    fn write_area(&mut self, id: u8, offset: usize, data: &[u8]) -> bool {
        self.write_held_area(id, offset, data)
    }

    fn frames(&self) -> Vec<StopFrame> {
        self.held_frames()
    }

    fn read_frame(&self, frame: usize, offset: usize, out: &mut [u8]) -> bool {
        self.read_held_frame(frame, offset, out)
    }

    fn write_frame(&mut self, frame: usize, offset: usize, data: &[u8]) -> bool {
        self.write_held_frame(frame, offset, data)
    }

    fn write_image(&mut self, address: &IoAddress, value: Value) -> Result<(), RuntimeError> {
        self.write_held_image(address, value)
    }

    fn hold_bound(&mut self, place: Place, type_index: u32) -> Result<(), RuntimeError> {
        self.publish_held(place, type_index)
    }
}

/// Sets the bit of every statement `wanted` takes, every bit when `every` is set, and clears the
/// rest; returns whether any bit is set.
pub(super) fn arm_bits(bits: &[Cell<u8>], every: bool, wanted: &dyn Fn(u32) -> bool) -> bool {
    let mut any = false;
    for (byte_index, byte) in bits.iter().enumerate() {
        let mut value = 0u8;
        for bit in 0..8u32 {
            let statement = u32::try_from(byte_index)
                .ok()
                .and_then(|index| index.checked_mul(8))
                .and_then(|base| base.checked_add(bit));
            if every || statement.is_some_and(wanted) {
                value |= 1 << bit;
            }
        }
        any |= value != 0;
        byte.set(value);
    }
    any
}

/// The kernel's sink for a call that a debugger may hold: it hands each stop to the scan's hooks,
/// shares what the call writes with the variables at the same addresses, and keeps the
/// error a hook ended the scan with, which the call reports in place of the module's fault.
pub(super) struct HeldScan<'h, 'i> {
    pub(super) hooks: &'h mut dyn ScanHooks,
    pub(super) image: Image<'i>,
    pub(super) bits: &'h [Cell<u8>],
    pub(super) images: HeldImages<'h>,
    pub(super) error: Option<RuntimeError>,
}

impl CallSink for HeldScan<'_, '_> {
    fn stop(&mut self, cx: &mut Cx, _stmt: u32) -> u32 {
        let mut stop = Stop::new(cx, self.image, self.bits, self.images);
        match self.hooks.on_stop(&mut stop) {
            Ok(()) => 0,
            Err(error) => {
                self.error = Some(error);
                FaultCode::ModuleInternal as u32
            }
        }
    }

    fn share(&mut self, mut cx: &Cx, area: u8, offset: u32, length: u32) {
        self.images.overlaps.written(&mut cx, area, offset, length);
    }
}
