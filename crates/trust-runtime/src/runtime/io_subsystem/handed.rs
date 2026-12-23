//! The output images that the drivers are handed outside a cycle's own write: the safe state of a stop
//! or a fault, its turns while it is in force, and an edge of identify's blink (specification 11, §6.5
//! and "Identify"). A driver that keeps the outputs that it took last gets those in their place
//! (specification 42, §4 item 6).

use super::{ImageLen, IoDriverEntry};
use crate::error::RuntimeError;
use crate::io::{ImageBit, IoAddress, IoDriver, IoDriverHealth};
use crate::value::Value;

/// An output image that every driver is handed outside a cycle's own write: the bytes, of which the
/// first `own` are the program's, and the memory for the image of a driver that keeps its own.
pub(in crate::runtime) struct Handed<'a> {
    pub(in crate::runtime) outputs: &'a [u8],
    pub(in crate::runtime) own: usize,
    pub(in crate::runtime) kept: &'a mut Vec<u8>,
}

/// Drives every driver's outputs from the safe output image `handed`, attempting all of them and
/// reporting the first failure. A driver that keeps the outputs that it took last, as one does whose
/// link the program switched off, gets those with the values `safe` of the safe state over them
/// (specification 42, §4 item 6). Each driver hands all of it over at once (specification 11,
/// safe-state handoff confirmation).
pub(in crate::runtime) fn write_safe_outputs(
    drivers: &mut [IoDriverEntry],
    handed: Handed<'_>,
    safe: &[(IoAddress, Value)],
) -> Result<(), RuntimeError> {
    let kept = drivers
        .iter_mut()
        .filter_map(|entry| entry.kept.as_mut())
        .try_for_each(|kept| kept.take(safe));
    let write = |driver: &mut dyn IoDriver, outputs: &[u8]| driver.write_safe_outputs(outputs);
    write_every_driver(drivers.iter_mut(), handed, None, "safe-state output", write).and(kept)
}

/// Hands every driver whose link is not switched off the image `handed`, in which identify's `bit`
/// is set when there is one, by its plain write, as identify does at an edge of its blink while no
/// scan runs (specification 11, "Identify"), attempting all of them and reporting the first failure:
/// the blink is no safe state, so a CAN transmit goes out when it is due.
pub(in crate::runtime) fn republish_outputs(
    drivers: &mut [IoDriverEntry],
    handed: Handed<'_>,
    bit: Option<ImageBit>,
) -> Result<(), RuntimeError> {
    let write = |driver: &mut dyn IoDriver, outputs: &[u8]| driver.write_outputs(outputs);
    let drivers = drivers.iter_mut().filter(|entry| entry.enabled);
    write_every_driver(drivers, handed, bit, "output", write)
}

/// Hands every driver of `drivers` the outputs it keeps, with identify's `bit` set when there is one,
/// or else the image `handed`, by `write`, attempting all of them, and reports the first failure,
/// named by `what` the outputs are: a failed write, or an output path that is not healthy after it.
fn write_every_driver<'d>(
    drivers: impl Iterator<Item = &'d mut IoDriverEntry>,
    handed: Handed<'_>,
    bit: Option<ImageBit>,
    what: &str,
    write: impl Fn(&mut dyn IoDriver, &[u8]) -> Result<(), RuntimeError>,
) -> Result<(), RuntimeError> {
    let Handed { outputs, own, kept } = handed;
    let whole = outputs.len();
    let mut first_failure = None;
    for entry in drivers {
        let reach = entry.reach(ImageLen { own, whole });
        let outputs = entry.outputs_of(outputs, bit, kept);
        let failure = match write(entry.driver.as_mut(), &outputs[..reach]) {
            Err(error) => Some(RuntimeError::IoDriver(
                format!("{what} write failed for driver '{}': {error}", entry.name).into(),
            )),
            Ok(()) => match entry.driver.output_health() {
                IoDriverHealth::Ok => None,
                IoDriverHealth::Degraded { error } | IoDriverHealth::Faulted { error } => {
                    Some(RuntimeError::IoDriver(
                        format!("{what} unconfirmed for driver '{}': {error}", entry.name).into(),
                    ))
                }
            },
        };
        if first_failure.is_none() {
            first_failure = failure;
        }
    }
    match first_failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// Gives every driver its turn to hold the image `handed`, which the drivers got last, or the outputs
/// that it keeps, while the safe state of a stop or a fault is in force and no scan runs
/// (specification 11 §6.5); a failure is the driver's health. A driver whose link the program switched
/// off gets no turn, as it gets no scan's write (specification 42, §4 item 6).
pub(in crate::runtime) fn hold_safe_outputs(drivers: &mut [IoDriverEntry], handed: Handed<'_>) {
    let Handed { outputs, own, kept } = handed;
    let whole = outputs.len();
    for entry in drivers.iter_mut().filter(|entry| entry.enabled) {
        let reach = entry.reach(ImageLen { own, whole });
        let outputs = entry.outputs_of(outputs, None, kept);
        entry.driver.hold_safe_outputs(&outputs[..reach]);
    }
}

impl IoDriverEntry {
    /// The outputs that the driver is handed: those that it keeps, in `kept`, as long as `outputs` and
    /// with identify's `bit` set when there is one, or else `outputs`.
    fn outputs_of<'o>(
        &self,
        outputs: &'o [u8],
        bit: Option<ImageBit>,
        kept: &'o mut Vec<u8>,
    ) -> &'o [u8] {
        match &self.kept {
            Some(own) => {
                own.fill(kept, outputs.len(), bit);
                kept
            }
            None => outputs,
        }
    }
}
