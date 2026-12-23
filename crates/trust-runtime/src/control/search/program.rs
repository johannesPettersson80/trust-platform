//! The program of an isolated run (specification 35 A2.6; protocol annex E8.3): the snapshot's
//! Structured Text, freshly compiled for this computer with the project's conversion rules
//! (specification 07 §2.10) and started at simulation time zero as a runtime starts the program it
//! loads, and its signals, read and written by the symbols Control Studio names them by, through
//! the program access seam (specification 44 §13.3).

use std::collections::BTreeMap;
use std::path::Path;

use trust_runtime_core::native::image::{SymbolRecord, NONE, SYMBOL_PROGRAM};

use super::snapshot::Snapshot;
use super::worker::BuildSetting;

use crate::harness::SourceFile;
use crate::io::IoAddress;
use crate::native::{build_isolated_run, IsolatedRun, Options, Target, Toolchain};
use crate::runtime::program_access::{Located, ProgramRead};
use crate::value::{Duration, Value};
use crate::{CompiledRuntime, RestartMode};
use trust_hir::Dialect;

/// The resource name of a program built without a `CONFIGURATION` (specification 10 §11.1.3).
const RESOURCE_NAME: &str = "RESOURCE";

/// The compiled program of one run, with the places of the signals the run has named.
pub(super) struct IsolatedProgram {
    runtime: CompiledRuntime,
    /// The program instances, by their declared names.
    programs: Vec<String>,
    /// Where each signal the run named lies: found once, since a run never changes its program.
    places: BTreeMap<String, Located>,
}

impl IsolatedProgram {
    /// The program of `sources`, built with the conversion rules `profile` and with what `build`
    /// names: the toolchain in its folder, or without one the toolchain the tools find
    /// (specification 44 §4.6), in a folder of this process in its temporary folder, or without
    /// one in this process's temporary folder, which the build removes. A project with a Rust crate,
    /// whose files `snapshot` holds, is built as a project of its own in that folder, with the
    /// sources inside the project written where they lie in it; the crates of its libraries are read
    /// where they lie (protocol annex E8.2). The image is a debug image like the one a project builds
    /// by default (§13.2). It starts as trust-runtime starts a program it loads: a cold restart gives
    /// every variable its starting value, and its tasks count their activations from time zero.
    ///
    /// # Errors
    ///
    /// No toolchain, sources that do not compile, a library whose Rust code changed after the
    /// snapshot, or an image this computer refuses.
    pub(super) fn compile(
        sources: &[SourceFile],
        snapshot: &Snapshot,
        profile: Dialect,
        build: &BuildSetting,
    ) -> Result<Self, String> {
        let toolchain = match &build.toolchain {
            Some(folder) => Toolchain::at(folder),
            None => Toolchain::find(),
        }
        .map_err(|error| error.to_string())?;
        let target = Target::this_cpu()
            .ok_or_else(|| String::from("this computer's CPU runs no program"))?;
        let work = build
            .temporary_folder
            .clone()
            .unwrap_or_else(std::env::temp_dir)
            .join(format!("trust-isolated-run-{}", std::process::id()));
        let options = Options {
            target,
            hooks: true,
        };
        let project = Path::new(&snapshot.project_identity);
        let in_place = &snapshot.crates_in_place;
        let (copy, originals) = if snapshot.crate_files.is_empty() {
            (None, BTreeMap::new())
        } else {
            let copy = work.join("project");
            let originals = write_project(&copy, snapshot)?;
            (Some(copy.join(&snapshot.project_in_workspace)), originals)
        };
        let output = match &copy {
            Some(copy) => copy.join("build").join("native"),
            None => work.clone(),
        };
        let run = IsolatedRun {
            project,
            copy: copy.as_deref(),
            originals,
            libraries: !in_place.is_empty(),
        };
        let built = build_isolated_run(run, sources, &options, profile, &toolchain, &output);
        // A folder that cannot be removed stays in the temporary folder.
        let _ = std::fs::remove_dir_all(&work);
        let built = built.map_err(|error| error.to_string())?;
        if !snapshot.crate_files.is_empty() || !in_place.is_empty() {
            super::crates_in_place::check_unchanged(project, in_place)?;
        }
        let resource = built.resource.unwrap_or_else(|| RESOURCE_NAME.into());
        let mut runtime =
            CompiledRuntime::load(built.image, resource).map_err(|error| error.to_string())?;
        runtime
            .restart(RestartMode::Cold)
            .map_err(|error| error.to_string())?;
        runtime.reset_task_timing(Duration::ZERO);
        let programs = runtime.with_program_view(program_instances);
        Ok(Self {
            runtime,
            programs,
            places: BTreeMap::new(),
        })
    }

    /// The program's runtime, which the run's plant reads after each scan.
    pub(super) fn runtime(&self) -> &CompiledRuntime {
        &self.runtime
    }

    /// The program's runtime, which the run's plant writes and whose scans the run executes.
    pub(super) fn runtime_mut(&mut self) -> &mut CompiledRuntime {
        &mut self.runtime
    }

    /// The program instances, by their declared names.
    pub(super) fn programs(&self) -> &[String] {
        &self.programs
    }

    /// The program instance `symbol` belongs to: its first name when that names a program
    /// instance, as `P1` in `P1.Parameters.IntegralGain`; `None` for a signal outside every program.
    pub(super) fn owning_program(&self, symbol: &str) -> Option<&str> {
        let first = symbol.split('.').next()?;
        self.programs
            .iter()
            .find(|name| name.eq_ignore_ascii_case(first))
            .map(String::as_str)
    }

    /// Where `symbol` lies, as Control Studio resolves a symbol path
    /// ([`crate::debug::resolve_control_parameter_path`]): a member of a program instance or of a
    /// global, at any depth (`Main.Kp`, `P1.Parameters.IntegralGain`), names compared without case.
    fn place(&mut self, symbol: &str) -> Result<Located, String> {
        if let Some(place) = self.places.get(symbol) {
            return Ok(*place);
        }
        let place = self
            .runtime
            .with_program_view(|program| {
                crate::debug::resolve_control_parameter_path(program, symbol)
            })?
            .at;
        self.places.insert(symbol.to_string(), place);
        Ok(place)
    }

    /// Whether `symbol` names a member a run may write as a parameter: declared, and neither
    /// constant, in-out nor located along its path ([`crate::debug::control_parameter_writable`]).
    pub(super) fn parameter_writable(&self, symbol: &str) -> bool {
        self.runtime.with_program_view(|program| {
            crate::debug::control_parameter_writable(&program.program_image(), symbol)
        })
    }

    /// The value of `symbol` as the last scan left it.
    ///
    /// # Errors
    ///
    /// A symbol that names nothing, or a place that holds no value (an instance).
    pub(super) fn value(&mut self, symbol: &str) -> Result<Value, String> {
        let place = self.place(symbol)?;
        self.runtime
            .with_program_view(|program| program.read_at(&place))
            .map_err(|error| format!("{symbol}: {error}"))
    }

    /// The name of the member of the enumeration `symbol` holds, as its type declares it.
    ///
    /// # Errors
    ///
    /// As [`Self::value`], and a value that is no enumeration's.
    pub(super) fn member(&mut self, symbol: &str) -> Result<String, String> {
        match self.value(symbol)? {
            Value::Enum(value) => Ok(value.variant_name().to_string()),
            _ => Err(format!("{symbol} is no enumeration")),
        }
    }

    /// Writes the member `member` of the enumeration `symbol` holds, a mode signal's Manual or Auto
    /// member (protocol annex E8.3). A mode signal has no process-image address (E6.2).
    ///
    /// # Errors
    ///
    /// As [`Self::member`], a name its type lacks, and a write the program refuses.
    pub(super) fn assign_member(&mut self, symbol: &str, member: &str) -> Result<(), String> {
        let place = self.place(symbol)?;
        let Value::Enum(current) = self.value(symbol)? else {
            return Err(format!("{symbol} is no enumeration"));
        };
        let value = self
            .runtime
            .with_program_view(|program| {
                trust_runtime_core::native::memory::enum_value(
                    &program.program_image(),
                    current.type_name(),
                    member,
                )
            })
            .ok_or_else(|| format!("{member} is not a value of {}", current.type_name()))?;
        self.runtime
            .with_program(|program| program.write_at(&place, &value))
            .map_err(|_| format!("cannot assign scalar binding {symbol}"))
    }

    /// The finite number `symbol` holds (a BOOL reads as 0 or 1).
    ///
    /// # Errors
    ///
    /// As [`Self::value`], and a value that is no exactly representable number or not finite.
    pub(super) fn read(&mut self, symbol: &str) -> Result<f64, String> {
        let value = crate::debug::numeric_control_value(&self.value(symbol)?).ok_or_else(|| {
            String::from("signal is not an exactly representable numeric/BOOL value")
        })?;
        if !value.is_finite() {
            return Err(format!("nonfinite signal {symbol}"));
        }
        Ok(value)
    }

    /// Writes `number` into `symbol` as a value of the variable's own type
    /// ([`crate::debug::control_number_as`]). A variable bound to process-image addresses takes
    /// the value at each of them too, in the image's representation, since its scan samples it
    /// from there.
    ///
    /// # Errors
    ///
    /// A symbol that names nothing, a number the variable's type does not take, or a write the
    /// program refuses.
    pub(super) fn assign(&mut self, symbol: &str, number: f64) -> Result<(), String> {
        let value = crate::debug::control_number_as(&self.value(symbol)?, number)?;
        self.write(symbol, value)
    }

    /// The number the parameter `symbol` holds: a TIME's seconds, its nanoseconds divided by 10^9
    /// (protocol annex E8.4), and any other value as [`Self::read`] reads it.
    ///
    /// # Errors
    ///
    /// As [`Self::read`].
    pub(super) fn read_parameter(&mut self, symbol: &str) -> Result<f64, String> {
        match self.value(symbol)? {
            Value::Time(time) => Ok(crate::debug::control_time_seconds(time.as_nanos())),
            _ => self.read(symbol),
        }
    }

    /// Writes the parameter value `number` into `symbol`: a TIME's seconds as their whole
    /// nanoseconds (protocol annex E8.4, E7.3 step 10), and any other value as [`Self::assign`]
    /// writes it.
    ///
    /// # Errors
    ///
    /// As [`Self::assign`], and seconds that are no whole number of nanoseconds.
    pub(super) fn assign_parameter(&mut self, symbol: &str, number: f64) -> Result<(), String> {
        match self.value(symbol)? {
            Value::Time(_) => {
                let nanos = crate::debug::control_time_nanos(number).ok_or_else(|| {
                    format!(
                        "{symbol}: a TIME value is the seconds of a whole number of nanoseconds"
                    )
                })?;
                self.write(symbol, Value::Time(Duration::from_nanos(nanos)))
            }
            _ => self.assign(symbol, number),
        }
    }

    /// Writes `value` into `symbol`, and at each process-image address the program binds it to, in
    /// the image's representation.
    fn write(&mut self, symbol: &str, value: Value) -> Result<(), String> {
        let place = self.place(symbol)?;
        if let Ok(index) = self.runtime.find_variable(symbol) {
            let codec = self.runtime.io_codec(index);
            for address in self.runtime.bound_addresses(index) {
                let image = codec
                    .encode(value.clone(), address.size)
                    .map_err(|error| error.to_string())?;
                self.runtime
                    .write_io(&address, image)
                    .map_err(|error| error.to_string())?;
            }
        }
        self.runtime
            .with_program(|program| program.write_at(&place, &value))
            .map_err(|_| format!("cannot assign scalar binding {symbol}"))
    }

    /// The process-image addresses the program binds `symbol` to; none for a variable without an
    /// address, or a member that no symbol of the program names.
    pub(super) fn bound_addresses(&self, symbol: &str) -> Vec<IoAddress> {
        self.runtime
            .find_variable(symbol)
            .map(|index| self.runtime.bound_addresses(index))
            .unwrap_or_default()
    }
}

/// The program instances of the program `program` reads, by their declared names: the root
/// symbols that the image marks as program instances (specification 44 §5.7).
fn program_instances(program: &dyn ProgramRead) -> Vec<String> {
    let image = program.program_image();
    let Ok(symbols) = image.table::<SymbolRecord>() else {
        return Vec::new();
    };
    symbols
        .iter()
        .filter(|symbol| symbol.flags & SYMBOL_PROGRAM != 0 && symbol.parent == NONE)
        .filter_map(|symbol| image.string(symbol.display).map(str::to_string))
        .collect()
}

/// Writes the project of a run with a Rust crate into `project`: the crate's files (E8.2), and each
/// source of `snapshot` that lies inside the project where it lies there, which the build reads
/// (the generated declarations among them, specification 48 RU-24). Gives the project's own text of each file
/// whose paths it made absolute.
fn write_project(
    project: &Path,
    snapshot: &Snapshot,
) -> Result<BTreeMap<std::path::PathBuf, String>, String> {
    let identity = std::path::Path::new(&snapshot.project_identity);
    let member = &snapshot.project_in_workspace;
    let originals = super::crate_files::write(&snapshot.crate_files, project, identity, member)?;
    let project = project.join(member);
    for source in &snapshot.sources {
        let path = std::path::Path::new(&source.path);
        // The project's identity is its canonical folder, and a source may name it through a link.
        let canonical = path.canonicalize().ok();
        let relative = if path.is_absolute() {
            match path
                .strip_prefix(identity)
                .ok()
                .or_else(|| canonical.as_deref()?.strip_prefix(identity).ok())
            {
                Some(relative) => relative,
                None => continue,
            }
        } else {
            path
        };
        if relative
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
        {
            continue;
        }
        let target = project.join(relative);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("{}: {error}", parent.display()))?;
        }
        std::fs::write(&target, &source.text)
            .map_err(|error| format!("{}: {error}", target.display()))?;
    }
    Ok(originals)
}

#[cfg(test)]
#[path = "program_crate_tests.rs"]
mod crate_tests;
