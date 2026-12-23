//! Replaying a cycle trace in the simulator (specification 48 RU-60; specification 11 §6.8.1,
//! "Replaying a trace"): the build takes the trace's start state, carried as an online change
//! carries a running program's when the build's memory is laid out otherwise, and its forces, and
//! runs each recorded cycle at its logical time after the cycle's changes from outside, with its
//! task activations, its input image and its wall-clock readings; each cycle's outputs, or its
//! fault, are compared with the trace's.

use trust_runtime_core::fault::{FaultSite, LibraryPart};
use trust_runtime_core::io_address::IoAddress;
use trust_runtime_core::memory::Generation;
use trust_runtime_core::native::fault_place::{
    fault_code_text, fault_place, library_fault_text, FaultPlace,
};
use trust_runtime_core::native::image::{Image, TaskRecord};
use trust_runtime_core::native::memory::pou_symbol;
use trust_runtime_core::native::variables::CompiledVariables;
use trust_runtime_core::trace::replay::{
    differing_outputs, located_address, located_bytes, located_value, names_variable, part_place,
    path_value, recorded_image, replay_value, replayed_fault, same_layout, task_names, whole_place,
    PartRefusal, RecordedMemory, ReplayedFault,
};
use trust_runtime_core::trace::{
    decode, readings, Change, ChangeKind, ChangeSource, Cycle, CycleFault, CycleFaultSite, IoArea,
    Located,
};
use trust_runtime_core::value::{Duration, Value};
use trust_runtime_services::method_call::{typed_call, ALLOWANCE};
use trust_runtime_services::runner::ResourceCycle;
use trust_runtime_services::simulator_replay::{
    carried_note, Difference, FirstDifference, OutputDifference, ReplayKind, ReplayRefusal,
    ReplayReport,
};
use trust_runtime_services::trace::session::cycle_fault;

use super::CompiledRuntime;
use crate::error::RuntimeError;

/// The recorded cycle that a replay's scan runs: its task activations, each a build task's index
/// and logical time, its input image, and the fault of library code that ended it.
#[derive(Clone, Copy)]
pub(super) struct ReplayedCycle<'r> {
    pub(super) activations: &'r [(usize, Duration)],
    pub(super) inputs: &'r [u8],
    pub(super) fault: Option<&'r ReplayedFault>,
}

impl CompiledRuntime {
    /// Replays the cycle trace `bytes` before the simulator's first cycle (specification 48 RU-60):
    /// the build takes the recorded memory, byte for byte when it lays its memory out as the
    /// recorded program did and otherwise as an online change carries a running program's values,
    /// and the recorded forces; then it applies each recorded cycle's changes from outside and runs
    /// the cycle at its logical time, the build's tasks of the recorded names at the recorded
    /// times, on the recorded input image with the recorded wall-clock readings, and compares its
    /// outputs, or its fault, with the trace's. It runs no library code: a recorded fault of the
    /// program's is raised again as recorded, and noted. A build that faults runs no further cycle.
    ///
    /// # Errors
    ///
    /// [`ReplayRefusal::SimulatorStarted`] after a cycle, and [`ReplayRefusal::TraceInvalid`] for a
    /// trace that does not read or whose start state does not carry into the build.
    pub(crate) fn replay_trace(&mut self, bytes: &[u8]) -> Result<ReplayReport, ReplayRefusal> {
        if self.cycle_counter > 0 {
            return Err(ReplayRefusal::SimulatorStarted);
        }
        let invalid = |reason: String| ReplayRefusal::TraceInvalid(reason);
        let decoded = decode(bytes).map_err(|error| invalid(error.to_string()))?;
        if let Some(cycle) = decoded.damaged_cycle {
            return Err(invalid(format!("its cycle {cycle} is damaged")));
        }
        let trace = decoded.trace;
        let recorded = task_names(&trace.image).map_err(|error| invalid(error.to_string()))?;
        // The recorded program's image reads the trace's memory and values (RU-60).
        let traced_bytes = recorded_image(&trace).map_err(|error| invalid(error.to_string()))?;
        let traced = Image::parse(&traced_bytes)
            .map_err(|_| invalid("its tables do not lay out as an image".to_string()))?;
        let image = self.image.image();
        let same = same_layout(&trace.image, &image);
        let header = image.header();
        let kind = ReplayKind::of(
            &trace.meta.sources_hash,
            trace.meta.target,
            &header.source_hash,
            header.target,
        );
        // A build of the trace's sources numbers its statements as the recorded program did, so its
        // tables name where the trace's fault was raised (specification 48 RU-60).
        let same_sources = kind != ReplayKind::ChangedProgram;
        let build: Vec<String> = image
            .table::<TaskRecord>()
            .map(|tasks| {
                tasks
                    .iter()
                    .map(|task| image.string(task.name).unwrap_or_default().to_string())
                    .collect()
            })
            .unwrap_or_default();
        let tasks: Vec<Option<usize>> = recorded
            .iter()
            .map(|name| build.iter().position(|own| own.eq_ignore_ascii_case(name)))
            .collect();
        let mut notes: Vec<String> = recorded
            .iter()
            .zip(&tasks)
            .filter(|(_, task)| task.is_none())
            .map(|(name, _)| format!("the build has no task {name}: its activations are skipped"))
            .collect();
        if same {
            for (id, area) in &trace.start.areas {
                let written =
                    u8::try_from(*id).is_ok_and(|id| self.cycle.program_mut().write(id, 0, area));
                if !written {
                    return Err(invalid(format!("its start state does not fit area {id}")));
                }
            }
        } else {
            // A build laid out otherwise takes the recorded values as an online change carries a
            // running program's into a new one (RU-60, "The start"; specification 44 §12.2).
            let memory = RecordedMemory::new(traced, &trace.start.areas);
            let events = self
                .cycle
                .program_mut()
                .carry_replay_start(&memory)
                .map_err(|error| {
                    invalid(format!(
                        "its start state does not carry into the build: {error}"
                    ))
                })?;
            notes.extend(events.iter().map(carried_note));
        }
        // A trace holds no value of a hierarchical address but its variable's.
        self.cycle.program_mut().publish_hierarchical();
        // The trace's forces start in effect (RU-60, "The start").
        for force in &trace.start.forces {
            self.apply_change(force, &traced, &mut notes);
        }
        // The build reads the recorded wall clock while the replay runs, and its own again after.
        let _playback = Playback;
        let mut first_difference = None;
        let mut later_differing_cycles = 0;
        let mut cycles = 0;
        for (index, cycle) in trace.cycles.iter().enumerate() {
            // The changes come between the scans, as the runtime applied them: at the previous
            // cycle's logical time, and before the cycle's wall-clock readings, which belong to
            // its scan; a method call reads its own (RU-60).
            for change in &cycle.changes {
                self.apply_change(change, &traced, &mut notes);
            }
            self.set_current_time(Duration::from_nanos(cycle.time_ns));
            readings::play(&cycle.wall_clock_ms);
            let activations: Vec<(usize, Duration)> = cycle
                .activations
                .iter()
                .filter_map(|activation| {
                    let task = tasks.get(usize::try_from(activation.task).ok()?)?;
                    task.map(|task| (task, Duration::from_nanos(activation.now_ns)))
                })
                .collect();
            let library_fault = cycle
                .fault
                .as_ref()
                .and_then(|fault| replayed_fault(fault, &trace.image, &self.image.image()));
            let result = self.execute_cycle_with(Some(ReplayedCycle {
                activations: &activations,
                inputs: &cycle.inputs,
                fault: library_fault.as_ref(),
            }));
            cycles += 1;
            // The replay raised a recorded fault of library code itself, so the cycle that ended with
            // it matches, and the report names the fault (RU-60).
            let ended_with = |fault: &ReplayedFault| result.as_ref().err() == Some(&fault.error);
            let raised = cycle
                .fault
                .filter(|_| library_fault.as_ref().is_some_and(ended_with));
            if let Some(fault) = &raised {
                notes.push(format!(
                    "cycle {index} ended with a fault of library code, raised as recorded: {}",
                    recorded_fault_text(fault, &self.image.image(), &traced, same_sources)
                ));
            }
            if raised.is_none()
                && let Some(difference) =
                    self.difference(&trace.located, &traced, same_sources, cycle, &result)
            {
                if first_difference.is_none() {
                    first_difference = Some(FirstDifference {
                        cycle: u64::try_from(index).unwrap_or(u64::MAX),
                        time_ns: cycle.time_ns,
                        difference,
                    });
                } else {
                    later_differing_cycles += 1;
                }
            }
            if result.is_err() {
                // A build that faulted runs no further cycle, so each later recorded one differs.
                let after = trace.cycles.len() - index - 1;
                later_differing_cycles += u64::try_from(after).unwrap_or(u64::MAX);
                break;
            }
        }
        Ok(ReplayReport {
            cycles,
            kind,
            first_difference,
            later_differing_cycles,
            notes,
        })
    }

    /// Applies a change from outside as the runtime applied it before the recorded cycle (RU-60,
    /// "Each cycle"): a variable's write through the checked write, and a link's or library code's as
    /// the bytes that it wrote, when the variable's type has the recorded one's shape in the build
    /// ([`whole_place`]); a force set or released through
    /// Live Values, which holds it from the cycle's start on; an address's write into the process
    /// image; a method call between the scans; a write of part of a variable as its bytes at their
    /// offset in it, the rest of it as it is, when the build declares the variable with the recorded
    /// type ([`part_place`]). A recorded value is read by the recorded program's image `traced`
    /// and converted to the build's type. A trace names a forced variable by its path, a
    /// global's name or an instance member's path as the debugger names it, and Live Values forces
    /// a variable named so through the checked write, which reaches either; the checked write takes
    /// the forced value first, so that a value the build refuses is noted rather than dropped at
    /// the cycle's start. A variable, address or method the build lacks, or a value it refuses, is
    /// noted once and skipped.
    fn apply_change(&mut self, change: &Change, traced: &Image<'_>, notes: &mut Vec<String>) {
        let image = self.image.image();
        let lacks = |what: &str, path: &str| {
            format!("the build has no {what} {path}: its changes are skipped")
        };
        match &change.kind {
            ChangeKind::VariableWrite { path, value, .. } => {
                // A link's and library code's value comes back byte for byte where the build takes it so.
                if change.source == ChangeSource::Link
                    && let Some((area, at)) = whole_place(&image, traced, path, value.len())
                {
                    let program = self.cycle.program_mut();
                    if !CompiledVariables::write_area_bytes(program, area, at, value) {
                        note_once(notes, &format!("the build refuses a write of {path}"));
                    }
                    return;
                }
                let Some(value) = self.requested(traced, path, value, "write", notes) else {
                    return;
                };
                if CompiledVariables::write_named(self.cycle.program_mut(), path, &value).is_err() {
                    note_once(notes, &format!("the build refuses a write of {path}"));
                }
            }
            ChangeKind::VariableForce { path, value, .. } => {
                let Some(value) = self.requested(traced, path, value, "force", notes) else {
                    return;
                };
                if CompiledVariables::write_named(self.cycle.program_mut(), path, &value).is_err() {
                    return note_once(notes, &format!("the build refuses a force of {path}"));
                }
                let forced = self
                    .debug
                    .as_ref()
                    .is_some_and(|debug| debug.try_force_global(path.as_str(), value).is_ok());
                if !forced {
                    note_once(notes, &format!("the build cannot force {path}"));
                }
            }
            ChangeKind::VariableRelease { path } => {
                if let Some(debug) = &self.debug {
                    debug.release_global(path);
                }
            }
            ChangeKind::AddressWrite {
                area,
                bit,
                offset,
                further,
                bytes,
            } => {
                let (text, address) = address_change(&image, *area, *bit, *offset, further, bytes);
                let Some((address, value)) = address else {
                    return note_once(notes, &lacks("address", &text));
                };
                if CompiledVariables::write_image(self.cycle.program_mut(), &address, value)
                    .is_err()
                {
                    note_once(notes, &format!("the build refuses a write of {text}"));
                }
            }
            ChangeKind::AddressForce {
                area,
                bit,
                offset,
                further,
                bytes,
            } => {
                let (text, address) = address_change(&image, *area, *bit, *offset, further, bytes);
                let Some((address, value)) = address else {
                    return note_once(notes, &lacks("address", &text));
                };
                let forced = self
                    .debug
                    .as_ref()
                    .is_some_and(|debug| debug.try_force_io(address, value).is_ok());
                if !forced {
                    note_once(notes, &format!("the build cannot force {text}"));
                }
            }
            ChangeKind::AddressRelease {
                area,
                bit,
                offset,
                further,
                size,
            } => {
                let bytes = [0; 8];
                let bytes = bytes.get(..(*size as usize).max(1)).unwrap_or_default();
                let (text, address) = address_change(&image, *area, *bit, *offset, further, bytes);
                let Some((address, _)) = address else {
                    return note_once(notes, &lacks("address", &text));
                };
                if let Some(debug) = &self.debug {
                    debug.release_io(&address);
                }
            }
            ChangeKind::MethodCall {
                instance,
                interface,
                method,
                inputs,
                readings: call_readings,
            } => {
                let inputs: Vec<(&str, &str)> = inputs
                    .iter()
                    .map(|(name, literal)| (name.as_str(), literal.as_str()))
                    .collect();
                // The call reads the wall clock as it read it when it was recorded; one that read
                // none reads the last reading the replay gave (RU-60).
                if !call_readings.is_empty() {
                    readings::play(call_readings);
                }
                let called = typed_call(&image, instance, interface, method, &inputs)
                    .map_err(|_| ())
                    .and_then(|call| {
                        self.call_method(
                            &call.instance,
                            &call.interface,
                            &call.method,
                            &call.inputs,
                            ALLOWANCE,
                        )
                        .map_err(|_| ())
                    });
                if called.is_err() {
                    note_once(
                        notes,
                        &format!("the build cannot call {method} of {instance}"),
                    );
                }
            }
            ChangeKind::PartWrite {
                path,
                type_name,
                offset,
                bytes,
            } => match part_place(&image, path, type_name, *offset, bytes.len()) {
                Ok((area, at)) => {
                    let program = self.cycle.program_mut();
                    if !CompiledVariables::write_area_bytes(program, area, at, bytes) {
                        note_once(notes, &format!("the build refuses a write of {path}"));
                    }
                }
                Err(PartRefusal::Lacks) => note_once(notes, &lacks("variable", path)),
                Err(PartRefusal::OtherType(declared)) => note_once(
                    notes,
                    &format!(
                        "the build declares {path} as {declared}, the trace as {type_name}: \
                         the writes of part of it are skipped"
                    ),
                ),
                Err(PartRefusal::PastEnd) => note_once(
                    notes,
                    &format!("a write of part of {path} reaches past its end: it is skipped"),
                ),
            },
        }
    }

    /// Checks the entire write or force before any part of it can reach the program.
    fn requested(
        &self,
        traced: &Image<'_>,
        path: &str,
        bytes: &[u8],
        request: &str,
        notes: &mut Vec<String>,
    ) -> Option<Value> {
        if !names_variable(&self.image.image(), path) {
            note_once(
                notes,
                &format!("the build has no variable {path}: its changes are skipped"),
            );
            return None;
        }
        let Some(value) = path_value(traced, path, bytes) else {
            note_once(
                notes,
                &format!("the trace's value of {path} does not read: its changes are skipped"),
            );
            return None;
        };
        let converted = replay_value(traced, &self.image.image(), path, value);
        if converted.is_none() {
            note_once(notes, &format!("the build refuses a {request} of {path}"));
        }
        converted
    }

    /// How the cycle just replayed differs from the recorded `cycle`: its outputs, by the trace's
    /// located output variables, each side's bytes read as the variable's type in the recorded
    /// program's image `traced`, or its fault, by the fault's code; none when it matches.
    fn difference(
        &self,
        located: &[Located],
        traced: &Image<'_>,
        same_sources: bool,
        cycle: &Cycle,
        result: &Result<(), RuntimeError>,
    ) -> Option<Difference> {
        let image = self.image.image();
        match (&cycle.fault, result) {
            (None, Ok(())) => {
                let build = &self.cycle.program().outputs;
                let value = |variable: &Located, outputs: &[u8]| {
                    located_bytes(variable, outputs)
                        .and_then(|bytes| located_value(traced, variable, &bytes))
                };
                let outputs: Vec<OutputDifference> =
                    differing_outputs(located, &cycle.outputs, build)
                        .into_iter()
                        .map(|variable| OutputDifference {
                            path: variable.path.clone(),
                            address: located_address(variable),
                            trace: value(variable, &cycle.outputs),
                            build: value(variable, build),
                        })
                        .collect();
                (!outputs.is_empty()).then_some(Difference::Outputs(outputs))
            }
            (Some(recorded), Err(error)) => {
                let fault = cycle_fault(&image, self.cycle.raised_fault());
                (fault.code != recorded.code).then(|| Difference::Faults {
                    trace: Some(recorded_fault_text(recorded, &image, traced, same_sources)),
                    build: Some(build_fault_text(error, &fault, &image)),
                })
            }
            (Some(recorded), Ok(())) => Some(Difference::Faults {
                trace: Some(recorded_fault_text(recorded, &image, traced, same_sources)),
                build: None,
            }),
            (None, Err(error)) => {
                let fault = cycle_fault(&image, self.cycle.raised_fault());
                Some(Difference::Faults {
                    trace: None,
                    build: Some(build_fault_text(error, &fault, &image)),
                })
            }
        }
    }
}

/// Adds `note` to `notes`, once.
fn note_once(notes: &mut Vec<String>, note: &str) {
    if !notes.iter().any(|noted| noted == note) {
        notes.push(note.to_string());
    }
}

/// The process image's address that a trace's address change names, as IEC 61131-3 writes it, and
/// the address with the value of its bytes as a write of it takes them: a bit as BOOL, one, two,
/// four and eight bytes as BYTE, WORD, DWORD and LWORD (specification 44 §7.3); none for another
/// length.
fn address_change(
    image: &Image<'_>,
    area: IoArea,
    bit: Option<u8>,
    offset: u32,
    further: &[u32],
    bytes: &[u8],
) -> (String, Option<(IoAddress, Value)>) {
    let area = match area {
        IoArea::Input => 'I',
        IoArea::Output => 'Q',
        IoArea::Memory => 'M',
    };
    // The components of a hierarchical address stand where a flat one has its byte.
    let place = further.iter().fold(offset.to_string(), |place, component| {
        format!("{place}.{component}")
    });
    let typed = match (bit, bytes) {
        (Some(bit), [byte]) => Some((format!("%{area}X{place}.{bit}"), Value::Bool(*byte == 1))),
        (None, [byte]) => Some((format!("%{area}B{place}"), Value::Byte(*byte))),
        (None, &[a, b]) => Some((
            format!("%{area}W{place}"),
            Value::Word(u16::from_le_bytes([a, b])),
        )),
        (None, &[a, b, c, d]) => Some((
            format!("%{area}D{place}"),
            Value::DWord(u32::from_le_bytes([a, b, c, d])),
        )),
        (None, &[a, b, c, d, e, f, g, h]) => Some((
            format!("%{area}L{place}"),
            Value::LWord(u64::from_le_bytes([a, b, c, d, e, f, g, h])),
        )),
        _ => None,
    };
    match typed {
        Some((text, value)) => {
            let address = IoAddress::parse(&text)
                .ok()
                .filter(|address| image.has_address(address))
                .map(|address| (address, value));
            (text, address)
        }
        None => (format!("%{area}{place} ({} bytes)", bytes.len()), None),
    }
}

/// Plays the trace's wall-clock readings to the build while it lives, and ends them when the
/// replay ends however it ends.
struct Playback;

impl Drop for Playback {
    fn drop(&mut self) {
        readings::stop_playing();
    }
}

/// A recorded fault as the report names it (specification 48 RU-60): the runtime's text of its
/// code, then where the program raised it ([`fault_place_text`]).
fn recorded_fault_text(
    fault: &CycleFault,
    build: &Image<'_>,
    traced: &Image<'_>,
    same_sources: bool,
) -> String {
    let text = if fault.is_of_library_code() {
        library_fault_text(fault.code)
    } else {
        fault_code_text(fault.code)
    };
    format!(
        "{text}{}",
        fault_place_text(fault, build, traced, same_sources)
    )
}

/// Where the program raised `fault`, as the report names it after the fault's text (specification
/// 48 RU-60, specification 11's fault entry): ` in <POU> at <file>:<line>` from the build's tables
/// when they number the fault's statements, as a build of the same sources does; else ` in <POU>`
/// from the recorded program's own symbols, `traced`; for library code [`library_place_text`];
/// nothing for a fault from outside the program.
fn fault_place_text(
    fault: &CycleFault,
    build: &Image<'_>,
    traced: &Image<'_>,
    same_sources: bool,
) -> String {
    let (pou, statement) = match fault.site {
        CycleFaultSite::Scan { .. } if fault.code == 0 => return String::new(),
        CycleFaultSite::Scan { pou, statement } => (pou, statement),
        CycleFaultSite::Library {
            part,
            family,
            instance,
        } => return library_place_text(traced, part, family, instance),
    };
    let site = FaultSite::Statement {
        pou: u16::try_from(pou).unwrap_or(u16::MAX),
        statement,
        generation: Generation::FIRST,
    };
    if same_sources
        && let Some(FaultPlace::Statement { pou, file, line }) = fault_place(build, site)
    {
        return format!(" in {pou} at {file}:{line}");
    }
    pou_symbol(traced, pou)
        .and_then(|(_, symbol)| traced.string(symbol.display))
        .map_or_else(String::new, |pou| format!(" in {pou}"))
}

/// Where library code raised the recorded fault, by the names in the recorded program's own tables,
/// `traced`: ` in the <part> of <library>/<family>` and, for an instance, `, <block> <path>`
/// (specification 48 RU-60, specification 44 NX-32).
fn library_place_text(traced: &Image<'_>, part: LibraryPart, family: u32, instance: u32) -> String {
    let site = FaultSite::Library {
        part,
        family: u16::try_from(family).unwrap_or(u16::MAX),
        instance,
        generation: Generation::FIRST,
    };
    let Some(FaultPlace::Library {
        library,
        family,
        instance,
        ..
    }) = fault_place(traced, site)
    else {
        return String::new();
    };
    let instance = instance.map_or_else(String::new, |(block, path)| format!(", {block} {path}"));
    format!(" in the {} of {library}/{family}{instance}", part.name())
}

/// The build's fault as the report names it: the runtime's text of `error`, then where the build
/// raised it, from its own tables (specification 48 RU-60).
fn build_fault_text(error: &RuntimeError, fault: &CycleFault, build: &Image<'_>) -> String {
    format!("{error}{}", fault_place_text(fault, build, build, true))
}

#[cfg(test)]
mod tests;
