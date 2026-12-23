//! The kernel's side of a compiled program (specification 44 §8, §10): admission, the starting
//! memory, the scan's task schedule, the process image bindings and the faults, with stand-in
//! modules written against the interface.

use alloc::vec;
use alloc::vec::Vec;
use core::cell::Cell;
use core::ptr::null;

use trust_plc_abi::kernel::{Entry, WITHOUT_DEBUGGER};
use trust_plc_abi::module::{call_with_own, enter, fault, leave, run};
use trust_plc_abi::{Cx, Fault, FaultCode, RefValue, AREA_INSTANCES};

use super::*;
use crate::native::image::{
    type_kind, AreaRecord, CodeImage, FileRecord, ImageError, ImageWriter, IoBindRecord,
    MemoryFigure, RetainRecord, SectionId, StmtRecord, StringPool, Target, TaskRecord, TypeRecord,
    AREA_HAS_INIT, BACKGROUND_PRIORITY, SYMBOL_PROGRAM,
};

const MS: i64 = 1_000_000;

/// The program `MAIN`: byte 0 counts its scans, byte 1 is the count's lowest bit.
fn count(cx: &mut Cx, view: &[Cell<u8>; 8]) {
    view[0].set(view[0].get().wrapping_add(1));
    view[1].set(view[0].get() & 1);
    let _ = cx;
}

macro_rules! entry {
    ($name:ident, $body:expr) => {
        #[cfg(target_arch = "x86_64")]
        extern "sysv64" fn $name(cx: *mut Cx) -> u32 {
            run(cx, $body)
        }
        #[cfg(not(target_arch = "x86_64"))]
        extern "C" fn $name(cx: *mut Cx) -> u32 {
            run(cx, $body)
        }
    };
}

entry!(counting, |cx, areas| {
    let view: &[Cell<u8>; 8] = areas.view(cx, AREA_INSTANCES)?;
    count(cx, view);
    Ok(())
});

entry!(dividing_by_zero, |cx, _| Err(fault(
    cx,
    FaultCode::DivisionByZero,
    7,
    0,
    0
)));

entry!(nothing, |_, _| Ok(()));

// The program `MAIN` of the interval tests: byte 2 is the interval its activation reads, in ms.
entry!(reading_interval, |cx, areas| {
    let view: &[Cell<u8>; 8] = areas.view(cx, AREA_INSTANCES)?;
    view[2].set(u8::try_from(cx.interval_ns / MS).unwrap_or(u8::MAX));
    Ok(())
});

// The program `MAIN` of the replay tests: byte 0 counts its activations, byte 3 is the logical time
// of its last one, in ms.
entry!(timing, |cx, areas| {
    let view: &[Cell<u8>; 8] = areas.view(cx, AREA_INSTANCES)?;
    view[0].set(view[0].get().wrapping_add(1));
    view[3].set(u8::try_from(cx.now_ns / MS).unwrap_or(u8::MAX));
    Ok(())
});

/// A recursion that does not end: each call counts in byte 0 and calls itself again.
fn deeper(cx: &mut Cx, view: &[Cell<u8>; 8]) -> Result<(), Fault> {
    view[0].set(view[0].get().wrapping_add(1));
    enter(cx)?;
    let result = deeper(cx, view);
    leave(cx);
    result
}

entry!(recursing, |cx, areas| {
    let view: &[Cell<u8>; 8] = areas.view(cx, AREA_INSTANCES)?;
    deeper(cx, view)
});

/// The module of the tests: code offset 0 counts, 16 divides by zero, 32 does nothing, 48 recurses,
/// 56 reads its task's interval, 60 counts and keeps the time of its activation.
struct StandIn;

impl ModuleCode for StandIn {
    fn entry(&self, offset: u32) -> Option<Entry> {
        match offset {
            0 => Some(Entry::from_fn(counting)),
            16 => Some(Entry::from_fn(dividing_by_zero)),
            32 => Some(Entry::from_fn(nothing)),
            48 => Some(Entry::from_fn(recursing)),
            56 => Some(Entry::from_fn(reading_interval)),
            60 => Some(Entry::from_fn(timing)),
            _ => None,
        }
    }
}

/// The binding of `MAIN.OUT` to `%QX0.1`.
pub(crate) fn output_bit() -> IoBindRecord {
    IoBindRecord {
        symbol: 2,
        area: 2,
        size: 0,
        byte: 0,
        bit: 1,
        kind: 0,
        flags: 0,
    }
}

/// An image of `MAIN` in a 10 ms task, its byte 1 bound to `%QX0.1`, whose body is at
/// `body`, with memory figure `total` and stack bound `stack`.
pub(crate) fn image(body: u32, total: u64, stack: u64, target: Target) -> Vec<u8> {
    image_with(body, total, stack, target, output_bit(), 0, 0)
}

/// The image of [`image`] with its one binding `binding` and a marker image of `markers` bytes.
fn image_with(
    body: u32,
    total: u64,
    stack: u64,
    target: Target,
    binding: IoBindRecord,
    markers: u64,
    call_level: u64,
) -> Vec<u8> {
    writer_with(body, total, stack, target, binding, markers, call_level)
        .finish()
        .unwrap()
}

/// The writer of [`image_with`] with every section written, before it finishes the image.
pub(crate) fn writer_with(
    body: u32,
    total: u64,
    stack: u64,
    target: Target,
    binding: IoBindRecord,
    markers: u64,
    call_level: u64,
) -> ImageWriter {
    let mut strings = StringPool::new();
    let main = strings.add("MAIN");
    let count_name = strings.add("MAIN.COUNT");
    let out = strings.add("MAIN.OUT");
    let fast = strings.add("Fast");
    let label = strings.add("main.st");
    let mut writer = ImageWriter::new(target, INTERFACE);
    writer.module(CodeImage {
        code: vec![0; 64],
        rodata: Vec::new(),
        rodata_distance: 64,
    });
    writer.table(
        &[
            EntryRecord {
                kind: EntryKind::ProgramBody as u32,
                index: 0,
                code_offset: body,
            },
            EntryRecord {
                kind: EntryKind::ColdInit as u32,
                index: 0,
                code_offset: 32,
            },
        ],
        &[],
    );
    let area = |id: u8, length: u64, flags: u32| AreaRecord {
        id: u32::from(id),
        length,
        alignment: 8,
        flags,
        init_offset: 0,
    };
    writer.table(
        &[
            area(1, 0, 0),
            area(2, 1, 0),
            area(3, markers, 0),
            area(4, 0, 0),
            area(5, 0, 0),
            area(6, 8, AREA_HAS_INIT),
        ],
        &[],
    );
    writer.section(SectionId::Init, vec![5, 0, 0, 0, 0, 0, 0, 0]);
    writer.table(
        &[TaskRecord {
            name: fast,
            interval_ns: 10 * MS as u64,
            priority: 1,
            single: NONE,
            program_count: 1,
            program_first: 0,
            flags: 0,
        }],
        &0u32.to_le_bytes(),
    );
    writer.table(&[binding], &[]);
    let symbol = |canonical, offset, size, flags, parent| SymbolRecord {
        canonical,
        display: canonical,
        type_index: 0,
        area: 6,
        flags,
        noinit: false,
        hidden: false,
        owner: 0,
        offset,
        size,
        parent,
        pou: NONE,
    };
    writer.table(
        &[
            symbol(main, 0, 8, SYMBOL_PROGRAM, NONE),
            symbol(count_name, 0, 1, 0, 0),
            symbol(out, 1, 1, 0, 0),
        ],
        &[],
    );
    writer.table(
        &[TypeRecord {
            kind: type_kind::USINT,
            name: 0,
            size: 1,
            alignment: 1,
            detail: 0,
            count: 0,
        }],
        &[],
    );
    writer.table::<StmtRecord>(&[], &[]);
    writer.table::<RetainRecord>(&[], &[]);
    writer.table(
        &[FileRecord {
            label,
            source_offset: NONE,
            source_length: 0,
        }],
        &[],
    );
    writer.section(
        SectionId::MemFig,
        MemoryFigure {
            total,
            stack,
            call_level,
            ..MemoryFigure::default()
        }
        .bytes()
        .to_vec(),
    );
    writer.section(SectionId::Strings, strings.into_bytes());
    writer
}

fn device() -> Device {
    Device {
        target: Target::this_cpu().unwrap_or(Target::X86_64),
        program_memory: 1000,
        task_stack: 4096,
        max_statements: 1000,
        trusted_keys: &[],
        components: &crate::components::Component::ALL,
        wall_clock: true,
    }
}

/// A device refuses an image for another CPU, of another interface, needing more memory or more
/// stack than it has, each with both numbers (specification 44 §10.2).
#[test]
fn a_device_refuses_what_it_cannot_run() {
    let device = device();
    let other = if device.target == Target::Rv32imac {
        Target::X86_64
    } else {
        Target::Rv32imac
    };
    assert!(matches!(
        admit(&image(0, 100, 50, other), &device),
        Err(Refusal::Target { .. })
    ));
    assert_eq!(
        admit(&image(0, 5000, 50, device.target), &device).err(),
        Some(Refusal::Memory {
            needs: 5000,
            has: 1000
        })
    );
    assert_eq!(
        admit(&image(0, 100, 8192, device.target), &device).err(),
        Some(Refusal::Stack {
            needs: 8192,
            has: 4096
        })
    );
    // An image of interface version 1, which has no kernel function `read_real`.
    let mut interface = image(0, 100, 50, device.target);
    interface[18] = 1;
    let end = HEADER + 16 * u32::from_le_bytes(interface[112..116].try_into().unwrap()) as usize;
    let crc = crate::crc32::checksum(&interface[12..end]);
    interface[8..12].copy_from_slice(&crc.to_le_bytes());
    assert_eq!(
        admit(&interface, &device).err(),
        Some(Refusal::Interface { image: 1 })
    );
    assert!(admit(&image(0, 100, 50, device.target), &device).is_ok());
}

/// Specification 44 §10.2 checks the header (step 2) before the section table (step 3), and the
/// first failure names its reason. A later toolchain's image, of the next interface version and
/// with a section that this kernel does not know (id 99 here), is refused for its interface, with
/// step 2's message; one for another CPU is refused for its target, and one that links another
/// program library for its library. A path that reads an image before it admits it gives the same
/// reasons. Catches an admission or a reader that takes the section table before the header's
/// numbers, which answered each with "image has unknown section 99".
#[test]
fn a_device_names_the_header_before_the_sections() {
    let device = device();
    let other = if device.target == Target::Rv32imac {
        Target::X86_64
    } else {
        Target::Rv32imac
    };
    // The image with its first section's id set to 99 and its CRC written again.
    let unknown_section = |mut bytes: Vec<u8>| {
        let table = u32::from_le_bytes(bytes[116..120].try_into().unwrap()) as usize;
        let count = u32::from_le_bytes(bytes[112..116].try_into().unwrap()) as usize;
        bytes[table..table + 4].copy_from_slice(&99u32.to_le_bytes());
        let crc = crate::crc32::checksum(&bytes[12..table + 16 * count]);
        bytes[8..12].copy_from_slice(&crc.to_le_bytes());
        bytes
    };
    let mut later = image(0, 100, 50, device.target);
    let next = u16::try_from(trust_plc_abi::INTERFACE_VERSION + 1).unwrap();
    later[18..20].copy_from_slice(&next.to_le_bytes());
    // Both steps' reasons, of the admission and of `read` alone, which must be the same.
    let refusal_of = |bytes: &[u8]| {
        let refusal = admit(bytes, &device).err();
        assert_eq!(read(bytes, &device).err(), refusal);
        refusal
    };
    let refusal = refusal_of(&unknown_section(later));
    assert_eq!(refusal, Some(Refusal::Interface { image: next }));
    assert_eq!(
        alloc::format!("{}", refusal.unwrap()),
        alloc::format!(
            "kernel interface {next} required, this runtime has {}: rebuild the project",
            trust_plc_abi::INTERFACE_VERSION
        )
    );
    let foreign = unknown_section(image(0, 100, 50, other));
    assert!(matches!(refusal_of(&foreign), Some(Refusal::Target { .. })));
    let mut library = image(0, 100, 50, device.target);
    library[96] ^= 0xFF;
    assert!(matches!(
        refusal_of(&unknown_section(library)),
        Some(Refusal::Library { .. })
    ));
    // With the header right, the unknown section is the reason (step 3).
    assert_eq!(
        refusal_of(&unknown_section(image(0, 100, 50, device.target))),
        Some(Refusal::Image(ImageError::UnknownSection(99)))
    );
}

/// This kernel does not run library code (specification 44 §8.11), which the kernel interface
/// version 11 brings: a device refuses an image with library code's tables, whose block families
/// would never run, and says to rebuild the project. The refusal follows step 5, whose checks name
/// a broken table first, and an image of a later interface is refused for that at step 2. Catches a
/// program admitted without the code it needs, and a refusal that hides the reason of another step.
#[test]
fn a_device_refuses_library_code_that_it_does_not_run() {
    let device = device();
    let all = [SectionId::Families, SectionId::Kinds, SectionId::Instances];
    // The image with these tables of no record each: their count and the reserved word.
    let with_tables = |tables: &[SectionId]| {
        let mut writer = writer_with(0, 100, 50, device.target, output_bit(), 0, 0);
        for &id in tables {
            writer.section(id, vec![0; 8]);
        }
        writer.finish().unwrap()
    };
    let refusal = admit(&with_tables(&all), &device).err();
    assert_eq!(refusal, Some(Refusal::LibraryCode));
    assert_eq!(
        alloc::format!("{}", refusal.unwrap()),
        "the program holds library code, which this runtime does not run: rebuild the project with \
         this release's toolchain"
    );
    assert_eq!(
        admit(&with_tables(&all[..1]), &device).err(),
        Some(Refusal::Image(ImageError::MissingSection(SectionId::Kinds)))
    );
    // The header's interface one later, and its CRC over the header and the section table again.
    let mut later = with_tables(&all);
    let next = u16::try_from(trust_plc_abi::INTERFACE_VERSION + 1).unwrap();
    later[18..20].copy_from_slice(&next.to_le_bytes());
    let table = u32::from_le_bytes(later[116..120].try_into().unwrap()) as usize;
    let count = u32::from_le_bytes(later[112..116].try_into().unwrap()) as usize;
    let crc = crate::crc32::checksum(&later[12..table + 16 * count]);
    later[8..12].copy_from_slice(&crc.to_le_bytes());
    assert_eq!(
        admit(&later, &device).err(),
        Some(Refusal::Interface { image: next })
    );
}

/// Specification 44 §10.2, step 2: an image that links another program library is refused with
/// both hashes, and the message says to rebuild with this release's toolchain; an image that the
/// tests write links this kernel's. Catches a header whose library is never compared.
#[test]
fn a_device_refuses_an_image_of_another_program_library() {
    let device = device();
    let mut other = image(0, 100, 50, device.target);
    other[96..112].fill(0xAB);
    let end = HEADER + 16 * u32::from_le_bytes(other[112..116].try_into().unwrap()) as usize;
    let crc = crate::crc32::checksum(&other[12..end]);
    other[8..12].copy_from_slice(&crc.to_le_bytes());
    let kernel = crate::native::library::library_hash(
        crate::native::library::PROGRAM_LIBRARY,
        device.target,
    );
    let refusal = admit(&other, &device).err();
    assert_eq!(
        refusal,
        Some(Refusal::Library {
            image: [0xAB; 16],
            kernel
        })
    );
    let message = alloc::format!("{}", refusal.expect("a refusal"));
    assert!(
        message.starts_with(
            "the program was built with another program library (abababababababababababababababab)"
        ),
        "{message}"
    );
    assert!(
        message.ends_with("rebuild the project with this release's toolchain"),
        "{message}"
    );
}

/// Specification 44 §10.2, step 5: an I/O binding must lie inside its process image. The output
/// image of the fixture is 1 byte: `%QX0.1` and `%QB0` lie inside it, `%QX1.0` (byte 1) and
/// `%QW0` (bytes 0 and 1) do not, and are refused by the binding's index. Catches a binding checked
/// only for its area's number, and a word's width taken as one byte.
#[test]
fn a_device_refuses_a_binding_outside_its_process_image() {
    let device = device();
    let binding = |size, byte, bit| IoBindRecord {
        symbol: 2,
        area: 2,
        size,
        byte,
        bit,
        kind: 0,
        flags: 0,
    };
    for (size, byte, bit, inside) in [
        (0, 0, 1, true),
        (1, 0, 0, true),
        (0, 1, 0, false),
        (2, 0, 0, false),
    ] {
        let bytes = image_with(0, 100, 50, device.target, binding(size, byte, bit), 0, 0);
        let admitted = admit(&bytes, &device);
        if inside {
            assert!(
                admitted.is_ok(),
                "{size} {byte} {bit}: {:?}",
                admitted.err()
            );
        } else {
            assert_eq!(
                admitted.err(),
                Some(Refusal::Binding(0)),
                "{size} {byte} {bit}"
            );
        }
    }
}

const HEADER: usize = crate::native::image::HEADER_BYTES;

/// The interface version of the images the tests write, the kernel's own.
#[allow(clippy::cast_possible_truncation)]
const INTERFACE: u16 = trust_plc_abi::INTERFACE_VERSION as u16;

/// A cold start copies the starting memory (the count starts at 5); a scan runs a due task's
/// program and publishes its bound output: at 10 ms the count is 6 and bit 1 of `%QB0` is 0, at
/// 20 ms 7 and 1, at 25 ms the task is not due and nothing changes.
#[test]
fn a_scan_runs_the_due_tasks_and_publishes_the_bound_outputs() {
    let device = device();
    let bytes = image(0, 100, 50, device.target);
    let image = admit(&bytes, &device).unwrap();
    let mut program = NativeProgram::new(image, StandIn, &device, &WITHOUT_DEBUGGER).unwrap();
    program.cold_start(Duration::ZERO).unwrap();
    let mut byte = [0u8; 2];
    program.read(AREA_INSTANCES, 0, &mut byte);
    assert_eq!(byte, [5, 0]);
    let scan = |program: &mut NativeProgram<'_, StandIn>, ms: i64| {
        program
            .scan(Duration::from_nanos(ms * MS), &mut NoHooks)
            .unwrap();
        let mut bytes = [0u8; 2];
        program.read(AREA_INSTANCES, 0, &mut bytes);
        (bytes[0], program.outputs[0])
    };
    assert_eq!(scan(&mut program, 10), (6, 0));
    assert_eq!(scan(&mut program, 20), (7, 0b10));
    assert_eq!(scan(&mut program, 25), (7, 0b10));
    assert_eq!(scan(&mut program, 30), (8, 0));
}

// A call with one `DINT` of its own that something refers to: byte 2 is the number of its first byte.
entry!(numbering, |cx, areas| {
    let view: &[Cell<u8>; 8] = areas.view(cx, AREA_INSTANCES)?;
    let own = Cell::new(0i32);
    call_with_own(cx, 0, null(), &own, |cx| {
        let reference = areas.refer(cx, &own, RefValue::VARIABLE)?;
        view[2].set(u8::try_from(reference.offset).unwrap_or(u8::MAX));
        Ok(())
    })
});

/// A module whose entries, its cold-start initialization too, are all [`numbering`].
struct Numbering;

impl ModuleCode for Numbering {
    fn entry(&self, _offset: u32) -> Option<Entry> {
        Some(Entry::from_fn(numbering))
    }
}

/// The numbers of the calls' own variables go on through a program's restarts and into the program
/// of an online change, whose initialization takes numbers before its first scan (specification 44
/// §7.3): each call has 4 bytes, so it takes 5 numbers and the calls start at 0, 5, 10 and so on.
/// Catches a count that starts again at a restart or in the new program, or that the new program
/// gets after its initialization: a pointer that a variable marked `noinit`, or an instance's
/// `FB_init`, kept from an ended call would then name a variable of a later one.
#[test]
fn the_numbers_of_calls_go_on_over_restarts_and_an_online_change() {
    let device = device();
    let bytes = image(0, 100, 50, device.target);
    let program = || {
        let image = admit(&bytes, &device).unwrap();
        NativeProgram::new(image, Numbering, &device, &WITHOUT_DEBUGGER).unwrap()
    };
    let number = |program: &NativeProgram<'_, Numbering>| {
        let mut byte = [0u8; 1];
        program.read(AREA_INSTANCES, 2, &mut byte);
        byte[0]
    };
    let at = |ms: i64| Duration::from_nanos(ms * MS);
    let mut running = program();
    running.cold_start(at(0)).unwrap();
    assert_eq!(number(&running), 0, "the initialization");
    running.scan(at(10), &mut NoHooks).unwrap();
    assert_eq!(number(&running), 5, "the first scan");
    running.cold_start(at(10)).unwrap();
    assert_eq!(number(&running), 10, "the initialization of a cold restart");
    // The image has no warm-start initialization.
    running.warm_start(at(10)).unwrap();
    running.scan(at(20), &mut NoHooks).unwrap();
    assert_eq!(number(&running), 15, "the scan after a warm restart");
    let mut changed = program();
    changed.change_from(&mut running, at(20)).unwrap();
    changed.scan(at(30), &mut NoHooks).unwrap();
    assert_eq!(
        number(&changed),
        25,
        "20 was the changed program's initialization"
    );
}

/// A safe-state write of an address past the program's one output byte grows the output image
/// (`write_flat_image`); the next scan still publishes the program's output byte into its first byte
/// and leaves the rest. Catches a publication that copies nothing once the image is longer than the
/// program's outputs.
/// The interval `MAIN` read in its last activation, in ms.
fn interval_read(program: &NativeProgram<'_, StandIn>) -> u8 {
    let mut byte = [0u8; 1];
    program.read(AREA_INSTANCES, 2, &mut byte);
    byte[0]
}

/// An activation reads the interval of its task (specification 44 §8.2): `MAIN` in its 10 ms task
/// reads 10 ms; a call outside a task reads 0; as a program without a task, `MAIN` reads the
/// resource's cycle interval, 0 until the resource gives it and then 20 ms. Catches an interval
/// that is not the running task's, one left from the last activation, and a program without a task
/// that reads its record's instead of the resource's.
#[test]
fn an_activation_reads_its_tasks_interval() {
    let device = device();
    let bytes = image(56, 100, 50, device.target);
    let image = admit(&bytes, &device).unwrap();
    let mut program = NativeProgram::new(image, StandIn, &device, &WITHOUT_DEBUGGER).unwrap();
    program.cold_start(Duration::ZERO).unwrap();
    program
        .scan(Duration::from_nanos(10 * MS), &mut NoHooks)
        .unwrap();
    assert_eq!(interval_read(&program), 10);
    program
        .run_instance(0, Duration::from_nanos(15 * MS))
        .unwrap();
    assert_eq!(interval_read(&program), 0);
    program.tasks[0].priority = BACKGROUND_PRIORITY;
    program
        .scan(Duration::from_nanos(20 * MS), &mut NoHooks)
        .unwrap();
    assert_eq!(interval_read(&program), 0);
    program.set_cycle_interval(Duration::from_nanos(20 * MS));
    program
        .scan(Duration::from_nanos(40 * MS), &mut NoHooks)
        .unwrap();
    assert_eq!(interval_read(&program), 20);
}

/// Specification 48 RU-60: a replay's scan runs exactly the activations of a recorded cycle, in
/// their order, each at the logical time it ran at, whatever task is due. Worked by hand, with
/// `MAIN` in its 10 ms task counting from 5 (byte 0) and keeping the time of its activation (byte
/// 3): one activation at 20 ms counts 6 and reads 20; none counts nothing, though its task is due;
/// two activations at 5 and 7 ms, off its interval, count 8 and read 7 last; an activation of a
/// task the program lacks is refused. Catches a replay that runs the due tasks instead of the given
/// ones, runs a task at the scan's time, or runs a repeated activation once.
#[test]
fn a_replays_scan_runs_the_activations_it_is_given_at_their_times() {
    let device = device();
    let bytes = image(60, 100, 50, device.target);
    let image = admit(&bytes, &device).unwrap();
    let mut program = NativeProgram::new(image, StandIn, &device, &WITHOUT_DEBUGGER).unwrap();
    program.cold_start(Duration::ZERO).unwrap();
    let replay = |program: &mut NativeProgram<'_, StandIn>, activations: &[(usize, i64)]| {
        let activations: Vec<(usize, Duration)> = activations
            .iter()
            .map(|&(task, ms)| (task, Duration::from_nanos(ms * MS)))
            .collect();
        program.replay_scan(&activations, &mut NoHooks).unwrap();
        let mut bytes = [0u8; 4];
        program.read(AREA_INSTANCES, 0, &mut bytes);
        (bytes[0], bytes[3])
    };
    assert_eq!(replay(&mut program, &[(0, 20)]), (6, 20));
    assert_eq!(replay(&mut program, &[]), (6, 20));
    assert_eq!(replay(&mut program, &[(0, 5), (0, 7)]), (8, 7));
    assert_eq!(
        program.replay_scan(&[(1, Duration::ZERO)], &mut NoHooks),
        Err(RuntimeError::InvalidExecutionState)
    );
}

/// Specification 48 RU-60, "The start": a build lays its memory out as the recorded program did
/// when its area, symbol and type tables equal the trace's. A trace of this image has its layout;
/// the image with a marker image of 4 bytes has another area table and so another layout. Catches a
/// layout judged by fewer tables than the three, or by none.
#[test]
fn a_trace_of_an_image_has_its_layout_and_another_images_has_not() {
    use crate::trace::replay::same_layout;
    use crate::trace::ImageTables;

    let device = device();
    let bytes = image(0, 100, 50, device.target);
    let image = admit(&bytes, &device).unwrap();
    let section = |id| image.section_bytes(id).to_vec();
    let tables = ImageTables {
        areas: section(SectionId::Areas),
        tasks: section(SectionId::Tasks),
        iobind: section(SectionId::IoBind),
        symbols: section(SectionId::Symbols),
        types: section(SectionId::Types),
        strings: section(SectionId::Strings),
        library: None,
    };
    assert!(same_layout(&tables, &image));
    let other = image_with(0, 100, 50, device.target, output_bit(), 4, 0);
    let other = admit(&other, &device).unwrap();
    assert!(!same_layout(&tables, &other));
}

/// The program of an online change runs its programs without a task at the running program's
/// cycle interval (specification 44 §8.2, §12.3): 20 ms here. Catches a changed program whose
/// programs without a task read no interval until the resource gives it again.
#[test]
fn an_online_change_keeps_the_cycle_interval() {
    let device = device();
    let bytes = image(56, 100, 50, device.target);
    let program = || {
        let image = admit(&bytes, &device).unwrap();
        NativeProgram::new(image, StandIn, &device, &WITHOUT_DEBUGGER).unwrap()
    };
    let mut running = program();
    running.cold_start(Duration::ZERO).unwrap();
    running.set_cycle_interval(Duration::from_nanos(20 * MS));
    let mut changed = program();
    changed
        .change_from(&mut running, Duration::from_nanos(10 * MS))
        .unwrap();
    changed.tasks[0].priority = BACKGROUND_PRIORITY;
    changed
        .scan(Duration::from_nanos(20 * MS), &mut NoHooks)
        .unwrap();
    assert_eq!(interval_read(&changed), 20);
}

#[test]
fn a_grown_output_image_still_takes_the_programs_outputs() {
    let device = device();
    let bytes = image(0, 100, 50, device.target);
    let image = admit(&bytes, &device).unwrap();
    let mut program = NativeProgram::new(image, StandIn, &device, &WITHOUT_DEBUGGER).unwrap();
    program.cold_start(Duration::ZERO).unwrap();
    program.outputs = vec![0, 0xA5];
    for ms in [10, 20] {
        program
            .scan(Duration::from_nanos(ms * MS), &mut NoHooks)
            .unwrap();
    }
    // The count went 5, 6, 7: its lowest bit is `%QX0.1`.
    assert_eq!(program.outputs, [0b10, 0xA5]);
}

/// A variable located at `%M` is published into the marker image when the program starts, so the
/// first scan's sample finds its starting value there, and a restart carries the rest of the image
/// over (specification 11 §6.7, "Directly represented variables at restart"). Here `MAIN.COUNT`,
/// starting at 5, is `%MB0`. Catches a start that leaves the marker image zero, which the first
/// scan copied over the count (it counted 0, 1, ... instead of 5, 6, ...), and a restart that
/// clears a marker byte no variable covers.
#[test]
fn a_start_publishes_the_marker_variables_and_keeps_the_image() {
    let device = device();
    let count_at_mb0 = IoBindRecord {
        symbol: 1,
        area: 3,
        size: 1,
        byte: 0,
        bit: 0,
        kind: 0,
        flags: 0,
    };
    let bytes = image_with(0, 100, 50, device.target, count_at_mb0, 2, 0);
    let image = admit(&bytes, &device).unwrap();
    let mut program = NativeProgram::new(image, StandIn, &device, &WITHOUT_DEBUGGER).unwrap();
    program.cold_start(Duration::ZERO).unwrap();
    let mut markers = [0u8; 2];
    assert!(program.read(3, 0, &mut markers));
    assert_eq!(markers, [5, 0]);
    // A byte a driver wrote, which no variable covers.
    assert!(program.write(3, 1, &[7]));
    program
        .scan(Duration::from_nanos(10 * MS), &mut NoHooks)
        .unwrap();
    assert!(program.read(3, 0, &mut markers));
    assert_eq!(markers, [6, 7]);
    // The count is not retained: a warm restart gives it 5 again and publishes it; byte 1 stays.
    program.warm_start(Duration::ZERO).unwrap();
    assert!(program.read(3, 0, &mut markers));
    assert_eq!(markers, [5, 7]);
}

/// A variable is read and written by its symbol through the type table: `MAIN.COUNT`, a `USINT`
/// starting at 5, takes a written `USINT` 9; an `INT` is refused as the interpreter refuses a
/// signed value for an unsigned variable, and the count keeps 9 (specification 44 §5.8). Catches
/// a write that converts across families or changes the variable before it refuses.
#[test]
fn a_variable_is_read_and_written_by_its_symbol() {
    use crate::value::Value;
    let device = device();
    let bytes = image(0, 100, 50, device.target);
    let image = admit(&bytes, &device).unwrap();
    let mut program = NativeProgram::new(image, StandIn, &device, &WITHOUT_DEBUGGER).unwrap();
    program.cold_start(Duration::ZERO).unwrap();
    let (count, _) = program.image().find_symbol("MAIN.COUNT").unwrap();
    assert_eq!(program.read_symbol(count), Ok(Value::USInt(5)));
    program.write_symbol(count, &Value::USInt(9)).unwrap();
    assert_eq!(program.value("MAIN.COUNT"), Some(Value::USInt(9)));
    assert_eq!(
        program.write_symbol(count, &Value::Int(3)),
        Err(RuntimeError::TypeMismatch)
    );
    assert_eq!(program.read_symbol(count), Ok(Value::USInt(9)));
    let (main, _) = program.image().find_symbol("MAIN").unwrap();
    assert_eq!(program.read_symbol(main), Err(RuntimeError::TypeMismatch));
}

/// A fault ends the scan with its runtime error and publishes nothing.
#[test]
fn a_module_fault_ends_the_scan() {
    let device = device();
    let bytes = image(16, 100, 50, device.target);
    let image = admit(&bytes, &device).unwrap();
    let mut program = NativeProgram::new(image, StandIn, &device, &WITHOUT_DEBUGGER).unwrap();
    program.cold_start(Duration::ZERO).unwrap();
    program.outputs[0] = 0xAA;
    let result = program.scan(Duration::from_nanos(10 * MS), &mut NoHooks);
    assert_eq!(result, Err(RuntimeError::DivisionByZero));
    assert_eq!(program.outputs[0], 0xAA);
    assert_eq!(program.last_fault().detail[0], 7);
}

/// A recursion takes the call depth the task stack holds beyond the stack bound (specification 44
/// §6.4, §8.5): with a task stack of 4,096 bytes, a bound of 1,000 and call levels of 512 bytes, an
/// activation may make (4,096 - 1,000) / 512 = 6 recursive calls, so the recursion runs 7 times,
/// the entry's call and 6 recursive ones, and the 7th recursive call ends the scan as the bytecode
/// engine ends a call beyond its call levels. The count starts at 5, its initial value, so it reads
/// 12 after the first activation and 19 after the next, which has the whole depth again.
#[test]
fn a_recursion_takes_the_depth_its_task_stack_holds() {
    use crate::value::Value;
    let device = device();
    let out = IoBindRecord {
        symbol: 2,
        area: 2,
        size: 0,
        byte: 0,
        bit: 1,
        kind: 0,
        flags: 0,
    };
    let bytes = image_with(48, 100, 1000, device.target, out, 0, 512);
    let image = admit(&bytes, &device).unwrap();
    let mut program = NativeProgram::new(image, StandIn, &device, &WITHOUT_DEBUGGER).unwrap();
    program.cold_start(Duration::ZERO).unwrap();
    let result = program.scan(Duration::from_nanos(10 * MS), &mut NoHooks);
    assert_eq!(result, Err(crate::error::RuntimeError::CallDepthExceeded));
    assert_eq!(program.value("MAIN.COUNT"), Some(Value::USInt(12)));
    let again = program.scan(Duration::from_nanos(20 * MS), &mut NoHooks);
    assert!(again.is_err());
    assert_eq!(program.value("MAIN.COUNT"), Some(Value::USInt(19)));
}

/// Each fault code maps to its runtime error with its numbers.
#[test]
fn fault_codes_map_to_runtime_errors() {
    let record = FaultRecord {
        code: FaultCode::IndexOutOfBounds as u32,
        stmt: 3,
        detail: [13, 1, 12],
    };
    assert_eq!(
        fault_error(&record, FaultCode::IndexOutOfBounds as u32, 10),
        RuntimeError::IndexOutOfBounds {
            index: 13,
            lower: 1,
            upper: 12
        }
    );
    assert!(matches!(
        fault_error(&record, FaultCode::InfiniteLoop as u32, 10),
        RuntimeError::ExecutionLimit { limit: 10, .. }
    ));
}

/// What a runner hears of the Rust POU reports (specification 48 RU-49).
#[derive(Default)]
struct RustReports {
    fresh: u32,
    pous: Vec<(u32, alloc::string::String, trust_plc_abi::RustTime, bool)>,
}

impl crate::cycle::CycleHooks for RustReports {
    fn on_rust_times_fresh(&mut self) {
        self.fresh += 1;
    }

    fn on_rust_pou(&mut self, report: &RustPouReport<'_>, _now: Duration) {
        self.pous.push((
            report.pou,
            report.name.into(),
            report.record,
            report.exceeded,
        ));
    }
}

/// The image of [`image`] with a Rust POU table: Clamp with a budget of 40 ns, Spin with 1,000 ns.
fn image_with_rust_pous(target: Target) -> Vec<u8> {
    let mut writer = writer_with(0, 100, 50, target, output_bit(), 0, 0);
    // The pool of `writer_with`, the same offsets, with the POUs' names after it.
    let mut strings = StringPool::new();
    for text in ["MAIN", "MAIN.COUNT", "MAIN.OUT", "Fast", "main.st"] {
        strings.add(text);
    }
    let records = [("Clamp", 40), ("Spin", 1_000)].map(|(name, budget_ns)| {
        crate::native::image::RustPouRecord {
            name: strings.add(name),
            reserved: 0,
            budget_ns,
        }
    });
    writer.table(&records, &[]);
    writer.section(SectionId::Strings, strings.into_bytes());
    writer.finish().unwrap()
}

/// After each scan the runner hears what changed in the Rust POU records (specification 48 RU-49;
/// specification 11, "Rust POU budgets"): the first report is fresh and gives both POUs, a report
/// without a change gives none. Clamp's first call over its 40 ns, 50 ns, is exceeded; a second
/// call over it that is not longer changes its record without being exceeded; one of 60 ns is
/// exceeded again. Spin's 500 ns within its 1,000 ns changes its record without being exceeded.
/// Catches an event for every scan over the budget, a report of unchanged records and a first
/// report that leaves out a POU without a call.
#[test]
fn a_report_gives_the_rust_pou_records_the_scans_changed() {
    let device = device();
    let bytes = image_with_rust_pous(device.target);
    let image = admit(&bytes, &device).unwrap();
    let mut program = NativeProgram::new(image, StandIn, &device, &WITHOUT_DEBUGGER).unwrap();
    let report = |program: &mut NativeProgram<'_, StandIn>| {
        let mut reports = RustReports::default();
        program.report_rust_times(Duration::ZERO, &mut reports);
        (reports.fresh, reports.pous)
    };
    let clamp = |longest_ns, over| trust_plc_abi::RustTime {
        budget_ns: 40,
        longest_ns,
        over,
    };
    let spin = |longest_ns, over| trust_plc_abi::RustTime {
        budget_ns: 1_000,
        longest_ns,
        over,
    };
    assert_eq!(
        report(&mut program),
        (
            1,
            vec![
                (0, "Clamp".into(), clamp(0, 0), false),
                (1, "Spin".into(), spin(0, 0), false)
            ]
        )
    );
    assert_eq!(report(&mut program), (0, vec![]));
    program.rust_times[0] = clamp(50, 1);
    assert_eq!(
        report(&mut program),
        (0, vec![(0, "Clamp".into(), clamp(50, 1), true)])
    );
    program.rust_times[0] = clamp(50, 2);
    assert_eq!(
        report(&mut program),
        (0, vec![(0, "Clamp".into(), clamp(50, 2), false)])
    );
    program.rust_times[0] = clamp(60, 3);
    program.rust_times[1] = spin(500, 0);
    assert_eq!(
        report(&mut program),
        (
            0,
            vec![
                (0, "Clamp".into(), clamp(60, 3), true),
                (1, "Spin".into(), spin(500, 0), false)
            ]
        )
    );
}
