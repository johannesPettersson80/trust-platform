//! The interface's layouts and the module side's hook, budget and fault records (specification 44
//! §7.2, §7.3, §8.2 to §8.6, §13.2 and Appendix A).

use core::cell::Cell;
use core::mem::{align_of, size_of};
use core::sync::atomic::{AtomicI64, AtomicU32, Ordering};

use crate::kernel::{
    clock, read_real, with_clock, without_debugger, KernelClock, RealReader, WITHOUT_DEBUGGER,
};
use crate::module::{recurse, run, stmt, tick};
use crate::{
    plain_struct, Cx, Fault, FaultCode, KernelApi, RefValue, RustTime, Str, WStr, AREA_GLOBALS,
    AREA_INSTANCES, INTERFACE_VERSION,
};

/// A reference is 16 bytes on every target (§7.3): a layout of 24 or 12 would put the next
/// variable at another offset than the symbol table names.
#[test]
fn a_reference_is_sixteen_bytes() {
    assert_eq!(size_of::<RefValue>(), 16);
    assert_eq!(align_of::<RefValue>(), 4);
    assert_eq!(size_of::<Cell<RefValue>>(), 16);
}

/// A reference lies in the bytes that specification 44 §7.3 names: the area id at 0, the kind at 1,
/// the generation (16 bits) at 2, the offset at 4, the extent at 8 and the position at 12, as the
/// struct itself lays them out, and its bytes read back as the reference. Worked by hand for the
/// area 4, the kind 4, the generation 1, the offset 16#01020304, the extent 16#05060708 and the
/// position 16#090A0B0C, each little-endian. Catches a position left in 16 bits, one placed where
/// the generation lies (a pointer's start read from the wrong bytes), a generation still 32 bits
/// wide, and a byte codec that disagrees with the struct's own layout.
#[test]
fn a_reference_lies_in_the_bytes_the_specification_names() {
    let reference = RefValue {
        area: 4,
        kind: RefValue::POINTER,
        generation: 1,
        offset: 0x0102_0304,
        extent: 0x0506_0708,
        position: 0x090A_0B0C,
    };
    let bytes = [
        4, 4, 1, 0, 0x04, 0x03, 0x02, 0x01, 0x08, 0x07, 0x06, 0x05, 0x0C, 0x0B, 0x0A, 0x09,
    ];
    assert_eq!(reference.to_bytes(), bytes);
    assert_eq!(RefValue::from_bytes(&bytes), reference);
    assert_eq!(core::mem::offset_of!(RefValue, area), 0);
    assert_eq!(core::mem::offset_of!(RefValue, kind), 1);
    assert_eq!(core::mem::offset_of!(RefValue, generation), 2);
    assert_eq!(core::mem::offset_of!(RefValue, offset), 4);
    assert_eq!(core::mem::offset_of!(RefValue, extent), 8);
    assert_eq!(core::mem::offset_of!(RefValue, position), 12);
}

/// `STRING[n]` is a 2-byte length and `n` bytes, rounded up to an even size (§6.2, §7.2): 18 for
/// `STRING[16]`, 8 for `STRING[5]` (2 + 5 = 7, rounded up), 82 for `STRING[80]`; `WSTRING[3]` is
/// 2 + 6 = 8. A length of 4 bytes, or no rounding, would break every array of strings.
#[test]
fn strings_lie_as_length_and_units() {
    assert_eq!(size_of::<Str<16>>(), 18);
    assert_eq!(size_of::<Str<5>>(), 8);
    assert_eq!(size_of::<Str<80>>(), 82);
    assert_eq!(align_of::<Str<80>>(), 2);
    assert_eq!(size_of::<WStr<3>>(), 8);
    assert_eq!(size_of::<[Str<5>; 3]>(), 24);
}

/// The fault codes are numbered from 1 in the order of Appendix A, and a number reads back as its
/// code: a kernel that numbered them differently would report a division by zero as an overflow.
#[test]
fn fault_codes_are_numbered_from_one_in_appendix_order() {
    for (index, code) in FaultCode::ALL.iter().enumerate() {
        assert_eq!(*code as u32, u32::try_from(index).unwrap() + 1);
        assert_eq!(FaultCode::from_raw(*code as u32), Some(*code));
    }
    assert_eq!(FaultCode::DivisionByZero as u32, 1);
    assert_eq!(FaultCode::InfiniteLoop as u32, 13);
    assert_eq!(FaultCode::ModuleInternal as u32, 16);
    assert_eq!(FaultCode::AssertionFailed as u32, 17);
    assert_eq!(FaultCode::AssertionNear as u32, 18);
    assert_eq!(FaultCode::CallDepth as u32, 19);
    assert_eq!(FaultCode::RustFault as u32, 20);
    assert_eq!(FaultCode::from_raw(0), None);
    assert_eq!(FaultCode::from_raw(21), None);
}

plain_struct! {
    struct Globals {
        counter: Cell<i32>,
        level: Cell<f32>,
        name: Str<6>,
    }
}

/// An area of 8-byte words, as a kernel aligns its areas.
fn area_words<const N: usize>() -> [u64; N] {
    [0; N]
}

fn context() -> Cx {
    Cx::new(&WITHOUT_DEBUGGER)
}

/// An entry reads and writes its area through the typed view at the declared offsets, and returns 0
/// (§8.3): the counter at offset 0, the level at offset 4, the name's length at offset 8.
#[test]
fn an_entry_writes_its_area_through_the_view() {
    let mut words = area_words::<4>();
    let mut cx = context();
    cx.set_area(AREA_GLOBALS, words.as_mut_ptr().cast(), 32);
    cx.budget = 10;
    let result = run(&raw mut cx, |cx, areas| {
        let globals: &Globals = areas.view(cx, AREA_GLOBALS)?;
        stmt(cx, 1)?;
        globals.counter.set(globals.counter.get() + 41);
        globals.level.set(2.5);
        globals.name.len.set(3);
        Ok(())
    });
    assert_eq!(result, 0);
    let bytes: [u8; 32] = unsafe_free_bytes(&words);
    assert_eq!(i32::from_ne_bytes(bytes[0..4].try_into().unwrap()), 41);
    assert_eq!(f32::from_ne_bytes(bytes[4..8].try_into().unwrap()), 2.5);
    assert_eq!(u16::from_ne_bytes(bytes[8..10].try_into().unwrap()), 3);
    assert_eq!(cx.stmt, 1);
    assert_eq!(cx.budget, 9);
}

fn unsafe_free_bytes(words: &[u64; 4]) -> [u8; 32] {
    let mut bytes = [0u8; 32];
    for (index, word) in words.iter().enumerate() {
        bytes[index * 8..index * 8 + 8].copy_from_slice(&word.to_ne_bytes());
    }
    bytes
}

/// A view larger than its area is refused with `ModuleInternal` and the area's numbers, never read
/// out of bounds: the globals need 16 bytes (4 + 4 + 2 + 6), the area has 12.
#[test]
fn a_view_larger_than_its_area_is_a_fault() {
    let mut words = area_words::<4>();
    let mut cx = context();
    cx.set_area(AREA_GLOBALS, words.as_mut_ptr().cast(), 12);
    let result = run(&raw mut cx, |cx, areas| {
        let _: &Globals = areas.view(cx, AREA_GLOBALS)?;
        Ok(())
    });
    assert_eq!(result, FaultCode::ModuleInternal as u32);
    assert_eq!(cx.fault.code, FaultCode::ModuleInternal as u32);
    assert_eq!(cx.fault.detail, [i64::from(AREA_GLOBALS), 16, 12]);
}

/// The budget counts every statement and every loop iteration, and an activation that uses it up
/// ends with `InfiniteLoop` at the statement that found it empty (§8.4): with a budget of 5, a loop
/// whose body is one statement runs two whole iterations (4 counts) and the third iteration's tick
/// takes the last; its statement then finds the budget empty.
#[test]
fn the_budget_ends_an_endless_loop() {
    let mut cx = context();
    cx.budget = 5;
    let iterations = Cell::new(0u32);
    let result = run(&raw mut cx, |cx, _| loop {
        tick(cx)?;
        stmt(cx, 7)?;
        iterations.set(iterations.get() + 1);
    });
    assert_eq!(result, FaultCode::InfiniteLoop as u32);
    assert_eq!(iterations.get(), 2);
    assert_eq!(cx.fault.code, FaultCode::InfiniteLoop as u32);
    assert_eq!(cx.fault.stmt, 7);
    assert_eq!(cx.budget, 0);
}

/// A recursive call takes one from the call depth before it runs and gives it back when it
/// returns, with a fault too, and one that finds none left ends the call with `CallDepth`
/// (specification 44 §6.4): with a depth of 3, a function that calls itself on and on runs 4 times,
/// the outermost call and three recursive ones, and the fourth recursive call finds the depth at
/// zero; after the fault every call has given its depth back, so the activation's depth is 3 again.
#[test]
fn the_call_depth_ends_a_recursion_that_does_not_end() {
    fn deeper(cx: &mut Cx, runs: &Cell<u32>) -> Result<(), Fault> {
        runs.set(runs.get() + 1);
        recurse(cx, |cx| deeper(cx, runs))
    }
    let mut cx = context();
    cx.depth = 3;
    let runs = Cell::new(0u32);
    let result = run(&raw mut cx, |cx, _| deeper(cx, &runs));
    assert_eq!(result, FaultCode::CallDepth as u32);
    assert_eq!(runs.get(), 4);
    assert_eq!(cx.fault.code, FaultCode::CallDepth as u32);
    assert_eq!(cx.depth, 3);
}

/// A recursive call that returns gives its value back and its depth too (specification 44 §6.4):
/// with a depth of 2, the call sees 1 left while it runs, returns 7, and the depth is 2 again; with
/// none left the call does not run. Catches a depth not given back after a call that returns.
#[test]
fn a_recursive_call_returns_its_value_and_its_depth() {
    let mut cx = context();
    cx.depth = 2;
    let inside = Cell::new(u32::MAX);
    let value = recurse(&mut cx, |cx| {
        inside.set(cx.depth);
        Ok(7)
    });
    assert_eq!(value, Ok(7));
    assert_eq!(inside.get(), 1);
    assert_eq!(cx.depth, 2);
    cx.depth = 0;
    let ran = Cell::new(false);
    let refused = recurse(&mut cx, |_| {
        ran.set(true);
        Ok(())
    });
    assert_eq!(refused, Err(Fault::new(FaultCode::CallDepth)));
    assert!(!ran.get());
}

static STOPS: AtomicU32 = AtomicU32::new(0);

#[cfg(target_arch = "x86_64")]
extern "sysv64" fn counting_stop(_cx: *mut Cx, stmt: u32) -> u32 {
    STOPS.fetch_add(stmt, Ordering::Relaxed);
    0
}
#[cfg(not(target_arch = "x86_64"))]
extern "C" fn counting_stop(_cx: *mut Cx, stmt: u32) -> u32 {
    STOPS.fetch_add(stmt, Ordering::Relaxed);
    0
}

#[cfg(target_arch = "x86_64")]
extern "sysv64" fn aborting_stop(_cx: *mut Cx, _stmt: u32) -> u32 {
    FaultCode::ModuleInternal as u32
}
#[cfg(not(target_arch = "x86_64"))]
extern "C" fn aborting_stop(_cx: *mut Cx, _stmt: u32) -> u32 {
    FaultCode::ModuleInternal as u32
}

static COUNTING: KernelApi = KernelApi {
    stop: counting_stop,
    debug_write: WITHOUT_DEBUGGER.debug_write,
    read_real: WITHOUT_DEBUGGER.read_real,
    wall_clock: WITHOUT_DEBUGGER.wall_clock,
    clock: WITHOUT_DEBUGGER.clock,
    share: WITHOUT_DEBUGGER.share,
};

static ABORTING: KernelApi = KernelApi {
    stop: aborting_stop,
    debug_write: WITHOUT_DEBUGGER.debug_write,
    read_real: WITHOUT_DEBUGGER.read_real,
    wall_clock: WITHOUT_DEBUGGER.wall_clock,
    clock: WITHOUT_DEBUGGER.clock,
    share: WITHOUT_DEBUGGER.share,
};

/// A reader that reads `2.5` and nothing else.
struct OneReal;

impl RealReader for OneReal {
    fn read(text: &[u8]) -> Result<f64, FaultCode> {
        if text == b"2.5" {
            Ok(2.5)
        } else {
            Err(FaultCode::TypeMismatch)
        }
    }
}

static READING: KernelApi = without_debugger(read_real::<OneReal>);

/// A module reads a real through the kernel (§8.2): the kernel's reader gets the module's bytes,
/// and the value or the fault comes back, the fault recorded as the call's; a kernel without a
/// reader refuses every text.
#[test]
fn a_module_reads_reals_through_the_kernel() {
    let mut cx = Cx::new(&READING);
    assert_eq!(crate::module::read_real(&mut cx, b"2.5"), Ok(2.5));
    let refused = crate::module::read_real(&mut cx, b"x").expect_err("a text of no real");
    assert_eq!(refused.raw(), FaultCode::TypeMismatch as u32);
    assert_eq!(cx.fault.code, FaultCode::TypeMismatch as u32);
    let mut plain = Cx::new(&WITHOUT_DEBUGGER);
    let refused = crate::module::read_real(&mut plain, b"2.5").expect_err("no reader");
    assert_eq!(refused.raw(), FaultCode::TypeMismatch as u32);
}

/// A Rust POU's record keeps its longest call and counts the calls longer than its budget (§8.2,
/// specification 48 RU-49): with a budget of 40 ns, calls of 30, 40, 41 and 35 ns leave 41 as the
/// longest and one call over, since a call of exactly the budget is within it. Catches `>=` for
/// `>`, a longest that a shorter call replaces and a call within the budget counted over it.
#[test]
fn a_rust_pou_record_keeps_its_longest_call_and_counts_the_calls_over_its_budget() {
    let mut record = RustTime::new(40);
    for (time, longest, over) in [(30, 30, 0), (40, 40, 0), (41, 41, 1), (35, 41, 1)] {
        record.note(time);
        assert_eq!(
            (record.longest_ns, record.over),
            (longest, over),
            "after {time} ns"
        );
    }
    assert_eq!(record.budget_ns, 40);
}

/// The time on the test kernel's clock.
static NOW: AtomicI64 = AtomicI64::new(0);

/// The clock of the test kernel, which reads [`NOW`].
struct TestClock;

impl KernelClock for TestClock {
    fn nanos() -> i64 {
        NOW.load(Ordering::Relaxed)
    }
}

static TIMING: KernelApi = with_clock(&WITHOUT_DEBUGGER, clock::<TestClock>);

/// A debug image notes a Rust POU's call in the record of its number, from the kernel's clock
/// (§8.2): a call from 5 to 105 ns is 100 ns, over the 10 ns budget of record 0 and within the
/// 1,000 ns of record 1; a number without a record ends the scan with `ModuleInternal` naming the
/// number, as a context without records does; a kernel without a clock reads 0. Catches the time
/// taken from the wrong end, a record written past the kernel's and a missing number quietly
/// dropped.
#[test]
fn a_debug_image_notes_a_rust_pou_call_in_the_record_of_its_number() {
    let mut records = [RustTime::new(10), RustTime::new(1_000)];
    let mut cx = Cx::new(&TIMING);
    cx.rust_times = records.as_mut_ptr();
    cx.rust_pous = 2;
    NOW.store(5, Ordering::Relaxed);
    let start = crate::module::clock(&mut cx).expect("the clock");
    assert_eq!(start, 5);
    NOW.store(105, Ordering::Relaxed);
    crate::module::rust_time(&mut cx, 0, start).expect("record 0");
    crate::module::rust_time(&mut cx, 1, start).expect("record 1");
    let refused = crate::module::rust_time(&mut cx, 2, start).expect_err("no record 2");
    assert_eq!(refused.raw(), FaultCode::ModuleInternal as u32);
    assert_eq!(cx.fault.detail[0], 2);
    assert_eq!(
        records,
        [
            RustTime {
                budget_ns: 10,
                longest_ns: 100,
                over: 1
            },
            RustTime {
                budget_ns: 1_000,
                longest_ns: 100,
                over: 0
            },
        ]
    );
    let mut release = Cx::new(&TIMING);
    let refused = crate::module::rust_time(&mut release, 0, 0).expect_err("no records");
    assert_eq!(refused.raw(), FaultCode::ModuleInternal as u32);
    let mut plain = Cx::new(&WITHOUT_DEBUGGER);
    assert_eq!(crate::module::clock(&mut plain), Ok(0));
}

/// While armed, a statement whose bit is set calls the kernel's stop with its id, and the others do
/// not (§13.2): bits for statements 3 and 9 set (byte 0 bit 3, byte 1 bit 1), statements 3, 4 and 9
/// run, so the stop sees 3 + 9 = 12. Unarmed, no statement stops.
#[test]
fn a_set_breakpoint_bit_calls_the_kernel() {
    let bits = [0b0000_1000u8, 0b0000_0010];
    let mut cx = Cx::new(&COUNTING);
    cx.budget = 100;
    cx.breakpoints = bits.as_ptr();
    cx.breakpoint_bytes = 2;
    cx.armed = 1;
    STOPS.store(0, Ordering::Relaxed);
    let result = run(&raw mut cx, |cx, _| {
        stmt(cx, 3)?;
        stmt(cx, 4)?;
        stmt(cx, 9)?;
        Ok(())
    });
    assert_eq!(result, 0);
    assert_eq!(STOPS.load(Ordering::Relaxed), 12);
    cx.armed = 0;
    let result = run(&raw mut cx, |cx, _| stmt(cx, 3));
    assert_eq!(result, 0);
    assert_eq!(STOPS.load(Ordering::Relaxed), 12);
}

/// A stop that returns a fault code ends the scan with it.
#[test]
fn a_stop_can_end_the_scan() {
    let bits = [0b0000_0001u8];
    let mut cx = Cx::new(&ABORTING);
    cx.budget = 100;
    cx.breakpoints = bits.as_ptr();
    cx.breakpoint_bytes = 1;
    cx.armed = 1;
    let reached = Cell::new(false);
    let result = run(&raw mut cx, |cx, _| {
        stmt(cx, 0)?;
        reached.set(true);
        Ok(())
    });
    assert_eq!(result, FaultCode::ModuleInternal as u32);
    assert!(!reached.get());
}

/// A kernel of another interface version is refused before the body runs: a module of version 4
/// (specification 44 §8.2) does not run in a kernel of version 3, whose context has no call
/// frames, and the fault names both versions.
#[test]
fn another_interface_version_is_refused() {
    let mut cx = context();
    cx.version = 3;
    let ran = Cell::new(false);
    let result = run(&raw mut cx, |_, _| {
        ran.set(true);
        Ok(())
    });
    assert_eq!(result, FaultCode::ModuleInternal as u32);
    assert!(!ran.get());
    assert_eq!(cx.fault.detail[..2], [3, i64::from(INTERFACE_VERSION)]);
}

/// The other areas are untouched: an area id outside 1 to 7 is refused.
#[test]
fn an_unknown_area_id_is_a_fault() {
    let mut cx = context();
    let result = run(&raw mut cx, |cx, areas| {
        let _: &Cell<u8> = areas.view(cx, 8)?;
        Ok(())
    });
    assert_eq!(result, FaultCode::ModuleInternal as u32);
    let result = run(&raw mut cx, |cx, areas| {
        let _: &[Cell<u8>; 0] = areas.view(cx, AREA_INSTANCES)?;
        Ok(())
    });
    assert_eq!(result, 0);
}

/// A reference to a variable names its area, its offset and its extent, in generation 1, and
/// reads and writes the variable through itself (§7.3): `counter` of the globals is area 4,
/// offset 0, 4 bytes; `level` is offset 4. Catches a reference with another offset than the
/// variable's, or one that a write through it does not reach.
#[test]
fn a_reference_names_its_variable_and_reaches_it() {
    let mut words = area_words::<4>();
    let mut cx = context();
    cx.set_area(AREA_GLOBALS, words.as_mut_ptr().cast(), 32);
    let result = run(&raw mut cx, |cx, areas| {
        let globals: &Globals = areas.view(cx, AREA_GLOBALS)?;
        let counter = areas.refer(cx, &globals.counter, RefValue::VARIABLE)?;
        let level = areas.refer(cx, &globals.level, RefValue::VARIABLE)?;
        assert_eq!(
            counter,
            RefValue {
                area: AREA_GLOBALS,
                kind: RefValue::VARIABLE,
                position: 0,
                offset: 0,
                extent: 4,
                generation: 1,
            }
        );
        assert_eq!(
            (level.area, level.offset, level.extent),
            (AREA_GLOBALS, 4, 4)
        );
        let target: &Cell<i32> = areas.deref(cx, &counter)?;
        target.set(77);
        assert_eq!(globals.counter.get(), 77);
        Ok(())
    });
    assert_eq!(result, 0);
}

/// A dereference refuses `NULL` with `NullReference`, a reference of another generation with
/// `ReferenceLifetime`, a target of another size with `TypeMismatch`, and a target outside its
/// area with `ReferenceLifetime`; a value on the stack that no running call owns has no reference
/// (§7.3). Catches a dereference that reads whatever lies at a stale or foreign offset.
#[test]
fn a_dereference_refuses_what_names_no_variable_of_its_type() {
    let mut words = area_words::<4>();
    let mut cx = context();
    cx.set_area(AREA_GLOBALS, words.as_mut_ptr().cast(), 32);
    let mut outcome = |reference: RefValue| {
        let mut cx = context();
        cx.set_area(AREA_GLOBALS, words.as_mut_ptr().cast(), 32);
        run(&raw mut cx, |cx, areas| {
            let _: &Cell<i32> = areas.deref(cx, &reference)?;
            Ok(())
        })
    };
    let valid = RefValue {
        area: AREA_GLOBALS,
        kind: RefValue::VARIABLE,
        position: 0,
        offset: 0,
        extent: 4,
        generation: 1,
    };
    assert_eq!(outcome(valid), 0);
    assert_eq!(outcome(RefValue::NULL_REF), FaultCode::NullReference as u32);
    assert_eq!(
        outcome(RefValue {
            generation: 2,
            ..valid
        }),
        FaultCode::ReferenceLifetime as u32
    );
    assert_eq!(
        outcome(RefValue { extent: 8, ..valid }),
        FaultCode::TypeMismatch as u32
    );
    assert_eq!(
        outcome(RefValue {
            offset: 30,
            ..valid
        }),
        FaultCode::ReferenceLifetime as u32
    );
    let on_stack = Cell::new(5i32);
    let result = run(&raw mut cx, |cx, areas| {
        areas.refer(cx, &on_stack, RefValue::VARIABLE)?;
        Ok(())
    });
    assert_eq!(result, FaultCode::ReferenceLifetime as u32);
}

/// A pointer (kind 4) spans from its target to the end of its object (specification 44 §7.3), so
/// its dereference needs an extent that holds a `T`, not one that is a `T`: a pointer of 8 bytes at
/// offset 4 names the `i32` there, as one of exactly 4 bytes does, and one of 2 bytes holds none
/// (`TypeMismatch`); a reference of any other kind spans exactly its target, so the 8 bytes of a
/// `REF` are refused. Catches an element pointer that cannot be dereferenced, a reach read as a type
/// the pointer does not hold, and a `REF` given the pointer's reach.
#[test]
fn a_pointer_holds_a_target_when_its_extent_reaches_one() {
    let mut words = area_words::<4>();
    let mut outcome = |reference: RefValue| {
        let mut cx = context();
        cx.set_area(AREA_GLOBALS, words.as_mut_ptr().cast(), 32);
        run(&raw mut cx, |cx, areas| {
            let _: &Cell<i32> = areas.deref(cx, &reference)?;
            Ok(())
        })
    };
    let pointer = RefValue {
        area: AREA_GLOBALS,
        kind: RefValue::POINTER,
        position: 0,
        offset: 4,
        extent: 8,
        generation: 1,
    };
    assert_eq!(outcome(pointer), 0);
    assert_eq!(
        outcome(RefValue {
            extent: 4,
            ..pointer
        }),
        0
    );
    assert_eq!(
        outcome(RefValue {
            extent: 2,
            ..pointer
        }),
        FaultCode::TypeMismatch as u32
    );
    assert_eq!(
        outcome(RefValue {
            kind: RefValue::VARIABLE,
            ..pointer
        }),
        FaultCode::TypeMismatch as u32
    );
}

plain_struct! {
    struct Shape {
        pub class: Cell<u32>,
        pub side: Cell<i32>,
    }
}

plain_struct! {
    struct Square {
        pub base: Shape,
        pub surface: Cell<i32>,
    }
}

plain_struct! {
    struct Instances {
        pub shape: Shape,
        pub square: Square,
    }
}

/// An instance reference finds the instance's class in its first four bytes and views the instance
/// as that class's type (§6.4): `square` lies at offset 8 with its base first and holds class 2, so
/// a reference taken as its base, `Shape` (extent 8), still reaches the whole `Square` and its
/// `surface` at offset 16. Catches a dispatch that trusts the reference's extent or its static type
/// instead of the class the instance holds.
#[test]
fn an_instance_reference_reaches_the_class_its_instance_holds() {
    let mut words = area_words::<4>();
    let mut cx = context();
    cx.set_area(AREA_INSTANCES, words.as_mut_ptr().cast(), 32);
    let result = run(&raw mut cx, |cx, areas| {
        let instances: &Instances = areas.view(cx, AREA_INSTANCES)?;
        instances.shape.class.set(1);
        instances.square.base.class.set(2);
        let as_base = areas.refer(cx, &instances.square.base, RefValue::INSTANCE)?;
        assert_eq!((as_base.offset, as_base.extent), (8, 8));
        assert_eq!(areas.class_of(cx, &as_base)?, 2);
        let square: &Square = areas.instance(cx, &as_base, 2)?;
        square.surface.set(9);
        assert_eq!(instances.square.surface.get(), 9);
        let shape = areas.refer(cx, &instances.shape, RefValue::INSTANCE)?;
        assert_eq!(areas.class_of(cx, &shape)?, 1);
        Ok(())
    });
    assert_eq!(result, 0);
}

/// An instance reference is refused for another class than the instance holds (`TypeMismatch`, the
/// held and the expected class in the record), for a reference to a variable (`TypeMismatch`), for
/// `NULL` (`NullReference`), and when the class's type would reach past the area
/// (`ReferenceLifetime`): a `Square` (12 bytes) at offset 24 of a 32-byte area. Catches a dispatch
/// that reads a foreign instance as the expected class.
#[test]
fn an_instance_reference_refuses_another_class() {
    let mut words = area_words::<4>();
    let mut outcome = |reference: RefValue, class: u32| {
        let mut cx = context();
        cx.set_area(AREA_INSTANCES, words.as_mut_ptr().cast(), 32);
        let result = run(&raw mut cx, |cx, areas| {
            let instances: &Instances = areas.view(cx, AREA_INSTANCES)?;
            instances.square.base.class.set(2);
            let _: &Square = areas.instance(cx, &reference, class)?;
            Ok(())
        });
        (result, cx.fault.detail)
    };
    let square = RefValue {
        area: AREA_INSTANCES,
        kind: RefValue::INSTANCE,
        position: 0,
        offset: 8,
        extent: 8,
        generation: 1,
    };
    assert_eq!(outcome(square, 2).0, 0);
    assert_eq!(
        outcome(square, 3),
        (FaultCode::TypeMismatch as u32, [2, 3, 0])
    );
    assert_eq!(
        outcome(
            RefValue {
                kind: RefValue::VARIABLE,
                ..square
            },
            2
        )
        .0,
        FaultCode::TypeMismatch as u32
    );
    assert_eq!(
        outcome(RefValue::NULL_REF, 2).0,
        FaultCode::NullReference as u32
    );
    assert_eq!(
        outcome(
            RefValue {
                offset: 24,
                ..square
            },
            0
        )
        .0,
        FaultCode::ReferenceLifetime as u32
    );
}

/// A module whose entry point returns `value`, in this computer's machine code: `mov eax, value`
/// and `ret` on x86-64.
#[cfg(all(feature = "host", target_arch = "x86_64"))]
fn returning(value: u8) -> [u8; 6] {
    [0xB8, value, 0, 0, 0, 0xC3]
}

/// A module whose entry point returns `value`, in this computer's machine code: `mov w0, #value`
/// and `ret` on AArch64.
#[cfg(all(feature = "host", target_arch = "aarch64"))]
fn returning(value: u8) -> [u8; 8] {
    let mut code = [0; 8];
    code[..4].copy_from_slice(&(0x5280_0000_u32 | (u32::from(value) << 5)).to_le_bytes());
    code[4..].copy_from_slice(&0xD65F_03C0_u32.to_le_bytes());
    code
}

/// A module whose entry point returns `value`, in this computer's machine code: `mov r0, #value`
/// and `bx lr` in the ARM (A32) instruction set of a 32-bit ARM CPU.
#[cfg(all(feature = "host", target_arch = "arm", target_os = "linux"))]
fn returning(value: u8) -> [u8; 8] {
    let mut code = [0; 8];
    code[..4].copy_from_slice(&(0xE3A0_0000_u32 | u32::from(value)).to_le_bytes());
    code[4..].copy_from_slice(&0xE12F_FF1E_u32.to_le_bytes());
    code
}

/// Each module is mapped after the one before it was unmapped, mostly at the same address, and must
/// run its own instructions. Without the instruction cache's invalidation after the copy, an ARM
/// CPU can run the instructions of the module before it there (specification 44 §10.3). Under
/// QEMU's user emulation, which sees each write to code itself, it proves the mapping and the call
/// of a 32-bit ARM module and that the call of `cacheflush` is taken; a device run proves the caches.
#[test]
#[cfg(all(
    feature = "host",
    any(
        target_arch = "x86_64",
        target_arch = "aarch64",
        all(target_arch = "arm", target_os = "linux")
    )
))]
fn a_module_mapped_where_another_ran_runs_its_own_instructions() {
    let mut cx = context();
    for round in 0..1000_u32 {
        let value = if round % 2 == 0 { 1 } else { 2 };
        let code = crate::kernel::Executable::load(&returning(value))
            .expect("the module is mapped executable");
        let entry = code.entry(0).expect("the entry lies inside the module");
        assert_eq!(entry.call(&mut cx), u32::from(value), "round {round}");
    }
}

/// Specification 06 §15, the table of the errors `__TRY` handles: each fault's CODESYS exception code,
/// written out from the vendor's `__SYSTEM.ExceptionCode` values, and none for the faults that end the
/// scan whatever `__TRY` says. Wrong behaviour caught: a statement budget, a stack margin or a failed
/// test assertion that `__CATCH` swallows, and a code that is not CODESYS's.
#[test]
fn a_catchable_fault_maps_to_its_codesys_exception_code_and_the_others_to_none() {
    use crate::exception_code;
    let code = |fault: FaultCode| exception_code(Fault::new(fault));
    assert_eq!(code(FaultCode::DivisionByZero), Some(0x0000_0102));
    assert_eq!(code(FaultCode::ModuloByZero), Some(0x0000_0102));
    assert_eq!(code(FaultCode::Overflow), Some(0x0000_0103));
    assert_eq!(code(FaultCode::DateTimeRange), Some(0x0000_0103));
    assert_eq!(code(FaultCode::IndexOutOfBounds), Some(0x0000_0101));
    assert_eq!(code(FaultCode::NullReference), Some(0x0000_0051));
    assert_eq!(code(FaultCode::ReferenceLifetime), Some(0x0000_0051));
    assert_eq!(code(FaultCode::CallDepth), Some(0x0000_0054));
    assert_eq!(code(FaultCode::NonFiniteValue), Some(0x0000_0154));
    for unknown in [
        FaultCode::SubrangeViolation,
        FaultCode::ForStepZero,
        FaultCode::TypeMismatch,
        FaultCode::StringCapacityExceeded,
        FaultCode::RustFault,
    ] {
        assert_eq!(code(unknown), Some(0xFFFF_FFFF), "{unknown:?}");
    }
    for uncaught in [
        FaultCode::InfiniteLoop,
        FaultCode::StackOverflow,
        FaultCode::MemoryProtection,
        FaultCode::ModuleInternal,
        FaultCode::AssertionFailed,
        FaultCode::AssertionNear,
    ] {
        assert_eq!(code(uncaught), None, "{uncaught:?}");
    }
}
