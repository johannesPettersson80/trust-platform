//! Format version 2 of a cycle trace, which a program with library code writes (specification 48
//! Appendix C; specification 44 NX-32). Every expected byte is worked out from the appendix's
//! offsets.

use alloc::vec;
use alloc::vec::Vec;

use super::tests::{full_trace, u32_at, u64_at};
use super::*;
use crate::fault::LibraryPart;

/// `IFAMILIES` of two families of 1 and 3 instances: the number of records and 4 reserved bytes,
/// then records of 64 bytes, whose last two fields are the index of the first instance and the number
/// of instances (specification 44 NX-23).
fn families() -> Vec<u8> {
    let mut section = vec![2, 0, 0, 0, 0, 0, 0, 0];
    for (first, instances) in [(0u32, 1u32), (1, 3)] {
        section.extend([0; 56]);
        section.extend(first.to_le_bytes());
        section.extend(instances.to_le_bytes());
    }
    section
}

/// `IINSTANCES` of `count` records of 32 bytes (specification 44 NX-24).
fn instances(count: u8) -> Vec<u8> {
    let mut section = vec![count, 0, 0, 0, 0, 0, 0, 0];
    section.resize(8 + 32 * usize::from(count), 9);
    section
}

/// The full trace of a program with library code.
fn library_trace() -> Trace {
    let mut trace = full_trace();
    trace.image.library = Some(LibraryTables {
        families: families(),
        kinds: vec![8; 24],
        instances: instances(4),
    });
    trace
}

/// A cycle that a library fault ended: what a link and the exchanges wrote before it, and nothing
/// else.
fn faulted(part: LibraryPart, family: u32, instance: u32) -> Cycle {
    let [written, _] = &full_trace().cycles[..] else {
        panic!("the full trace has two cycles");
    };
    Cycle {
        time_ns: 20_000_000,
        changes: written.changes.clone(),
        fault: Some(CycleFault {
            code: 3,
            site: CycleFaultSite::Library {
                part,
                family,
                instance,
            },
        }),
        ..Cycle::default()
    }
}

/// What a reader makes of a trace whose only cycle is `cycle`: whether it is damaged.
fn is_damaged(mut trace: Trace, cycle: Cycle) -> bool {
    trace.cycles = vec![cycle];
    let decoded = decode(&encode(&trace)).expect("the trace reads");
    decoded.damaged_cycle == Some(0)
}

/// C.1 and C.2: the trace of a program with library code has version 2 and its three tables after
/// the others and before the cycles, and reads back as it was written. That of a program without
/// it stays version 1, which a reader of an earlier runtime takes. Catches a version that every
/// trace gets, tables in another place, and a table that is lost.
#[test]
fn the_trace_of_a_program_with_library_code_has_version_2_and_its_tables() {
    let trace = library_trace();
    let bytes = encode(&trace);
    let ids = |bytes: &[u8]| -> Vec<u32> {
        (0..u32_at(bytes, 24) as usize)
            .map(|entry| u32_at(bytes, 64 + 32 * entry))
            .collect()
    };
    assert_eq!(bytes[12..14], [2, 0]);
    let expected = [
        1, 2, 3, 4, 104, 106, 107, 108, 109, 110, 120, 121, 122, 5, 5,
    ];
    assert_eq!(ids(&bytes), expected);
    let decoded = decode(&bytes).expect("a trace");
    assert_eq!((decoded.trace, decoded.damaged_cycle), (trace, None));

    let bytes = encode(&full_trace());
    assert_eq!(bytes[12..14], [1, 0]);
    assert_eq!(
        ids(&bytes),
        [1, 2, 3, 4, 104, 106, 107, 108, 109, 110, 5, 5]
    );
}

/// C.6: the last 16 bytes of a faulted cycle are the code, the POU or the family, the statement or
/// the instance, and the site: 0 a statement's, 1 the exchange's, 2 the operation's, where
/// `0xFFFF_FFFF` stands for the whole family and code 0 for the watchdog's fault. Catches a site that
/// shifts the other fields, and the two parts exchanged.
#[test]
fn a_cycles_fault_says_whose_it_is_in_its_last_word() {
    let last = |cycle: &Cycle| {
        let mut bytes = Vec::new();
        encode_cycle(cycle, &mut bytes);
        let record = bytes.len() - 16;
        let words = [0, 4, 8, 12].map(|at| u32_at(&bytes, record + at));
        (words, super::read::read_cycle(&bytes))
    };
    let statement = full_trace().cycles.remove(1);
    assert_eq!(last(&statement), ([3, 12, 345, 0], Ok(statement.clone())));
    let exchange = faulted(LibraryPart::Exchange, 1, 2);
    assert_eq!(last(&exchange), ([3, 1, 2, 1], Ok(exchange.clone())));
    let mut operation = faulted(LibraryPart::Operation, 0, u32::MAX);
    if let Some(fault) = &mut operation.fault {
        fault.code = 0;
    }
    let expected = [0, 0, 0xFFFF_FFFF, 2];
    assert_eq!(last(&operation), (expected, Ok(operation.clone())));
}

/// C.6: a library fault's cycle names a family of `IFAMILIES` and one of its instances, or none, and
/// has no activation, reading or image. The second family's instances are 0 to 2. Any other is
/// damaged, and so is one in version 1, whose reader would take it for a statement's fault. Catches
/// a trace that a replay follows into another family's instance, a fault that is reported without the
/// instance it had, and a cycle that ran tasks after the fault that ended it.
#[test]
fn a_library_fault_that_no_runtime_records_is_damage() {
    let whole = u32::MAX;
    for part in [LibraryPart::Exchange, LibraryPart::Operation] {
        for (family, instance, damaged) in [
            (0, 0, false),
            (0, 1, true),
            (1, 2, false),
            (1, 3, true),
            (1, whole, false),
            (2, whole, true),
        ] {
            assert_eq!(
                is_damaged(library_trace(), faulted(part, family, instance)),
                damaged,
                "{part:?} of family {family}, instance {instance}"
            );
        }
    }
    // A table that ends before the second family's last instance has no name for it.
    for (instance, damaged) in [(1, false), (2, true)] {
        let mut trace = library_trace();
        if let Some(library) = &mut trace.image.library {
            library.instances = instances(3);
        }
        let cycle = faulted(LibraryPart::Exchange, 1, instance);
        assert_eq!(is_damaged(trace, cycle), damaged, "instance {instance}");
    }
    type Ran = (&'static str, fn(&mut Cycle));
    let ran: [Ran; 4] = [
        ("an activation", |cycle| {
            cycle.activations = vec![Activation { task: 0, now_ns: 0 }];
        }),
        ("a reading", |cycle| cycle.wall_clock_ms = vec![1]),
        ("an input image", |cycle| cycle.inputs = vec![0]),
        ("an output image", |cycle| cycle.outputs = vec![0]),
    ];
    for (what, change) in ran {
        let mut cycle = faulted(LibraryPart::Exchange, 0, 0);
        change(&mut cycle);
        assert!(is_damaged(library_trace(), cycle), "with {what}");
    }
    let cycle = faulted(LibraryPart::Exchange, 0, 0);
    assert!(is_damaged(full_trace(), cycle), "in version 1");
}

/// C.6: a reader knows the sites 0 to 2, and no lifecycle call's, which ends no cycle. Catches a
/// later format's site taken for a statement.
#[test]
fn a_cycle_with_an_unknown_site_is_damaged() {
    for site in [3, u32::MAX] {
        let mut bytes = Vec::new();
        encode_cycle(&faulted(LibraryPart::Operation, 0, 0), &mut bytes);
        let last = bytes.len() - 4;
        bytes[last..].copy_from_slice(&site.to_le_bytes());
        assert!(super::read::read_cycle(&bytes).is_err(), "site {site}");
    }
}

/// C.2: a trace of version 2 needs its three tables whole, and each refusal names the section. The
/// table of 15 sections is 480 bytes from 64, and `IFAMILIES`, `IKINDS` and `IINSTANCES` are its
/// entries 10 to 12. Catches a reader that goes on without a table and then names no place for a
/// fault.
#[test]
fn a_trace_of_version_2_without_one_of_its_tables_is_refused() {
    let bytes = encode(&library_trace());
    let resealed = |mut bytes: Vec<u8>| {
        let crc = crate::crc32::checksum(&bytes[12..64 + 480]);
        bytes[8..12].copy_from_slice(&crc.to_le_bytes());
        decode(&bytes).map(|_| ())
    };
    for (entry, name) in [(10, "IFAMILIES"), (11, "IKINDS"), (12, "IINSTANCES")] {
        let mut without = bytes.clone();
        without[64 + 32 * entry] = 99;
        let missing = TraceError::SectionCount { name, count: 0 };
        assert_eq!(resealed(without), Err(missing));

        let mut damaged = bytes.clone();
        let section = u64_at(&bytes, 64 + 32 * entry + 8) as usize;
        damaged[section] ^= 1;
        assert_eq!(resealed(damaged), Err(TraceError::SectionDamaged(name)));
    }

    type Grown = (&'static str, fn(&mut LibraryTables));
    let grown: [Grown; 2] = [
        ("IFAMILIES", |tables| tables.families[0] = 3),
        ("IINSTANCES", |tables| tables.instances[0] = 5),
    ];
    for (section, grow) in grown {
        let mut trace = library_trace();
        grow(trace.image.library.as_mut().expect("the tables"));
        let reason = "its records do not fit the section";
        let expected = Err(TraceError::Malformed { section, reason });
        assert_eq!(decode(&encode(&trace)).map(|_| ()), expected);
    }
}
