//! Loopback I/O driver for development.

use super::sampled::{fill_bits, Sampling};
use crate::error::RuntimeError;
use crate::io::IoDriver;
use crate::value::Duration;

#[derive(Debug)]
pub struct LoopbackIoDriver {
    last_outputs: Vec<u8>,
    held: Vec<u8>,
    bits: usize,
    hold_ns: Option<u64>,
    sampling: Sampling,
}

impl Default for LoopbackIoDriver {
    fn default() -> Self {
        Self::new(usize::MAX, None)
    }
}

impl LoopbackIoDriver {
    pub(super) fn new(bits: usize, hold_ns: Option<u64>) -> Self {
        Self {
            last_outputs: Vec::new(),
            held: Vec::new(),
            bits,
            hold_ns,
            sampling: Sampling::default(),
        }
    }
}

impl IoDriver for LoopbackIoDriver {
    fn is_simulated(&self) -> bool {
        true
    }
    fn read_inputs(&mut self, inputs: &mut [u8]) -> Result<(), RuntimeError> {
        let output = if self.hold_ns.is_some() {
            &self.held
        } else {
            &self.last_outputs
        };
        let len = inputs.len().min(output.len());
        fill_bits(&mut inputs[..len], self.bits, |i| output[i]);
        Ok(())
    }

    fn read_inputs_at(&mut self, inputs: &mut [u8], now: Duration) -> Result<(), RuntimeError> {
        if let Some(period) = self.hold_ns
            && self.sampling.advance(now, period)
        {
            self.held.clone_from(&self.last_outputs);
        }
        self.read_inputs(inputs)
    }

    fn write_outputs(&mut self, outputs: &[u8]) -> Result<(), RuntimeError> {
        self.last_outputs.clear();
        let len = outputs.len().min(self.bits.div_ceil(8));
        self.last_outputs.extend_from_slice(&outputs[..len]);
        Ok(())
    }

    fn write_safe_outputs(&mut self, outputs: &[u8]) -> Result<(), RuntimeError> {
        self.write_outputs(outputs)?;
        if self.hold_ns.is_some() {
            self.held.clone_from(&self.last_outputs);
        }
        Ok(())
    }

    /// The input image from its start as far as the output image reaches, which it copies over
    /// the inputs (specification 42, §5 item 4); nothing without an output image.
    fn input_bytes_with_outputs(&self, outputs: usize) -> Vec<std::ops::Range<usize>> {
        crate::io::declared_inputs::loopback(outputs.min(self.bits.div_ceil(8)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loopback_declares_the_input_bytes_its_copy_of_the_outputs_reaches() {
        // Specification 42, §5 item 4: the loopback driver copies the last output image over the
        // input image from its first byte, as far as both reach, so with a 1-byte output image
        // it fills input byte 0 of 3 and declares 0..1, and with no output image nothing. Catches
        // a loopback that declares nothing, which neither a stale value nor an overlap warning
        // would name, and one that declares input bytes its copy never reaches.
        let mut loopback = LoopbackIoDriver::default();
        loopback.write_outputs(&[0xA5]).unwrap();
        let mut inputs = [0u8; 3];
        loopback.read_inputs(&mut inputs).unwrap();
        assert_eq!(inputs, [0xA5, 0, 0], "the copy reaches byte 0 alone");
        assert_eq!(loopback.input_bytes_with_outputs(1), vec![0..1]);
        assert_eq!(
            loopback.input_bytes_with_outputs(0),
            Vec::<std::ops::Range<usize>>::new()
        );
    }
}
