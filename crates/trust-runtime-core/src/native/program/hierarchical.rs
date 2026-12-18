//! The hierarchical image (IEC §6.5.5.2; specification 44 §5.6): a slot of [`HIERARCHICAL_SLOT`]
//! bytes for each binding at a hierarchical address, which no driver fills and which Live Values
//! and a test write and read by address. The program keeps each address as a key in its run, the
//! address's path in one span of its path table (specification 34 MEM-15, stage 1).

use alloc::vec;

use smol_str::SmolStr;

use super::{ModuleCode, NativeProgram, HIERARCHICAL_SLOT};
use crate::error::RuntimeError;
use crate::io_address::{IoAddress, IoSize};
use crate::io_image::{read_flat_image, write_flat_image};
use crate::memory::IoArea;
use crate::value::Value;

/// A hierarchical address that a variable binds, as the program keeps it; its slot in the
/// hierarchical image is its position among the program's keys times [`HIERARCHICAL_SLOT`].
#[derive(Clone, Copy)]
pub(in crate::native) struct HierarchicalKey {
    pub(in crate::native) area: IoArea,
    pub(in crate::native) size: IoSize,
    pub(in crate::native) bit: u8,
    /// The address's path: its first component in the program's path table, and their count.
    pub(in crate::native) path: (u32, u32),
}

/// A hierarchical address as two of them compare: its area, size, bit and path.
#[derive(PartialEq)]
pub(super) struct Hierarchical<'p> {
    area: IoArea,
    size: IoSize,
    bit: u8,
    path: &'p [u32],
}

impl HierarchicalKey {
    /// The key's address, its path in `paths`, the path table of the key's program.
    pub(super) fn address<'p>(&self, paths: &'p [u32]) -> Hierarchical<'p> {
        let (first, count) = (self.path.0 as usize, self.path.1 as usize);
        Hierarchical {
            area: self.area,
            size: self.size,
            bit: self.bit,
            path: paths.get(first..first.saturating_add(count)).unwrap_or(&[]),
        }
    }
}

impl<'p> From<&'p IoAddress> for Hierarchical<'p> {
    fn from(address: &'p IoAddress) -> Self {
        Self {
            area: address.area,
            size: address.size,
            bit: address.bit,
            path: &address.path,
        }
    }
}

/// The address of the value of hierarchical `address` in its slot: its first byte, a bit at bit 0.
fn slot_address(address: &IoAddress) -> IoAddress {
    IoAddress {
        area: address.area,
        size: address.size,
        byte: 0,
        bit: 0,
        path: vec![0],
        wildcard: false,
    }
}

impl<C: ModuleCode> NativeProgram<'_, C> {
    /// The slot in the hierarchical image of the hierarchical address `address`, which a variable
    /// binds (IEC §6.5.5.2; specification 44 §5.6).
    fn hierarchical_slot(&self, address: &IoAddress) -> Result<usize, RuntimeError> {
        let wanted = Hierarchical::from(address);
        self.hierarchical_keys
            .iter()
            .position(|key| key.address(&self.hierarchical_paths) == wanted)
            .map(|position| position * HIERARCHICAL_SLOT)
            .ok_or_else(|| {
                RuntimeError::InvalidIoAddress(SmolStr::new(alloc::format!(
                    "no variable is bound at the hierarchical address {:?}",
                    address.path
                )))
            })
    }

    /// The value at the hierarchical address `address`, as its variable was last sampled from or
    /// published to it.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::InvalidIoAddress`] for an address no variable binds.
    pub(crate) fn read_hierarchical(&self, address: &IoAddress) -> Result<Value, RuntimeError> {
        let slot = self.hierarchical_slot(address)?;
        let bytes = &self.hierarchical[slot..slot + HIERARCHICAL_SLOT];
        read_flat_image(bytes, &slot_address(address))
    }

    /// Writes `value` at the hierarchical address `address`, which the next scan samples into its
    /// variable.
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
        let slot = self.hierarchical_slot(address)?;
        let mut bytes = self.hierarchical[slot..slot + HIERARCHICAL_SLOT].to_vec();
        write_flat_image(&mut bytes, &slot_address(address), value)?;
        self.hierarchical[slot..slot + HIERARCHICAL_SLOT]
            .copy_from_slice(&bytes[..HIERARCHICAL_SLOT]);
        Ok(())
    }
}
