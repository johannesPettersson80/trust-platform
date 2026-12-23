//! The needs of an image (specification 44 §5.15) and the checks of step 5 of §10.2 for them, on the
//! sample image of the image tests with library code. The system families are those of specification 34
//! Appendix H.3: `net`, `serial`, `can`, `ethernet-frames` and `opcua-stack`.

use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

use super::super::families::tests::Library;
use super::super::tests::sample_with_library;
use super::*;
use crate::native::admission::{admit, Device, Refusal};
use crate::native::image::{Target, FLAG_RELEASE, HEADER_BYTES, SECTION_ENTRY_BYTES};
use crate::native::library::{library_hash, PROGRAM_LIBRARY};
use crate::native::start::call_depth;
use trust_plc_abi::INTERFACE_VERSION;

/// Gives the sample the needs `needs`, each a name and a version.
fn set(library: &mut Library, needs: &[(&str, u32)]) {
    let records = needs.iter().map(|&(name, version)| NeedRecord {
        name: library.strings.add(name),
        version,
    });
    library.needs = Some(records.collect());
}

/// The sample with the library's tables as `change` leaves them, as a build for this kernel writes it:
/// with the kernel's interface version, for which the sample has 1, and the header's checksum over it.
fn for_this_kernel(change: fn(&mut Library)) -> Vec<u8> {
    for_a_device(change, Target::X86_64, 0)
}

/// As [`for_this_kernel`], for a device of the CPU `target`, with the header's flags `flags`.
fn for_a_device(change: fn(&mut Library), target: Target, flags: u32) -> Vec<u8> {
    let mut image = sample_with_library(change, None);
    let version = u16::try_from(INTERFACE_VERSION).unwrap();
    image[18..20].copy_from_slice(&version.to_le_bytes());
    image[20..24].copy_from_slice(&(target as u32).to_le_bytes());
    image[96..112].copy_from_slice(&library_hash(PROGRAM_LIBRARY, target));
    image[120..124].copy_from_slice(&flags.to_le_bytes());
    let sections = u32::from_le_bytes(image[112..116].try_into().unwrap());
    let end = HEADER_BYTES + usize::try_from(sections).unwrap() * SECTION_ENTRY_BYTES;
    let checksum = crate::crc32::checksum(&image[12..end]);
    image[8..12].copy_from_slice(&checksum.to_le_bytes());
    image
}

/// A device of the sample's CPU that has room for every program and whose runtime implements
/// `components`.
const fn device(components: &'static [Component]) -> Device {
    Device {
        target: Target::X86_64,
        program_memory: u64::MAX,
        task_stack: u64::MAX,
        max_statements: 1_000,
        trusted_keys: &[],
        components,
        wall_clock: true,
    }
}

/// The checks' verdict on the sample with the library's tables as `change` leaves them.
fn verdict(change: fn(&mut Library)) -> Result<(), ImageError> {
    Image::parse(&sample_with_library(change, None)).and_then(|image| image.check_tables())
}

fn refused(index: u32, reason: &'static str) -> Result<(), ImageError> {
    Err(ImageError::Record {
        section: SectionId::Needs,
        index,
        reason,
    })
}

/// §5.15: section 23, `NEEDS`, holds records of 8 bytes, the name's string offset and the lowest
/// version. Catches a table that a reader of another build finds at another number, and two fields in
/// each other's place.
#[test]
fn a_need_is_eight_bytes_in_section_23() {
    let need = NeedRecord {
        name: 0x0102_0304,
        version: 5,
    };
    let mut bytes = [0; 8];
    need.write(&mut bytes);
    assert_eq!(bytes, [4, 3, 2, 1, 5, 0, 0, 0]);
    assert_eq!(NeedRecord::read(&bytes), need);
    assert_eq!(NeedRecord::BYTES, 8);
    assert_eq!(SectionId::Needs as u32, 23);
    assert_eq!(SectionId::Needs.name(), "NEEDS");
}

/// §5.15: an image gives the needs of its table in their order, and one without the table needs
/// nothing. Catches a need that the device never sees, and an image without library code that would
/// need a table.
#[test]
fn an_image_gives_its_needs_and_one_without_the_table_has_none() {
    let bytes = sample_with_library(|library| set(library, &[("can", 1), ("net", 2)]), None);
    let image = Image::parse(&bytes).expect("the image reads");
    assert_eq!(image.check_tables(), Ok(()));
    let needs: Vec<_> = image
        .needs()
        .map(|need| (need.component, need.version))
        .collect();
    assert_eq!(needs, [(Component::Can, 1), (Component::Net, 2)]);

    let bytes = sample_with_library(|_| {}, None);
    let image = Image::parse(&bytes).expect("the image reads");
    assert_eq!((image.check_tables(), image.needs().count()), (Ok(()), 0));
}

/// §10.2, step 5: a table that is there is not empty and comes with library code; each name is a system
/// family's, each version is above 0, and the records are in the order of their names, each once.
/// Catches a need of a component that no library code can call (`gpio`), one whose name the pool does not
/// hold, one that every version meets, and two versions of one family.
#[test]
fn a_malformed_list_of_needs_is_refused() {
    assert_eq!(
        verdict(|library| set(library, &[])),
        Err(ImageError::Table(SectionId::Needs))
    );
    assert_eq!(
        verdict(|library| {
            set(library, &[("net", 1)]);
            library.tables = false;
            library.entries.clear();
        }),
        Err(ImageError::MissingSection(SectionId::Families))
    );
    let unnamed = "name of no system family";
    assert_eq!(
        verdict(|library| set(library, &[("net", 1), ("gpio", 1)])),
        refused(1, unnamed)
    );
    assert_eq!(
        verdict(|library| set(library, &[("sockets", 1)])),
        refused(0, unnamed)
    );
    assert_eq!(
        verdict(|library| {
            library.needs = Some(vec![NeedRecord {
                name: 1_000_000,
                version: 1,
            }]);
        }),
        refused(0, unnamed)
    );
    assert_eq!(
        verdict(|library| set(library, &[("can", 1), ("net", 0)])),
        refused(1, "version 0")
    );
    for needs in [
        |library: &mut Library| set(library, &[("net", 1), ("can", 1)]),
        |library: &mut Library| set(library, &[("net", 1), ("net", 2)]),
    ] {
        assert_eq!(verdict(needs), refused(1, "out of order or repeated"));
    }
}

/// §5.15 and §10.2, step 5: the table ends with its last record. Catches a count that leaves out `net`, the
/// second of two needs, which a device without sockets would then take.
#[test]
fn a_count_that_hides_a_need_is_refused() {
    let mut bytes = sample_with_library(|library| set(library, &[("can", 1), ("net", 2)]), None);
    let image = Image::parse(&bytes).expect("the image reads");
    let section = image.section(SectionId::Needs).expect("the table");
    let count = usize::try_from(section.offset).unwrap();
    assert_eq!(bytes[count..count + 4], [2, 0, 0, 0]);
    bytes[count] = 1;
    let image = Image::parse(&bytes).expect("the image reads");
    assert_eq!(
        image.check_tables(),
        Err(ImageError::Table(SectionId::Needs))
    );
}

/// §10.2, step 5: a device admits an image only when its runtime implements each system family that the
/// image needs, at that version or a later one, in the words of the specification. Catches a device that
/// would link library code against functions it does not have, and a device with the family that refuses
/// it all the same.
#[test]
fn a_device_refuses_an_image_that_needs_what_its_runtime_lacks() {
    let refusal = |bytes: &[u8], components| {
        admit(bytes, &device(components))
            .err()
            .expect("the image is refused")
    };
    let net = for_this_kernel(|library| set(library, &[("net", 1)]));
    let without = refusal(&net, &[Component::Engine, Component::Can]);
    assert!(matches!(without, Refusal::Need(_)), "{without}");
    assert_eq!(
        without.to_string(),
        "the program needs net, which this runtime does not implement"
    );
    let with_net = device(&[Component::Engine, Component::Net]);
    assert_eq!(admit(&net, &with_net).err(), None);
    let later = for_this_kernel(|library| set(library, &[("can", 1), ("net", 2)]));
    assert_eq!(
        refusal(&later, &Component::ALL).to_string(),
        "the program needs net version 2, this runtime implements version 1"
    );
}

/// §8.11 NX-33 and §10.2, step 6: a device refuses library code whose exchange and lifecycle, or whose
/// operation, needs more stack than the device has, with both numbers, and takes it on a stack of just
/// that size. Catches a bound that nobody compares, one of the two left out, and a stack that has to be
/// larger than the bound.
#[test]
fn a_device_refuses_library_code_that_needs_more_stack_than_it_has() {
    let with_stack = |task_stack| Device {
        task_stack,
        ..device(&Component::ALL)
    };
    let exchange = for_this_kernel(|library| {
        library.families[0].exchange_stack = 40_000;
        library.families[0].operation_stack = 30_000;
    });
    let operation = for_this_kernel(|library| {
        library.families[0].exchange_stack = 30_000;
        library.families[0].operation_stack = 50_000;
    });
    for (image, bound) in [(&exchange, 40_000), (&operation, 50_000)] {
        assert_eq!(admit(image, &with_stack(bound)).err(), None);
        assert_eq!(
            admit(image, &with_stack(bound - 1)).err(),
            Some(Refusal::LibraryStack {
                needs: bound,
                has: bound - 1
            })
        );
    }
    let refusal = admit(&exchange, &with_stack(39_999)).err();
    assert_eq!(
        refusal.expect("the image is refused").to_string(),
        "insufficient stack: the program's library code needs 40000 bytes, the task stack has 39999"
    );
}

/// §8.5, §8.11 NX-33 and §10.2, step 6: a chip and a WebAssembly host run the operations on the stack of
/// the program that a debugger holds, so there the program's bound and the largest operation bound fit
/// the stack together, and the calls that a recursion may make leave the operations their bytes. The
/// sample's bound is 512 bytes and its call level 40: with operations of 3,000 bytes the program takes
/// 3,512, and on a stack of 4,000 an activation makes (4,000 - 3,512) / 40 = 12 recursive calls. A
/// release image is never held and a computer's operations have a stack of their own: both run on 3,000
/// bytes, and a recursion makes (4,000 - 512) / 40 = 87 calls. Catches a held program whose library
/// overwrites the memory below the stack.
#[test]
fn a_held_program_and_its_librarys_operations_fit_the_stack_together() {
    let operations = |library: &mut Library| {
        library.families[0].exchange_stack = 100;
        library.families[0].operation_stack = 3_000;
    };
    let on = |target, task_stack| Device {
        target,
        task_stack,
        ..device(&Component::ALL)
    };
    for target in [Target::Rv32imac, Target::ThumbV8mMainHf, Target::Wasm] {
        let debug = for_a_device(operations, target, 0);
        let held = Image::parse(&debug).unwrap();
        assert_eq!(call_depth(&on(target, 4_000), &held), Ok(12));
        if target == Target::Wasm {
            // The sample's entry points are places in code, not the module's table: no host admits them.
            continue;
        }
        assert_eq!(admit(&debug, &on(target, 3_512)).err(), None);
        let refusal = admit(&debug, &on(target, 3_511))
            .err()
            .expect("the image is refused");
        assert_eq!(
            refusal.to_string(),
            "insufficient stack: the program and its library's operations, which run on while a \
             debugger holds it, need 3512 bytes together, the task stack has 3511"
        );
    }
    for (target, flags) in [(Target::Rv32imac, FLAG_RELEASE), (Target::X86_64, 0)] {
        let never_held = for_a_device(operations, target, flags);
        assert_eq!(admit(&never_held, &on(target, 3_000)).err(), None);
        let image = Image::parse(&never_held).unwrap();
        assert_eq!(call_depth(&on(target, 4_000), &image), Ok(87));
    }
}

/// §10.2, step 6, §8.11 NX-34 and §10.4: a device counts the library area beside the figure of `MEMFIG`, which
/// does not hold it. The sample's figure is 592 bytes; with instance records of 100,000 bytes its area is the shared
/// record of 16 and two of these, 200,016 bytes, the queue of 24 and the kernel's records of 80: 200,120 bytes,
/// together 200,712. Catches a device that admits a program for whose area it then has no memory.
#[test]
fn a_device_counts_the_library_area_in_the_programs_memory() {
    let image = for_this_kernel(|library| library.families[0].instance_bytes = 100_000);
    let with_memory = |program_memory| Device {
        program_memory,
        ..device(&Component::ALL)
    };
    assert_eq!(admit(&image, &with_memory(200_712)).err(), None);
    assert_eq!(
        admit(&image, &with_memory(200_711)).err(),
        Some(Refusal::Memory {
            needs: 200_712,
            has: 200_711
        })
    );
}
