//! Specification 34, "The allocation count", on a computer: the program's allocator counts each
//! thread's allocator operations, each allocation, reallocation and free once. This test binary
//! installs the counting allocator as the trust-runtime program does.

use std::alloc::{GlobalAlloc, Layout, System};

use trust_runtime::allocation_count::{count_operation, operations};

/// The system's allocator, counting as the trust-runtime program's does.
struct CountingAllocator;

// SAFETY: every operation forwards the caller's unchanged layout, pointer and new size to
// `System`; the counting touches only an atomic and a const-initialized thread-local `Cell`.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count_operation();
        // SAFETY: the caller's valid layout of non-zero size, unchanged.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        count_operation();
        // SAFETY: the caller returns a pointer/layout pair that `System` produced.
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count_operation();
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
