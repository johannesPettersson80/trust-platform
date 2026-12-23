//! A place known by its address is read and written by the functions of its own type (specification
//! 48 RU-29).

use core::cell::Cell;

use super::{Access, AnyPlace};

/// Reads and writes a number in a cell of its own type, and one that lies as its negative.
struct AsIt;
struct Negated;

impl Access<Cell<i32>, i32> for AsIt {
    fn load(place: &Cell<i32>) -> i32 {
        place.get()
    }

    fn store(place: &Cell<i32>, value: &i32) {
        place.set(*value);
    }
}

impl Access<Cell<i64>, i32> for Negated {
    fn load(place: &Cell<i64>) -> i32 {
        i32::try_from(-place.get()).expect("a number of an i32")
    }

    fn store(place: &Cell<i64>, value: &i32) {
        place.set(-i64::from(*value));
    }
}

#[test]
fn places_of_two_types_in_one_list_keep_their_own_reads_and_writes() {
    // RU-29: an in-out is the caller's variable, in whatever form that lies. The list holds a cell
    // of 4 bytes with 7 and one of 8 bytes with -20, which is 20. Catches a place that is read or
    // written by the functions of the other type.
    let (plain, negated) = (Cell::new(7_i32), Cell::new(-20_i64));
    let list: [AnyPlace<'_, i32>; 2] = [
        AnyPlace::new::<_, AsIt>(&plain),
        AnyPlace::new::<_, Negated>(&negated),
    ];
    assert_eq!(list.each_ref().map(AnyPlace::load), [7, 20]);
    for place in &list {
        place.store(&(place.load() + 1));
    }
    assert_eq!((plain.get(), negated.get()), (8, -21));
}
