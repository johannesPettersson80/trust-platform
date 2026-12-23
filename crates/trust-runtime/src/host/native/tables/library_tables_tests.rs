//! The records of the block families, their kinds and their instances (specification 44 §8.11), the
//! staging queue of a family as specification 48 RU-96 sizes it, and the needs of §5.15, worked out by
//! hand.

use std::collections::BTreeMap;

use trust_plc_decl::family::{Family, PartBudgets, StagedBytes, Stages};
use trust_runtime_core::components::Component;
use trust_runtime_core::native::image::{StringPool, NONE};

use super::super::super::library_families::{Instance, ProgramFamily, SystemNeed};
use super::super::super::library_layer::FamilyFigures;
use super::super::super::rust_pous::LibraryFamily;
use super::super::super::types::Ty;
use super::super::{Pending, Sorted};
use super::{needs, queue_bytes, records};

/// The family that `stages`, with two kinds.
fn family(stages: Stages) -> Family {
    Family {
        name: "sockets".into(),
        item: "Sockets".into(),
        version: 1,
        converts_from: None,
        max_instances: None,
        kinds: Vec::new(),
        needs: Vec::new(),
        budget: PartBudgets {
            exchange_ns: 1,
            operation_ns: 1,
            lifecycle_ns: 1,
        },
        stages,
    }
}

fn staged(family: u32, kinds: [u32; 2]) -> StagedBytes {
    StagedBytes {
        family,
        kinds: kinds.into(),
    }
}

fn stages() -> Stages {
    Stages {
        largest: 100,
        exchange: staged(16, [24, 40]),
        retire: staged(8, [16, 32]),
        stop: staged(32, [0, 8]),
        renumber: 48,
    }
}

/// RU-96, for two instances of the first kind and three of the second: the exchange
/// 16 + 2 × 24 + 3 × 40 = 184, a Retire of each 2 × (8 + 16) + 3 × (8 + 32) = 168, the Stop
/// 32 + 3 × 8 = 56, the renumbering 48: 456. The largest record alone, 1,000 bytes and 8, is more in a
/// second family. Catches a Retire counted once for all instances, or without its family's part, and a
/// queue that cannot hold one record.
#[test]
fn the_queue_holds_what_every_call_may_stage() {
    assert_eq!(queue_bytes(&family(stages()), &[2, 3]), Some(456));
    // 100 bytes take 104 of the queue, and 8 more.
    assert_eq!(
        queue_bytes(
            &family(Stages {
                exchange: staged(0, [0, 0]),
                retire: staged(0, [0, 0]),
                stop: staged(0, [0, 0]),
                renumber: 0,
                ..stages()
            }),
            &[2, 3]
        ),
        Some(112)
    );
    let large = Stages {
        largest: 1_000,
        ..stages()
    };
    assert_eq!(queue_bytes(&family(large), &[2, 3]), Some(1_008));
}

/// RU-96: a queue past 32 bits has no size, and the build refuses the family. Catches a sum that wraps
/// into a small queue, which would lose records at run time.
#[test]
fn a_queue_past_32_bits_has_no_size() {
    let most = |family_bytes, renumber| Stages {
        largest: 1,
        exchange: staged(family_bytes, [0, 0]),
        retire: staged(0, [0, 0]),
        stop: staged(0, [0, 0]),
        renumber,
    };
    let queue = |stages| queue_bytes(&family(stages), &[u32::MAX, 0]);
    assert_eq!(queue(most(u32::MAX, 0)), Some(u32::MAX));
    assert_eq!(queue(most(u32::MAX, 1)), None);
    let every = Stages {
        exchange: staged(u32::MAX, [u32::MAX, u32::MAX]),
        retire: staged(u32::MAX, [u32::MAX, u32::MAX]),
        stop: staged(u32::MAX, [u32::MAX, u32::MAX]),
        ..stages()
    };
    assert_eq!(queue_bytes(&family(every), &[u32::MAX, u32::MAX]), None);
}

/// The symbol of the variable `name`, at `offset`.
fn symbol(name: &str, offset: u32) -> Pending {
    Pending {
        canonical: name.into(),
        display: name.into(),
        type_index: 0,
        area: 6,
        flags: 0,
        noinit: false,
        hidden: false,
        owner: 0,
        offset,
        size: 8,
        parent: None,
        pou: NONE,
    }
}

/// A family of the library Comm that `family` declares.
fn declared(family: Family) -> LibraryFamily {
    LibraryFamily {
        family,
        members: Vec::new(),
        file: "src/lib.rs".into(),
        line: 1,
        path: vec!["Sockets".into()],
    }
}

/// What the program has of the family `declared`, whose kinds have the types `kinds`.
fn served(
    declared: &LibraryFamily,
    kinds: [u32; 2],
    instances: Vec<Instance>,
) -> (ProgramFamily<'_>, FamilyFigures) {
    let family = ProgramFamily {
        krate: 0,
        library: "Comm",
        declared,
        kinds: kinds.map(Ty).into(),
        needs: Vec::new(),
        instances,
        numbers: Vec::new(),
    };
    let figures = FamilyFigures {
        shared_bytes: 8,
        instance_bytes: 4,
        alignment: 8,
        exchange_stack: 1,
        operation_stack: 1,
    };
    (family, figures)
}

/// The instance of the kind `kind` and the type `ty` at `offset`.
fn instance(kind: usize, path: &str, ty: u32, offset: u32, variable: &str) -> Instance {
    Instance {
        kind,
        path: path.into(),
        ty: Ty(ty),
        area: 6,
        offset,
        variable: variable.into(),
    }
}

/// Specification 44 §5.15 and 48 RU-93: the program needs what its families need for all their kinds, and
/// what they need for a kind that it has an instance of, each system family once, in the highest version
/// that any of them declares, in the order of the names. Here the first family, with an instance of its
/// second kind alone, needs `net` 1, `serial` 2 for that kind and `can` for the other; the second needs
/// `net` 3 and `ethernet_frames`, the component `ethernet-frames`. Catches a device refused for a
/// block that the program does not use, a lower version that wins because it comes last or first, and a
/// name that no device knows.
#[test]
fn a_program_needs_what_the_kinds_that_it_uses_need() {
    let family = declared(family(stages()));
    let uses = |needs: &[(Option<usize>, Component, u32)]| {
        let block = instance(1, "Main.A", 11, 0, "MAIN.A");
        let mut uses = served(&family, [10, 11], vec![block]);
        let needs = needs.iter().map(|&(kind, system, version)| SystemNeed {
            kind,
            system,
            version,
        });
        uses.0.needs = needs.collect();
        uses
    };
    let first = uses(&[
        (None, Component::Net, 1),
        (Some(1), Component::Serial, 2),
        (Some(0), Component::Can, 1),
    ]);
    let second = uses(&[
        (None, Component::Net, 3),
        (None, Component::EthernetFrames, 1),
    ]);
    let expected = BTreeMap::from([("ethernet-frames", 1), ("net", 3), ("serial", 2)]);
    let mut families = [first, second];
    assert_eq!(needs(&families), expected);
    families.reverse();
    assert_eq!(needs(&families), expected);
    assert_eq!(needs(&[]), BTreeMap::new());
}

/// Specification 44 §8.11: a kind and an instance name the place of their own family, a kind the type
/// that the family declares for it, and an instance its own type, which for a block that extends the
/// kind's is another; a family says the oldest version that it converts from, and `NONE` when it
/// converts from none. Two families of version 3 with two kinds each: the first, which converts from
/// none, has the types 10 and 11 and serves one block of type 11; the second, which converts from 2, has
/// 20 and 21 and serves one of type 25, which extends 21, and one of type 20. Catches a second family whose
/// kinds or instances count as the first's, a derived block that the kernel would read by its base's
/// members, and an online change that starts a family afresh although its library can convert.
#[test]
fn each_record_names_its_own_family_and_an_instance_its_own_type() {
    let version_3 = |converts_from| {
        declared(Family {
            version: 3,
            converts_from,
            ..family(stages())
        })
    };
    let (first, second) = (version_3(None), version_3(Some(2)));
    let families = [
        served(
            &first,
            [10, 11],
            vec![instance(1, "Main.A", 11, 0, "MAIN.A")],
        ),
        served(
            &second,
            [20, 21],
            vec![
                instance(1, "Main.B", 25, 8, "MAIN.B"),
                instance(0, "Main.C", 20, 16, "MAIN.C"),
            ],
        ),
    ];
    let sorted = Sorted(vec![
        symbol("MAIN.A", 0),
        symbol("MAIN.B", 8),
        symbol("MAIN.C", 16),
    ]);

    let (records, kinds, instances) =
        records(&mut StringPool::new(), &sorted, &families).expect("the records");

    let runs: Vec<_> = records
        .iter()
        .map(|family| {
            (
                (family.first_kind, family.kinds),
                (family.first_instance, family.instances),
            )
        })
        .collect();
    assert_eq!(runs, [((0, 2), (0, 1)), ((2, 2), (1, 2))]);
    let versions: Vec<_> = records
        .iter()
        .map(|family| (family.version, family.converts_from))
        .collect();
    assert_eq!(versions, [(3, NONE), (3, 2)]);
    let kinds: Vec<_> = kinds
        .iter()
        .map(|kind| (kind.family, kind.type_index))
        .collect();
    assert_eq!(kinds, [(0, 10), (0, 11), (1, 20), (1, 21)]);
    let instances: Vec<_> = instances
        .iter()
        .map(|instance| {
            (
                (instance.family, instance.kind, instance.type_index),
                (instance.offset, instance.variable),
            )
        })
        .collect();
    assert_eq!(
        instances,
        [
            ((0, 1, 11), (0, 0)),
            ((1, 1, 25), (8, 1)),
            ((1, 0, 20), (16, 2)),
        ]
    );
}
