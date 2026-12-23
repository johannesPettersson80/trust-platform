//! The outputs of a driver whose link the program switched off (specification 42, §4 item 6). It is
//! not written, so its device holds what the driver took last, and a stop or a fault gives it that
//! again with the safe values over it: what the program set meanwhile never reaches the device.

use super::IoDriverEntry;
use crate::error::RuntimeError;
use crate::io::IoAddress;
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

    /// The image that the driver gets, as long as the one of `length` bytes that the others get; an
    /// output that the driver never took is 0.
    pub(super) fn image(&self, length: usize) -> Vec<u8> {
        let mut image = self.own.clone();
        image.resize(length.saturating_sub(self.mapped.len()), 0);
        image.extend_from_slice(&self.mapped);
        image
    }
}

/// Keeps `last`, the outputs that the drivers took last, for each driver that was switched off since,
/// and forgets those of each driver that is on.
pub(in crate::runtime) fn keep_outputs(
    drivers: &mut [IoDriverEntry],
    last: impl Fn() -> KeptOutputs,
) {
    for entry in drivers {
        if entry.enabled {
            entry.kept = None;
        } else if entry.kept.is_none() {
            entry.kept = Some(last());
        }
    }
}
