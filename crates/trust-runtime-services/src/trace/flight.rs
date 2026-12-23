//! The flight recorder (specification 48 RU-59, "The flight recorder"; specification 11 §6.8.1,
//! "Cycle traces"): with `[runtime.trace] flight_recorder = n` a runtime always keeps the last `n`
//! to `2n` cycles, and when the resource faults it keeps them, up to the faulted cycle, as the
//! fault's trace.
//!
//! It keeps two recordings of `n` cycles, both reserved when it is armed. The runner records into
//! one; when that one holds its `n` cycles, the other is emptied in place and records next, with
//! the program's state as the full one's last cycle left it as its start. The fault's trace joins
//! the full recording and the one that faulted, from the full one's start. Nothing is allocated
//! between the cycles (specification 34 MEM-09): emptying keeps a recording's memory.

use alloc::string::String;
use alloc::vec::Vec;

use trust_runtime_core::trace::{CycleFault, ImageTables, Located, TraceEnd, TraceOrigin};

use super::{Budget, Goal, Identity, Recorder, ReserveError, ServedTrace, Sizes, Tally};

/// How a cycle ended for the flight recorder ([`FlightRecorder::end_cycle`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlightCycle {
    /// The recording goes on in the same recording.
    Recording,
    /// The recording that held its `n` cycles handed over to the other, emptied: the runner gives
    /// that one its start state now ([`Recorder::start_area`], [`Recorder::start_force`]), the
    /// memory and the forces as this cycle left them.
    StartDue,
    /// The recording has ended at a fault: the fault's trace ([`FlightRecorder::fault_file`],
    /// [`FlightRecorder::fault_served`]).
    Faulted,
}

/// A runtime's flight recorder (module docs).
#[derive(Debug)]
pub struct FlightRecorder {
    recordings: [Recorder; 2],
    /// The recording the runner records into.
    current: usize,
    /// Whether the other recording holds, complete, the cycles right before the current one's, so
    /// that the fault's trace starts from it.
    joined: bool,
    /// Whether the resource faulted, which ended the recording: its trace is then the fault's.
    fault: bool,
    /// The supervisor still has to handle the fault of the scan just discarded.
    held_fault: bool,
    /// The UTC time, in milliseconds, when each recording began ([`Self::began`]).
    began_utc_ms: [i64; 2],
}

impl FlightRecorder {
    /// Reserves the memory of a flight recorder that keeps the last `cycles` to twice as many cycles
    /// of a program of `sizes`, each of its two recordings within `budget`.
    ///
    /// # Errors
    ///
    /// [`ReserveError::InsufficientMemory`], with the bytes both recordings need, when they cannot
    /// be reserved.
    pub fn arm(cycles: u64, sizes: Sizes, budget: Budget) -> Result<Self, ReserveError> {
        let goal = Goal::Cycles(cycles.max(1));
        let both = |ReserveError::InsufficientMemory { needed }| ReserveError::InsufficientMemory {
            needed: needed.saturating_mul(2),
        };
        let first = Recorder::arm(goal, sizes, budget).map_err(both)?;
        let second = Recorder::arm(goal, sizes, budget).map_err(both)?;
        Ok(Self {
            recordings: [first, second],
            current: 0,
            joined: false,
            fault: false,
            held_fault: false,
            began_utc_ms: [0; 2],
        })
    }

    /// The bytes the flight recorder reserved.
    #[must_use]
    pub fn reserved_bytes(&self) -> usize {
        self.recordings
            .iter()
            .map(Recorder::reserved_bytes)
            .fold(0, usize::saturating_add)
    }

    /// The recording the runner records the cycle into, as it records a trace on demand.
    pub fn recorder(&mut self) -> &mut Recorder {
        &mut self.recordings[self.current]
    }

    /// A replay cannot run a scan that the debugger held. Start afresh in the reserved memory
    /// with the next cycle's state, even when the held scan faulted (RU-59).
    pub fn restart_after_hold(&mut self, failed: bool, utc_ms: i64) {
        self.joined = false;
        self.held_fault = failed;
        let recording = self.recorder();
        recording.continue_empty();
        recording.continued = false;
        self.began(utc_ms);
    }

    /// The cycle ends, faulted with `fault` or not ([`Recorder::end_cycle`]). A faulted cycle ends
    /// the recording, whose trace is then the fault's, ending `faulted`, or `memory_full` when the
    /// faulted cycle did not fit; a fault before the cycle began, as a scan's that fails before
    /// its program runs, ends it with the cycles before, as a fault outside a scan does
    /// ([`Self::fault`]). A recording that has ended without a fault, complete or out of memory,
    /// hands over to the other one, emptied in place; the fault's trace starts from a complete one
    /// only, since an out of memory recording lacks the cycle it could not keep.
    pub fn end_cycle(&mut self, fault: Option<CycleFault>) -> FlightCycle {
        self.held_fault = false;
        let recording = &mut self.recordings[self.current];
        let ended = recording.end_cycle(fault);
        if fault.is_some() {
            self.fault = true;
            if recording.end().is_none() {
                recording.finish(TraceEnd::Faulted);
            }
            return FlightCycle::Faulted;
        }
        if !ended {
            return FlightCycle::Recording;
        }
        self.joined = recording.end() == Some(TraceEnd::Complete);
        self.current = 1 - self.current;
        self.recordings[self.current].continue_empty();
        FlightCycle::StartDue
    }

    /// The current recording began at the UTC time `utc_ms`, in milliseconds: the runner says so
    /// when it arms the flight recorder and at each hand-over, and the fault's trace's identity
    /// gives the time its first recording began ([`Self::fault_began_utc_ms`]).
    pub fn began(&mut self, utc_ms: i64) {
        self.began_utc_ms[self.current] = utc_ms;
    }

    /// The UTC time, in milliseconds, when the fault's trace's first recording began, once the
    /// recording has ended at a fault.
    #[must_use]
    pub fn fault_began_utc_ms(&self) -> Option<i64> {
        if !self.fault {
            return None;
        }
        let start = if self.joined {
            1 - self.current
        } else {
            self.current
        };
        Some(self.began_utc_ms[start])
    }

    /// The resource faulted outside a scan: the recording ends with the cycles before, as the
    /// fault's trace.
    pub fn fault(&mut self) {
        // The supervisor also reports a failed scan here. Its fault belongs to the discarded scan.
        if core::mem::take(&mut self.held_fault) {
            return;
        }
        self.fault = true;
        self.recordings[self.current].finish(TraceEnd::Faulted);
    }

    /// Whether the recording has ended at a fault, so that its trace is the fault's.
    #[must_use]
    pub const fn faulted(&self) -> bool {
        self.fault
    }

    /// Why the fault's trace ended, once the recording has ended at a fault: `faulted`, or
    /// `memory_full` when the faulted cycle did not fit.
    #[must_use]
    pub fn fault_end(&self) -> Option<TraceEnd> {
        if !self.fault {
            return None;
        }
        self.recordings[self.current].end()
    }

    /// The cycles the fault's trace holds, once the recording has ended at a fault.
    #[must_use]
    pub fn fault_cycles(&self) -> Option<u64> {
        let (start, later) = self.parts()?;
        Some(start.cycles() + later.map_or(0, Recorder::cycles))
    }

    /// The fault's `.trusttrace` file, once the recording has ended at a fault: `identity` and the
    /// recorded image's located variables and tables, the start state of the complete recording
    /// before the faulted one, or of the faulted one when there is none, and the cycles of both,
    /// up to the faulted one, with the variables named as the requests named them.
    #[must_use]
    pub fn fault_file(
        &self,
        identity: &Identity<'_>,
        located: &[Located],
        image: &ImageTables,
    ) -> Option<Vec<u8>> {
        let (start, later) = self.parts()?;
        let records: Vec<&[u8]> = start
            .cycle_records()
            .chain(later.into_iter().flat_map(Recorder::cycle_records))
            .collect();
        let begin = start.start_with(&start.start_forces);
        Some(start.encoded(identity, located, image, &records, &begin, self.tally()?))
    }

    /// The fault's file as [`Self::fault_file`] writes it, with each variable's path and each
    /// method call's instance named by `name`, as [`Recorder::file_named`] names them.
    #[must_use]
    pub fn fault_file_named(
        &self,
        identity: &Identity<'_>,
        located: &[Located],
        image: &ImageTables,
        name: &mut dyn FnMut(&str) -> Option<String>,
    ) -> Option<Vec<u8>> {
        let (start, later) = self.parts()?;
        let named: Vec<Vec<u8>> = start
            .cycle_records()
            .chain(later.into_iter().flat_map(Recorder::cycle_records))
            .map(|record| {
                trust_runtime_core::trace::named_cycle(record, name)
                    .unwrap_or_else(|_| record.to_vec())
            })
            .collect();
        let records: Vec<&[u8]> = named.iter().map(Vec::as_slice).collect();
        let forces = start.named_forces(name);
        let begin = start.start_with(&forces);
        Some(start.encoded(identity, located, image, &records, &begin, self.tally()?))
    }

    /// The fault's trace served part by part, once the recording has ended at a fault: byte for
    /// byte the file [`Self::fault_file_named`] writes with the same names, served as a trace on
    /// demand is ([`Recorder::served`]). The trace takes the records of the recordings it joins
    /// without copying them, so the flight recorder keeps none and is done with; `None`, and the
    /// flight recorder as it was, before a fault.
    pub fn fault_served(
        &mut self,
        identity: &Identity<'_>,
        located: &[Located],
        tables: ImageTables,
        name: &mut dyn FnMut(&str) -> Option<String>,
    ) -> Option<ServedTrace> {
        let tally = self.tally()?;
        let (start, later) = self.parts_mut()?;
        Some(ServedTrace::joined(
            start, later, identity, located, tables, tally, name,
        ))
    }

    /// The recording the fault's trace starts from, and the faulted one after it when the trace
    /// joins two; none before a fault.
    fn parts(&self) -> Option<(&Recorder, Option<&Recorder>)> {
        if !self.faulted() {
            return None;
        }
        let faulted = &self.recordings[self.current];
        Some(if self.joined {
            (&self.recordings[1 - self.current], Some(faulted))
        } else {
            (faulted, None)
        })
    }

    /// The recordings [`Self::parts`] gives, for the served trace to take their records.
    fn parts_mut(&mut self) -> Option<(&mut Recorder, Option<&mut Recorder>)> {
        if !self.fault {
            return None;
        }
        let (current, joined) = (self.current, self.joined);
        let [first, second] = &mut self.recordings;
        let (faulted, full) = if current == 0 {
            (first, second)
        } else {
            (second, first)
        };
        Some(if joined {
            (full, Some(faulted))
        } else {
            (faulted, None)
        })
    }

    /// The fault's trace's count of cycles, its end, the faulted recording's, and its origin.
    fn tally(&self) -> Option<Tally> {
        Some(Tally {
            cycles: self.fault_cycles()?,
            end: self.recordings[self.current].end()?,
            origin: TraceOrigin::FlightRecorder,
        })
    }
}

#[cfg(test)]
mod tests;
