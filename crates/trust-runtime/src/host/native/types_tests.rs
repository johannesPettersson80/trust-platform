//! The layout and the type table of the compiled types (specification 44 §7.2 and §5.8).

use indexmap::IndexMap;

use super::*;

/// The layout rules of specification 44 §7.2: each member at its natural alignment, the whole
/// padded to its largest alignment. A `STRING[16]` (18 bytes, aligned 2) then a `REAL` (4) then
/// a `TIME` (8): 0, 20, 24, size 32, alignment 8.
#[test]
fn members_lie_at_their_natural_alignment() {
    let registry = TypeRegistry::new();
    let (blocks, classes, interfaces, edges) = (
        IndexMap::new(),
        IndexMap::new(),
        IndexMap::new(),
        IndexMap::new(),
    );
    let mut types = Types::new(registry, Defs::new(&blocks, &classes, &interfaces, &edges));
    let name = types.string(16);
    let level = types.elem(Elem::Real);
    let hold = types.elem(Elem::Time);
    let (members, size, align) = lay_out(
        vec![
            ("Name".into(), name, 0),
            ("FillLevel".into(), level, 0),
            ("HoldTime".into(), hold, 0),
        ],
        &types,
    );
    let offsets: Vec<u32> = members.iter().map(|member| member.offset).collect();
    assert_eq!(offsets, [0, 20, 24]);
    assert_eq!((size, align), (32, 8));
}

/// A `STRING[n]` is 2 + n bytes rounded up to an even number, as `Str<n>` is in the interface.
#[test]
fn strings_take_their_length_and_capacity() {
    let registry = TypeRegistry::new();
    let (blocks, classes, interfaces, edges) = (
        IndexMap::new(),
        IndexMap::new(),
        IndexMap::new(),
        IndexMap::new(),
    );
    let mut types = Types::new(registry, Defs::new(&blocks, &classes, &interfaces, &edges));
    let five = types.string(5);
    assert_eq!(types.info(five).size, 8);
    assert_eq!(
        types.info(five).size as usize,
        size_of::<trust_plc_abi::Str<5>>()
    );
    let eighty = types.string(80);
    assert_eq!(types.info(eighty).size, 82);
}

/// The timers' members are the library's own: `TON`'s `ET` at 24, its size 48.
#[test]
fn standard_function_blocks_take_the_library_layout() {
    let registry = TypeRegistry::new();
    let (blocks, classes, interfaces, edges) = (
        IndexMap::new(),
        IndexMap::new(),
        IndexMap::new(),
        IndexMap::new(),
    );
    let mut types = Types::new(registry, Defs::new(&blocks, &classes, &interfaces, &edges));
    let ton = StdFb::Ton(Span::Time);
    let members = types.std_fb_members(ton);
    let ton = types.std_fb(ton);
    assert_eq!(types.info(ton).size, 48);
    let et = members.iter().find(|member| member.name == "ET").unwrap();
    assert_eq!(et.offset, 24);
}

/// The type table names no type outside itself (specification 44 §5.8): a standard block comes
/// into it with the types of its members, here into an empty one each. Catches a program whose
/// method takes a `TON` and which has no other `TIME`: its image named the wrong type for `PT`,
/// so that every device would refuse it.
#[test]
fn a_standard_function_block_brings_the_types_of_its_members() {
    for name in [
        "TON",
        "TOF",
        "TP",
        "R_TRIG",
        "F_TRIG",
        "SR",
        "RS",
        "SERVICE_FRESH",
        "CTU",
        "CTD_LINT",
        "CTUD_UDINT",
    ] {
        let (blocks, classes, interfaces, edges) = (
            IndexMap::new(),
            IndexMap::new(),
            IndexMap::new(),
            IndexMap::new(),
        );
        let defs = Defs::new(&blocks, &classes, &interfaces, &edges);
        let mut types = Types::new(TypeRegistry::new(), defs);
        let fb = StdFb::named(name).expect("a standard function block");
        types.std_fb(fb);
        let listed = types.all().count();

        let members = types.std_fb_members(fb);

        assert!(!members.is_empty(), "{name}");
        assert_eq!(types.all().count(), listed, "{name}");
    }
}
