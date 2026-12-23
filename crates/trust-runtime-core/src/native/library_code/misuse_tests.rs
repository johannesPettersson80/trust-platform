//! The misuse of the kernel's functions by library code (specification 44 NX-25 and NX-32): which
//! calls are misuse, and how it is reported, on the program of `tests`. Every expected value is worked
//! out from the specification.

use alloc::string::ToString;
use alloc::vec;

use trust_plc_abi::kernel::{LibrarySink, StandIn, LIBRARY_API};
use trust_plc_abi::library::{exchange, form, lifecycle, part, result, Buffer, LibCx, NO_INSTANCE};
use trust_plc_abi::FaultCode;

use super::tests::{
    as_part, blocks, exchange, global, invocation, misuse, Memory, Recording, CHECKED, INT,
    OPEN_BYTES, TCP_CLIENT,
};
use super::*;
use crate::fault::Misuse;
use crate::native::image::{sample_with_library, Library};

/// A call, and the misuse that it is: the function's place, the wrong argument, its value and the
/// instance.
type WrongCall = (
    fn(&mut dyn LibrarySink) -> u32,
    (u32, u32, i64, Option<u32>),
);

/// NX-25: each argument that only faulty library code gives, by its place after the context and its
/// value; 0 is the value of a null pointer. The family has the instances 0 and 1, the logger 10
/// members (its number 10 would be its property's alias), of which 8 is the compiler's `__CLASS`,
/// which `member` never gives, and a queue of 64 bytes. Catches a check left out, one that names
/// another argument, a wrong call that wrote or staged something, and library code that makes an
/// object one of another class.
#[test]
fn each_wrong_argument_is_named() {
    let cases: [WrongCall; 43] = [
        (
            |api| api.member(2, Some(b"Enable"), Some(&mut 0)),
            (1, 1, 2, None),
        ),
        (|api| api.member(0, None, Some(&mut 0)), (1, 2, 0, Some(0))),
        (
            |api| api.member(0, Some(b"Enable"), None),
            (1, 4, 0, Some(0)),
        ),
        (|api| api.read(2, 0, Some(&mut [0])), (2, 1, 2, None)),
        (
            |api| api.read(1, 10, Some(&mut [0; 4])),
            (2, 2, 10, Some(1)),
        ),
        (|api| api.read(1, 8, Some(&mut [0; 2])), (2, 2, 8, Some(1))),
        (|api| api.read(1, 0, None), (2, 3, 0, Some(1))),
        (|api| api.read(1, 2, Some(&mut [0; 3])), (2, 4, 3, Some(1))),
        (|api| api.write(2, 1, Some(&[1])), (3, 1, 2, None)),
        // `SockResult` is the logger's alone; then an input, an in-out member and a constant.
        (|api| api.write(0, 6, Some(&[1; 4])), (3, 2, 6, Some(0))),
        (|api| api.write(0, 0, Some(&[1])), (3, 2, 0, Some(0))),
        (|api| api.write(0, 3, Some(&[1; 32])), (3, 2, 3, Some(0))),
        (|api| api.write(0, 5, Some(&[1; 2])), (3, 2, 5, Some(0))),
        (|api| api.write(1, 8, Some(&[1, 0])), (3, 2, 8, Some(1))),
        (|api| api.write(0, 1, None), (3, 3, 0, Some(0))),
        (|api| api.write(0, 1, Some(&[1; 2])), (3, 4, 2, Some(0))),
        (|api| api.write(1, 2, Some(&[1; 3])), (3, 4, 3, Some(1))),
        (
            |api| api.buffer(2, 3, Some(&mut Buffer::default())),
            (4, 1, 2, None),
        ),
        // No member; an output; an in-out member that takes no array of bytes.
        (
            |api| api.buffer(1, 10, Some(&mut Buffer::default())),
            (4, 2, 10, Some(1)),
        ),
        (
            |api| api.buffer(1, 6, Some(&mut Buffer::default())),
            (4, 2, 6, Some(1)),
        ),
        (
            |api| api.buffer(1, 9, Some(&mut Buffer::default())),
            (4, 2, 9, Some(1)),
        ),
        (
            |api| api.buffer(1, 8, Some(&mut Buffer::default())),
            (4, 2, 8, Some(1)),
        ),
        (|api| api.buffer(1, 3, None), (4, 3, 0, Some(1))),
        (
            |api| api.buffer_read(None, 0, Some(&mut [0])),
            (5, 1, 0, None),
        ),
        (
            |api| {
                let other = Buffer {
                    instance: 2,
                    ..CHECKED
                };
                api.buffer_read(Some(other), 0, Some(&mut [0]))
            },
            (5, 1, 3, None),
        ),
        // The client's reference is `NULL`.
        (
            |api| {
                let other = Buffer {
                    instance: 0,
                    ..CHECKED
                };
                api.buffer_read(Some(other), 0, Some(&mut [0]))
            },
            (5, 1, 3, Some(0)),
        ),
        (
            |api| {
                let other = Buffer {
                    member: 6,
                    ..CHECKED
                };
                api.buffer_read(Some(other), 0, Some(&mut [0]))
            },
            (5, 1, 6, Some(1)),
        ),
        (
            |api| api.buffer_read(Some(Buffer { len: 9, ..CHECKED }), 0, Some(&mut [0])),
            (5, 1, 3, Some(1)),
        ),
        (
            |api| api.buffer_read(Some(CHECKED), 9, Some(&mut [])),
            (5, 2, 9, Some(1)),
        ),
        (
            |api| api.buffer_read(Some(CHECKED), 0, None),
            (5, 3, 0, Some(1)),
        ),
        (
            |api| api.buffer_read(Some(CHECKED), 4, Some(&mut [0; 5])),
            (5, 4, 5, Some(1)),
        ),
        (|api| api.buffer_write(None, 0, Some(&[1])), (6, 1, 0, None)),
        (
            |api| api.buffer_write(Some(CHECKED), 9, Some(&[])),
            (6, 2, 9, Some(1)),
        ),
        (
            |api| api.buffer_write(Some(CHECKED), 0, None),
            (6, 3, 0, Some(1)),
        ),
        (
            |api| api.buffer_write(Some(CHECKED), 4, Some(&[1; 5])),
            (6, 4, 5, Some(1)),
        ),
        (|api| api.stage(2, form::EVENT, Some(&[1])), (7, 1, 2, None)),
        (|api| api.stage(1, 0, Some(&[1])), (7, 2, 0, Some(1))),
        (|api| api.stage(1, 5, Some(&[1])), (7, 2, 5, Some(1))),
        // Only the call that renumbers stages a handle to close.
        (
            |api| api.stage(NO_INSTANCE, form::CLOSE_HANDLE, Some(&[1; 4])),
            (7, 2, 4, None),
        ),
        (|api| api.stage(1, form::EVENT, None), (7, 3, 0, Some(1))),
        // 57 bytes round up to 64, and 8 more do not fit.
        (
            |api| api.stage(1, form::EVENT, Some(&[1; 57])),
            (7, 4, 57, Some(1)),
        ),
        (|api| api.continues(2, Some(&mut 0)), (8, 1, 2, None)),
        (|api| api.continues(1, None), (8, 2, 0, Some(1))),
    ];
    for (call, (function, argument, value, instance)) in cases {
        let mut memory = Memory::with_buffer(global(116, 8));
        let before = memory.globals.clone();
        let mut area = LibraryArea::new(&memory.image()).unwrap();
        let (answer, misused, changes) = as_part(&mut memory, &mut area, (part::EXCHANGE, 0), call);
        let expected = misuse(function, argument, value, instance);
        assert_eq!((answer, misused), (result::MISUSE, expected));
        assert_eq!((&memory.globals, changes.len()), (&before, 0));
        let family = area.family(&memory.image(), 0).unwrap();
        assert_eq!(family.staged().count(), 0);
    }
}

/// NX-25, NX-26: `buffer` takes an in-out `ARRAY[*] OF BYTE` only. The logger's `RxBuffer` (3) is an
/// `ARRAY[*] OF INT` here, and then an `ARRAY[0..7] OF BYTE`. Catches a check that asks only for open
/// bounds, whose elements would be cut in two, and one that asks only for bytes, beside whose
/// reference the caller leaves no bounds.
#[test]
fn a_buffer_is_an_in_out_array_of_bytes_with_open_bounds() {
    let integers: fn(&mut Library) = |library| {
        blocks(library);
        library.types[(OPEN_BYTES - TCP_CLIENT) as usize].base = INT;
    };
    let closed: fn(&mut Library) = |library| {
        blocks(library);
        library.types[(OPEN_BYTES - TCP_CLIENT) as usize].bounds = vec![(0, 7)];
    };
    for change in [integers, closed] {
        let mut memory = Memory::with_buffer(global(116, 8));
        memory.image = sample_with_library(change, None);
        let (answer, misused, _) = exchange(&mut memory, |api| {
            api.buffer(1, 3, Some(&mut Buffer::default()))
        });
        let expected = misuse(4, 2, 3, Some(1));
        assert_eq!((answer, misused), (result::MISUSE, expected));
    }
}

/// A part that calls `read` for an instance that its family does not have, and then ends with a fault
/// of its own.
struct MisusesAndFaults;

impl StandIn for MisusesAndFaults {
    fn call(cx: &mut LibCx) -> u32 {
        let answer = (LIBRARY_API.read)(cx, 2, 0, core::ptr::null_mut(), 1);
        assert_eq!(answer, result::MISUSE);
        cx.fault.stmt = 1;
        FaultCode::DivisionByZero as u32
    }
}

/// NX-32: the first misuse is the fault of the part, whatever the part returned after it. Catches a
/// division by zero reported to the user in place of the library's mistake that led to it.
#[test]
fn a_misuse_is_reported_before_the_parts_own_fault() {
    let mut memory = Memory::new();
    let mut names = Names::new(&memory.image()).unwrap();
    let mut area = LibraryArea::new(&memory.image()).unwrap();
    let family = area.family(&memory.image(), 0).unwrap();
    let program = Program {
        memory: &mut memory,
        names: &mut names,
        hooks: &mut Recording::default(),
    };

    let entry = LibEntry::standing_in::<MisusesAndFaults>();
    let result = family.call(entry, invocation(part::EXCHANGE, 0), Some(program));

    assert_eq!(result.err(), misuse(2, 1, 2, None));
}

/// NX-25: "A call after the first misuse does nothing and is misuse too, so the first one is
/// reported." Catches a library whose author is sent to a later call that only followed from the
/// first, and one that goes on writing the program's blocks.
#[test]
fn after_a_misuse_no_call_does_anything() {
    let mut memory = Memory::with_buffer(global(116, 8));
    let before = memory.globals.clone();
    let mut area = LibraryArea::new(&memory.image()).unwrap();
    let mut number = 99;
    let (answers, misused, changes) = as_part(&mut memory, &mut area, (part::EXCHANGE, 0), |api| {
        [
            api.read(1, 77, Some(&mut [0; 4])),
            api.read(5, 0, Some(&mut [0])),
            api.write(1, 2, Some(&[1; 4])),
            api.buffer_write(Some(CHECKED), 0, Some(&[1])),
            api.stage(1, form::EVENT, Some(&[1])),
            api.member(0, Some(b"Connected"), Some(&mut number)),
        ]
    });
    assert_eq!(answers, [result::MISUSE; 6]);
    assert_eq!(misused, misuse(2, 2, 77, Some(1)));
    assert_eq!(
        (memory.globals.clone(), changes, number),
        (before, vec![], 99)
    );
    let family = area.family(&memory.image(), 0).unwrap();
    assert_eq!(family.staged().count(), 0);
}

/// NX-25's table and NX-26: the exchange may call all but `answer` (9), its call that renumbers only
/// `stage` (7) in form 4 and `continues` (8), Stop and Retire only `stage`, Convert only `continues`,
/// and the operation none. A call of another function is misuse by its argument 0. Catches a part that
/// reaches the program's blocks while the program runs.
#[test]
fn each_part_calls_only_its_own_functions() {
    let parts: [((u32, u32), &[u32]); 6] = [
        (
            (part::EXCHANGE, exchange::FIRST_SINCE_START),
            &[1, 2, 3, 4, 5, 6, 7, 8],
        ),
        ((part::EXCHANGE, exchange::RENUMBER), &[7, 8]),
        ((part::OPERATION, 0), &[]),
        ((part::LIFECYCLE, lifecycle::STOP), &[7]),
        ((part::LIFECYCLE, lifecycle::RETIRE), &[7]),
        ((part::LIFECYCLE, lifecycle::CONVERT), &[8]),
    ];
    for (called, allowed) in parts {
        let renumbers = called == (part::EXCHANGE, exchange::RENUMBER);
        let form = if renumbers {
            form::CLOSE_HANDLE
        } else {
            form::EVENT
        };
        for function in 1..=9 {
            let mut memory = Memory::with_buffer(global(116, 8));
            let mut area = LibraryArea::new(&memory.image()).unwrap();
            let (_, misused, _) = as_part(&mut memory, &mut area, called, |api| match function {
                1 => api.member(1, Some(b"Enable"), Some(&mut 0)),
                2 => api.read(1, 0, Some(&mut [0])),
                3 => api.write(1, 1, Some(&[1])),
                4 => api.buffer(1, 3, Some(&mut Buffer::default())),
                5 => api.buffer_read(Some(CHECKED), 0, Some(&mut [0])),
                6 => api.buffer_write(Some(CHECKED), 0, Some(&[1])),
                7 => api.stage(1, form, Some(&[1; 4])),
                8 => api.continues(1, Some(&mut 0)),
                _ => api.answer(Some(&[1])),
            });
            let expected = if allowed.contains(&function) {
                None
            } else {
                misuse(function, 0, 0, (function != 9).then_some(1))
            };
            assert_eq!(misused, expected, "{called:?}: {function}");
        }
    }
}

/// NX-32's texts and stable code. The functions of `LibApi` have their names, and a function of a
/// system family its family's id and its place there (id × 65,536 + place): 65,539 is place 3 of the
/// family 1. Catches a text that sends the library's author to another function or argument.
#[test]
fn a_misuse_names_the_function_and_the_argument() {
    let text = |function, argument, value| {
        RuntimeError::LibraryMisuse(Misuse {
            function,
            argument,
            value,
        })
        .to_string()
    };
    for (function, name) in (1..).zip([
        "member",
        "read",
        "write",
        "buffer",
        "buffer_read",
        "buffer_write",
        "stage",
        "continues",
        "answer",
    ]) {
        assert_eq!(
            text(function, 0, 0),
            alloc::format!("library code called {name}, which its part may not call")
        );
    }
    assert_eq!(text(2, 4, 3), "library code misused read: argument 4 is 3");
    assert_eq!(
        text(65_539, 1, 7),
        "library code misused 1.3: argument 1 is 7"
    );
    let error = misuse(2, 4, 3, None).unwrap().error;
    assert_eq!(error.stable_code().as_str(), "runtime_library_misuse");
}
