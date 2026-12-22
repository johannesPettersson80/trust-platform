//! References to a call's own variables (specification 44 §7.3): the number each holds, how long it
//! reaches its variable, and the records the calls link, each figure worked out by hand from the
//! specification.

use core::cell::Cell;
use core::ptr::{from_ref, null};

use crate::kernel::{frames, WITHOUT_DEBUGGER};
use crate::module::{call, call_with_own, fault, lend, run, Areas};
use crate::{plain_struct, Cx, Fault, FaultCode, Plain, RefValue, Str, AREA_CALL};

plain_struct! {
    /// A call's own variables: 4 bytes at 0, 4 at 4, and a `STRING[16]` of 18 at 8; 28 bytes with
    /// the 2 that align the next one.
    struct Own {
        pub counter: Cell<i32>,
        pub level: Cell<f32>,
        pub name: Str<16>,
    }
}

/// `ReferenceLifetime` as a call returns it.
const ENDED: u32 = FaultCode::ReferenceLifetime as u32;

/// The variables of a call with `counter`.
fn own(counter: i32) -> Own {
    let own = Own::ZEROED;
    own.counter.set(counter);
    own
}

/// Runs `body` as an entry point's with `next` as the next number. Gives what it returned and the
/// number that is next then.
fn entry_from(
    next: u64,
    body: impl for<'s> FnOnce(&'s mut Cx, &Areas<'s>) -> Result<(), Fault>,
) -> (u32, u64) {
    let mut cx = Cx::new(&WITHOUT_DEBUGGER);
    cx.next_number = next;
    let code = run(&raw mut cx, |cx, areas| body(cx, &areas));
    (code, cx.next_number)
}

/// Runs `body` as the first entry point's and gives what it returned.
fn entry(body: impl for<'s> FnOnce(&'s mut Cx, &Areas<'s>) -> Result<(), Fault>) -> u32 {
    entry_from(0, body).0
}

/// The `DINT` that `reference` names, or the code of the fault.
fn read(cx: &mut Cx, areas: &Areas<'_>, reference: &RefValue) -> Result<i32, u32> {
    areas
        .deref::<Cell<i32>>(cx, reference)
        .map(Cell::get)
        .map_err(Fault::raw)
}

/// A reference to a call's own variable holds 8 for the area and the number of the variable's first
/// byte: with 100 as the next number, `level` at byte 4 has number 104, and the call's 28 bytes
/// and its end leave 129 as the next. A write through the reference reaches the variable. Catches a reference
/// to the stack refused, as before, one that names another variable of the call, and two calls that
/// get the same numbers.
#[test]
fn a_call_refers_to_its_own_variable_by_its_number() {
    let (code, next) = entry_from(100, |cx, areas| {
        let own = own(0);
        call_with_own(cx, 3, null(), &own, |cx| {
            let level = areas.refer(cx, &own.level, RefValue::VARIABLE)?;
            assert_eq!(
                level,
                RefValue {
                    area: AREA_CALL,
                    kind: RefValue::VARIABLE,
                    generation: 0,
                    offset: 104,
                    extent: 4,
                    position: 0,
                }
            );
            areas.deref::<Cell<f32>>(cx, &level)?.set(2.5);
            assert_eq!(own.level.get(), 2.5);
            assert_eq!(own.counter.get(), 0);
            Ok(())
        })
    });
    assert_eq!((code, next), (0, 129));
}

/// A reference that outlives its call is `ReferenceLifetime`, and stays it while a later call of
/// the same POU runs with its variables in the very same memory. Catches a kept pointer that reads
/// whatever a later call put on the stack.
#[test]
fn a_reference_ends_with_the_call_it_was_taken_in() {
    let code = entry(|cx, areas| {
        let own = own(5);
        let kept = call_with_own(cx, 3, null(), &own, |cx| {
            let kept = areas.refer(cx, &own.counter, RefValue::VARIABLE)?;
            assert_eq!(read(cx, areas, &kept), Ok(5));
            Ok(kept)
        })?;
        assert_eq!(read(cx, areas, &kept), Err(ENDED));
        call_with_own(cx, 3, null(), &own, |cx| {
            let again = areas.refer(cx, &own.counter, RefValue::VARIABLE)?;
            assert_eq!(read(cx, areas, &again), Ok(5));
            assert_eq!(read(cx, areas, &kept), Err(ENDED));
            // 8 for the area, the number 0 the first call's counter had, and the bytes wanted.
            assert_eq!(cx.fault.detail, [8, 0, 4]);
            Ok(())
        })
    });
    assert_eq!(code, 0);
}

/// A callee reads and writes its caller's variable through a reference it is given, beside its own
/// variable of the same name, as `VAR_IN_OUT` and `POINTER TO` need it. Catches a search that looks
/// at the innermost call alone, and one that finds the callee's variable for the caller's.
#[test]
fn a_callee_reaches_its_callers_variable() {
    let code = entry(|cx, areas| {
        let outer = own(1);
        call_with_own(cx, 3, null(), &outer, |cx| {
            let given = areas.refer(cx, &outer.counter, RefValue::VARIABLE)?;
            let inner = own(20);
            call_with_own(cx, 4, null(), &inner, |cx| {
                let mine = areas.refer(cx, &inner.counter, RefValue::VARIABLE)?;
                assert_eq!((given.offset, mine.offset), (0, 29));
                let sum = read(cx, areas, &given).unwrap() + read(cx, areas, &mine).unwrap();
                areas.deref::<Cell<i32>>(cx, &given)?.set(sum);
                Ok(())
            })?;
            assert_eq!((outer.counter.get(), inner.counter.get()), (21, 20));
            Ok(())
        })
    });
    assert_eq!(code, 0);
}

/// The numbers of a call share the upper 16 bits: the 29 of 28 bytes and their end fit below 2^32
/// when they end there, and one number later the call starts at 2^32. Catches a structure cut by the carry, where `p[i]`, which
/// counts the lower 32 bits on, would name a number no byte has.
#[test]
fn a_call_takes_no_numbers_across_a_generation() {
    for (start, generation, offset, after) in [
        (0xFFFF_FFE3, 0, 0xFFFF_FFE3, 0x1_0000_0000),
        (0xFFFF_FFE4, 1, 0, 0x1_0000_001D),
    ] {
        let (code, next) = entry_from(start, |cx, areas| {
            let own = own(7);
            call_with_own(cx, 3, null(), &own, |cx| {
                let counter = areas.refer(cx, &own.counter, RefValue::VARIABLE)?;
                assert_eq!((counter.generation, counter.offset), (generation, offset));
                assert_eq!(read(cx, areas, &counter), Ok(7));
                Ok(())
            })
        });
        assert_eq!((code, next), (0, after));
    }
}

/// A reference holds the lower 48 bits of the count, so after the number 2^48 - 1 a call's numbers
/// start again at 0 while the count goes on: the 29 of the inner call end at 2^48 + 29. A caller can
/// then have higher numbers than the call it makes, and its variable is still reached there. Catches
/// a search that ends at the first record with lower numbers, a number that does not fit the
/// reference, and a count that goes back.
#[test]
fn a_callers_variable_is_reached_after_the_numbers_start_again() {
    let (code, next) = entry_from(0xFFFF_FFFF_FFE3, |cx, areas| {
        let outer = own(1);
        call_with_own(cx, 3, null(), &outer, |cx| {
            let given = areas.refer(cx, &outer.counter, RefValue::VARIABLE)?;
            assert_eq!((given.generation, given.offset), (0xFFFF, 0xFFFF_FFE3));
            let inner = own(2);
            call_with_own(cx, 4, null(), &inner, |cx| {
                let mine = areas.refer(cx, &inner.counter, RefValue::VARIABLE)?;
                assert_eq!((mine.generation, mine.offset), (0, 0));
                assert_eq!(read(cx, areas, &given), Ok(1));
                assert_eq!(read(cx, areas, &mine), Ok(2));
                Ok(())
            })
        })
    });
    assert_eq!((code, next), (0, 0x1_0000_0000_001D));
}

/// A call that ends with a fault takes its record out as one that returns does, and leaves its
/// caller's statement the running one, so a `__TRY` that goes on reaches the caller's variables and
/// none of the call's. Catches a record left linked to memory that is gone.
#[test]
fn a_fault_ends_the_call_too() {
    let code = entry(|cx, areas| {
        let outer = own(1);
        call_with_own(cx, 3, null(), &outer, |cx| {
            let mine = areas.refer(cx, &outer.counter, RefValue::VARIABLE)?;
            cx.stmt = 7;
            let mut kept = RefValue::NULL_REF;
            let ended = {
                let inner = own(2);
                call_with_own(cx, 4, null(), &inner, |cx| -> Result<(), Fault> {
                    cx.stmt = 11;
                    kept = areas.refer(cx, &inner.counter, RefValue::VARIABLE)?;
                    Err(fault(cx, FaultCode::DivisionByZero, 0, 0, 0))
                })
            };
            assert_eq!(
                ended.map_err(Fault::raw),
                Err(FaultCode::DivisionByZero as u32)
            );
            assert_eq!(cx.stmt, 7);
            assert_eq!(read(cx, areas, &kept), Err(ENDED));
            assert_eq!(read(cx, areas, &mine), Ok(1));
            Ok(())
        })
    });
    assert_eq!(code, 0);
}

/// The bytes of a call's string are written through a pointer as those of a string in an area, and
/// give the text its length: the string at byte 8 of a call with 100 as its first number has
/// number 108 and spans its length and 16 bytes, 18. Catches a write through the pointer that
/// leaves the length at 0, which reads as an empty text.
#[test]
fn bytes_written_to_a_calls_string_become_its_text() {
    let (code, _) = entry_from(100, |cx, areas| {
        let own = own(0);
        call_with_own(cx, 3, null(), &own, |cx| {
            let bytes = areas.refer_text_bytes(cx, own.name.view(), 0)?;
            assert_eq!(
                (bytes.area, bytes.offset, bytes.extent, bytes.position),
                (AREA_CALL, 108, 18, 0)
            );
            for (position, byte) in (0u32..).zip(*b"Hi\0") {
                let at = RefValue { position, ..bytes };
                areas.deref::<Cell<u8>>(cx, &at)?.set(byte);
                areas.bytes_written(cx, &at, 1)?;
            }
            assert_eq!(own.name.len.get(), 2);
            Ok(())
        })
    });
    assert_eq!(code, 0);
}

/// A kernel reads a call's record as it reads a debug image's: the POU, the statement that called
/// it and its variables by their offsets, whether something refers to them or not; and a variable
/// of a call without numbers, which leaves the next number at 29, has no reference. Catches a record whose frame does not come first,
/// and a reference made up for a variable that no search finds again.
#[test]
fn a_kernel_reads_the_frame_of_either_kind_of_call() {
    let (code, next) = entry_from(0, |cx, areas| {
        cx.stmt = 5;
        let outer = own(258);
        call_with_own(cx, 3, null(), &outer, |cx| {
            cx.stmt = 6;
            let inner = own(772);
            call(cx, 4, null(), from_ref(&inner).cast(), |cx| {
                let mut linked = frames(cx);
                for expected in [(4, 6, 772), (3, 5, 258)] {
                    let frame = linked.next().unwrap();
                    let mut counter = [0; 4];
                    assert!(frame.read(28, 0, &mut counter));
                    let counter = i32::from_ne_bytes(counter);
                    assert_eq!((frame.pou, frame.call_stmt, counter), expected);
                }
                assert!(linked.next().is_none());
                let none = areas.refer(cx, &inner.counter, RefValue::VARIABLE);
                assert_eq!(none.map_err(Fault::raw), Err(ENDED));
                Ok(())
            })
        })
    });
    assert_eq!((code, next), (0, 29));
}

plain_struct! {
    /// A call's own variables with an instance of a block without variables behind them: 4 bytes,
    /// and the instance of none at the end, byte 4.
    struct WithEmpty {
        pub counter: Cell<i32>,
        pub empty: Empty,
    }
}

plain_struct! {
    /// The instance of a function block without variables.
    struct Empty {}
}

/// An instance without variables has a number too, one that no byte and no other call has: in a
/// call of 4 bytes with 0 as its first number it is 4, and the next call's first variable gets 5.
/// So a pointer to it ends with its call, as one to a variable does. Catches an instance of no
/// bytes that shares its number with the next call, whose variables a kept pointer would name, and
/// one that a call without numbers is found for.
#[test]
fn an_instance_without_variables_has_its_own_number() {
    let code = entry(|cx, areas| {
        let first = WithEmpty::ZEROED;
        let kept = call_with_own(cx, 3, null(), &first, |cx| {
            let kept = areas.refer(cx, &first.empty, RefValue::INSTANCE)?;
            assert_eq!((kept.offset, kept.extent), (4, 0));
            assert!(areas.deref::<Empty>(cx, &kept).is_ok());
            Ok(kept)
        })?;
        let second = own(1);
        call_with_own(cx, 4, null(), &second, |cx| {
            let counter = areas.refer(cx, &second.counter, RefValue::VARIABLE)?;
            assert_eq!(counter.offset, 5);
            let ended = areas.deref::<Empty>(cx, &kept).map(|_| ());
            assert_eq!(ended.map_err(Fault::raw), Err(ENDED));
            Ok(())
        })?;
        let zero = RefValue { offset: 0, ..kept };
        call(cx, 5, null(), from_ref(&second).cast(), |cx| {
            let ended = areas.deref::<Empty>(cx, &zero).map(|_| ());
            assert_eq!(ended.map_err(Fault::raw), Err(ENDED));
            Ok(())
        })
    });
    assert_eq!(code, 0);
}

/// Values that a Rust POU lends the Structured Text it calls have numbers of their own while that
/// call runs, beside the caller's variables, and none after it; the debugger's call stack shows the
/// calls that run and nothing for the values. Catches an in-out of a Rust POU that still ends the
/// scan, one value that hides the other or the caller's variables, and a frame of a POU that does
/// not exist.
#[test]
fn a_lent_value_is_reached_until_the_call_returns() {
    let code = entry(|cx, areas| {
        let outer = own(1);
        call_with_own(cx, 3, null(), &outer, |cx| {
            let mine = areas.refer(cx, &outer.counter, RefValue::VARIABLE)?;
            let (first, second) = (Cell::new(10), Cell::new(20));
            let kept = lend(cx, &first, |cx| {
                lend(cx, &second, |cx| {
                    let a = areas.refer(cx, &first, RefValue::VARIABLE)?;
                    let b = areas.refer(cx, &second, RefValue::VARIABLE)?;
                    // The caller's 29 numbers, then the 5 of the first value.
                    assert_eq!((mine.offset, a.offset, b.offset), (0, 29, 34));
                    let called = own(0);
                    call(cx, 4, null(), from_ref(&called).cast(), |cx| {
                        areas.deref::<Cell<i32>>(cx, &a)?.set(11);
                        assert_eq!(read(cx, areas, &b), Ok(20));
                        assert_eq!(read(cx, areas, &mine), Ok(1));
                        assert!(frames(cx).map(|frame| frame.pou).eq([4, 3]));
                        Ok(())
                    })?;
                    Ok(a)
                })
            })?;
            assert_eq!(first.get(), 11);
            assert_eq!(read(cx, areas, &kept), Err(ENDED));
            assert_eq!(read(cx, areas, &mine), Ok(1));
            Ok(())
        })
    });
    assert_eq!(code, 0);
}

/// A release image links no record for a call that nothing refers into, so a Rust POU may lend a
/// value where no call has one. Catches a value lent only where a record is linked.
#[test]
fn a_value_is_lent_where_no_call_has_a_record() {
    let code = entry(|cx, areas| {
        let value = Cell::new(10);
        lend(cx, &value, |cx| {
            let lent = areas.refer(cx, &value, RefValue::VARIABLE)?;
            assert_eq!(read(cx, areas, &lent), Ok(10));
            Ok(())
        })
    });
    assert_eq!(code, 0);
}
