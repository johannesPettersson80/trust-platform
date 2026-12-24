//! PLC-time sampling for simulated and loopback I/O (specification 11 §6.5).

use std::ops::Range;

use super::{IoDriver, LoopbackIoDriver, SimulatedIoDriver};
use crate::error::RuntimeError;
use crate::value::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Static,
    Counter,
    Random,
    Mirror,
    HoldLast,
}

#[derive(Clone, Copy)]
struct Settings {
    mode: Mode,
    input_bits: usize,
    output_bits: usize,
    period_ns: u64,
}

pub(crate) const MAX_BITS: i64 = 4096;
pub(crate) const DEFAULT_PERIOD_MS: i64 = 10;
pub(crate) const MAX_PERIOD_MS: i64 = 60_000;

fn choices(loopback: bool) -> &'static [(&'static str, Mode)] {
    if loopback {
        &[("mirror", Mode::Mirror), ("hold_last", Mode::HoldLast)]
    } else {
        &[
            ("static", Mode::Static),
            ("counter", Mode::Counter),
            ("random", Mode::Random),
        ]
    }
}

pub(crate) fn modes(loopback: bool) -> Vec<&'static str> {
    choices(loopback).iter().map(|(name, _)| *name).collect()
}

type Refusal = (&'static str, String);

/// The form lists all invalid fields. Startup reports the first of the same errors.
pub(crate) fn refusals(table: &toml::Table, loopback: bool) -> Vec<Refusal> {
    Settings::checked(table, loopback).err().unwrap_or_default()
}

impl Settings {
    fn parse(value: &toml::Value, loopback: bool) -> Result<Self, RuntimeError> {
        let table = value
            .as_table()
            .ok_or_else(|| RuntimeError::InvalidConfig("io.params must be a table".into()))?;
        super::param_keys::only(
            table,
            &["input_count", "output_count", "scan_period_ms", "mode"],
            "",
            if loopback { "loopback" } else { "simulated" },
        )?;
        Self::checked(table, loopback).map_err(|errors| {
            let (field, message) = &errors[0];
            RuntimeError::InvalidConfig(format!("io.params.{field}: {message}").into())
        })
    }

    fn checked(table: &toml::Table, loopback: bool) -> Result<Self, Vec<Refusal>> {
        let mut errors = Vec::new();
        let mut number = |name: &'static str, min: i64, max: i64| {
            let value = table.get(name)?;
            match value.as_integer() {
                Some(n) if (min..=max).contains(&n) => return Some(n),
                Some(_) => errors.push((name, format!("Enter a value from {min} to {max}."))),
                None => errors.push((name, "Enter a whole number.".to_owned())),
            }
            None
        };
        let input_bits = number("input_count", 0, MAX_BITS);
        let output_bits = number("output_count", 0, MAX_BITS);
        let period = number("scan_period_ms", 1, MAX_PERIOD_MS);
        let options = choices(loopback);
        let mode = match table.get("mode") {
            None => options[0].1,
            Some(value) => {
                let name = value.as_str().map(str::trim);
                let Some((_, mode)) = options.iter().find(|(label, _)| Some(*label) == name) else {
                    errors.push(("mode", format!("Choose {}.", modes(loopback).join(" or "))));
                    return Err(errors);
                };
                *mode
            }
        };
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(Self {
            mode,
            input_bits: input_bits.map_or(usize::MAX, |n| n as usize),
            output_bits: output_bits.map_or(usize::MAX, |n| n as usize),
            period_ns: period.unwrap_or(DEFAULT_PERIOD_MS) as u64 * 1_000_000,
        })
    }

    fn ranges(self, outputs: usize) -> Vec<Range<usize>> {
        let bytes = match self.mode {
            Mode::Static => 0,
            Mode::Mirror | Mode::HoldLast => self
                .input_bits
                .min(self.output_bits)
                .div_ceil(8)
                .min(outputs),
            Mode::Counter | Mode::Random if self.input_bits == usize::MAX => usize::MAX,
            Mode::Counter | Mode::Random => self.input_bits.div_ceil(8),
        };
        (bytes > 0).then_some(0..bytes).into_iter().collect()
    }
}

/// Keep phase across late scans. A stopped clock never advances the sample.
#[derive(Debug, Default)]
pub(super) struct Sampling {
    first: Option<i64>,
    last: i64,
    index: u64,
}

impl Sampling {
    pub(super) fn advance(&mut self, now: Duration, period_ns: u64) -> bool {
        let time = now.as_nanos();
        let reset = self.first.is_none() || time < self.last;
        if reset {
            self.first = Some(time);
        }
        self.last = time;
        let index = time.abs_diff(self.first.unwrap_or(time)) / period_ns;
        let changed = reset || index != self.index;
        self.index = index;
        changed
    }
}

/// Only the configured low bits belong to this driver, even in a shared byte.
pub(super) fn fill_bits(image: &mut [u8], bits: usize, byte: impl Fn(usize) -> u8) {
    let bits = bits.min(image.len().saturating_mul(8));
    for (i, dst) in image[..bits / 8].iter_mut().enumerate() {
        *dst = byte(i);
    }
    if !bits.is_multiple_of(8) {
        let mask = (1_u8 << (bits % 8)) - 1;
        let dst = &mut image[bits / 8];
        *dst = (*dst & !mask) | (byte(bits / 8) & mask);
    }
}

struct Generator {
    settings: Settings,
    sampling: Sampling,
}

// Mix the period and byte index directly so seeking to any scan is constant
// work per byte and reproduces the same simulated values after a restart.
fn random_byte(period: u64, byte: usize) -> u8 {
    let mut x = period.wrapping_add(0x9e37_79b9_7f4a_7c15)
        ^ (byte as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (x ^ (x >> 31)).to_le_bytes()[0]
}

impl IoDriver for Generator {
    fn is_simulated(&self) -> bool {
        true
    }

    fn read_inputs(&mut self, inputs: &mut [u8]) -> Result<(), RuntimeError> {
        let index = self.sampling.index;
        let counter = index.to_le_bytes();
        fill_bits(inputs, self.settings.input_bits, |i| {
            if self.settings.mode == Mode::Counter {
                counter.get(i).copied().unwrap_or(0)
            } else {
                random_byte(index, i)
            }
        });
        Ok(())
    }

    fn read_inputs_at(&mut self, inputs: &mut [u8], now: Duration) -> Result<(), RuntimeError> {
        self.sampling.advance(now, self.settings.period_ns);
        self.read_inputs(inputs)
    }

    fn write_outputs(&mut self, _outputs: &[u8]) -> Result<(), RuntimeError> {
        Ok(())
    }

    fn input_bytes(&self) -> Vec<Range<usize>> {
        self.settings.ranges(0)
    }
}

pub(super) fn create_simulated(params: &toml::Value) -> Result<Box<dyn IoDriver>, RuntimeError> {
    let settings = Settings::parse(params, false)?;
    if settings.mode == Mode::Static {
        return Ok(Box::new(SimulatedIoDriver));
    }
    Ok(Box::new(Generator {
        settings,
        sampling: Sampling::default(),
    }))
}

pub(super) fn create_loopback(params: &toml::Value) -> Result<Box<dyn IoDriver>, RuntimeError> {
    let settings = Settings::parse(params, true)?;
    let hold = (settings.mode == Mode::HoldLast).then_some(settings.period_ns);
    Ok(Box::new(LoopbackIoDriver::new(
        settings.input_bits.min(settings.output_bits),
        hold,
    )))
}

pub(super) fn validate_simulated(params: &toml::Value) -> Result<(), RuntimeError> {
    Settings::parse(params, false).map(drop)
}

pub(super) fn validate_loopback(params: &toml::Value) -> Result<(), RuntimeError> {
    Settings::parse(params, true).map(drop)
}

pub(super) fn simulated_input_bytes(
    params: &toml::Value,
    outputs: usize,
) -> Result<Vec<Range<usize>>, RuntimeError> {
    Ok(Settings::parse(params, false)?.ranges(outputs))
}

pub(super) fn loopback_input_bytes(
    params: &toml::Value,
    outputs: usize,
) -> Result<Vec<Range<usize>>, RuntimeError> {
    Ok(Settings::parse(params, true)?.ranges(outputs))
}

#[cfg(test)]
mod tests;
