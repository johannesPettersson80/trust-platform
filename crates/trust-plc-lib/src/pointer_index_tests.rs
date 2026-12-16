//! `p[i]` of a `POINTER TO T` (specification 02 §4.2): the element `i` places of `SIZEOF(T)` bytes
//! on from the one the pointer points at, bounded to the object the pointer reaches (specification
//! 44 §7.3), never a read or a write beside it.

use trust_plc_abi::kernel::WITHOUT_DEBUGGER;
use trust_plc_abi::{Cx, FaultCode, RefValue};

use crate::*;

fn cx() -> Cx {
    Cx::new(&WITHOUT_DEBUGGER)
}

/// A pointer of kind `POINTER` into the globals at `offset`, reaching `extent` bytes.
fn pointer(offset: u32, extent: u32) -> RefValue {
    RefValue {
        area: 1,
        kind: RefValue::POINTER,
        char_index: 0,
        offset,
        extent,
        generation: 1,
    }
}

// Worked by hand: `a : ARRAY[0..9] OF INT` lies at offset 100, 20 bytes, and `p := ADR(a[2])` points
// at offset 104 and reaches the 16 bytes to the array's end. The elements are 0 to 7: `p[0]` is
// offset 104 (a[2]) with the 16 bytes left, `p[7]` offset 118 (a[9]) with the 2 bytes of that last
// element; `p[8]` (offset 120, beside the array) and `p[-1]` (offset 102, a[1], below the pointed
// element) are refused with the details index, 0 and 7. Catches an index checked against the
// pointee's own bytes (only `p[0]` would pass), one that reaches past the array's end, and a
// negative index taken as an element before the pointed one.
#[test]
fn a_pointer_reaches_from_its_element_to_the_end_of_its_object() {
    let p = pointer(104, 16);
    let mut cx = cx();
    assert_eq!(pointer_index(&mut cx, p, 0, 2), Ok(p));
    assert_eq!(pointer_index(&mut cx, p, 3, 2), Ok(pointer(110, 10)));
    assert_eq!(pointer_index(&mut cx, p, 7, 2), Ok(pointer(118, 2)));
    for index in [8, -1] {
        assert!(pointer_index(&mut cx, p, index, 2).is_err(), "{index}");
        assert_eq!(cx.fault.code, FaultCode::IndexOutOfBounds as u32);
        assert_eq!(cx.fault.detail, [index, 0, 7], "{index}");
    }
    // An index that does not fit 32 bits is outside as well, as the index of a LINT is.
    assert!(pointer_index(&mut cx, p, i64::MAX, 2).is_err());
    assert!(pointer_index(&mut cx, p, i64::MIN, 2).is_err());
    assert_eq!(cx.fault.detail, [i64::MIN, 0, 7]);
}

// A pointer whose extent is not a whole number of elements reaches the whole ones: 7 bytes of
// 2-byte elements are 3 elements, indices 0 to 2. Catches the partial element at the end read.
#[test]
fn a_pointer_reaches_whole_elements_only() {
    let p = pointer(4, 7);
    let mut cx = cx();
    assert_eq!(pointer_index(&mut cx, p, 2, 2), Ok(pointer(8, 3)));
    assert!(pointer_index(&mut cx, p, 3, 2).is_err());
    assert_eq!(cx.fault.detail, [3, 0, 2]);
    // A pointer that holds less than one element reaches none, not even `p[0]`.
    assert!(pointer_index(&mut cx, pointer(4, 1), 0, 2).is_err());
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

// Worked by hand: a pointer to the bytes of a `STRING[8]` (kind 5) names the string from its character
// index, and its extent is the 2 bytes of the length and the 8 of the capacity: 10. From character 0 it
// reaches the bytes 0 to 7, `p[3]` is character 3; from character 5 it reaches 3 bytes, so `p[2]` is
// character 7 and `p[3]` is refused with the details 3, 0 and 2. Catches an index moved by the extent
// instead of the character index, and one that reaches past the capacity.
#[test]
fn a_pointer_to_a_strings_bytes_moves_its_character_index() {
    let text = RefValue {
        area: 4,
        kind: RefValue::TEXT_BYTES,
        char_index: 0,
        offset: 2,
        extent: 10,
        generation: 1,
    };
    let mut cx = cx();
    assert_eq!(
        pointer_index(&mut cx, text, 3, 1),
        Ok(RefValue {
            char_index: 3,
            ..text
        })
    );
    let fifth = RefValue {
        char_index: 5,
        ..text
    };
    assert_eq!(
        pointer_index(&mut cx, fifth, 2, 1),
        Ok(RefValue {
            char_index: 7,
            ..text
        })
    );
    assert!(pointer_index(&mut cx, fifth, 3, 1).is_err());
    assert_eq!(cx.fault.detail, [3, 0, 2]);
    assert!(pointer_index(&mut cx, text, 8, 1).is_err());
    assert_eq!(cx.fault.detail, [8, 0, 7]);
}

// A pointer to a `WSTRING[4]`'s code units (kind 6) has the extent 2 + 2 x 4 = 10 and moves by units:
// from unit 1 it reaches 3 units, `p[2]` is unit 3 and `p[3]` is refused with 3, 0 and 2.
#[test]
fn a_pointer_to_a_wide_strings_units_moves_by_units() {
    let text = RefValue {
        area: 4,
        kind: RefValue::TEXT_UNITS,
        char_index: 1,
        offset: 2,
        extent: 10,
        generation: 1,
    };
    let mut cx = cx();
    assert_eq!(
        pointer_index(&mut cx, text, 2, 2),
        Ok(RefValue {
            char_index: 3,
            ..text
        })
    );
    assert!(pointer_index(&mut cx, text, 3, 2).is_err());
    assert_eq!(cx.fault.detail, [3, 0, 2]);
}

// Worked by hand: `a : ARRAY[0..9] OF INT` lies at offset 100 and takes 20 bytes, to offset 120. `ADR`
// takes `a[2]` at offset 104, `a[9]` at offset 118 and `a[0]` at offset 100, each of 2 bytes, and
// they reach 120 - 104 = 16, 120 - 118 = 2 and 120 - 100 = 20 bytes. An element in another area,
// one before the array, one that ends past it and `NULL` stay as they are. Catches a reach counted
// from the array's start, one that stays the element's own 2 bytes, and one given to a pointer that
// is no element of the array.
#[test]
fn a_pointer_to_an_element_reaches_the_end_of_its_array() {
    let array = pointer(100, 20);
    let element = |offset: u32| pointer(offset, 2);
    assert_eq!(reach(element(104), array), pointer(104, 16));
    assert_eq!(reach(element(118), array), pointer(118, 2));
    assert_eq!(reach(element(100), array), pointer(100, 20));
    assert_eq!(reach(element(98), array), element(98));
    assert_eq!(reach(element(120), array), element(120));
    assert_eq!(reach(pointer(119, 4), array), pointer(119, 4));
    let other_area = RefValue {
        area: 2,
        ..element(104)
    };
    assert_eq!(reach(other_area, array), other_area);
    assert_eq!(reach(RefValue::NULL_REF, array), RefValue::NULL_REF);
}
