//! `p[i]` of a `POINTER TO T` (specification 02 §4.2): the element `i` places of `SIZEOF(T)` bytes
//! on from the one the pointer points at, or back from it, bounded to the whole object the pointer
//! reaches (specification 44 §7.3), never a read or a write beside it.

use trust_plc_abi::kernel::WITHOUT_DEBUGGER;
use trust_plc_abi::{Cx, FaultCode, RefValue};

use crate::*;

fn cx() -> Cx {
    Cx::new(&WITHOUT_DEBUGGER)
}

/// A pointer of kind `POINTER` into the globals at `offset`, reaching `extent` bytes on from there
/// and `position` bytes back to the first byte of its object.
fn pointer(offset: u32, extent: u32, position: u32) -> RefValue {
    RefValue {
        area: 1,
        kind: RefValue::POINTER,
        generation: 1,
        offset,
        extent,
        position,
    }
}

// Worked by hand: `a : ARRAY[0..9] OF INT` lies at offset 100, 20 bytes, and `p := ADR(a[5])` points
// at offset 110, reaches the 10 bytes to the array's end and the 10 bytes back to its first byte.
// The elements are -5 to 4: `p[0]` is `p`, `p[-1]` is a[4] at offset 108 with 12 bytes ahead and 8
// behind, `p[-5]` is a[0] at offset 100 with the 20 bytes of the array and none behind, `p[3]` is
// a[8] at offset 116 and `p[4]` is a[9] at offset 118 with the 2 bytes of that last element and 18
// behind; `p[-6]` (offset 98, beside the array) and `p[5]` (offset 120, beside it too) are refused
// with the details index, -5 and 4. Catches a pointer that reaches only from its target on (`p[-1]`
// refused), a bound taken from the pointee's own bytes (only `p[0]` would pass), an index that
// reaches before the array's first byte or past its end, and a move that leaves the extent or the
// position of the new pointer behind.
#[test]
fn a_pointer_reaches_the_whole_object_it_points_into() {
    let p = pointer(110, 10, 10);
    let mut cx = cx();
    assert_eq!(pointer_index(&mut cx, p, 0, 2), Ok(p));
    assert_eq!(pointer_index(&mut cx, p, -1, 2), Ok(pointer(108, 12, 8)));
    assert_eq!(pointer_index(&mut cx, p, -5, 2), Ok(pointer(100, 20, 0)));
    assert_eq!(pointer_index(&mut cx, p, 3, 2), Ok(pointer(116, 4, 16)));
    assert_eq!(pointer_index(&mut cx, p, 4, 2), Ok(pointer(118, 2, 18)));
    for index in [-6, 5] {
        assert!(pointer_index(&mut cx, p, index, 2).is_err(), "{index}");
        assert_eq!(cx.fault.code, FaultCode::IndexOutOfBounds as u32);
        assert_eq!(cx.fault.detail, [index, -5, 4], "{index}");
    }
    // An index that does not fit 32 bits is outside as well, as the index of a LINT is.
    assert!(pointer_index(&mut cx, p, i64::MAX, 2).is_err());
    assert!(pointer_index(&mut cx, p, i64::MIN, 2).is_err());
    assert_eq!(cx.fault.detail, [i64::MIN, -5, 4]);
}

// A pointer moved on keeps its object: `q` = `p[4]`, a[9] at offset 118, has 18 bytes behind it and
// the 2 of its own ahead, so `q[-9]` is a[0] and `q[-10]` and `q[1]` are refused with the details
// index, -9 and 0. Catches a move that leaves the position of the new pointer where it was (it
// would reach back 5 elements only, and `q[-9]` would be refused) and one that leaves its extent
// where it was (`q[1]`, beside the array, would be taken).
#[test]
fn a_moved_pointer_reaches_the_same_object() {
    let mut cx = cx();
    let q = pointer_index(&mut cx, pointer(110, 10, 10), 4, 2).expect("a[9] is inside");
    assert_eq!(pointer_index(&mut cx, q, -9, 2), Ok(pointer(100, 20, 0)));
    for index in [-10, 1] {
        assert!(pointer_index(&mut cx, q, index, 2).is_err(), "{index}");
        assert_eq!(cx.fault.detail, [index, -9, 0], "{index}");
    }
}

// A pointer to one variable, `ADR(x)` of the `INT` at offset 40, reaches that variable only: `p[0]`
// is `x`, and `p[-1]` (offset 38) and `p[1]` (offset 42), the neighbours, are refused with the
// details index, 0 and 0. Catches a pointer that reaches the memory beside its variable.
#[test]
fn a_pointer_to_a_variable_reaches_only_that_variable() {
    let p = pointer(40, 2, 0);
    let mut cx = cx();
    assert_eq!(pointer_index(&mut cx, p, 0, 2), Ok(p));
    for index in [-1, 1] {
        assert!(pointer_index(&mut cx, p, index, 2).is_err(), "{index}");
        assert_eq!(cx.fault.detail, [index, 0, 0], "{index}");
    }
}

// A pointer whose reach is not a whole number of elements reaches the whole ones: 7 bytes of 2-byte
// elements ahead are 3 elements, indices 0 to 2, and 3 bytes behind are 1 element, index -1 (the
// element at the byte 1 of the object); `p[-2]` would start before the object's first byte. Catches
// the partial element at either end read.
#[test]
fn a_pointer_reaches_whole_elements_only() {
    let p = pointer(4, 7, 3);
    let mut cx = cx();
    assert_eq!(pointer_index(&mut cx, p, 2, 2), Ok(pointer(8, 3, 7)));
    assert_eq!(pointer_index(&mut cx, p, -1, 2), Ok(pointer(2, 9, 1)));
    assert!(pointer_index(&mut cx, p, 3, 2).is_err());
    assert_eq!(cx.fault.detail, [3, -1, 2]);
    assert!(pointer_index(&mut cx, p, -2, 2).is_err());
    assert_eq!(cx.fault.detail, [-2, -1, 2]);
    // A pointer that holds less than one element reaches none, not even `p[0]`.
    assert!(pointer_index(&mut cx, pointer(4, 1, 0), 0, 2).is_err());
    assert_eq!(cx.fault.detail, [0, 0, -1]);
}

// `NULL` stays `NULL` for every index, as its dereference then ends the scan with `NullReference`;
// an index of a `NULL` pointer is no bounds error.
#[test]
fn indexing_null_stays_null() {
    let mut cx = cx();
    for index in [0, 5, -3] {
        assert_eq!(
            pointer_index(&mut cx, RefValue::NULL_REF, index, 4),
            Ok(RefValue::NULL_REF)
        );
    }
}

// Worked by hand: a pointer to the bytes of a `STRING[8]` (kind 5) names the string from its
// character index, and its extent is the 2 bytes of the length and the 8 of the capacity: 10. It
// reaches the whole string, the bytes 0 to 7. From character 0, `p[3]` is character 3 and `p[-1]`
// and `p[8]` are refused with the details index, 0 and 7. From character 5 the pointer reaches 5
// bytes back and 3 on: `p[-5]` is character 0, `p[2]` is character 7, `p[-6]` and `p[3]` are refused
// with the details index, -5 and 2. Catches an index moved by the extent instead of the character
// index, one that reaches past the capacity, and one that reaches back into the string's length.
#[test]
fn a_pointer_to_a_strings_bytes_moves_its_character_index() {
    let text = RefValue {
        area: 4,
        kind: RefValue::TEXT_BYTES,
        generation: 1,
        offset: 2,
        extent: 10,
        position: 0,
    };
    let mut cx = cx();
    assert_eq!(
        pointer_index(&mut cx, text, 3, 1),
        Ok(RefValue {
            position: 3,
            ..text
        })
    );
    for index in [-1, 8] {
        assert!(pointer_index(&mut cx, text, index, 1).is_err(), "{index}");
        assert_eq!(cx.fault.detail, [index, 0, 7], "{index}");
    }
    let fifth = RefValue {
        position: 5,
        ..text
    };
    assert_eq!(pointer_index(&mut cx, fifth, -5, 1), Ok(text));
    assert_eq!(
        pointer_index(&mut cx, fifth, 2, 1),
        Ok(RefValue {
            position: 7,
            ..text
        })
    );
    for index in [-6, 3] {
        assert!(pointer_index(&mut cx, fifth, index, 1).is_err(), "{index}");
        assert_eq!(cx.fault.detail, [index, -5, 2], "{index}");
    }
}

// A pointer to a `WSTRING[4]`'s code units (kind 6) has the extent 2 + 2 x 4 = 10 and moves by units:
// from unit 1 it reaches 1 unit back and 3 on, `p[-1]` is unit 0, `p[2]` is unit 3, and `p[-2]` and
// `p[3]` are refused with the details index, -1 and 2.
#[test]
fn a_pointer_to_a_wide_strings_units_moves_by_units() {
    let text = RefValue {
        area: 4,
        kind: RefValue::TEXT_UNITS,
        generation: 1,
        offset: 2,
        extent: 10,
        position: 1,
    };
    let mut cx = cx();
    assert_eq!(
        pointer_index(&mut cx, text, 2, 2),
        Ok(RefValue {
            position: 3,
            ..text
        })
    );
    assert_eq!(
        pointer_index(&mut cx, text, -1, 2),
        Ok(RefValue {
            position: 0,
            ..text
        })
    );
    for index in [-2, 3] {
        assert!(pointer_index(&mut cx, text, index, 2).is_err(), "{index}");
        assert_eq!(cx.fault.detail, [index, -1, 2], "{index}");
    }
}

// Worked by hand: `a : ARRAY[0..9] OF INT` lies at offset 100 and takes 20 bytes, to offset 120. `ADR`
// takes `a[2]` at offset 104, `a[9]` at offset 118 and `a[0]` at offset 100, each of 2 bytes, and
// they reach 120 - 104 = 16, 120 - 118 = 2 and 120 - 100 = 20 bytes on, and 104 - 100 = 4, 18 and 0
// bytes back. An element in another area, one before the array, one that ends past it and `NULL`
// stay as they are. Catches a reach counted from the array's start, one that stays the element's own
// 2 bytes, a pointer that does not know where its array starts, and one given to a pointer that is
// no element of the array.
#[test]
fn a_pointer_to_an_element_reaches_the_whole_array() {
    let array = pointer(100, 20, 0);
    let element = |offset: u32| pointer(offset, 2, 0);
    assert_eq!(reach(element(104), array), pointer(104, 16, 4));
    assert_eq!(reach(element(118), array), pointer(118, 2, 18));
    assert_eq!(reach(element(100), array), pointer(100, 20, 0));
    assert_eq!(reach(element(98), array), element(98));
    assert_eq!(reach(element(120), array), element(120));
    assert_eq!(reach(pointer(119, 4, 0), array), pointer(119, 4, 0));
    let other_area = RefValue {
        area: 2,
        ..element(104)
    };
    assert_eq!(reach(other_area, array), other_area);
    assert_eq!(reach(RefValue::NULL_REF, array), RefValue::NULL_REF);
}
