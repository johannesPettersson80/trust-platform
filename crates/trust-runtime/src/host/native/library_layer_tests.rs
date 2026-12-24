//! The generated layer of library code as specification 44 §8.11 and specification 48 §9.2, RU-94 and
//! RU-95 describe it; every number is worked out by hand.

use trust_runtime_core::native::image::{EntryKind, Target};

use super::super::call_graph::{CallGraph, Function};
use super::super::library_families::{
    of_program,
    tests::{main, prepared, sockets, PORT},
};
use super::super::stack::Chains;
use super::{add, figures, part_named, FamilyFigures};

/// NX-25, RU-95: the kernel calls each part of a family through an entry of its own, which names the
/// family's type in its library's crate, the kinds that the program has (the client's bit alone), and, for
/// the exchange, the numbers of the members in the type of each instance: of `Comm.Client`, whose first
/// members are its class, as another block extends it, `Enable` and `Port` 2, no `SockResult`; of the
/// block derived from it, whose own output follows its base and the seven members that it inherits, 8.
/// Before them the compiler proves that each kind's members are those that got these numbers. Catches
/// entries of one part that run another, an entry that the image's table does not list, an instance whose
/// numbers are those of another's type, and a member that the crate compiles and the build does not read.
#[test]
fn each_part_of_a_family_has_an_entry_of_its_own() {
    let front = main("Plain : Comm.Client; Layer : LayerClient; Again : Comm.Client;");
    let library = sockets(&format!(
        "const RESULT: Optional<Out<Fsockets, u32>> = Optional::new(\"SockResult\");\n{PORT}"
    ));
    let mut prepared = prepared(&front);
    let before = (
        prepared.generated.source.len(),
        prepared.generated.entries.len(),
    );
    let (families, _) = of_program(std::slice::from_ref(&library), &front, &mut prepared.model)
        .expect("the family");

    let libraries = std::slice::from_ref(&library);
    add(&mut prepared.generated, libraries, &families, "C");

    // The members as each `impl` declares them, for the compiler to compare with those that it reads.
    let same = |bit: u32, kind: &str, members: &str| {
        format!(
            "    assert!(\n        trust_plc::__private::same(\n            <trust_library_0::Fsockets as \
             trust_plc::__private::NamedMembers<{bit}>>::DECLARED,\n            {members:?},\n        \
             ),\n        \"the crate compiles other members of the kind `{kind}` than the build reads in \
             its `#[members(kind = {kind})]` (specification 48 RU-93)\",\n    );\n"
        )
    };
    let entry = |letter: char, part: &str, members: &str| {
        format!(
            "\n#[allow(unsafe_code)]\n#[unsafe(no_mangle)]\npub extern \"C\" fn \
             trust_entry_l{letter}0(cx: *mut trust_plc_abi::library::LibCx) -> u32 {{\n    \
             trust_plc::__private::entries::{part}::<trust_library_0::Fsockets, 1>(cx{members})\n}}\n"
        )
    };
    let members =
        ", trust_plc::__private::Members { rows: &[0, 2, 0], numbers: &[4294967295, 2, 8, 2] }";
    let expected = [
        "\nconst _: () = {\n".to_string(),
        same(
            1,
            "Client",
            "\"SockResult\": Optional Out UDINT; \"Port\": In UINT; ",
        ),
        same(2, "Server", "\"Port\": In UINT; "),
        "};\n".to_string(),
        entry('x', "exchange", members),
        entry('o', "operation", ""),
        entry('l', "lifecycle", ""),
        "\n#[allow(unsafe_code)]\n#[used]\n#[unsafe(link_section = \".trust.records\")]\nstatic \
         TRUST_RECORDS: [[u64; 3]; 1] = [\n    \
         trust_plc::__private::entries::records::<trust_library_0::Fsockets>(),\n];\n"
            .to_string(),
    ]
    .concat();
    assert_eq!(prepared.generated.source[before.0..], expected);
    let added: Vec<_> = prepared.generated.entries[before.1..]
        .iter()
        .map(|entry| (entry.symbol.as_str(), entry.kind, entry.index))
        .collect();
    assert_eq!(
        added,
        [
            ("trust_entry_lx0", EntryKind::LibraryExchange, 0),
            ("trust_entry_lo0", EntryKind::LibraryOperation, 0),
            ("trust_entry_ll0", EntryKind::LibraryLifecycle, 0),
        ]
    );

    let named = |function| part_named(function, &families);
    let what = named("trust_entry_lo0").expect("the operation's entry");
    assert!(
        what.starts_with("the operation of the block family sockets of the library Comm ("),
        "{what}"
    );
    assert_eq!(named("trust_entry_lo1"), None);
    assert_eq!(named("trust_entry_p0"), None);
}

/// RU-93: a family that declares `converts_from` gets the lifecycle that converts. Catches a program that
/// says it takes over an older version's records and faults when an online change asks it to.
#[test]
fn a_family_that_converts_has_the_lifecycle_that_does() {
    let front = main("Up : Comm.Client;");
    let mut library = sockets(PORT);
    library.families[0].family.converts_from = Some(1);
    let mut prepared = prepared(&front);
    let (families, _) = of_program(std::slice::from_ref(&library), &front, &mut prepared.model)
        .expect("the family");

    let libraries = std::slice::from_ref(&library);
    add(&mut prepared.generated, libraries, &families, "C");

    let source = &prepared.generated.source;
    for (letter, part) in [
        ('x', "exchange"),
        ('o', "operation"),
        ('l', "converting_lifecycle"),
    ] {
        let entry = source.split_once(&format!("fn trust_entry_l{letter}0("));
        let (_, entry) = entry.expect("the entry");
        let (body, _) = entry.split_once("\n}").expect("its end");
        let call = format!("entries::{part}::<trust_library_0::Fsockets, 1>(cx");
        assert!(body.contains(&call), "{body}");
    }
}

/// RU-93: the compiler compares the members of a family without an instance too, and the program gets
/// nothing else of it. Catches a library whose code names other members than its build reads, which only
/// the first program with one of its blocks would find, and a program that carries a family it does not use.
#[test]
fn a_family_without_an_instance_is_compared_and_no_more() {
    let front = main("Count : INT;");
    let library = sockets(PORT);
    let mut prepared = prepared(&front);
    let before = (
        prepared.generated.source.len(),
        prepared.generated.entries.len(),
    );
    let libraries = std::slice::from_ref(&library);
    let (families, _) = of_program(libraries, &front, &mut prepared.model).expect("the family");
    assert!(families.is_empty());

    add(&mut prepared.generated, libraries, &families, "C");

    let added = &prepared.generated.source[before.0..];
    for bit in [1, 2] {
        let compared = format!(
            "<trust_library_0::Fsockets as trust_plc::__private::NamedMembers<{bit}>>::DECLARED"
        );
        assert_eq!(added.matches(&compared).count(), 1, "{added}");
    }
    assert!(!added.contains("fn "), "{added}");
    assert!(!added.contains("static "), "{added}");
    assert_eq!(prepared.generated.entries.len(), before.1);
}

/// A program without library code gets nothing: its module stays what it was. Catches a section, or a
/// table of no families, in every program that truST builds.
#[test]
fn a_program_without_library_code_has_no_layer_for_it() {
    let front = main("Count : INT;");
    let mut prepared = prepared(&front);
    let (source, entries) = (
        prepared.generated.source.clone(),
        prepared.generated.entries.len(),
    );
    add(&mut prepared.generated, &[], &[], "C");
    assert_eq!(prepared.generated.source, source);
    assert_eq!(prepared.generated.entries.len(), entries);
}

/// The chains of a module with the three entries of one family, whose exchange (100 bytes) and
/// operation (40 bytes) call a helper (20 bytes) and nothing, and whose lifecycle takes `lifecycle` bytes.
fn chains(lifecycle: u64) -> Chains {
    let functions = ["trust_entry_lx0", "trust_entry_lo0", "trust_entry_ll0", "f"];
    let frames = [100, 40, lifecycle, 20];
    let named = || functions.iter().map(ToString::to_string);
    let graph = CallGraph {
        functions: (0..)
            .zip(named())
            .map(|(index, name)| Function {
                start: index * 16,
                end: index * 16 + 16,
                raw: name.clone(),
                name,
                thumb: false,
            })
            .collect(),
        names: named().zip(0..).collect(),
        edges: vec![(0, 3)],
        through_pointers: Vec::new(),
    };
    let frames: Vec<_> = named().zip(frames).collect();
    Chains::of_graph(graph, Target::Aarch64, &frames).expect("the chains")
}

/// NX-33, §8.5: the exchange and the lifecycle run on the task's stack and the operation on its
/// worker's, so each has its bound: the deepest chain, 4,096 bytes for the kernel's functions and a
/// quarter more. The exchange's chain takes 100 + 20 = 120 bytes, more than a lifecycle of 104:
/// (120 + 4096) × 5/4 = 5270; one of 160 is deeper: (160 + 4096) × 5/4 = 5320. The operation's is
/// (40 + 4096) × 5/4 = 5170. The records' sizes are the three numbers of the section; one of 2^32 + 8
/// bytes, which the image's table cannot say, becomes the most that it can, 2^32 - 1, which no image
/// holds. Catches a worker's stack sized for the exchange, a lifecycle that is not counted, sizes read in
/// another order, and a record of 4 GiB that passes for one of 8 bytes.
#[test]
fn a_family_s_figures_come_from_the_linked_module() {
    let records: Vec<u8> = [24_u64, 40, 8]
        .iter()
        .flat_map(|n| n.to_le_bytes())
        .collect();
    let expected = FamilyFigures {
        shared_bytes: 24,
        instance_bytes: 40,
        alignment: 8,
        exchange_stack: 5270,
        operation_stack: 5170,
    };
    let found = figures(&records, &chains(104), 1).expect("the figures");
    assert_eq!(found, [expected]);
    let deeper = FamilyFigures {
        exchange_stack: 5320,
        ..expected
    };
    let found = figures(&records, &chains(160), 1).expect("the figures");
    assert_eq!(found, [deeper]);
    assert_eq!(figures(&[], &chains(104), 0).expect("no family"), []);
    let huge: Vec<u8> = [24_u64, 4_294_967_304, 8]
        .iter()
        .flat_map(|n| n.to_le_bytes())
        .collect();
    let largest = FamilyFigures {
        instance_bytes: 4_294_967_295,
        ..expected
    };
    let found = figures(&huge, &chains(104), 1).expect("the figures");
    assert_eq!(found, [largest]);

    let refusals = [
        (&records[..23], 1),
        (&records[..16], 1),
        (&records[..], 0),
        (&records[..], 2),
    ];
    for (records, count) in refusals {
        let refused = figures(records, &chains(104), count).expect_err("another count");
        assert!(
            refused.to_string().contains("does not hold the records"),
            "{refused}"
        );
    }
    let lacking = records.repeat(2);
    let refused = figures(&lacking, &chains(104), 2).expect_err("no entries of the second family");
    assert!(refused.to_string().contains("trust_entry_lx1"), "{refused}");
}
