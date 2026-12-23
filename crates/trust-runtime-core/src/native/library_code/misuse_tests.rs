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
use crate::native::image::{sample_with_library, type_kind, Library, LibraryType};

/// A call, and the misuse that it is: the function's place, the wrong argument, its value and the
/// instance.
type WrongCall = (
    fn(&mut dyn LibrarySink) -> u32,
    (u32, u32, i64, Option<u32>),
);

/// NX-25: each argument that only faulty library code gives, by its place after the context and its
/// value; 0 is the value of a null pointer. The family has the instances 0 and 1, the logger 10
/// members (its number 10 would be its property's alias), of which 8 is the compiler's `__CLASS`,
/// and a queue of 64 bytes. Catches a check left out, one that names another argument, a wrong call
/// that wrote or staged something, and library code that makes an object one of another class.
#[test]
fn each_wrong_argument_is_named() {
    let cases: [WrongCall; 40] = [
        (|api| api.read(2, 0, Some(&mut [0])), (1, 1, 2, None)),
        (
            |api| api.read(1, 10, Some(&mut [0; 4])),
            (1, 2, 10, Some(1)),
        ),
        (|api| api.read(1, 8, Some(&mut [0; 2])), (1, 2, 8, Some(1))),
        (|api| api.read(1, 0, None), (1, 3, 0, Some(1))),
        (|api| api.read(1, 2, Some(&mut [0; 3])), (1, 4, 3, Some(1))),
        (|api| api.write(2, 1, Some(&[1])), (2, 1, 2, None)),
        // `SockResult` is the logger's alone; then an input, an in-out member and a constant.
        (|api| api.write(0, 6, Some(&[1; 4])), (2, 2, 6, Some(0))),
        (|api| api.write(0, 0, Some(&[1])), (2, 2, 0, Some(0))),
        (|api| api.write(0, 3, Some(&[1; 32])), (2, 2, 3, Some(0))),
        (|api| api.write(0, 5, Some(&[1; 2])), (2, 2, 5, Some(0))),
        (|api| api.write(1, 8, Some(&[1, 0])), (2, 2, 8, Some(1))),
        (|api| api.write(0, 1, None), (2, 3, 0, Some(0))),
        (|api| api.write(0, 1, Some(&[1; 2])), (2, 4, 2, Some(0))),
        (|api| api.write(1, 2, Some(&[1; 3])), (2, 4, 3, Some(1))),
        (
            |api| api.buffer(2, 3, Some(&mut Buffer::default())),
            (3, 1, 2, None),
        ),
        // No member; an output; an in-out member that takes no array of bytes.
        (
            |api| api.buffer(1, 10, Some(&mut Buffer::default())),
            (3, 2, 10, Some(1)),
        ),
        (
            |api| api.buffer(1, 6, Some(&mut Buffer::default())),
            (3, 2, 6, Some(1)),
        ),
        (
            |api| api.buffer(1, 9, Some(&mut Buffer::default())),
            (3, 2, 9, Some(1)),
        ),
        (
            |api| api.buffer(1, 8, Some(&mut Buffer::default())),
            (3, 2, 8, Some(1)),
        ),
        (|api| api.buffer(1, 3, None), (3, 3, 0, Some(1))),
        (
            |api| api.buffer_read(None, 0, Some(&mut [0])),
            (4, 1, 0, None),
        ),
        (
            |api| {
                let other = Buffer {
                    instance: 2,
                    ..CHECKED
                };
                api.buffer_read(Some(other), 0, Some(&mut [0]))
            },
            (4, 1, 3, None),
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
            (4, 1, 3, Some(0)),
        ),
        (
            |api| {
                let other = Buffer {
                    member: 6,
                    ..CHECKED
                };
                api.buffer_read(Some(other), 0, Some(&mut [0]))
            },
            (4, 1, 6, Some(1)),
        ),
        (
            |api| api.buffer_read(Some(Buffer { len: 9, ..CHECKED }), 0, Some(&mut [0])),
            (4, 1, 3, Some(1)),
        ),
        (
            |api| api.buffer_read(Some(CHECKED), 9, Some(&mut [])),
            (4, 2, 9, Some(1)),
        ),
        (
            |api| api.buffer_read(Some(CHECKED), 0, None),
            (4, 3, 0, Some(1)),
        ),
        (
            |api| api.buffer_read(Some(CHECKED), 4, Some(&mut [0; 5])),
            (4, 4, 5, Some(1)),
        ),
        (|api| api.buffer_write(None, 0, Some(&[1])), (5, 1, 0, None)),
        (
            |api| api.buffer_write(Some(CHECKED), 9, Some(&[])),
            (5, 2, 9, Some(1)),
        ),
        (
            |api| api.buffer_write(Some(CHECKED), 0, None),
            (5, 3, 0, Some(1)),
        ),
        (
            |api| api.buffer_write(Some(CHECKED), 4, Some(&[1; 5])),
            (5, 4, 5, Some(1)),
        ),
        (|api| api.stage(2, form::EVENT, Some(&[1])), (6, 1, 2, None)),
        (|api| api.stage(1, 0, Some(&[1])), (6, 2, 0, Some(1))),
        (|api| api.stage(1, 5, Some(&[1])), (6, 2, 5, Some(1))),
        // Only the call that renumbers stages a handle to close.
        (
            |api| api.stage(NO_INSTANCE, form::CLOSE_HANDLE, Some(&[1; 4])),
            (6, 2, 4, None),
        ),
        (|api| api.stage(1, form::EVENT, None), (6, 3, 0, Some(1))),
        // 57 bytes round up to 64, and 8 more do not fit.
        (
            |api| api.stage(1, form::EVENT, Some(&[1; 57])),
            (6, 4, 57, Some(1)),
        ),
        (|api| api.continues(2, Some(&mut 0)), (7, 1, 2, None)),
        (|api| api.continues(1, None), (7, 2, 0, Some(1))),
    ];
    for (call, (function, argument, value, instance)) in cases {
        let mut memory = Memory::with_buffer(global(116, 8));
        let before = memory.globals.clone();
        let mut area = FamilyMemory::new(&memory.image(), 0).unwrap();
        let (answer, misused, changes) = as_part(&mut memory, &mut area, (part::EXCHANGE, 0), call);
        let expected = misuse(function, argument, value, instance);
        assert_eq!((answer, misused), (result::MISUSE, expected));
        assert_eq!((&memory.globals, changes.len()), (&before, 0));
        let family = area.family();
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
        let expected = misuse(3, 2, 3, Some(1));
        assert_eq!((answer, misused), (result::MISUSE, expected));
    }
}

/// The program of `tests` with members of an enumeration and of subranges: `Count` (4) is an
/// `INT (-5..20)` by an alias's name, `Received` (2) an `ARRAY[0..0] OF ARRAY[0..1]` of it, and the
/// logger's `Mode` (10) an enumeration of the numbers 0 and 7.
fn bounded(library: &mut Library) {
    blocks(library);
    let first = TCP_CLIENT + u32::try_from(library.types.len()).unwrap();
    let [level, alias, pair, pairs, mode] = [0, 1, 2, 3, 4].map(|place| first + place);
    let values = ["Auto", "Manual"].map(|name| i64::from(library.strings.add(name)));
    let ty = |kind, base, size, bounds| LibraryType {
        kind,
        base,
        size,
        bounds,
        ..LibraryType::default()
    };
    library.types.extend([
        ty(type_kind::SUBRANGE, type_kind::INT, 2, vec![(-5, 20)]),
        ty(type_kind::ALIAS, level, 2, vec![]),
        ty(type_kind::ARRAY, alias, 4, vec![(0, 1)]),
        ty(type_kind::ARRAY, pair, 4, vec![(0, 0)]),
        ty(type_kind::ENUM, 0, 2, vec![(values[0], 0), (values[1], 7)]),
    ]);
    for block in &mut library.types[..2] {
        block.members[4].1 = alias;
        block.members[2].1 = pairs;
    }
    library.types[1].members.insert(10, ("Mode", mode, 68, 0));
}

/// NX-25, NX-26 and specification 10 §2.4: a number that its member's type does not take, outside a
/// subrange or not declared by an enumeration, is misuse of the bytes, argument 3, whose detail is the
/// number; nothing is written or recorded. One that it takes is written, the bounds themselves
/// included. Catches a value in the program that Structured Text can never store there, which a replay
/// then refuses, a check of an array's first element only, and one that reads a negative number as a
/// large one.
#[test]
fn a_number_that_the_members_type_does_not_take_is_misuse() {
    let numbers = |numbers: [i16; 2]| {
        let [first, second] = numbers.map(i16::to_le_bytes);
        [first[0], first[1], second[0], second[1]]
    };
    let written = |member, bytes: &[u8]| {
        let mut memory = Memory::new();
        memory.image = sample_with_library(bounded, None);
        let image = Image::parse(&memory.image).unwrap();
        assert_eq!(image.check_tables(), Ok(()), "a kernel admits the image");
        let before = memory.globals.clone();
        let (_, misused, changes) = exchange(&mut memory, |api| api.write(1, member, Some(bytes)));
        if misused.is_some() {
            assert_eq!((&memory.globals, changes.len()), (&before, 0));
        }
        misused
    };
    let single = |number: i16| number.to_le_bytes();
    for (member, taken, refused) in [(4, [-5, 20], [-6, 21]), (10, [0, 7], [-1, 3])] {
        for number in taken {
            assert_eq!(written(member, &single(number)), None, "{number}");
        }
        for number in refused {
            let expected = misuse(2, 3, number.into(), Some(1));
            assert_eq!(written(member, &single(number)), expected);
        }
    }
    assert_eq!(written(2, &numbers([20, -5])), None);
    assert_eq!(written(2, &numbers([20, 21])), misuse(2, 3, 21, Some(1)));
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
    let mut area = FamilyMemory::new(&memory.image(), 0).unwrap();
    let family = area.family();
    let program = Program {
        memory: &mut memory,
        names: &mut names,
        hooks: &mut Recording::default(),
    };

    let entry = LibEntry::standing_in::<MisusesAndFaults>();
    let result = family.call(entry, invocation(part::EXCHANGE, 0), Some(program));

    assert_eq!(result.err(), misuse(1, 1, 2, None));
}

/// NX-25: "A call after the first misuse does nothing and is misuse too, so the first one is
/// reported." Catches a library whose author is sent to a later call that only followed from the
/// first, and one that goes on writing the program's blocks.
#[test]
fn after_a_misuse_no_call_does_anything() {
    let mut memory = Memory::with_buffer(global(116, 8));
    let before = memory.globals.clone();
    let mut area = FamilyMemory::new(&memory.image(), 0).unwrap();
    let mut number = 99;
    let (answers, misused, changes) = as_part(&mut memory, &mut area, (part::EXCHANGE, 0), |api| {
        [
            api.read(1, 77, Some(&mut [0; 4])),
            api.read(5, 0, Some(&mut [0])),
            api.write(1, 2, Some(&[1; 4])),
            api.buffer_write(Some(CHECKED), 0, Some(&[1])),
            api.stage(1, form::EVENT, Some(&[1])),
            api.continues(1, Some(&mut number)),
        ]
    });
    assert_eq!(answers, [result::MISUSE; 6]);
    assert_eq!(misused, misuse(1, 2, 77, Some(1)));
    assert_eq!(
        (memory.globals.clone(), changes, number),
        (before, vec![], 99)
    );
    let family = area.family();
    assert_eq!(family.staged().count(), 0);
}

/// NX-25's table and NX-26: the exchange may call all but `answer` (8), its call that renumbers only
/// `stage` (6) in form 4 and `continues` (7), Stop and Retire only `stage`, Convert only `continues`,
/// and the operation none. A call of another function is misuse by its argument 0. Catches a part that
/// reaches the program's blocks while the program runs.
#[test]
fn each_part_calls_only_its_own_functions() {
    let parts: [((u32, u32), &[u32]); 6] = [
        (
            (part::EXCHANGE, exchange::FIRST_SINCE_START),
            &[1, 2, 3, 4, 5, 6, 7],
        ),
        ((part::EXCHANGE, exchange::RENUMBER), &[6, 7]),
        ((part::OPERATION, 0), &[]),
        ((part::LIFECYCLE, lifecycle::STOP), &[6]),
        ((part::LIFECYCLE, lifecycle::RETIRE), &[6]),
        ((part::LIFECYCLE, lifecycle::CONVERT), &[7]),
    ];
    for (called, allowed) in parts {
        let renumbers = called == (part::EXCHANGE, exchange::RENUMBER);
        let form = if renumbers {
            form::CLOSE_HANDLE
        } else {
            form::EVENT
        };
        for function in 1..=8 {
            let mut memory = Memory::with_buffer(global(116, 8));
            let mut area = FamilyMemory::new(&memory.image(), 0).unwrap();
            let (_, misused, _) = as_part(&mut memory, &mut area, called, |api| match function {
                1 => api.read(1, 0, Some(&mut [0])),
                2 => api.write(1, 1, Some(&[1])),
                3 => api.buffer(1, 3, Some(&mut Buffer::default())),
                4 => api.buffer_read(Some(CHECKED), 0, Some(&mut [0])),
                5 => api.buffer_write(Some(CHECKED), 0, Some(&[1])),
                6 => api.stage(1, form, Some(&[1; 4])),
                7 => api.continues(1, Some(&mut 0)),
                _ => api.answer(Some(&[1])),
            });
            let expected = if allowed.contains(&function) {
                None
            } else {
                misuse(function, 0, 0, (function != 8).then_some(1))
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
    assert_eq!(text(1, 4, 3), "library code misused read: argument 4 is 3");
    assert_eq!(
        text(65_539, 1, 7),
        "library code misused 1.3: argument 1 is 7"
    );
    let error = misuse(1, 4, 3, None).unwrap().error;
    assert_eq!(error.stable_code().as_str(), "runtime_library_misuse");
}
