//! The variables that a program binds to process-image addresses (specification 44 §5.6): how each
//! takes the value that its image holds, at a scan's sample and at a write of its address, and how
//! its value goes out to the image.

use alloc::vec::Vec;
use core::cell::Cell;
use core::ops::Range;

use smol_str::SmolStr;

use super::{slot, ModuleCode, NativeProgram};
use crate::error::RuntimeError;
use crate::io_address::{IoAddress, IoSize};
use crate::io_image::{
    hierarchical_slot, read_hierarchical, slot_address, write_flat_image, IoAddressKey,
    HIERARCHICAL_SLOT,
};
use crate::memory::IoArea;
use crate::native::image::BIND_TIME_MILLIS;
use crate::native::memory::ProgramMemory;
use crate::native::shared::{Overlaps, Storage};
use crate::value::Value;

/// A variable bound to a process image address.
#[derive(Clone, Copy)]
pub(in crate::native) struct Binding {
    /// 1 inputs, 2 outputs, 3 markers.
    pub(in crate::native) image: u8,
    /// 0 a bit, else a width in bytes.
    pub(in crate::native) width: u32,
    pub(in crate::native) byte: u32,
    pub(in crate::native) bit: u8,
    /// The bound leaf's area and offset: the variable's, plus the leaf's offset within it.
    pub(in crate::native) area: u8,
    pub(in crate::native) offset: u32,
    /// The codec: `BIND_RAW` or [`BIND_TIME_MILLIS`].
    pub(in crate::native) codec: u32,
    /// Whether the declaration gives the variable an initial value (specification 44 §7.7).
    pub(in crate::native) initial: bool,
    /// Whether the address is hierarchical: then `byte` is the binding's slot in the hierarchical
    /// image and `bit` is 0 (specification 44 §5.6).
    pub(in crate::native) hierarchical: bool,
    /// For a variable of an enumeration, its declared values: the first and the count in the
    /// program's `enum_values`, and the enumeration's name, a string offset; a value that is none
    /// of them is refused at the sample.
    pub(in crate::native) declared: Option<(u32, u32, u32)>,
    /// The bytes of the `REAL` (4) or `LREAL` (8) the binding binds, whose input bits the sample
    /// refuses when they are no finite number; 0 for every other type.
    pub(in crate::native) float: u8,
}

impl Binding {
    /// The sample and a held write both check the complete value, even for a write of one bit.
    pub(in crate::native) fn check_declared(
        &self,
        memory: &dyn ProgramMemory,
        enum_values: &[i64],
        bytes: &[u8],
    ) -> Result<(), RuntimeError> {
        let Some((first, count, name)) = self.declared else {
            return Ok(());
        };
        let width = self.image_bytes();
        let mut value = [0; 8];
        if let Some(held) = bytes.get(..width) {
            value[..width].copy_from_slice(held);
        }
        // The image holds the base's bits, signed or not, which the type table does not say.
        let unsigned = u64::from_le_bytes(value);
        let shift = 64 - width * 8;
        let signed = (unsigned.cast_signed() << shift) >> shift;
        let declared = enum_values
            .get(first as usize..(first + count) as usize)
            .unwrap_or(&[])
            .iter()
            .any(|value| *value == signed || *value == unsigned.cast_signed());
        if !declared {
            return Err(RuntimeError::IoDriver(SmolStr::new(alloc::format!(
                "process-image value {signed} is not declared by enum {}",
                memory.image().string(name).unwrap_or("")
            ))));
        }
        Ok(())
    }

    /// A task must never sample a non-finite floating-point input (specification 44 §5.6).
    pub(in crate::native) fn check_finite(&self, bytes: &[u8]) -> Result<(), RuntimeError> {
        match self.float {
            4 if bytes
                .first_chunk()
                .is_some_and(|bits| !f32::from_le_bytes(*bits).is_finite()) =>
            {
                Err(RuntimeError::IoDriver(SmolStr::new_static(
                    "typed REAL process-image value must be finite",
                )))
            }
            8 if bytes
                .first_chunk()
                .is_some_and(|bits| !f64::from_le_bytes(*bits).is_finite()) =>
            {
                Err(RuntimeError::IoDriver(SmolStr::new_static(
                    "typed LREAL process-image value must be finite",
                )))
            }
            _ => Ok(()),
        }
    }

    /// The bytes of the image that the variable's value takes.
    pub(in crate::native) fn image_bytes(&self) -> usize {
        match self.codec {
            BIND_TIME_MILLIS => 4,
            _ => (self.width as usize).clamp(1, 8),
        }
    }

    /// What the variable takes when its image's bytes are the first of `image`, and how many bytes
    /// of the variable that is: a bit, a `TIME` in nanoseconds from whole milliseconds, or the
    /// image's bytes.
    pub(in crate::native) fn taken(&self, image: [u8; 8]) -> ([u8; 8], usize) {
        if self.width == 0 {
            let [first, ..] = image;
            let bit = (first >> self.bit) & 1;
            ([bit, 0, 0, 0, 0, 0, 0, 0], 1)
        } else if self.codec == BIND_TIME_MILLIS {
            let [b0, b1, b2, b3, ..] = image;
            let millis = u32::from_le_bytes([b0, b1, b2, b3]);
            ((i64::from(millis) * 1_000_000).to_le_bytes(), 8)
        } else {
            (image, self.image_bytes())
        }
    }

    /// The bytes the variable gives its address. A bit of an overlay keeps its neighbours in
    /// the image, even when the program has written different values to them.
    pub(in crate::native) fn encoded(
        &self,
        storage: &(impl Storage + ?Sized),
        previous: u8,
        bit: Option<u8>,
    ) -> Result<([u8; 8], usize), RuntimeError> {
        let mut value = [0; 8];
        let length = if self.codec == BIND_TIME_MILLIS {
            8
        } else {
            self.image_bytes()
        };
        storage.read(self.area, self.offset as usize, &mut value[..length]);
        if self.width == 0 {
            let mask = 1u8 << self.bit;
            value[0] = if value[0] != 0 {
                previous | mask
            } else {
                previous & !mask
            };
        } else if let Some(bit) = bit {
            let mask = 1u8 << bit;
            value[0] = (previous & !mask) | (value[0] & mask);
            return Ok((value, 1));
        } else if self.codec == BIND_TIME_MILLIS {
            let millis = whole_millis(i64::from_le_bytes(value)).ok_or(RuntimeError::Overflow)?;
            value[..4].copy_from_slice(&millis.to_le_bytes());
        }
        Ok((value, self.image_bytes()))
    }
}

/// The bytes, or the bit, that a write at a flat process-image address reaches.
pub(in crate::native) struct FlatWrite {
    /// The image, as [`Binding::image`] numbers it.
    image: u8,
    pub(in crate::native) bytes: Range<usize>,
    bit: Option<u8>,
}

impl FlatWrite {
    /// The write at `address`; none for an address that reaches no byte.
    ///
    /// # Errors
    ///
    /// The error of an address that is no address of an image.
    pub(in crate::native) fn at(address: &IoAddress) -> Result<Option<Self>, RuntimeError> {
        let image = match address.area {
            IoArea::Input => 1,
            IoArea::Output => 2,
            IoArea::Memory => 3,
        };
        Ok(address.flat_byte_end()?.map(|end| Self {
            image,
            bytes: address.byte as usize..end as usize,
            bit: (address.size == IoSize::Bit).then_some(address.bit),
        }))
    }

    /// What the write gives the variable of `binding`, whose address's bytes `image` holds now: the
    /// bits that it wrote, from which byte of the image on and which of each byte.
    pub(in crate::native) fn given<'b>(
        &self,
        binding: &Binding,
        image: &'b [u8; 8],
    ) -> (u32, &'b [u8], u8) {
        let first = binding.byte as usize;
        let start = self.bytes.start.max(first);
        let end = self.bytes.end.min(first + binding.image_bytes());
        let bytes = image.get(start - first..end.saturating_sub(first));
        let mask = self.bit.map_or(u8::MAX, |bit| 1 << bit);
        (
            u32::try_from(start).unwrap_or(u32::MAX),
            bytes.unwrap_or(&[]),
            mask,
        )
    }

    /// Whether the variable of `binding` lies at a byte, or at the bit, that the write reached.
    pub(in crate::native) fn reaches(&self, binding: &Binding) -> bool {
        let start = binding.byte as usize;
        let end = start + (binding.width as usize).max(1);
        binding.image == self.image
            && !binding.hierarchical
            && start < self.bytes.end
            && self.bytes.start < end
            && (binding.width != 0 || self.bit.is_none_or(|bit| bit == binding.bit))
    }
}

/// What a write at an address of a held scan reaches beside the areas that the module uses: the
/// bound variables, the input image that the drivers fill, which the next scan samples, and the
/// hierarchical image. The hold writes through a shared reference, so the images are cells.
#[derive(Clone, Copy)]
pub(in crate::native) struct HeldImages<'s> {
    pub(in crate::native) overlaps: Overlaps<'s>,
    pub(in crate::native) enum_values: &'s [i64],
    pub(in crate::native) inputs: &'s [Cell<u8>],
    pub(in crate::native) hierarchical: &'s [Cell<u8>],
    pub(in crate::native) hierarchical_keys: &'s [(IoAddressKey, usize)],
}

/// The whole milliseconds, truncated toward zero, that an address bound in milliseconds holds for
/// a `TIME` of `nanos` nanoseconds: `None` for a negative one or one past `u32::MAX` milliseconds.
pub(in crate::native) fn whole_millis(nanos: i64) -> Option<u32> {
    u64::try_from(nanos)
        .ok()
        .and_then(|nanos| u32::try_from(nanos / 1_000_000).ok())
}

/// The bytes of the slot of the hierarchical `address`, which holds `slot`, once `value` is written
/// there.
///
/// # Errors
///
/// The error of a value of another size than the address's.
pub(in crate::native) fn written_slot(
    slot: &[u8],
    address: &IoAddress,
    value: Value,
) -> Result<[u8; HIERARCHICAL_SLOT], RuntimeError> {
    let mut bytes: Vec<u8> = slot.to_vec();
    write_flat_image(&mut bytes, &slot_address(address), value)?;
    let mut written = [0; HIERARCHICAL_SLOT];
    written.copy_from_slice(&bytes[..HIERARCHICAL_SLOT]);
    Ok(written)
}

impl<C: ModuleCode> NativeProgram<'_, C> {
    /// Copies the image of `binding` in to its variable.
    pub(super) fn sample_binding(&mut self, binding: Binding) {
        let Some(area) = slot(binding.area) else {
            return;
        };
        let mut image = [0u8; 8];
        self.image_read(&binding, &mut image[..binding.image_bytes()]);
        let (value, length) = binding.taken(image);
        self.areas[area].write(binding.offset as usize, &value[..length]);
    }

    /// Carries a write at the flat output or marker `address`, which its image already holds, into
    /// the program: an output's bytes into the output area, and what it wrote into every variable
    /// bound there, which keeps its other bits. The program and the runtime's links then read the
    /// written value, and each scan's publication carries it on, an output's to the drivers, until
    /// the program writes the variable itself (specification 44 §13.3).
    pub(in crate::native) fn take_write(
        &mut self,
        address: &IoAddress,
    ) -> Result<(), RuntimeError> {
        let Some(write) = FlatWrite::at(address)? else {
            return Ok(());
        };
        let length = self.outputs.len().min(self.areas[1].len);
        if address.area == IoArea::Output && write.bytes.start < length {
            let start = write.bytes.start;
            self.areas[1].write(start, &self.outputs[start..write.bytes.end.min(length)]);
        }
        for index in 0..self.bindings.len() {
            let binding = self.bindings[index];
            if write.reaches(&binding) {
                let mut image = [0; 8];
                self.image_read(&binding, &mut image[..binding.image_bytes()]);
                let (start, bytes, mask) = write.given(&binding, &image);
                binding.take_bits(&mut self.areas, start, bytes, mask);
            }
        }
        Ok(())
    }

    /// Copies the bytes of the flat output `binding` from the output area into the output image,
    /// where the drivers take them: the byte of a bit, else the binding's bytes. Bytes past the
    /// program's outputs are left as they are.
    pub(in crate::native) fn output_binding_to_image(&mut self, binding: &Binding) {
        let start = binding.byte as usize;
        let end = start + (binding.width as usize).max(1);
        if end <= self.outputs.len().min(self.areas[1].len) {
            self.areas[1].read(start, &mut self.outputs[start..end]);
        }
    }

    /// Reads `out.len()` bytes of the image of `binding` from its byte: its process image, or its
    /// slot of the hierarchical image.
    fn image_read(&self, binding: &Binding, out: &mut [u8]) {
        let start = binding.byte as usize;
        if binding.hierarchical {
            if let Some(bytes) = self.hierarchical.get(start..start + out.len()) {
                out.copy_from_slice(bytes);
            }
        } else {
            self.areas[usize::from(binding.image - 1)].read(start, out);
        }
    }

    /// Writes `data` into the image of `binding` from its byte: its process image, or its slot of
    /// the hierarchical image.
    fn image_write(&mut self, binding: &Binding, data: &[u8]) {
        let start = binding.byte as usize;
        if binding.hierarchical {
            if let Some(bytes) = self.hierarchical.get_mut(start..start + data.len()) {
                bytes.copy_from_slice(data);
            }
        } else {
            self.areas[usize::from(binding.image - 1)].write(start, data);
        }
    }

    /// Reads `out.len()` bytes of the image of `binding` where its next sample reads them: the
    /// input image the drivers fill for a flat input address, else as [`Self::image_read`] does.
    pub(in crate::native) fn sampled_read(&self, binding: &Binding, out: &mut [u8]) {
        if binding.image == 1 && !binding.hierarchical {
            let start = binding.byte as usize;
            if let Some(bytes) = self.inputs.get(start..start + out.len()) {
                out.copy_from_slice(bytes);
            }
        } else {
            self.image_read(binding, out);
        }
    }

    /// Writes `data` into the image of `binding` where its next sample reads it: the input image
    /// the drivers fill for a flat input address, else as [`Self::image_write`] does.
    fn sampled_write(&mut self, binding: &Binding, data: &[u8]) {
        if binding.image == 1 && !binding.hierarchical {
            let start = binding.byte as usize;
            if let Some(bytes) = self.inputs.get_mut(start..start + data.len()) {
                bytes.copy_from_slice(data);
            }
        } else {
            self.image_write(binding, data);
        }
    }

    /// Copies the bound variable of `binding` out to its image, where the next sample reads it: its
    /// output or marker image after the tasks ran, and its input or marker image when a write or a
    /// force of it is held there ([`Self::hold_bound`]).
    ///
    /// # Errors
    ///
    /// [`RuntimeError::Overflow`] for a `TIME` that whole unsigned 32-bit milliseconds cannot
    /// hold; the image keeps its bytes.
    pub(in crate::native) fn publish_binding(
        &mut self,
        binding: Binding,
        bit: Option<u8>,
    ) -> Result<(), RuntimeError> {
        let mut byte = [0u8];
        if binding.width == 0 || bit.is_some() {
            self.sampled_read(&binding, &mut byte);
        }
        let (bytes, length) = binding.encoded(&self.areas, byte[0], bit)?;
        self.sampled_write(&binding, &bytes[..length]);
        Ok(())
    }

    /// Publishes the variables located at `%M` into the marker image, so that the first scan's
    /// sample finds their starting or retained values there (specification 11 §6.7). Every other
    /// byte of the image keeps its value.
    pub(in crate::native) fn publish_markers(&mut self) -> Result<(), RuntimeError> {
        for index in 0..self.bindings.len() {
            let binding = self.bindings[index];
            if binding.image == 3 {
                self.publish_binding(binding, None)?;
            }
        }
        Ok(())
    }

    /// Gives each hierarchical address the value of its variable, which the last scan sampled there or
    /// published: for a replay, whose trace holds the variables alone (specification 48 RU-60). A `TIME`
    /// that its address cannot hold leaves it as it was, which the scan's publication refuses.
    pub fn publish_hierarchical(&mut self) {
        for index in 0..self.bindings.len() {
            let binding = self.bindings[index];
            if binding.hierarchical {
                let _ = self.publish_binding(binding, None);
            }
        }
    }

    /// The value at the hierarchical address `address`, as its variable was last sampled from or
    /// published to it.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::InvalidIoAddress`] for an address no variable binds.
    pub(crate) fn read_hierarchical(&self, address: &IoAddress) -> Result<Value, RuntimeError> {
        read_hierarchical(&self.hierarchical, &self.hierarchical_keys, address)
    }

    /// Writes `value` at the hierarchical address `address`: an input's is sampled into its variable
    /// by the next scan, an output's or a marker's is the variable's at once ([`Self::take_write`]).
    ///
    /// # Errors
    ///
    /// [`RuntimeError::InvalidIoAddress`] for an address no variable binds, and the error of a
    /// value of another size than the address's.
    pub(crate) fn write_hierarchical(
        &mut self,
        address: &IoAddress,
        value: Value,
    ) -> Result<(), RuntimeError> {
        let slot = hierarchical_slot(&self.hierarchical_keys, address)?;
        let start = slot.start;
        let written = written_slot(&self.hierarchical[slot.clone()], address, value)?;
        self.hierarchical[slot].copy_from_slice(&written);
        for index in 0..self.bindings.len() {
            let binding = self.bindings[index];
            if binding.hierarchical && binding.image != 1 && binding.byte as usize == start {
                self.sample_binding(binding);
            }
        }
        Ok(())
    }
}
