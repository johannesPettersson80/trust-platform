//! Plant command sources and feedback targets (Specification 46 §13.1–§13.3): a process-image address, the
//! symbolic path of a compiled program variable that has no address, or (feedback only) `pid:` and the path of a
//! Control.PID instance whose measurement the plant gives.

use crate::debug::resolve_control_parameter_path;
use crate::error::RuntimeError;
use crate::io::IoAddress;
use crate::memory::IoArea;
use crate::value::Value;
use crate::{CompiledRuntime, Located, ProgramRead, ProgramWrite};
use trust_runtime_core::native::reflect::resolve_for_write;

/// The prefix of a Control.PID measurement target, `pid:Main.TIC101`.
const CONTROLLER_PREFIX: &str = "pid:";

/// The members in which a Control.PID holds the measurement a plant gives it, the Control library's
/// simulation extension (Specification 46 §13.2): the value, and whether one is held.
const HELD_MEASUREMENT: &str = "HeldMeasurement";
const MEASUREMENT_HELD: &str = "MeasurementHeld";

/// The members that the instance of a `pid:` target must have, the Control library's simulation
/// extension (Specification 46 §13.2): an older library's `PID` has neither.
pub const PLANT_CONTROLLER_MEMBERS: [&str; 2] = [HELD_MEASUREMENT, MEASUREMENT_HELD];

#[derive(Clone, Debug, PartialEq)]
pub(super) enum PlantSignal {
    Address(IoAddress),
    Symbol(String),
    /// The measurement a Control.PID instance receives in `Update`, by the instance's path.
    Controller(String),
}

/// What a text of a plant's `command_sources` or `feedback_targets` names of the program, as the
/// plant reads it, for the editor (specification 25 §12.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlantName<'a> {
    /// A program variable, by its dotted path.
    Variable(&'a str),
    /// The path after `pid:` of a feedback target: a Control.PID instance.
    Controller(&'a str),
}

/// What `text`, a text of a plant's `command_sources` where `command` holds or else of its
/// `feedback_targets`, names of the program, as the plant reads it (Specification 46 §13.1,
/// §13.2). `None` for an address, which is no path, for a `pid:` command source and for any other
/// text that is no path; the plant reads the first and refuses the others.
pub fn plant_name(text: &str, command: bool) -> Option<PlantName<'_>> {
    if let Some(instance) = text.strip_prefix(CONTROLLER_PREFIX) {
        return (!command && is_path(instance)).then_some(PlantName::Controller(instance));
    }
    is_path(text).then_some(PlantName::Variable(text))
}

fn is_path(text: &str) -> bool {
    let identifier = |part: &str| {
        let mut chars = part.chars();
        chars
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
            && chars.all(|next| next.is_ascii_alphanumeric() || next == '_')
    };
    text.len() <= 256 && text.split('.').all(identifier)
}

impl PlantSignal {
    /// An address always starts with `%`, a Control.PID measurement with `pid:`; any other text names a program
    /// variable by its dotted path.
    pub(super) fn parse(text: &str, areas: &[IoArea], role: &str) -> Result<Self, RuntimeError> {
        if text.trim_start().starts_with('%') {
            let mut parsed = super::validation::parse_addresses(&[text.to_string()], areas, role)?;
            return Ok(Self::Address(parsed.remove(0)));
        }
        if let Some(instance) = text.strip_prefix(CONTROLLER_PREFIX) {
            if role != "feedback" {
                return super::validation::invalid(format!(
                    "plant {role} cannot be a Control.PID measurement: '{text}'"
                ));
            }
            if !is_path(instance) {
                return super::validation::invalid(format!(
                    "plant {role} names no Control.PID instance path: '{text}'"
                ));
            }
            return Ok(Self::Controller(instance.to_string()));
        }
        if !is_path(text) {
            return super::validation::invalid(format!(
                "plant {role} is neither an address nor a program variable: '{text}'"
            ));
        }
        Ok(Self::Symbol(text.to_string()))
    }

    /// The program's signals this one reaches: an address, a variable by its path, and for a
    /// Control.PID's held measurement the instance's two members that hold it (Specification 46
    /// §13.2), so that a runner stepping the program elsewhere carries them (specification 22).
    pub(super) fn program_signals(&self) -> Vec<super::super::ProgramSignal> {
        use super::super::ProgramSignal;
        match self {
            Self::Address(address) => vec![ProgramSignal::Address(address.clone())],
            Self::Symbol(symbol) => vec![ProgramSignal::Variable(symbol.clone())],
            Self::Controller(path) => [HELD_MEASUREMENT, MEASUREMENT_HELD]
                .iter()
                .map(|member| ProgramSignal::Variable(format!("{path}.{member}")))
                .collect(),
        }
    }

    pub(super) fn address(&self) -> Option<&IoAddress> {
        match self {
            Self::Address(address) => Some(address),
            Self::Symbol(_) | Self::Controller(_) => None,
        }
    }

    /// Two targets that would write the same process-image bits, the same program variable or the same
    /// controller's measurement.
    pub(super) fn overlaps(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Address(left), Self::Address(right)) => {
                super::super::addresses_overlap(left, right)
            }
            (Self::Symbol(left), Self::Symbol(right))
            | (Self::Controller(left), Self::Controller(right)) => left.eq_ignore_ascii_case(right),
            _ => false,
        }
    }

    /// The signal's value as the last scan left the program: a command source's command, or the
    /// measurement a `pid:` target holds.
    pub(super) fn read(&self, runtime: &CompiledRuntime) -> Result<f64, RuntimeError> {
        match self {
            Self::Address(address) => super::numeric_io::read_numeric(runtime, address),
            Self::Symbol(symbol) => runtime.with_program_view(|program| {
                super::numeric_io::decode_storage(&resolve(program, symbol)?.1)
            }),
            Self::Controller(path) => runtime
                .with_program_view(|program| controller_instance(program, path)?.held(program))?
                .ok_or_else(|| {
                    RuntimeError::SimulationFault(
                        format!(
                            "plant feedback target pid:{path} has no published measurement yet"
                        )
                        .into(),
                    )
                }),
        }
    }
}

/// Where a Control.PID instance holds the measurement a plant gives it (Specification 46 §13.2):
/// while one is held, each `Update` takes it as `Input.ProcessValue`.
#[derive(Clone, Copy, Debug)]
pub(super) struct HeldMeasurement {
    value: Located,
    held: Located,
}

impl HeldMeasurement {
    /// The measurement held, `None` while none is.
    fn held<P: ProgramRead + ?Sized>(&self, program: &P) -> Result<Option<f64>, RuntimeError> {
        if program.read_at(&self.held)? != Value::Bool(true) {
            return Ok(None);
        }
        match program.read_at(&self.value)? {
            Value::LReal(value) => Ok(Some(value)),
            _ => Err(RuntimeError::TypeMismatch),
        }
    }

    /// Holds `value` for every later `Update` of the instance, until the next publish replaces it.
    pub(super) fn hold(
        &self,
        program: &mut dyn ProgramWrite,
        value: f64,
    ) -> Result<(), RuntimeError> {
        program.write_at(&self.value, &Value::LReal(value))?;
        program.write_at(&self.held, &Value::Bool(true))
    }

    /// Removes the held measurement: `Update` takes the program's own `ProcessValue` again.
    pub(super) fn release(&self, program: &mut dyn ProgramWrite) -> Result<(), RuntimeError> {
        program.write_at(&self.held, &Value::Bool(false))
    }
}

/// The paths of the members of the Control.PID instance at `path` that a plant's measurement writes,
/// in the order [`HeldMeasurement::hold`] writes them: the held measurement, then its flag.
pub(super) fn held_paths(path: &str) -> [String; 2] {
    [
        format!("{path}.{HELD_MEASUREMENT}"),
        format!("{path}.{MEASUREMENT_HELD}"),
    ]
}

/// The path of the flag of the Control.PID instance at `path` that [`HeldMeasurement::release`]
/// clears.
pub(super) fn held_flag_path(path: &str) -> String {
    format!("{path}.{MEASUREMENT_HELD}")
}

/// The Control.PID instance a `pid:` target names, refused with a plain reason when the path
/// names no instance of the Control library's `PID`.
pub(super) fn controller_instance<P: ProgramRead + ?Sized>(
    program: &P,
    path: &str,
) -> Result<HeldMeasurement, RuntimeError> {
    let fault = |reason: &str| {
        RuntimeError::SimulationFault(format!("plant feedback target pid:{path}: {reason}").into())
    };
    let at = program
        .locate(path)
        .map_err(|error| fault(&error.to_string()))?;
    if !is_control_pid(program, &at) {
        // A value reads; an instance holds none.
        return Err(fault(if program.read_at(&at).is_ok() {
            "names no function block instance"
        } else {
            "is not an instance of Control.PID"
        }));
    }
    match (
        program.member(&at, HELD_MEASUREMENT),
        program.member(&at, MEASUREMENT_HELD),
    ) {
        (Some(value), Some(held)) => Ok(HeldMeasurement { value, held }),
        _ => Err(fault(
            "is a Control.PID without the simulation members HeldMeasurement and MeasurementHeld",
        )),
    }
}

/// Whether an instance is one of the Control library's `PID`, which a `pid:` target names
/// (Specification 46 §13.2): of `Control.PID`, by its qualified name, or of a block derived from
/// it; or of a block named `PID`, or derived from one, with the controller's parameter record and
/// state. `is_a` tells whether the instance is of the named block or of one derived from it, and
/// `has` whether it has the named member, its own or inherited, both without regard to case: the
/// runtime asks the compiled program, the editor the program's sources (specification 25 §12.6).
pub fn is_plant_controller(is_a: impl Fn(&str) -> bool, has: impl Fn(&str) -> bool) -> bool {
    is_a("Control.PID") || (is_a("PID") && has("ParametersValue") && has("StateValue"))
}

/// An instance of `Control.PID`, as [`is_plant_controller`] tells it of the compiled program.
fn is_control_pid<P: ProgramRead + ?Sized>(program: &P, at: &Located) -> bool {
    is_plant_controller(
        |name| program.is_a(at, name),
        |member| program.member(at, member).is_some(),
    )
}

/// Where the program variable lies, and its value as the program holds it, found as Control Studio
/// finds a symbol.
pub(super) fn resolve(
    program: &dyn ProgramRead,
    symbol: &str,
) -> Result<(Located, Value), RuntimeError> {
    let resolved = resolve_control_parameter_path(program, symbol).map_err(|reason| {
        RuntimeError::SimulationFault(format!("plant signal {symbol}: {reason}").into())
    })?;
    Ok((resolved.at, resolved.value))
}

/// Where the program variable a symbolic feedback target names lies, and its value, found as
/// [`resolve`] finds it and refused as every named write refuses a variable (specification 46
/// §13.2; specification 44 §13.3): a constant is never written (IEC 61131-3 §6.5.2.1,
/// `CONSTANT`), so the plant faults naming it.
pub(super) fn resolve_target(
    program: &dyn ProgramRead,
    symbol: &str,
) -> Result<(Located, Value), RuntimeError> {
    let resolved = resolve(program, symbol)?;
    resolve_for_write(&program.program_image(), symbol, &|_| None).map_err(|error| {
        RuntimeError::SimulationFault(format!("plant signal {symbol}: {error}").into())
    })?;
    Ok(resolved)
}
