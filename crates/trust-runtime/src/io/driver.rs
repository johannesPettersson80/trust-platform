/// I/O driver interface for process image exchange.
pub trait IoDriver: Send {
    /// Read hardware or simulated inputs into the input image.
    fn read_inputs(&mut self, inputs: &mut [u8]) -> Result<(), RuntimeError>;

    /// Samples a driver with the PLC time of this input boundary (§6.5).
    /// Untimed probes use [`Self::read_inputs`] and never advance the clock.
    fn read_inputs_at(
        &mut self,
        inputs: &mut [u8],
        _now: crate::value::Duration,
    ) -> Result<(), RuntimeError> {
        self.read_inputs(inputs)
    }

    /// Write the output image to hardware or a simulator.
    fn write_outputs(&mut self, outputs: &[u8]) -> Result<(), RuntimeError>;

    /// Drives `outputs`, the safe output image of a stop or a fault, with all of it handed over
    /// now, so that the safe state is confirmed only when it all went out (specification 11,
    /// safe-state handoff confirmation). Defaults to `write_outputs`; a driver that sends its
    /// outputs at periods of its own overrides it, as the CAN driver sends a frame of every
    /// transmit at once (§6.5).
    fn write_safe_outputs(&mut self, outputs: &[u8]) -> Result<(), RuntimeError> {
        self.write_outputs(outputs)
    }

    /// Takes a turn while the safe state of a stop or a fault is in force and no scan runs: the
    /// waits of the stopped and the faulted resource hand the driver `outputs`, the image it got
    /// last, at each of their passes, so that a driver that sends its outputs at periods keeps
    /// sending the safe values at them (specification 11 §6.5). A failure is the driver's health
    /// alone; the resource's state stays. The default does nothing, as an output that keeps its
    /// value by itself needs no turn.
    fn hold_safe_outputs(&mut self, outputs: &[u8]) {
        let _ = outputs;
    }

    /// True only for an in-process simulator with no physical I/O side effects.
    fn is_simulated(&self) -> bool { false }

    /// Report the current driver health.
    fn health(&self) -> IoDriverHealth {
        IoDriverHealth::Ok
    }

    /// Report the output-path health that a safe-state handoff depends on (specification 11,
    /// safe-state handoff confirmation). Defaults to `health()`; a driver overrides it only when
    /// its reported health includes conditions that concern received data alone.
    fn output_health(&self) -> IoDriverHealth {
        self.health()
    }

    /// Whether the driver has nothing to read or write, so that it has not asked its device and its
    /// health says nothing about it (specification 11, fleet topology).
    fn is_idle(&self) -> bool {
        false
    }

    /// The bytes of the input image it fills, from its own configuration, so a value located
    /// there turns stale while its link exchanges no data (specification 42, §5 item 4); `0..
    /// usize::MAX` for a driver that fills the image from its start. None marks nothing.
    fn input_bytes(&self) -> Vec<std::ops::Range<usize>> {
        Vec::new()
    }

    /// The bytes of the input image it fills while the output image the drivers get is
    /// `outputs` bytes long, which the runtime asks for the stale values and the overlap of
    /// composed drivers (specification 42, §5 item 4; specification 11 §6.5): its
    /// `input_bytes`, unless what it fills follows the output image, as the loopback driver's
    /// copy of it does.
    fn input_bytes_with_outputs(&self, _outputs: usize) -> Vec<std::ops::Range<usize>> {
        self.input_bytes()
    }

    /// Whether it exchanges variables by MQTT mappings, whose storage lies past the program's own
    /// process image (specification 32 §5). Such a driver gets the images with that storage after
    /// them; every other driver gets the program's own images alone.
    fn exchanges_mappings(&self) -> bool {
        false
    }

    /// The protocol's own state in words, beside the health (specification 42, §4 item 9).
    fn detail(&self) -> Option<SmolStr> {
        None
    }
}

// Driver health is shared runtime code (spec 34 ARCH-11); `status` and `health` report it.
pub use trust_runtime_services::status::{IoDriverHealth, IoDriverStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IoDriverErrorPolicy {
    Fault,
    Warn,
    Ignore,
}

impl IoDriverErrorPolicy {
    pub fn parse(value: &str) -> Result<Self, RuntimeError> {
        let value = value.trim().to_ascii_lowercase();
        match value.as_str() {
            "fault" => Ok(Self::Fault),
            "warn" | "warning" => Ok(Self::Warn),
            "ignore" => Ok(Self::Ignore),
            _ => Err(RuntimeError::InvalidConfig(
                format!("invalid io.on_error '{value}' (expected fault/warn/ignore)").into(),
            )),
        }
    }
}

/// Default simulated I/O driver (no-op).
#[derive(Debug, Default)]
pub struct SimulatedIoDriver;

impl IoDriver for SimulatedIoDriver {
    fn is_simulated(&self) -> bool { true }
    fn read_inputs(&mut self, _inputs: &mut [u8]) -> Result<(), RuntimeError> {
        Ok(())
    }

    fn write_outputs(&mut self, _outputs: &[u8]) -> Result<(), RuntimeError> {
        Ok(())
    }
}

/// Byte ranges sorted, with overlapping and touching ones joined (specification 42, §5 item 4).
pub(crate) fn joined_bytes(mut ranges: Vec<std::ops::Range<usize>>) -> Vec<std::ops::Range<usize>> {
    ranges.retain(|range| range.start < range.end);
    ranges.sort_by_key(|range| range.start);
    let mut joined: Vec<std::ops::Range<usize>> = Vec::with_capacity(ranges.len());
    for range in ranges {
        match joined.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => joined.push(range),
        }
    }
    joined
}

/// How severe a health is: healthy, degraded, faulted.
pub(crate) fn health_severity(health: &IoDriverHealth) -> u8 {
    match health {
        IoDriverHealth::Ok => 0,
        IoDriverHealth::Degraded { .. } => 1,
        IoDriverHealth::Faulted { .. } => 2,
    }
}
