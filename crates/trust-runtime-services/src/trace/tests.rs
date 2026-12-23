//! A recording's goals, its start state and cycles, and its ends (specification 48 RU-59), each read
//! back from the file it gives (Appendix C).

use alloc::vec;
use alloc::vec::Vec;

use smol_str::SmolStr;
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::io_address::IoAddress;
use trust_runtime_core::native::image::Image;
use trust_runtime_core::native::reflect::Located as NativeLocated;
use trust_runtime_core::trace::{decode, Change, ChangeKind, CycleFaultSite, IoArea, Trace};
use trust_runtime_core::value::Value;

use super::*;

/// Areas of 2 (`%I`), 4 (`%Q`), 0, 8, 0 and 16 bytes; two tasks; a 10 ms resource; a 20 ms task.
pub(super) fn sizes() -> Sizes {
    Sizes {
        areas: [2, 4, 0, 8, 0, 16],
        tasks: 2,
        cycle_interval: Duration::from_millis(10),
        task_interval: Some(Duration::from_millis(20)),
    }
}

pub(super) fn identity() -> Identity<'static> {
    Identity {
        image_sha256: [0x11; 32],
        sources_hash: [0x22; 32],
        target: 3,
        runtime_version: "0.44.1",
        runtime_id: "pc-1",
        platform: "linux-x64",
        resource: "Cell",
        task: None,
        started_utc_ms: 1_795_000_000_000,
    }
}

pub(super) fn image() -> ImageTables {
    ImageTables {
        areas: vec![1],
        tasks: vec![2, 2],
        iobind: vec![3],
        symbols: vec![4],
        types: vec![5],
        strings: vec![0],
        library: None,
    }
}

pub(super) fn ms(millis: i64) -> Duration {
    Duration::from_millis(millis)
}

/// The served trace's file, read in parts of `part` bytes from offset 0.
pub(super) fn read_in_parts(served: &ServedTrace, part: usize) -> Vec<u8> {
    let mut file = Vec::new();
    let mut out = vec![0xEE; part];
    loop {
        let count = served.part(file.len(), &mut out);
        if count == 0 {
            break;
        }
        file.extend_from_slice(&out[..count]);
    }
    file
}

/// A screen's write of the `INT` `Main.x`: 8 bytes of header and 19 of data, 32 bytes padded.
pub(super) const WRITE: ChangeRef<'static> = ChangeRef::VariableWrite {
    path: "Main.x",
    type_name: "INT",
    value: &[0x2A, 0],
};

/// A cycle at `at` milliseconds with the activations of `tasks`, the images given, and no change.
fn cycle(recorder: &mut Recorder, at: i64, tasks: &[u32], inputs: &[u8], outputs: &[u8]) -> bool {
    recorder.begin_cycle(ms(at), 100 + u64::try_from(at).unwrap());
    for task in tasks {
        recorder.activation(*task, ms(at).as_nanos());
    }
    recorder.inputs(inputs);
    recorder.outputs(outputs);
    recorder.end_cycle(None)
}

fn read(recorder: &Recorder) -> Trace {
    let file = recorder
        .file(&identity(), &[], &image())
        .expect("an ended recording");
    let decoded = decode(&file).expect("a trace");
    assert_eq!(decoded.damaged_cycle, None);
    decoded.trace
}

#[test]
fn a_recording_holds_its_start_and_every_cycle_as_they_ran() {
    // Catches a start state, a change, an activation, a reading or an image recorded in the wrong
    // place or cycle. Three cycles from the runtime's cycle 41, at 0, 10 and 20 ms.
    let mut recorder = Recorder::arm(Goal::Cycles(3), sizes(), Budget::COMPUTER).unwrap();
    assert_eq!(recorder.begin_cycle(ms(0), 41), Begin::First);
    for (id, fill) in [(1, 0xA0), (2, 0xB0), (4, 0x40), (6, 0x60)] {
        let area = recorder.start_area(id).expect("a reserved area");
        for (offset, byte) in area.iter_mut().enumerate() {
            *byte = fill + u8::try_from(offset).unwrap();
        }
    }
    assert!(recorder.start_area(7).is_none());
    recorder.start_force(
        ChangeSource::ControlLink,
        &ChangeRef::VariableForce {
            path: "Main.limit",
            type_name: "REAL",
            value: &21.5f32.to_le_bytes(),
        },
    );
    recorder.change(ChangeSource::Screen, &WRITE);
    recorder.activation(0, 0);
    recorder.wall_clock(1_795_000_000_123);
    recorder.inputs(&[1, 0]);
    recorder.outputs(&[0, 0, 0x2A, 0]);
    assert!(!recorder.end_cycle(None));
    assert!(!cycle(&mut recorder, 10, &[0, 1], &[0, 1], &[0; 4]));
    assert!(cycle(&mut recorder, 20, &[0], &[0, 0], &[0; 4]));
    assert_eq!(recorder.begin_cycle(ms(30), 44), Begin::Ended);

    let trace = read(&recorder);
    assert_eq!(trace.meta.end, TraceEnd::Complete);
    assert_eq!(trace.meta.cycle_count, 3);
    assert_eq!(trace.meta.first_cycle, 41);
    assert_eq!(trace.meta.cycle_interval_ns, 10_000_000);
    assert_eq!(trace.meta.origin, TraceOrigin::OnDemand);
    assert_eq!(trace.image, image());
    assert_eq!(
        trace.start.areas,
        vec![
            (1, vec![0xA0, 0xA1]),
            (2, vec![0xB0, 0xB1, 0xB2, 0xB3]),
            (3, vec![]),
            (4, (0x40..0x48).collect()),
            (5, vec![]),
            (6, (0x60..0x70).collect()),
        ]
    );
    assert_eq!(
        trace.start.forces,
        vec![Change {
            source: ChangeSource::ControlLink,
            kind: ChangeKind::VariableForce {
                path: "Main.limit".into(),
                type_name: "REAL".into(),
                value: 21.5f32.to_le_bytes().to_vec(),
            },
        }]
    );
    let first = &trace.cycles[0];
    assert_eq!(first.time_ns, 0);
    assert_eq!(first.activations, vec![Activation { task: 0, now_ns: 0 }]);
    assert_eq!(first.wall_clock_ms, vec![1_795_000_000_123]);
    assert_eq!(
        first.changes,
        vec![Change {
            source: ChangeSource::Screen,
            kind: ChangeKind::VariableWrite {
                path: "Main.x".into(),
                type_name: "INT".into(),
                value: vec![0x2A, 0],
            },
        }]
    );
    assert_eq!(
        (first.inputs.as_slice(), first.outputs.as_slice()),
        (&[1, 0][..], &[0, 0, 0x2A, 0][..])
    );
    let second = &trace.cycles[1];
    assert_eq!(second.time_ns, 10_000_000);
    assert_eq!(
        second.activations,
        vec![
            Activation {
                task: 0,
                now_ns: 10_000_000
            },
            Activation {
                task: 1,
                now_ns: 10_000_000
            }
        ]
    );
    assert!(second.changes.is_empty() && second.wall_clock_ms.is_empty());
    assert_eq!(trace.cycles[2].time_ns, 20_000_000);
}

#[test]
fn a_recording_holds_the_programs_own_bytes_of_longer_images() {
    // Specification 44 §12.2: after an online change that removed the last inputs and outputs the drivers
    // still exchange the bytes of the program before, here 2 more each way than the 2 and 4 that the
    // program has. The recording, whose replay runs the program alone, holds the program's. Catches every
    // recording that ended at once, "memory full", after such a change, a fault's too.
    let mut recorder = Recorder::arm(Goal::Cycles(1), sizes(), Budget::COMPUTER).unwrap();
    let ended = cycle(&mut recorder, 0, &[0], &[1, 2, 7, 7], &[3, 4, 5, 6, 8, 8]);
    assert!(ended);
    let trace = read(&recorder);
    assert_eq!(trace.meta.end, TraceEnd::Complete);
    assert_eq!(trace.cycles[0].inputs, [1, 2]);
    assert_eq!(trace.cycles[0].outputs, [3, 4, 5, 6]);
}

#[test]
fn a_duration_goal_records_the_cycles_within_it() {
    // Catches a duration counted inclusively or from the wrong cycle: of the cycles at 0, 10 and 20
    // ms, those within 20 ms of the first are the first two; the one at 20 ms is past it.
    let mut recorder = Recorder::arm(Goal::Duration(ms(20)), sizes(), Budget::COMPUTER).unwrap();
    for at in [0, 10] {
        assert!(!cycle(&mut recorder, at, &[0], &[0, 0], &[0; 4]));
    }
    assert_eq!(recorder.begin_cycle(ms(20), 2), Begin::Ended);
    let trace = read(&recorder);
    assert_eq!(
        (trace.meta.end, trace.meta.cycle_count),
        (TraceEnd::Complete, 2)
    );
}

#[test]
fn a_task_goal_records_every_cycle_until_the_tasks_runs() {
    // Catches a task goal that records only the task's cycles, or counts the resource's: task 1 of
    // 20 ms runs in the cycles at 0 and 20 ms, so its two runs take three cycles of 10 ms.
    let goal = Goal::TaskRuns { task: 1, runs: 2 };
    let mut recorder = Recorder::arm(goal, sizes(), Budget::COMPUTER).unwrap();
    assert!(!cycle(&mut recorder, 0, &[0, 1], &[0, 0], &[0; 4]));
    assert!(!cycle(&mut recorder, 10, &[0], &[0, 0], &[0; 4]));
    assert!(cycle(&mut recorder, 20, &[0, 1], &[0, 0], &[0; 4]));
    let trace = read(&recorder);
    assert_eq!(
        (trace.meta.end, trace.meta.cycle_count),
        (TraceEnd::Complete, 3)
    );
    assert_eq!(trace.cycles[1].activations.len(), 1);
}

#[test]
fn a_faulted_cycle_is_the_last_and_holds_its_fault() {
    // Catches a recording that drops the faulted cycle or records on after it, and a faulted cycle
    // recorded without the inputs its scan sampled, which a replay gives the faulting scan.
    let mut recorder = Recorder::arm(Goal::Cycles(5), sizes(), Budget::COMPUTER).unwrap();
    assert!(!cycle(&mut recorder, 0, &[0], &[0, 0], &[0; 4]));
    recorder.begin_cycle(ms(10), 1);
    recorder.activation(0, ms(10).as_nanos());
    recorder.inputs(&[0x05, 0x80]);
    let fault = CycleFault {
        code: 3,
        site: CycleFaultSite::Scan {
            pou: 12,
            statement: 345,
        },
    };
    assert!(recorder.end_cycle(Some(fault)));
    assert_eq!(recorder.begin_cycle(ms(20), 2), Begin::Ended);
    let trace = read(&recorder);
    assert_eq!(
        (trace.meta.end, trace.meta.cycle_count),
        (TraceEnd::Faulted, 2)
    );
    assert_eq!(trace.cycles[1].fault, Some(fault));
    assert_eq!(trace.cycles[1].inputs, vec![0x05, 0x80]);
}

#[test]
fn a_cycle_whose_changes_outgrow_their_room_ends_the_recording_memory_full() {
    // Catches a change written past its reserved room, or a cycle kept without it. Room for 32 bytes
    // of changes a cycle holds one screen write (32 bytes), not two.
    let budget = Budget {
        cycle_changes: 32,
        ..Budget::COMPUTER
    };
    let mut recorder = Recorder::arm(Goal::Cycles(5), sizes(), budget).unwrap();
    recorder.begin_cycle(ms(0), 0);
    recorder.change(ChangeSource::Screen, &WRITE);
    assert!(!recorder.end_cycle(None));
    recorder.begin_cycle(ms(10), 1);
    recorder.change(ChangeSource::Screen, &WRITE);
    recorder.change(ChangeSource::Screen, &WRITE);
    assert!(recorder.end_cycle(None));
    let trace = read(&recorder);
    assert_eq!(
        (trace.meta.end, trace.meta.cycle_count),
        (TraceEnd::MemoryFull, 1)
    );
    assert_eq!(trace.cycles[0].changes.len(), 1);
}

#[test]
fn a_trace_without_room_for_the_next_record_ends_memory_full() {
    // Catches a record appended past the trace's reserved room. Two cycles reserve 2 x 104 bytes:
    // 24, two activations (32), the fault (16), the 2-byte input image (16) and the 4-byte output
    // image (16). A cycle of one activation and a 32-byte change takes 24 + 16 + 32 + 16 + 16 = 104;
    // the next, of two activations and that change, 120 more, which do not fit into 208.
    let budget = Budget {
        extra: 0,
        ..Budget::COMPUTER
    };
    let mut recorder = Recorder::arm(Goal::Cycles(2), sizes(), budget).unwrap();
    recorder.begin_cycle(ms(0), 0);
    recorder.change(ChangeSource::Screen, &WRITE);
    recorder.activation(0, 0);
    recorder.inputs(&[0, 0]);
    recorder.outputs(&[0; 4]);
    assert!(!recorder.end_cycle(None));
    recorder.begin_cycle(ms(10), 1);
    recorder.change(ChangeSource::Screen, &WRITE);
    recorder.activation(0, ms(10).as_nanos());
    recorder.activation(1, ms(10).as_nanos());
    recorder.inputs(&[0, 0]);
    recorder.outputs(&[0; 4]);
    assert!(recorder.end_cycle(None));
    let trace = read(&recorder);
    assert_eq!(
        (trace.meta.end, trace.meta.cycle_count),
        (TraceEnd::MemoryFull, 1)
    );
}

#[test]
fn a_recording_ended_inside_a_cycle_keeps_the_cycles_before() {
    // Catches a half-recorded cycle kept when the program pauses, stops or changes inside it.
    let mut recorder = Recorder::arm(Goal::Cycles(5), sizes(), Budget::COMPUTER).unwrap();
    assert!(!cycle(&mut recorder, 0, &[0], &[0, 0], &[0; 4]));
    recorder.begin_cycle(ms(10), 1);
    recorder.change(ChangeSource::Screen, &WRITE);
    recorder.finish(TraceEnd::Paused);
    assert!(recorder.end_cycle(None));
    let trace = read(&recorder);
    assert_eq!(
        (trace.meta.end, trace.meta.cycle_count),
        (TraceEnd::Paused, 1)
    );
}

#[test]
fn arming_more_than_can_be_reserved_is_refused_with_the_bytes_needed() {
    // Catches a recording that starts without its memory, or a refusal that names no figure
    // (specification 48 RU-59, "Memory").
    let huge = Sizes {
        areas: [usize::MAX / 4, 0, 0, 0, 0, 0],
        ..sizes()
    };
    let refused = Recorder::arm(Goal::Cycles(1), huge, Budget::COMPUTER).unwrap_err();
    let ReserveError::InsufficientMemory { needed } = refused;
    assert!(needed >= usize::MAX / 4);
    assert!(alloc::format!("{refused}").contains(&alloc::format!("{needed} bytes")));
}

#[test]
fn an_address_change_and_a_method_call_read_back_as_recorded() {
    // Catches the address and method-call kinds recorded otherwise than the file reads them.
    let mut recorder = Recorder::arm(Goal::Cycles(1), sizes(), Budget::COMPUTER).unwrap();
    recorder.begin_cycle(ms(0), 0);
    recorder.change(
        ChangeSource::ControlLink,
        &ChangeRef::AddressWrite {
            area: IoArea::Memory,
            bit: None,
            offset: 4,
            further: &[],
            bytes: &[7, 8],
        },
    );
    recorder.change(
        ChangeSource::ControlStudio,
        &ChangeRef::MethodCall {
            instance: "Main.Heating",
            interface: "Plant.ISequence",
            method: "Start",
            inputs: &[("Setpoint", "21.5")],
            readings: &[],
        },
    );
    assert!(recorder.end_cycle(None));
    let changes: Vec<ChangeKind> = read(&recorder).cycles[0]
        .changes
        .iter()
        .map(|change| change.kind.clone())
        .collect();
    assert_eq!(
        changes,
        vec![
            ChangeKind::AddressWrite {
                area: IoArea::Memory,
                bit: None,
                offset: 4,
                further: vec![],
                bytes: vec![7, 8],
            },
            ChangeKind::MethodCall {
                instance: "Main.Heating".into(),
                interface: "Plant.ISequence".into(),
                method: "Start".into(),
                inputs: vec![("Setpoint".into(), "21.5".into())],
                readings: vec![],
            },
        ]
    );
}

/// The stand-in reads two variables by name. Forces take their types from the fixture's image.
pub(super) struct Variables;

impl CompiledVariables for Variables {
    fn read_named(&self, name: &str) -> Result<Value, RuntimeError> {
        Err(RuntimeError::UndefinedVariable(name.into()))
    }

    fn read_named_bytes(
        &self,
        name: &str,
        out: &mut [u8],
    ) -> Result<(usize, SmolStr), RuntimeError> {
        let (bytes, type_name): (&[u8], &'static str) = match name {
            "Main.x" => (&[0x2A, 0], "INT"),
            "Main.text" => (&[b'a'; 300], "STRING(298)"),
            _ => return Err(RuntimeError::UndefinedVariable(name.into())),
        };
        let out = out
            .get_mut(..bytes.len())
            .ok_or_else(|| RuntimeError::ControlError(SmolStr::new_static("too long")))?;
        out.copy_from_slice(bytes);
        Ok((bytes.len(), SmolStr::new_static(type_name)))
    }

    fn write_named(&mut self, name: &str, _value: &Value) -> Result<(), RuntimeError> {
        Err(RuntimeError::UndefinedVariable(name.into()))
    }

    fn write_retained(&mut self, label: &str, _value: &Value) -> Result<(), RuntimeError> {
        Err(RuntimeError::UndefinedVariable(label.into()))
    }

    fn write_member(
        &mut self,
        _instance: u32,
        member: &str,
        _value: &Value,
    ) -> Result<(), RuntimeError> {
        Err(RuntimeError::UndefinedVariable(member.into()))
    }

    fn write_image(&mut self, _address: &IoAddress, _value: Value) -> Result<(), RuntimeError> {
        Err(RuntimeError::InvalidExecutionState)
    }

    fn program_image(&self) -> Image<'_> {
        static IMAGE: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        Image::parse(IMAGE.get_or_init(crate::live_values::typed_fixture::image)).unwrap()
    }

    fn read_located(&self, _at: &NativeLocated) -> Result<Value, RuntimeError> {
        Err(RuntimeError::InvalidExecutionState)
    }

    fn write_located(&mut self, _at: &NativeLocated, _value: &Value) -> Result<(), RuntimeError> {
        Err(RuntimeError::InvalidExecutionState)
    }
}

#[test]
fn a_write_from_outside_is_recorded_as_the_bytes_the_variable_then_holds() {
    // Specification 48 RU-59: a variable's write is recorded with its path, its type's name and its
    // bytes at the declared size, read back after the runtime applied it. Catches a write recorded
    // without its bytes or type, and one recorded outside a cycle.
    let mut recorder = Recorder::arm(Goal::Cycles(1), sizes(), Budget::COMPUTER).unwrap();
    recorder.written(ChangeSource::ControlLink, "Main.x", &Variables);
    recorder.begin_cycle(ms(0), 0);
    recorder.written(ChangeSource::ControlLink, "Main.x", &Variables);
    assert!(recorder.end_cycle(None));
    assert_eq!(
        read(&recorder).cycles[0].changes,
        vec![Change {
            source: ChangeSource::ControlLink,
            kind: ChangeKind::VariableWrite {
                path: "Main.x".into(),
                type_name: "INT".into(),
                value: vec![0x2A, 0],
            },
        }]
    );
}

#[test]
fn a_written_value_longer_than_its_room_ends_the_recording_memory_full() {
    // Catches a value cut to its room, which a replay would write wrong: with room for 256 bytes of
    // value, the 300-byte text is not recorded, and the recording ends with the cycles before.
    let budget = Budget {
        value: 256,
        ..Budget::COMPUTER
    };
    let mut recorder = Recorder::arm(Goal::Cycles(3), sizes(), budget).unwrap();
    assert!(!cycle(&mut recorder, 0, &[0], &[0, 0], &[0; 4]));
    recorder.begin_cycle(ms(10), 1);
    recorder.written(ChangeSource::Plant, "Main.text", &Variables);
    assert!(recorder.end_cycle(None));
    let trace = read(&recorder);
    assert_eq!(
        (trace.meta.end, trace.meta.cycle_count),
        (TraceEnd::MemoryFull, 1)
    );
}

#[test]
fn a_force_is_recorded_once_where_it_is_set_or_released_and_not_in_the_first_cycle() {
    // Specification 48 RU-59: a force is recorded in the cycle it is set or released before, as the
    // bytes of the force or by its path. The trace's first cycle records none: its
    // start state holds the forces in effect. Here the INT `Level` (42) is forced in the first and
    // second cycles and released in the second; lost force changes then end the recording
    // memory_full with the cycles before. Catches a force recorded twice, once in the start state
    // and once as the first cycle's change, a release recorded without its path, and lost changes
    // passed over.
    use crate::live_values::apply::ForceEffect;
    use crate::live_values::queues::{ForcedVarTarget, PendingVarTarget};

    let target = ForcedVarTarget::Global("Level".into());
    let mut recorder = Recorder::arm(Goal::Cycles(5), sizes(), Budget::COMPUTER).unwrap();
    recorder.begin_cycle(ms(0), 0);
    recorder.forced(
        ChangeSource::ControlLink,
        ForceEffect::VariableSet(&target, &Value::LInt(42)),
        &Variables,
    );
    assert!(!recorder.end_cycle(None));
    recorder.begin_cycle(ms(10), 1);
    recorder.forced(
        ChangeSource::ControlLink,
        ForceEffect::VariableSet(&target, &Value::LInt(42)),
        &Variables,
    );
    recorder.forced(
        ChangeSource::ControlLink,
        ForceEffect::VariableReleased(&target),
        &Variables,
    );
    recorder.written_target(
        ChangeSource::ControlLink,
        &PendingVarTarget::Global("Main.x".into()),
        &Variables,
    );
    assert!(!recorder.end_cycle(None));
    recorder.begin_cycle(ms(20), 2);
    recorder.force_changes_lost();
    assert!(recorder.end_cycle(None));

    let trace = read(&recorder);
    assert_eq!(
        (trace.meta.end, trace.cycles.len()),
        (TraceEnd::MemoryFull, 2)
    );
    assert_eq!(trace.cycles[0].changes, vec![]);
    let control = |kind| Change {
        source: ChangeSource::ControlLink,
        kind,
    };
    assert_eq!(
        trace.cycles[1].changes,
        vec![
            control(ChangeKind::VariableForce {
                path: "Level".into(),
                type_name: "INT".into(),
                value: vec![0x2A, 0],
            }),
            control(ChangeKind::VariableRelease {
                path: "Level".into(),
            }),
            control(ChangeKind::VariableWrite {
                path: "Main.x".into(),
                type_name: "INT".into(),
                value: vec![0x2A, 0],
            }),
        ]
    );
}

#[test]
fn a_write_between_two_cycles_is_the_next_cycles_and_none_is_before_the_first() {
    // Specification 48 RU-59: a screen writes between two scans, so its write is the next cycle's;
    // one made before the trace's first cycle is in its start state, and one after the recording
    // ended is not recorded. Here a screen writes `Main.x` (INT 42, the bytes 2A 00) before the
    // first cycle, between the two, and after the end. Catches a write between two cycles lost,
    // which every screen's write is, and one recorded before the first cycle or after the end.
    let mut recorder = Recorder::arm(Goal::Cycles(2), sizes(), Budget::COMPUTER).unwrap();
    recorder.written(ChangeSource::Screen, "Main.x", &Variables);
    assert!(!cycle(&mut recorder, 0, &[0], &[0, 0], &[0; 4]));
    recorder.written(ChangeSource::Screen, "Main.x", &Variables);
    assert!(cycle(&mut recorder, 10, &[0], &[0, 0], &[0; 4]));
    recorder.written(ChangeSource::Screen, "Main.x", &Variables);

    let trace = read(&recorder);
    assert_eq!(trace.cycles[0].changes, vec![]);
    assert_eq!(
        trace.cycles[1].changes,
        vec![Change {
            source: ChangeSource::Screen,
            kind: ChangeKind::VariableWrite {
                path: "Main.x".into(),
                type_name: "INT".into(),
                value: vec![0x2A, 0],
            },
        }]
    );
}

#[test]
fn the_file_names_each_variable_as_the_debugger_names_it() {
    // Appendix C, C.6: a trace names each variable and each method call's instance as the debugger
    // names it, whatever form the request named it in. The recording keeps `main.limit`,
    // `main.x`, `main.heating` and `tank.level` as given; its file names the first three `Main.limit`,
    // `Main.x` and `Main.Heating`, and keeps `tank.level`, which the debugger does not name. The
    // plain file keeps every name as given. Catches a file that keeps the requests' names, a start
    // force or an instance not named, and a name given where the debugger gives none.
    let mut recorder = Recorder::arm(Goal::Cycles(1), sizes(), Budget::COMPUTER).unwrap();
    assert_eq!(recorder.begin_cycle(ms(0), 7), Begin::First);
    recorder.start_force(
        ChangeSource::ControlLink,
        &ChangeRef::VariableForce {
            path: "main.limit",
            type_name: "REAL",
            value: &21.5f32.to_le_bytes(),
        },
    );
    let write = |path| ChangeRef::VariableWrite {
        path,
        type_name: "INT",
        value: &[0x2A, 0],
    };
    recorder.change(ChangeSource::Screen, &write("main.x"));
    recorder.change(
        ChangeSource::ControlLink,
        &ChangeRef::MethodCall {
            instance: "main.heating",
            interface: "ISequence",
            method: "Start",
            inputs: &[("Setpoint", "21.5")],
            readings: &[],
        },
    );
    recorder.change(ChangeSource::Plant, &write("tank.level"));
    recorder.activation(0, 0);
    recorder.inputs(&[0, 0]);
    recorder.outputs(&[0; 4]);
    assert!(recorder.end_cycle(None));

    let mut debugger = |path: &str| -> Option<String> {
        match path {
            "main.limit" => Some("Main.limit".into()),
            "main.x" => Some("Main.x".into()),
            "main.heating" => Some("Main.Heating".into()),
            _ => None,
        }
    };
    let file = recorder
        .file_named(&identity(), &[], &image(), &mut debugger)
        .expect("an ended recording");
    let trace = decode(&file).expect("a trace").trace;
    let names = |trace: &Trace| -> Vec<String> {
        let start = trace.start.forces.iter();
        start
            .chain(&trace.cycles[0].changes)
            .map(|change| match &change.kind {
                ChangeKind::VariableWrite { path, .. }
                | ChangeKind::VariableForce { path, .. }
                | ChangeKind::VariableRelease { path } => path.clone(),
                ChangeKind::MethodCall { instance, .. } => instance.clone(),
                other => panic!("no change of {other:?} was recorded"),
            })
            .collect()
    };
    assert_eq!(
        names(&trace),
        ["Main.limit", "Main.x", "Main.Heating", "tank.level"]
    );
    assert_eq!(
        names(&read(&recorder)),
        ["main.limit", "main.x", "main.heating", "tank.level"]
    );
    let ChangeKind::MethodCall { inputs, .. } = &trace.cycles[0].changes[1].kind else {
        panic!("the method call is the cycle's second change");
    };
    assert_eq!(inputs, &[(String::from("Setpoint"), String::from("21.5"))]);
}

#[test]
fn a_change_between_two_cycles_is_the_next_cycles_and_none_is_before_the_first() {
    // Specification 48 RU-59: a change made between two cycles, such as a method call, is the next
    // cycle's; one made before the trace's first cycle is in its start state, and one after the
    // recording ended is not recorded. Here `Start` of `Main.Heating`'s ISequence, with the literal
    // 21.5 for `Setpoint`, is called before the first cycle, between the two, where it reads the
    // wall clock at 1,795,000,000,123 and 1,795,000,000,124 ms, and after the end. Catches a call
    // recorded in the cycle before, recorded where the start state already holds it, lost between
    // two cycles, and recorded without its inputs' literals or the readings it made.
    use crate::method_call::MethodCall;

    let call = MethodCall {
        instance: "main.heating".into(),
        interface: "ISequence".into(),
        method: "Start".into(),
        inputs: vec![("Setpoint".into(), Value::LReal(21.5))],
        literals: vec!["21.5".into()],
    };
    let mut recorder = Recorder::arm(Goal::Cycles(2), sizes(), Budget::COMPUTER).unwrap();
    recorder.method_called(ChangeSource::ControlLink, "Main.Heating", &call, &[]);
    assert!(!cycle(&mut recorder, 0, &[0], &[0, 0], &[0; 4]));
    recorder.method_called(
        ChangeSource::ControlLink,
        "Main.Heating",
        &call,
        &[1_795_000_000_123, 1_795_000_000_124],
    );
    assert!(cycle(&mut recorder, 10, &[0], &[0, 0], &[0; 4]));
    recorder.method_called(ChangeSource::ControlLink, "Main.Heating", &call, &[]);

    let trace = read(&recorder);
    assert_eq!(trace.cycles[0].changes, vec![]);
    assert_eq!(
        trace.cycles[1].changes,
        vec![Change {
            source: ChangeSource::ControlLink,
            kind: ChangeKind::MethodCall {
                instance: "Main.Heating".into(),
                interface: "ISequence".into(),
                method: "Start".into(),
                inputs: vec![("Setpoint".into(), "21.5".into())],
                readings: vec![1_795_000_000_123, 1_795_000_000_124],
            },
        }]
    );
}

#[test]
fn a_budget_follows_the_memory_a_runtime_has_by_one_rule() {
    // Specification 48 RU-59, "Memory": a recording reserves its memory before it begins, and a
    // device's limit is reported, never cut. One rule sizes its rooms on every runtime: a
    // computer's, each at most a share of the memory the runtime has. Worked by hand for a C6
    // with 90,000 bytes free: changes 90,000 / 16 = 5,625, readings 90,000 / 64 / 8 = 175, extra
    // 90,000 / 4 = 22,500, forces 5,625, one value 90,000 / 32 = 2,812, the whole recording within
    // the 90,000. With 64 MiB free every share exceeds a computer's figure, so the rooms are a
    // computer's within the 64 MiB; a runtime that does not know its memory has a computer's
    // budget, without a limit. Catches a share mixed up, a computer that loses room, a chip given
    // a computer's budget, which it could never reserve, and a chip's recording without a limit.
    assert_eq!(
        Budget::for_free(Some(90_000)),
        Budget {
            cycle_changes: 5_625,
            cycle_readings: 175,
            extra: 22_500,
            forces: 5_625,
            value: 2_812,
            limit: Some(90_000),
        }
    );
    assert_eq!(
        Budget::for_free(Some(64 * 1024 * 1024)),
        Budget {
            limit: Some(64 * 1024 * 1024),
            ..Budget::COMPUTER
        }
    );
    assert_eq!(Budget::for_free(None), Budget::COMPUTER);
}

#[test]
fn a_recording_is_refused_before_it_reserves_more_than_the_runtime_has() {
    // Specification 48 RU-59, "Memory": a recording never takes the working memory the runtime
    // keeps. Worked from the recorder itself: a recording of 1,000 cycles of the test's program
    // with a computer's rooms needs N bytes, which it reserves without a limit. Within a limit of
    // exactly N it arms and reserves N; within N - 1 it is refused with the same N, before it
    // reserves anything. Catches a recording sized by its shares alone, whose many cycles take
    // more than the memory the runtime has (checklist G307), and a limit applied one byte off.
    let goal = Goal::Cycles(1_000);
    let needed = Recorder::arm(goal, sizes(), Budget::COMPUTER)
        .expect("a computer's recording arms")
        .reserved_bytes();
    let within = Budget {
        limit: Some(needed),
        ..Budget::COMPUTER
    };
    let armed = Recorder::arm(goal, sizes(), within).expect("a recording within its limit arms");
    assert_eq!(armed.reserved_bytes(), needed);
    let short = Budget {
        limit: Some(needed - 1),
        ..Budget::COMPUTER
    };
    assert_eq!(
        Recorder::arm(goal, sizes(), short).err(),
        Some(ReserveError::InsufficientMemory { needed })
    );
}
