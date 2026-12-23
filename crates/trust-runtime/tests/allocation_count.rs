//! Specification 34, "The allocation count", on a computer: the program's allocator counts each
//! thread's allocator operations, each allocation, reallocation and free once. This test binary
//! installs the counting allocator as the trust-runtime program does.
//!
//! The allocator can also give a thread no more than a number of bytes, as a chip's heap does, for the
//! tests of a restart on a device whose memory is short (specification 34 §10).

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use trust_runtime::allocation_count::{count_operation, operations};

thread_local! {
    /// The bytes that this thread's heap still has, or none for a heap without a limit.
    static FREE: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Takes `size` bytes of this thread's heap; `false` when it does not have them.
fn take(size: usize) -> bool {
    FREE.try_with(|free| match free.get() {
        Some(bytes) if bytes < size => false,
        Some(bytes) => {
            free.set(Some(bytes - size));
            true
        }
        None => true,
    })
    .unwrap_or(true)
}

/// Gives `size` bytes back to this thread's heap.
fn give(size: usize) {
    let _ = FREE.try_with(|free| free.set(free.get().map(|bytes| bytes.saturating_add(size))));
}

/// The system's allocator, counting as the trust-runtime program's does.
struct CountingAllocator;

// SAFETY: every operation forwards the caller's unchanged layout, pointer and new size to `System`, or
// refuses it with a null pointer, which leaves an old block as it is; the counting touches only an atomic
// and const-initialized thread-local `Cell`s.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count_operation();
        if !take(layout.size()) {
            return std::ptr::null_mut();
        }
        // SAFETY: the caller's valid layout of non-zero size, unchanged.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        count_operation();
        give(layout.size());
        // SAFETY: the caller returns a pointer/layout pair that `System` produced.
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count_operation();
        if !take(new_size) {
            return std::ptr::null_mut();
        }
        give(layout.size());
        // SAFETY: the caller's pair from `System` and its valid new size, unchanged.
        unsafe { System.realloc(pointer, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn each_allocation_reallocation_and_free_of_this_thread_counts_once() {
    // Worked by hand: a vector of one element is one allocation of capacity 1, a push grows it with
    // one reallocation, and dropping it is one free: 3 operations of this thread, whatever other
    // threads allocate meanwhile. The wrong behaviour: a reallocation counted as an allocation and a
    // free, a free left out, or another thread's operations counted.
    let before = operations().expect("the test's allocator counts");
    let mut values = vec![1_u64];
    values.push(2);
    drop(std::hint::black_box(values));
    let after = operations().expect("the test's allocator counts");
    // The count is 32 bits that wrap, so the difference wraps too.
    assert_eq!(after.wrapping_sub(before), 3);
}

/// Specification 44 §10.2: step 5's checks of the tables that grow with a program, its types and its
/// variables, read the image where it lies and allocate nothing, for a program whose tables have a
/// record of every shape: a derived block, a class, an interface, an enumeration, a subrange, a
/// structure, an overlap, a text, a reference, an open array and arrays of blocks. Catches a check
/// that collects a table or formats a text, which a chip has no memory for.
///
/// The test needs the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.
#[test]
fn the_checks_of_an_image_allocate_nothing() {
    use trust_runtime::harness::SourceFile;
    use trust_runtime::native::{build, Options, Target, Toolchain};
    use trust_runtime_core::native::image::Image;

    let source = "
TYPE
    Mode : (Idle, Run);
    Level : INT (0..100);
    Station : STRUCT Speed : REAL; Name : STRING[20]; END_STRUCT;
    Frame : STRUCT OVERLAP Whole AT %B0 : DWORD; First AT %B0 : BYTE; END_STRUCT;
END_TYPE
INTERFACE Runs
METHOD Go END_METHOD
END_INTERFACE
CLASS Shaft
VAR Angle : INT; END_VAR
END_CLASS
FUNCTION_BLOCK Drive IMPLEMENTS Runs
VAR_INPUT Enabled : BOOL; END_VAR
VAR Timer : TON; Mode : Mode; END_VAR
METHOD PUBLIC Go Timer(IN := Enabled, PT := T#1s); END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK Fan EXTENDS Drive
VAR Level : Level; Shaft : Shaft; END_VAR
END_FUNCTION_BLOCK
FUNCTION Total : INT
VAR_IN_OUT Values : ARRAY[*] OF INT; END_VAR
Total := Values[0];
END_FUNCTION
PROGRAM Main
VAR
    Fans : ARRAY[1..3] OF Fan;
    Stations : ARRAY[0..1, 0..2] OF Station;
    Frame : Frame;
    Values : ARRAY[0..4] OF INT;
    Sum : INT;
    Other : REF_TO INT := REF(Sum);
END_VAR
Fans[1].Go();
Sum := Total(Values := Values);
END_PROGRAM
";
    let work = trust_test_support::unique_temp_path("trust-image-check-allocations");
    let built = build(
        &[SourceFile::new(source)],
        &Options {
            target: Target::this_cpu().expect("a computer target"),
            hooks: false,
        },
        &Toolchain::find().expect("TRUST_TOOLCHAIN names the toolchain"),
        &work,
    )
    .expect("the program compiles");
    let _ = std::fs::remove_dir_all(&work);
    let image = Image::parse(&built.image).expect("the image reads");
    let before = operations().expect("the test's allocator counts");
    let checked = image.check_tables();
    let after = operations().expect("the test's allocator counts");
    assert_eq!(checked, Ok(()));
    assert_eq!(after.wrapping_sub(before), 0);
}

/// A program of about 74 KB: 64 KiB of `Table`, 8 KiB of the retained `Log`, and little else. `FB_init`
/// divides by zero in a start at the logical time 1 s and in no other, under the CODESYS profile, which calls it.
const FAILS_AT_ONE_SECOND: &str = "
VAR_GLOBAL RETAIN
    Count : DINT := 5;
    Log : ARRAY[0..2047] OF DINT;
END_VAR
VAR_GLOBAL
    Plain : DINT := 3;
    Left : DINT;
    Table : ARRAY[0..16383] OF DINT;
END_VAR
INTERFACE ISets
METHOD SetPlain : DINT
VAR_INPUT Value : DINT; END_VAR
END_METHOD
END_INTERFACE
FUNCTION_BLOCK FB_Starts IMPLEMENTS ISets
VAR
    Ratio : DINT;
END_VAR
METHOD PUBLIC SetPlain : DINT
VAR_INPUT Value : DINT; END_VAR
Plain := Value;
SetPlain := Value;
END_METHOD
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
END_VAR
Ratio := DINT#10 / (DINT#1000 - TIME_TO_DINT(TIME()));
FB_init := TRUE;
END_METHOD
METHOD FB_exit : BOOL
VAR_INPUT
    bInCopyCode : BOOL;
END_VAR
Left := Left + DINT#1;
FB_exit := TRUE;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    Starts : FB_Starts;
END_VAR
Count := DINT#7;
Log[2047] := DINT#9;
Plain := DINT#4;
Table[16383] := DINT#8;
END_PROGRAM
";

/// Specification 34 §10, "An initialization or budget failure", and specification 11 §6.6, for a restart whose
/// `FB_init` divides by zero after a scan gave `Count` 7, `Log[2047]` 9 and `Plain` 4. Worked by hand, with the
/// program's memory of about 74,000 bytes: a heap of 200,000 has room for its copy, so everything is as it was. One
/// of 78,000 has room for the copy and not for 8 KiB beside it, and one of 20,000 for the 8,196 bytes of the retained
/// variables alone: those stay, and `Plain` has its starting value 3. One of 4,000 has room for neither: the restart is
/// refused, no `FB_exit` ran, and all is as it was. Catches a stop that saves the starting values of a program that
/// could not start again over the retained ones, a copy that leaves a chip's links no memory, and a refusal that comes
/// after the instances have left.
#[test]
fn a_restart_that_fails_keeps_the_retained_values_however_little_memory_there_is() {
    use trust_runtime::error::RuntimeError;
    use trust_runtime::value::{Duration, Value};

    let refused = RuntimeError::InvalidConfig(
        "the device has no memory left to keep the retained values while the program restarts"
            .into(),
    );
    for (heap, error, plain) in [
        (200_000, RuntimeError::DivisionByZero, 4),
        (78_000, RuntimeError::DivisionByZero, 3),
        (20_000, RuntimeError::DivisionByZero, 3),
        (4_000, refused, 4),
    ] {
        for warm in [false, true] {
            let mut values = Vec::new();
            let result = restarted(FAILS_AT_ONE_SECOND, heap, &mut values, |program| {
                let at = Duration::from_millis(1_000);
                if warm {
                    program.warm_start(at)
                } else {
                    program.cold_start(at)
                }
            });
            assert_eq!(result, Err(error.clone()), "{heap} bytes, warm {warm}");
            let expected = [7, 9, plain, 0].map(Value::DInt);
            assert_eq!(values, expected, "{heap} bytes, warm {warm}");
        }
    }
}

/// Eight bytes hold the first area's one word but no vector of area descriptors. Both operations
/// must refuse before running the method or the exit. An infallible allocation here ends the runner
/// (specification 34 §10 and specification 44 §13.3).
#[test]
fn rollback_descriptors_cannot_exhaust_the_heap() {
    use trust_runtime::error::RuntimeError;
    use trust_runtime::value::{Duration, Value};
    use trust_runtime_core::native::image::{EntryKind, EntryRecord};
    use trust_runtime_core::native::tool::MethodCallError;

    let mut values = Vec::new();
    let result = restarted(FAILS_AT_ONE_SECOND, 8, &mut values, |program| {
        let at = Duration::from_millis(500);
        let entry = program
            .image()
            .table::<EntryRecord>()
            .unwrap()
            .iter()
            .position(|record| record.kind == EntryKind::Method as u32)
            .expect("SetPlain has a tool entry");
        assert!(matches!(
            program.call_tool_entry(entry, 10_000, at),
            Err(MethodCallError::Refused(RuntimeError::InvalidConfig(_)))
        ));
        program.cold_start(at)
    });
    assert!(matches!(result, Err(RuntimeError::InvalidConfig(_))));
    assert_eq!(values, [7, 9, 4, 0].map(Value::DInt));

    // The retained Log alone fits in 8,200 bytes. Its descriptor does not.
    let log_only = FAILS_AT_ONE_SECOND
        .replace("    Count : DINT := 5;\n", "")
        .replace("    Plain :", "    Count : DINT := 5;\n    Plain :");
    values.clear();
    let result = restarted(&log_only, 8_200, &mut values, |program| {
        program.cold_start(Duration::from_millis(500))
    });
    assert!(matches!(result, Err(RuntimeError::InvalidConfig(_))));
    assert_eq!(values, [7, 9, 4, 0].map(Value::DInt));
}

/// Specification 34 §10 and specification 11 §6.7. A heap of 12,000 bytes holds the 8,196
/// retained bytes once. A warm restart keeps 7 and 9 unless the checkpoint gives Count 42.
/// A refused checkpoint must leave Plain at 4 and must not let FB_exit increment Left.
#[test]
fn a_warm_restart_needs_only_one_copy_of_the_retained_values() {
    use trust_runtime::error::RuntimeError;
    use trust_runtime::value::{Duration, Value};
    use trust_runtime_core::retain::RetainSnapshot;

    for (saved, expected) in [
        (None, [7, 9, 3, 0]),
        (Some(Value::DInt(42)), [42, 9, 3, 0]),
        (Some(Value::Bool(true)), [7, 9, 4, 0]),
    ] {
        let mut checkpoint = RetainSnapshot::default();
        if let Some(value) = &saved {
            checkpoint.insert("Count", value.clone());
        }
        let mut values = Vec::new();
        let result = restarted(FAILS_AT_ONE_SECOND, 12_000, &mut values, |program| {
            let at = Duration::from_millis(500);
            match saved {
                None => program.warm_start(at),
                Some(_) => program.warm_start_from(at, &checkpoint).map(|_| ()),
            }
        });
        if matches!(saved, Some(Value::Bool(_))) {
            assert!(matches!(result, Err(RuntimeError::RetainMigration(_))));
        } else {
            assert_eq!(result, Ok(()));
        }
        assert_eq!(values, expected.map(Value::DInt));
    }

    // A noinit table needs 64 KiB of its own. Its refusal must come before FB_exit changes Left.
    let noinit =
        FAILS_AT_ONE_SECOND.replace("    Table :", "    {attribute 'noinit'}\n    Table :");
    let mut values = Vec::new();
    let result = restarted(&noinit, 12_000, &mut values, |program| {
        program.cold_start(Duration::from_millis(500))
    });
    assert!(matches!(result, Err(RuntimeError::InvalidConfig(_))));
    assert_eq!(values, [7, 9, 4, 0].map(Value::DInt));
}

/// Specification 44 §13.3: a tool's call of a method needs a copy of the program's memory, which undoes a call
/// that does not end within its allowance. Worked by hand: a heap of 200,000 bytes has room for the 74,000, so
/// `SetPlain` gives `Plain` 5; one of 20,000 has none, so the call is refused and `Plain` keeps the scan's 4.
/// Catches a screen's command that ends a chip's program because the heap cannot hold its variables twice.
#[test]
fn a_tools_call_is_refused_where_the_program_has_no_room_beside_itself() {
    use trust_runtime::error::RuntimeError;
    use trust_runtime::value::{Duration, Value};
    use trust_runtime_core::native::tool::MethodCallError;

    let refused = RuntimeError::InvalidConfig(
        "the device has no memory left to keep the program's variables while the method runs"
            .into(),
    );
    for (heap, expected, plain) in [(200_000, Ok(()), 5), (20_000, Err(refused), 4)] {
        let inputs = [("Value".into(), Value::DInt(5))];
        let mut values = Vec::new();
        let result = restarted(FAILS_AT_ONE_SECOND, heap, &mut values, |program| {
            let at = Duration::from_millis(20);
            program
                .call_method("Main.Starts", "ISets", "SetPlain", &inputs, 10_000, at)
                .map(|_| ())
                .map_err(|(MethodCallError::Refused(error) | MethodCallError::Fault(error))| error)
        });
        assert_eq!(result, expected, "{heap} bytes");
        let expected = [7, 9, plain, 0].map(Value::DInt);
        assert_eq!(values, expected, "{heap} bytes");
    }
}

/// Runs `restart` on the given program after its first scan, in a heap with `heap` bytes free, and adds
/// what `Count`, `Log[2047]`, `Plain` and `Left` hold then to `values`.
fn restarted(
    source: &str,
    heap: usize,
    values: &mut Vec<trust_runtime::value::Value>,
    restart: impl FnOnce(
        &mut trust_runtime::native::NativeProgram<'_, trust_runtime::native::HostCode>,
    ) -> Result<(), trust_runtime::error::RuntimeError>,
) -> Result<(), trust_runtime::error::RuntimeError> {
    use trust_runtime::harness::SourceFile;
    use trust_runtime::native::{
        build_with_language, load, Device, NoHooks, Options, Target, Toolchain,
    };
    use trust_runtime::value::{Duration, Value};

    let target = Target::this_cpu().expect("a computer target");
    let work = trust_test_support::unique_temp_path("trust-restart-memory");
    let built = build_with_language(
        &[SourceFile::new(source)],
        &[],
        &Options {
            target,
            hooks: false,
        },
        trust_hir::Dialect::Codesys,
        &Toolchain::find().expect("TRUST_TOOLCHAIN names the toolchain"),
        &work,
    )
    .expect("the program compiles");
    let _ = std::fs::remove_dir_all(&work);
    let device = Device {
        target,
        program_memory: 1 << 20,
        task_stack: 1 << 20,
        max_statements: 1_000,
        trusted_keys: &[],
        components: &trust_runtime_core::components::Component::ALL,
        wall_clock: true,
    };
    let mut program = load(&built.image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the first start");
    let scanned = program.scan(Duration::from_millis(10), &mut NoHooks);
    scanned.expect("the first scan");
    FREE.with(|free| free.set(Some(heap)));
    let result = restart(&mut program);
    FREE.with(|free| free.set(None));
    for name in ["Count", "Log", "Plain", "Left"] {
        let symbol = program.image().find_variable(name).expect("a global");
        let value = program.read_symbol(symbol).expect("its value");
        values.push(match &value {
            Value::Array(array) => array.elements()[2047].clone(),
            _ => value,
        });
    }
    result
}
