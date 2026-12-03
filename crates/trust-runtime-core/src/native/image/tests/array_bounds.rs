//! Specification 44 §5.8 and §10.2 step 5: the bounds of an array type in `TYPES`, which admission
//! checks and which an element's position is worked out from (checklist G405).

use super::*;

/// Specification 44 §10.2 step 5 and §5.8: each dimension of an array type has its lower bound at
/// most its upper bound and at most `i64::MAX` below it, as an open array's sentinel `(0, i64::MAX)`
/// is. Worked by hand: `(3, 1)` is out of order; `(i64::MIN, 0)` is 2^63 apart, one more than an
/// `i64` holds; `(1, 3)` and the sentinel pass. Wrong behaviour caught: an image admitted with bounds
/// whose length overflows every reader's arithmetic, and a check that refuses every open array.
#[test]
fn an_array_whose_bounds_are_out_of_order_or_too_wide_is_refused() {
    let check = |bounds| {
        let image = sample(&Sample {
            array: Some(bounds),
            ..Sample::default()
        });
        Image::parse(&image).unwrap().check_tables().err()
    };
    let refused = Some(ImageError::Record {
        section: SectionId::Types,
        index: 3,
        reason: "array bounds out of order or too wide",
    });
    assert_eq!(check((3, 1)), refused);
    assert_eq!(check((i64::MIN, 0)), refused);
    assert_eq!(check((1, 3)), None);
    assert_eq!(check((0, i64::MAX)), None);
}

/// Specification 44 §5.7 and §5.8: an element lies at its row-major position from the array's
/// bounds, also within the widest bounds admission takes, `i64::MAX` apart, which hold
/// `i64::MAX + 1` elements; an open array's type, with the sentinel bounds `(0, i64::MAX)`, names no
/// element, as its elements and their bounds are the caller's array's. Worked by hand: element
/// `i64::MIN + 3` of `(i64::MIN + 1, 0)` is the third, 2 × 2 bytes of `INT` after the array's
/// offset 8, at 12. Bounds more than `i64::MAX` apart, which admission refuses, give an overflow
/// when a tool reads an image that was not admitted. Wrong behaviour caught: `upper - lower + 1`
/// overflowing `i64`, which panics a debug build and refuses the element in a release build, and an
/// element of an open array found against the sentinel bounds (checklist G405).
#[test]
fn an_element_of_the_widest_bounds_is_found_and_an_open_array_names_none() {
    use crate::native::memory::Place;
    use crate::native::reflect::{element_of, Located};
    let array = Located {
        place: Place::Area { area: 1, offset: 8 },
        type_index: 3,
    };
    let element = |bounds, index| {
        let image = sample(&Sample {
            array: Some(bounds),
            ..Sample::default()
        });
        element_of(&Image::parse(&image).unwrap(), &array, &[index])
    };
    assert_eq!(
        element((i64::MIN + 1, 0), i64::MIN + 3),
        Ok(Some(Located {
            place: Place::Area {
                area: 1,
                offset: 12
            },
            type_index: 0,
        }))
    );
    assert_eq!(element((0, i64::MAX), 2), Ok(None));
    assert_eq!(
        element((i64::MIN, i64::MAX), 0),
        Err(RuntimeError::Overflow)
    );
}
