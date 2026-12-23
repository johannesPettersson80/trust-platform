//! The places of block instances (specification 44 NX-24, NX-34), on the image tests' sample with
//! library code. The types of these tests follow its `TcpClient` (3), of 8 bytes, `LogClient`,
//! `TcpAlias` and `Station`, so the first is type 7. Every offset is worked out by hand.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::super::families::tests::LibraryType;
use super::super::tests::sample_with_library;
use super::*;

const INT: u32 = 0;
const CLIENT: u32 = 3;
const CLIENTS: u32 = 7;
const LINE: u32 = 9;
const BACKUP: u32 = 10;
const CELL: u32 = 11;

/// A global of type `type_index` at 100 of its area.
fn global(type_index: u32) -> SymbolRecord {
    SymbolRecord {
        canonical: 0,
        display: 0,
        type_index,
        area: 4,
        flags: 0,
        noinit: false,
        hidden: false,
        owner: 0,
        offset: 100,
        size: 0,
        parent: NONE,
        pou: NONE,
    }
}

/// The sample with three types more:
/// - 7: `ARRAY[-1..0, 1..3] OF TcpClient`, 6 elements of 8 bytes, 48 bytes;
/// - 8, `Station`: an `INT`, `Speed`, at 0 and the array, `Clients`, at 8, 56 bytes;
/// - 9, `Line`, a function block: `__BASE`, a `TcpClient`, at 0, a `Station`, `First`, at 8, and an
///   alias of a property, `Shown`, of its first client, at 16, 64 bytes;
/// - 10, `Backup`, a function block that extends one with a private `Client`: that one, at 0, and its
///   own `Client`, at 8, 16 bytes;
/// - 11, `Plant.Cell`, a function block with the client that its method `Run` keeps in `VAR_STAT`, 8 bytes.
fn image() -> Vec<u8> {
    sample_with_library(
        |library| {
            library.types.extend([
                LibraryType {
                    kind: type_kind::ARRAY,
                    base: CLIENT,
                    size: 48,
                    bounds: vec![(-1, 0), (1, 3)],
                    ..LibraryType::default()
                },
                LibraryType {
                    name: "Station",
                    kind: type_kind::STRUCT,
                    size: 56,
                    members: vec![("Speed", INT, 0, 0), ("Clients", CLIENTS, 8, 0)],
                    ..LibraryType::default()
                },
                LibraryType {
                    name: "Line",
                    kind: type_kind::FUNCTION_BLOCK,
                    base: NONE,
                    size: 64,
                    members: vec![
                        ("__BASE", CLIENT, 0, 0),
                        ("First", 8, 8, 0),
                        ("Shown", CLIENT, 16, MEMBER_ALIAS),
                    ],
                    ..LibraryType::default()
                },
                LibraryType {
                    name: "Backup",
                    kind: type_kind::FUNCTION_BLOCK,
                    base: NONE,
                    size: 16,
                    members: vec![("Client", CLIENT, 0, 0), ("Client", CLIENT, 8, 0)],
                    ..LibraryType::default()
                },
                LibraryType {
                    name: "Plant.Cell",
                    kind: type_kind::FUNCTION_BLOCK,
                    base: NONE,
                    size: 8,
                    members: vec![("__STAT::Plant.Cell::Run::Client", CLIENT, 0, 0)],
                    ..LibraryType::default()
                },
            ]);
        },
        None,
    )
}

/// NX-34: a path's steps lead to a part of its variable. `[0,2]` is the array's fifth element: one
/// row of three before it and one element in its own, so 4 × 8 bytes into the array, which lies 8 + 8
/// bytes into the variable. Catches an element counted with the wrong dimension fastest or from
/// index 0 instead of the lower bound, and an offset that leaves out a level.
#[test]
fn a_path_leads_to_a_part_of_its_variable() {
    let bytes = image();
    let image = Image::parse(&bytes).unwrap();
    let types = Types::of(&image).unwrap();
    let at = |steps: &str, target| {
        part_at(&types, &global(LINE), steps, target).map(|part| (part.type_index, part.offset))
    };
    assert_eq!(at("", 100), Some((LINE, 100)));
    assert_eq!(at(".First", 108), Some((8, 108)));
    assert_eq!(at(".First.Clients[-1,1]", 116), Some((CLIENT, 116)));
    assert_eq!(at(".First.Clients[0,2]", 148), Some((CLIENT, 148)));
    assert_eq!(at(".First.Clients[0,3]", 156), Some((CLIENT, 156)));
    for steps in [
        // Outside the bounds, an index too few and one too many, and none at all.
        ".First.Clients[1,1]",
        ".First.Clients[0,4]",
        ".First.Clients[0]",
        ".First.Clients[0,2,1]",
        ".First.Clients[]",
        // Not as a path writes a number, and not closed.
        ".First.Clients[+0,2]",
        ".First.Clients[-0,2]",
        ".First.Clients[00,2]",
        ".First.Clients[0, 2]",
        ".First.Clients[0,2",
        // No such member, another case, an alias, a hidden member, and parts of what has none.
        ".First.Client",
        ".first",
        ".Shown",
        ".__BASE",
        ".First.Speed.Value",
        ".First[0]",
        ".First.Clients.First",
        // No step at all.
        "First",
        ".",
        ".First.",
    ] {
        let found = (100..164).find_map(|target| at(steps, target));
        assert_eq!(found, None, "{steps}");
    }
}

/// Specification 44 §5.7: a method's `VAR_STAT` is a step under its name in the image, whose owner may lie
/// in a namespace. Catches a program that is refused because its path is cut at the namespace's `.`.
#[test]
fn a_path_leads_into_a_methods_static_variables() {
    let bytes = image();
    let image = Image::parse(&bytes).unwrap();
    let types = Types::of(&image).unwrap();
    let at = |steps| {
        part_at(&types, &global(CELL), steps, 100).map(|part| (part.type_index, part.offset))
    };
    assert_eq!(at(".__STAT::Plant.Cell::Run::Client"), Some((CLIENT, 100)));
    for steps in [
        ".__STAT::Plant.Cell::Run",
        ".__STAT::Cell::Run::Client",
        ".Client",
    ] {
        assert_eq!(at(steps), None, "{steps}");
    }
}

/// NX-24: a derived block may declare a variable with the name of a private one of its base
/// (specification 09 §5.4), and both instances then have the path that ends in it, each at its own
/// place: `.Client` leads to the base's for a byte of 100 to 107 and to the block's own for one of
/// 108 to 115. Catches a valid program that is refused because the name's first declaration is
/// another instance's.
#[test]
fn a_name_of_two_variables_leads_to_the_one_that_holds_the_instance() {
    let bytes = image();
    let image = Image::parse(&bytes).unwrap();
    let types = Types::of(&image).unwrap();
    let at = |target| part_at(&types, &global(BACKUP), ".Client", target).map(|part| part.offset);
    assert_eq!([100, 107].map(at), [Some(100); 2]);
    assert_eq!([108, 115].map(at), [Some(108); 2]);
    assert_eq!([99, 116].map(at), [None; 2]);
}

/// NX-24: at most 32 steps lead to an instance. A structure whose one member is of its own type, as
/// only a damaged table has, would lead on for ever. Catches work that a long path in the string pool
/// could make without end, and a bound one off.
#[test]
fn a_path_has_at_most_32_steps() {
    let bytes = sample_with_library(
        |library| {
            library.types.push(LibraryType {
                name: "Endless",
                kind: type_kind::STRUCT,
                size: 8,
                members: vec![("In", 7, 0, 0)],
                ..LibraryType::default()
            });
        },
        None,
    );
    let image = Image::parse(&bytes).unwrap();
    let types = Types::of(&image).unwrap();
    let steps = |count| -> String { ".In".repeat(count) };
    let part = Part {
        type_index: 7,
        offset: 100,
    };
    assert_eq!(part_at(&types, &global(7), &steps(32), 100), Some(part));
    assert_eq!(part_at(&types, &global(7), &steps(33), 100), None);
}

/// NX-24's order: the instances of a program instance before those of a later one and of the
/// globals, those of one by area and then by offset, and none inside the one before it. The one before
/// takes 12 bytes at 8 of area 4 in the program instance of symbol 5. Catches an instance that a scan
/// would serve twice, as itself and as a part of another.
#[test]
fn a_place_follows_another() {
    let place = |owner, area, offset| Place {
        owner,
        area,
        offset,
    };
    let before = place(5, 4, 8);
    for (after, expected) in [
        (place(5, 4, 20), true),
        (place(5, 4, 19), false),
        (place(5, 4, 8), false),
        (place(5, 4, 0), false),
        (place(5, 6, 0), true),
        (place(6, 4, 0), true),
        (place(NONE, 4, 0), true),
        (place(4, 6, 40), false),
    ] {
        assert_eq!(after.follows(&before, 12), expected, "{after:?}");
    }
    assert!(!before.follows(&place(NONE, 4, 0), 12));
}

/// NX-34: an instance's variable is a program instance's own, whose place names that program
/// instance's symbol, or a global, whose place names none. The sample's `Vat` is symbol 0, its own
/// `Vat.Batches` symbol 1 and the global `Weigher` symbol 3; a variable of `Vat.Batches` would be
/// neither. Catches a part of a variable taken for a variable, whose path would miss its first steps.
#[test]
fn an_instances_variable_is_a_programs_own_or_a_global() {
    let bytes = sample_with_library(
        |library| {
            let inner = SymbolRecord {
                parent: 1,
                ..library.variables[0]
            };
            library.variables.push(inner);
        },
        None,
    );
    let image = Image::parse(&bytes).unwrap();
    let parent = |index| image.program_variable(index).map(|symbol| symbol.parent);
    assert_eq!(
        [0, 1, 3, 4, 5].map(parent),
        [None, Some(0), Some(NONE), None, None]
    );
}
