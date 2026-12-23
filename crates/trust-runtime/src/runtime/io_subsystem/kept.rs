//! The outputs of a driver whose link the program switched off (specification 42, §4 item 6). It is
//! not written, so its device holds what the driver took last, and a stop or a fault gives it that
//! again with the safe values over it: what the program set meanwhile never reaches the device. So
//! it stays until a whole cycle's outputs have gone to the driver again, for a cycle that fails right
//! after the link was switched on too.

use std::collections::TryReserveError;

use super::IoDriverEntry;
use crate::error::RuntimeError;
use crate::io::{ImageBit, IoAddress};
use crate::value::Value;

/// The outputs that a driver took last.
#[derive(Debug, Clone, Default)]
pub(in crate::runtime) struct KeptOutputs {
    /// The program's own output image.
    pub(in crate::runtime) own: Vec<u8>,
    /// The storage of the MQTT mappings after it (specification 32 §5).
    pub(in crate::runtime) mapped: Vec<u8>,
}

impl KeptOutputs {
    /// Writes the values `safe` of `[[io.safe_state]]` over them.
    ///
    /// # Errors
    ///
    /// The error of the first value that its address does not take.
    pub(super) fn take(&mut self, safe: &[(IoAddress, Value)]) -> Result<(), RuntimeError> {
        safe.iter().try_for_each(|(address, value)| {
            trust_runtime_core::io_image::write_flat_image(&mut self.own, address, value.clone())
        })
    }

    /// Fills `image` with the image that the driver gets, as long as the one of `length` bytes that
    /// the others get, with `identify`'s bit set when there is one; an output that the driver never
    /// took is 0.
    pub(super) fn fill(&self, image: &mut Vec<u8>, length: usize, identify: Option<ImageBit>) {
        image.clear();
        image.extend_from_slice(&self.own);
        image.resize(length.saturating_sub(self.mapped.len()), 0);
        if let Some(bit) = identify {
            bit.set_bit(image);
        }
        image.extend_from_slice(&self.mapped);
    }

    /// Room for an own image of `own` bytes and mappings of `mapped` bytes.
    fn reserve(&mut self, own: usize, mapped: usize) -> Result<(), TryReserveError> {
        reserve(&mut self.own, own)?;
        reserve(&mut self.mapped, mapped)
    }
}

/// Gives `image` room for `length` bytes, its own length unchanged.
pub(in crate::runtime) fn reserve(
    image: &mut Vec<u8>,
    length: usize,
) -> Result<(), TryReserveError> {
    image.try_reserve_exact(length.saturating_sub(image.len()))
}

impl IoDriverEntry {
    /// Gives the outputs that the driver keeps while its link is off room for an own image of `own`
    /// bytes and mappings of `mapped` bytes, so that neither the switch nor a stop or a fault needs
    /// memory (specification 34 STATE-02).
    pub(in crate::runtime) fn reserve_kept(
        &mut self,
        own: usize,
        mapped: usize,
    ) -> Result<(), TryReserveError> {
        self.kept
            .as_mut()
            .unwrap_or(&mut self.room)
            .reserve(own, mapped)
    }
}

/// Keeps `own` and `mapped`, the outputs of the last cycle that wrote its drivers, for each driver of
/// `drivers` whose link was switched off since.
pub(in crate::runtime) fn keep_outputs(drivers: &mut [IoDriverEntry], own: &[u8], mapped: &[u8]) {
    let switched_off = |entry: &&mut IoDriverEntry| !entry.enabled && entry.kept.is_none();
    for entry in drivers.iter_mut().filter(switched_off) {
        let mut kept = std::mem::take(&mut entry.room);
        kept.own.clear();
        kept.own.extend_from_slice(own);
        kept.mapped.clear();
        kept.mapped.extend_from_slice(mapped);
        entry.kept = Some(kept);
    }
}

/// Every driver of `drivers` whose link is on has taken the outputs of a whole cycle: what it kept
/// before counts no more.
pub(in crate::runtime) fn all_took(drivers: &mut [IoDriverEntry]) {
    for entry in drivers.iter_mut().filter(|entry| entry.enabled) {
        if let Some(kept) = entry.kept.take() {
            entry.room = kept;
        }
    }
}
