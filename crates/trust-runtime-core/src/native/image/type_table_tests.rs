//! Step 5's check of `TYPES` (specification 44 §5.8 and §10.2) on the image tests' sample with types
//! added after its own three: `INT` (0), of 2 bytes, the program `VatControl` (1), of 4, and `UDINT`
//! (2), of 4. So the first type that a test adds is type 3. Every expected value is worked out from
//! §5.8.

use alloc::vec;
use alloc::vec::Vec;
use core::slice::from_ref;

use super::super::tests::{sample_with_types, AddedType};
use super::super::MEMBER_ALIAS;
use super::*;

const INT: u32 = 0;
const FIRST: u32 = 3;
/// An offset past every string of the pool.
const NO_STRING: u32 = 0xFFFF_FF00;
/// An index past every type.
const NO_TYPE: u32 = 0xFFFF_FF00;

/// A type without a name, whose detail is `words`, little-endian.
fn ty(kind: u32, size: u32, count: u32, words: &[u32]) -> AddedType {
    AddedType {
        kind,
        name: 0,
        size,
        count,
        detail: words.iter().flat_map(|word| word.to_le_bytes()).collect(),
    }
}

/// `ARRAY[bounds] OF element`, of `size` bytes.
fn array(element: u32, size: u32, bounds: &[(i64, i64)]) -> AddedType {
    let mut array = ty(
        type_kind::ARRAY,
        size,
        u32::try_from(bounds.len()).unwrap(),
        &[element, 0],
    );
    for (lower, upper) in bounds {
        array.detail.extend_from_slice(&lower.to_le_bytes());
        array.detail.extend_from_slice(&upper.to_le_bytes());
    }
    array
}

/// A structure of `size` bytes with one member of type `of` at `offset`.
fn structure(size: u32, of: u32, offset: u32) -> AddedType {
    ty(type_kind::STRUCT, size, 1, &[0, of, offset, 0])
}

/// A function block or class without members and interfaces that extends `base`.
fn block(kind: u32, base: u32) -> AddedType {
    ty(kind, 0, 0, &[base, 0])
}

fn alias(size: u32, base: u32) -> AddedType {
    ty(type_kind::ALIAS, size, 0, &[base])
}

/// The type that the check refuses in the sample with `types` added, and its reason; `None` when the
/// image passes step 5.
fn refusal(types: &[AddedType]) -> Option<(u32, &'static str)> {
    let bytes = sample_with_types(types.to_vec());
    match Image::parse(&bytes).unwrap().check_tables() {
        Ok(()) => None,
        Err(ImageError::Record {
            section: SectionId::Types,
            index,
            reason,
        }) => Some((index, reason)),
        Err(other) => panic!("no refusal of a type: {other}"),
    }
}

/// A detail lies whole in the table (§5.8): each kind's passes with the bytes it takes, and one that
/// counts one record more, or lacks its last bytes, runs past the table's end and is refused. Catches
/// a check that looks only at where a detail starts, as the one before it did.
#[test]
fn a_detail_that_ends_past_the_table_is_refused() {
    let one_more = |ty: &AddedType| AddedType {
        count: ty.count + 1,
        ..ty.clone()
    };
    for whole in [
        ty(type_kind::ENUM, 2, 1, &[0, 0, 5, 0]),
        array(INT, 6, &[(1, 3)]),
        structure(2, INT, 0),
        ty(type_kind::UNION, 2, 1, &[0, INT, 0, 0]),
        ty(type_kind::PROGRAM, 2, 1, &[0, INT, 0, 0]),
        ty(type_kind::FUNCTION_BLOCK, 2, 1, &[0, INT, 0, 0, NONE, 1, 0]),
        ty(type_kind::CLASS, 2, 1, &[0, INT, 0, 0, NONE, 0]),
    ] {
        assert_eq!(refusal(from_ref(&whole)), None, "kind {}", whole.kind);
        assert_eq!(
            refusal(&[one_more(&whole)]),
            Some((FIRST, OUTSIDE)),
            "kind {}",
            whole.kind
        );
    }
    for (whole, cut) in [
        (
            ty(type_kind::SUBRANGE, 2, 0, &[3, 0, 1, 0, 9, 0]),
            ty(type_kind::SUBRANGE, 2, 0, &[3, 0, 1, 0, 9]),
        ),
        (
            ty(type_kind::REFERENCE, 16, 0, &[INT, 0]),
            ty(type_kind::REFERENCE, 16, 0, &[]),
        ),
        (
            ty(type_kind::POINTER, 16, 0, &[INT, 0]),
            ty(type_kind::POINTER, 16, 0, &[]),
        ),
        (alias(2, INT), ty(type_kind::ALIAS, 2, 0, &[])),
        (
            ty(type_kind::CLASS, 0, 0, &[NONE, 2, 0, 0]),
            ty(type_kind::CLASS, 0, 0, &[NONE, 2, 0]),
        ),
    ] {
        assert_eq!(refusal(from_ref(&whole)), None, "kind {}", whole.kind);
        assert_eq!(
            refusal(&[cut]),
            Some((FIRST, OUTSIDE)),
            "kind {}",
            whole.kind
        );
    }
    let far = ty(type_kind::STRUCT, 2, u32::MAX, &[]);
    assert_eq!(refusal(&[far]), Some((FIRST, OUTSIDE)));
}

/// Each name is a string of the pool and each type that a detail names one of the table (§5.8).
/// Catches a name or a type index that a tool finds damaged only when it reads it.
#[test]
fn each_name_and_type_of_a_detail_is_the_images() {
    let named = AddedType {
        name: NO_STRING,
        ..ty(type_kind::BOOL, 1, 0, &[])
    };
    let outside = "member's or element's type outside TYPES";
    for (types, reason) in [
        (named, "name outside STRINGS"),
        (
            ty(type_kind::ENUM, 2, 1, &[NO_STRING, 0, 5, 0]),
            "value's name outside STRINGS",
        ),
        (
            ty(type_kind::STRUCT, 2, 1, &[NO_STRING, INT, 0, 0]),
            "member's name outside STRINGS",
        ),
        (
            ty(type_kind::CLASS, 0, 0, &[NONE, 2, 0, NO_STRING]),
            "interface's name outside STRINGS",
        ),
        (structure(2, NO_TYPE, 0), outside),
        (array(NO_TYPE, 6, &[(1, 3)]), outside),
        (
            ty(type_kind::REFERENCE, 16, 0, &[NO_TYPE]),
            "target outside TYPES",
        ),
        (
            ty(type_kind::POINTER, 16, 0, &[NO_TYPE]),
            "target outside TYPES",
        ),
        (alias(2, NO_TYPE), "alias's base outside TYPES"),
        (
            block(type_kind::CLASS, NO_TYPE),
            "extended type outside TYPES, or its aliases do not end",
        ),
    ] {
        assert_eq!(refusal(&[types]), Some((FIRST, reason)));
    }
}

/// The kinds are 1 to 25 and 100 to 113 (§5.8); any other is refused. Catches a table of a later
/// format that a reader takes for one of values without a detail.
#[test]
fn a_kind_that_the_format_does_not_have_is_refused() {
    for kind in [0, 26, 99, 114, u32::MAX] {
        assert_eq!(
            refusal(&[ty(kind, 4, 0, &[])]),
            Some((FIRST, "unknown kind")),
            "{kind}"
        );
    }
}

/// An elementary type takes the bytes of its kind (§5.8): `BOOL`, `SINT`, `USINT`, `BYTE` and `CHAR`
/// one, `INT`, `UINT`, `WORD` and `WCHAR` two, `DINT`, `UDINT`, `REAL` and `DWORD` four, and the
/// other twelve eight. A `BOOL` that takes a bit of its byte counts it from 1 to 8. Catches a value
/// read past its bytes, and an `INT` of no bytes, of which an array of 0 bytes has any number.
#[test]
fn an_elementary_type_takes_the_bytes_of_its_kind() {
    let wrong = Some((FIRST, "bytes that its kind does not take"));
    let mut known = 0;
    for (size, kinds) in [
        (1, &[1, 2, 6, 12, 24][..]),
        (2, &[3, 7, 13, 25]),
        (4, &[4, 8, 10, 14]),
        (8, &[5, 9, 11, 15, 16, 17, 18, 19, 20, 21, 22, 23]),
    ] {
        known += kinds.len();
        for kind in kinds {
            for bytes in [0, 1, 2, 4, 8, 16] {
                let expected = if bytes == size { None } else { wrong };
                let found = refusal(&[ty(*kind, bytes, 0, &[])]);
                assert_eq!(found, expected, "kind {kind} of {bytes} bytes");
            }
        }
    }
    assert_eq!(known, 25);
    assert_eq!(refusal(&[ty(type_kind::BOOL, 1, 8, &[])]), None);
    assert_eq!(refusal(&[ty(type_kind::BOOL, 1, 9, &[])]), wrong);
}

/// The types that hold a value of another size than an elementary kind's take the bytes of theirs
/// (§5.8): a `STRING` of capacity 5 at least 2 + 5, a `WSTRING` of it at least 2 + 2 × 5, one of
/// capacity 2^32 - 1 none that 32 bits can count; an enumeration 1, 2, 4 or 8, and a subrange of an
/// `INT` 2; an interface 16; a reference and a pointer 16, and to an array of two open dimensions
/// 16 + 2 × 16. Catches a text whose capacity ends past its bytes, a subrange read at its base's
/// width where it has less, and bounds read after a reference that has none.
#[test]
fn a_type_with_a_detail_takes_the_bytes_of_its_kind() {
    use type_kind::{ENUM, INTERFACE, POINTER, REFERENCE, STRING, SUBRANGE, WSTRING};
    let wrong = "bytes that its kind does not take";
    let of_int = [3, 0, 1, 0, 9, 0];
    let of_enumeration = [ENUM, 0, 1, 0, 9, 0];
    let open = array(INT, 0, &[(0, i64::MAX), (0, i64::MAX)]);
    for (kind, count, detail, right, others) in [
        (STRING, 5, &[][..], &[7, 8][..], &[0, 6][..]),
        (WSTRING, 5, &[], &[12], &[0, 11]),
        (WSTRING, u32::MAX, &[], &[], &[4, u32::MAX]),
        (ENUM, 0, &[], &[1, 2, 4, 8], &[0, 3, 16]),
        (SUBRANGE, 0, &of_int, &[2], &[0, 1, 4]),
        (SUBRANGE, 0, &of_enumeration, &[], &[1, 2, 4, 8]),
        (INTERFACE, 0, &[], &[16], &[0, 8, 32]),
        (REFERENCE, 0, &[INT], &[16], &[0, 8, 32]),
        (POINTER, 0, &[INT], &[16], &[0, 8, 32]),
        (REFERENCE, 0, &[FIRST], &[48], &[16, 32]),
        (POINTER, 0, &[FIRST], &[48], &[16, 32]),
    ] {
        for size in right {
            let types = [open.clone(), ty(kind, *size, count, detail)];
            assert_eq!(refusal(&types), None, "kind {kind} of {size} bytes");
        }
        for size in others {
            let types = [open.clone(), ty(kind, *size, count, detail)];
            let refused = Some((FIRST + 1, wrong));
            assert_eq!(refusal(&types), refused, "kind {kind} of {size} bytes");
        }
    }
}

/// A member's bytes lie inside those of the type that holds it, and so do those of the alias of a
/// property (§5.8): an `INT` in a structure of 4 bytes lies at 0 to 2. Catches an offset checked
/// without the member's size, one whose end overflows 32 bits, and an alias left out.
#[test]
fn a_member_lies_inside_the_type_that_holds_it() {
    let refused = Some((FIRST, "member outside its type's bytes"));
    assert_eq!(refusal(&[structure(4, INT, 2)]), None);
    for offset in [3, 4, u32::MAX] {
        assert_eq!(refusal(&[structure(4, INT, offset)]), refused, "{offset}");
    }
    let property = |offset| {
        let member = [0, INT, 0, 0];
        let alias = [0, INT, offset, MEMBER_ALIAS];
        let words = [&member[..], &alias, &[NONE, 0]].concat();
        ty(type_kind::FUNCTION_BLOCK, 4, 2, &words)
    };
    assert_eq!(refusal(&[property(2)]), None);
    assert_eq!(refusal(&[property(3)]), refused);
}

/// An array's elements lie inside its bytes and are fewer than 2^32 (§5.8): three `INT`s take 6
/// bytes, 3 by 2 of them 12. An element without bytes, an empty structure, makes no exception: 2^32
/// of them, in one dimension or in two of 65,536, are refused and 2^32 - 1 pass. Catches a walk that
/// steps past the array, and one whose element count overflows 32 bits.
#[test]
fn the_elements_lie_inside_the_array_and_are_fewer_than_2_to_the_32() {
    let refused = Some((FIRST, "elements outside the array's bytes"));
    assert_eq!(refusal(&[array(INT, 6, &[(1, 3)])]), None);
    assert_eq!(refusal(&[array(INT, 5, &[(1, 3)])]), refused);
    assert_eq!(refusal(&[array(INT, 12, &[(-1, 1), (4, 5)])]), None);
    assert_eq!(refusal(&[array(INT, 11, &[(-1, 1), (4, 5)])]), refused);

    let empty = ty(type_kind::STRUCT, 0, 0, &[]);
    let of_empty = |bounds: &[(i64, i64)]| refusal(&[empty.clone(), array(FIRST, 0, bounds)]);
    let too_many = Some((FIRST + 1, "array of 2^32 or more elements"));
    assert_eq!(of_empty(&[(1, 0xFFFF_FFFF)]), None);
    assert_eq!(of_empty(&[(0, 0xFFFF_FFFF)]), too_many);
    assert_eq!(of_empty(&[(0, 0xFFFF), (0, 0xFFFF)]), too_many);
    assert_eq!(of_empty(&[(1, 0), (0, 1)]).map(|(index, _)| index), Some(4));
    assert_eq!(
        refusal(&[array(INT, 6, &[])]),
        Some((FIRST, "array without a dimension"))
    );
}

/// An open array has the sentinel in every dimension and no bytes, and only a reference, a pointer
/// or an alias names it (§5.8). As the type of a member or an element, by itself or through an alias,
/// it is refused; `image/tests.rs` has a variable's. Catches a walk of the 2^63 elements that its
/// sentinel counts.
#[test]
fn an_open_array_is_only_named_by_a_reference() {
    const OPEN_BOUNDS: (i64, i64) = (0, i64::MAX);
    let open = array(INT, 0, &[OPEN_BOUNDS, OPEN_BOUNDS]);
    assert_eq!(
        refusal(&[
            open.clone(),
            ty(type_kind::REFERENCE, 48, 0, &[FIRST]),
            ty(type_kind::POINTER, 48, 0, &[FIRST]),
            alias(0, FIRST),
            ty(type_kind::REFERENCE, 48, 0, &[FIRST + 3]),
        ]),
        None
    );
    let refused = |index| Some((index, "member or element of an open array's type"));
    assert_eq!(
        refusal(&[open.clone(), structure(4, FIRST, 0)]),
        refused(FIRST + 1)
    );
    assert_eq!(
        refusal(&[open.clone(), array(FIRST, 4, &[(0, 1)])]),
        refused(FIRST + 1)
    );
    assert_eq!(
        refusal(&[open, alias(0, FIRST), structure(4, FIRST + 1, 0)]),
        refused(FIRST + 2)
    );
    let mixed = Some((FIRST, "open array with bounds of its own or with bytes"));
    assert_eq!(refusal(&[array(INT, 0, &[OPEN_BOUNDS, (1, 3)])]), mixed);
    assert_eq!(refusal(&[array(INT, 2, &[OPEN_BOUNDS])]), mixed);
}

/// An alias takes its base's bytes, and 64 aliases at most lead from one to a type that is none
/// (§5.8): the last of a chain of 64 passes, the last of 65 is refused, and so is one that names
/// itself. Catches an array stepped through by an alias's bytes where its element takes others, and
/// a reader that follows an alias without an end.
#[test]
fn an_alias_takes_its_bases_bytes_and_its_chain_ends() {
    let chain = |aliases: u32| {
        let base = |at| if at == 0 { INT } else { FIRST + at - 1 };
        let types: Vec<_> = (0..aliases).map(|at| alias(2, base(at))).collect();
        refusal(&types)
    };
    let endless = "more than 64 aliases, or aliases that do not end";
    assert_eq!(chain(64), None);
    assert_eq!(chain(65), Some((FIRST + 64, endless)));
    assert_eq!(refusal(&[alias(2, FIRST)]), Some((FIRST, endless)));
    assert_eq!(
        refusal(&[alias(4, INT)]),
        Some((FIRST, "alias of other bytes than its base's"))
    );
}

/// What a function block or class extends is a type that it may extend and comes before it in the
/// table, its aliases resolved, with no more bytes than its own (§5.8): a block extends a block or a
/// class, a class only a class. Catches a hierarchy that no program can declare, one that leads back
/// to its own type, and an instance read as its base past its own bytes.
#[test]
fn a_block_extends_a_type_before_it_that_it_may_extend() {
    use type_kind::{CLASS, FUNCTION_BLOCK};
    let extends = |kind, base| refusal(&[block(base, NONE), block(kind, FIRST)]);
    let forbidden = Some((FIRST + 1, "type extends a type that it may not"));
    assert_eq!(extends(FUNCTION_BLOCK, FUNCTION_BLOCK), None);
    assert_eq!(extends(FUNCTION_BLOCK, CLASS), None);
    assert_eq!(extends(CLASS, CLASS), None);
    assert_eq!(extends(CLASS, FUNCTION_BLOCK), forbidden);
    assert_eq!(
        refusal(&[block(FUNCTION_BLOCK, INT)]),
        Some((FIRST, "type extends a type that it may not"))
    );
    let through_alias =
        |kind| refusal(&[block(kind, NONE), alias(0, FIRST), block(CLASS, FIRST + 1)]);
    assert_eq!(through_alias(CLASS), None);
    assert_eq!(
        through_alias(FUNCTION_BLOCK),
        Some((FIRST + 2, "type extends a type that it may not"))
    );

    let after = Some((FIRST, "type extends a type that does not come before it"));
    assert_eq!(refusal(&[block(CLASS, FIRST)]), after);
    assert_eq!(
        refusal(&[block(CLASS, FIRST + 1), block(CLASS, FIRST)]),
        after
    );
    assert_eq!(refusal(&[block(CLASS, FIRST + 1), alias(0, FIRST)]), after);

    // Its bytes hold those of the type that it extends: 8 in 8, and not in 7.
    let of = |size, base| ty(CLASS, size, 0, &[base, 0]);
    assert_eq!(refusal(&[of(8, NONE), of(8, FIRST)]), None);
    assert_eq!(
        refusal(&[of(8, NONE), of(7, FIRST)]),
        Some((FIRST + 1, "type extends a type of more bytes"))
    );
}

/// `type_is_a` finds a block's type and every type that it extends, however many: the hundredth of a
/// chain is a `VatControl`, the name that its first block bears here, and no `INT`. Catches a search
/// that ends after 32 types and answers that a deep block is not of its base's type.
#[test]
fn a_block_is_of_each_type_that_it_extends() {
    let bytes = sample_with_types(Vec::new());
    let sample = Image::parse(&bytes).unwrap();
    let vat_control = sample.table::<TypeRecord>().unwrap().get(1).unwrap().name;
    let mut types = vec![AddedType {
        name: vat_control,
        ..block(type_kind::CLASS, NONE)
    }];
    types.extend((0..99).map(|at| block(type_kind::CLASS, FIRST + at)));
    let bytes = sample_with_types(types);
    let image = Image::parse(&bytes).unwrap();
    assert_eq!(image.check_tables(), Ok(()));
    let is_a = |name| crate::native::reflect::type_is_a(&image, FIRST + 99, name);
    assert_eq!(is_a("vatcontrol"), Ok(true));
    assert_eq!(is_a("INT"), Ok(false));
}
