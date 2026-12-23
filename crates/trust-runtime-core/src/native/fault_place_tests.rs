//! What the image's tables name for a fault of library code (specification 44 NX-32), on the sample
//! image of the image tests: `sockets` of `Comm`, whose one kind is `TcpClient`, with
//! `Weigher.Client` and with `Weigher.Logger`, a `LogClient` that extends `TcpClient`.

use alloc::vec;

use super::*;
use crate::native::image::{sample_with_library, Library, SectionId};
use crate::trace::replay::replayed_fault;
use crate::trace::{CycleFault, CycleFaultSite, ImageTables, LibraryTables};

/// NX-32: the report names the library, the family and the part, and for a fault that concerns an
/// instance its kind's type and its path. Catches the program's own derived type, `LogClient`, in
/// place of the library's block, an instance of another number, a place for a fault of the whole
/// family that names one of its blocks, and one that a family or an instance the image does not have
/// gets.
#[test]
fn a_library_fault_names_its_family_its_part_and_the_librarys_block() {
    let bytes = sample_with_library(|_| {}, None);
    let image = Image::parse(&bytes).unwrap();
    let place = |part, family, instance| {
        let raised = RaisedFault::Library {
            code: FaultCode::DivisionByZero as u32,
            part,
            family,
            instance,
        };
        fault_place(&image, fault_site(&image, raised, Generation(7)))
    };
    let named = |part, instance| {
        Some(FaultPlace::Library {
            library: "Comm",
            family: "sockets",
            part,
            instance,
        })
    };
    let [exchange, operation] = [LibraryPart::Exchange, LibraryPart::Operation];

    let logger = Some(("TcpClient", "Weigher.Logger"));
    assert_eq!(place(exchange, 0, Some(1)), named(exchange, logger));
    assert_eq!(place(operation, 0, None), named(operation, None));
    assert_eq!(place(exchange, 0, Some(2)), None);
    assert_eq!(place(exchange, 1, None), None);
    assert_eq!(place(exchange, 0x1_0000, None), None);
}

/// The sample with one block of each of two families: `Weigher.Client`, a `TcpClient`, of the first and
/// `Weigher.Logger`, whose kind is `LogClient`, of the second.
fn two_families(library: &mut Library) {
    let mut first = library.families[0];
    first.instances = 1;
    let second = FamilyRecord {
        first_kind: 1,
        first_instance: 1,
        ..first
    };
    library.families = vec![first, second];
    let kind = library.kinds[0];
    library.kinds.push(KindRecord {
        family: 1,
        type_index: kind.type_index + 1,
        ..kind
    });
    library.instances[1].family = 1;
}

/// NX-32 with NX-24: a fault names its kind and its instance by their numbers in their own family, so
/// those of the second family are counted from where its rows begin. Catches the first family's block
/// named for the second one's, and an instance that a family does not have named as the next family's.
#[test]
fn a_library_fault_counts_from_its_own_familys_first_rows() {
    let bytes = sample_with_library(two_families, None);
    let image = Image::parse(&bytes).unwrap();
    let instance = |family, number| {
        let family = image.table::<FamilyRecord>().unwrap().get(family).unwrap();
        library_instance(&image, &family, number)
    };

    assert_eq!(instance(0, 0), Some(("TcpClient", "Weigher.Client")));
    assert_eq!(instance(1, 0), Some(("LogClient", "Weigher.Logger")));
    assert_eq!(instance(0, 1), None);
}

/// Specification 48 RU-60: a trace keeps a fault's code and not its detail, so its text has no
/// number that nobody recorded, and code 0 is the watchdog's fault of an operation (NX-32).
/// Catches `array index 0 out of bounds [0..0]` and a misuse named as an invalid state.
#[test]
fn the_text_of_a_recorded_library_fault_invents_no_number() {
    for (code, text) in [
        (0, "watchdog timeout"),
        (FaultCode::DivisionByZero as u32, "division by zero"),
        (
            FaultCode::IndexOutOfBounds as u32,
            "array index out of bounds",
        ),
        (
            FaultCode::ModuleInternal as u32,
            "library code misused a function of the kernel",
        ),
    ] {
        assert_eq!(library_fault_text(code), text, "code {code}");
    }
}

/// Specification 48 RU-60: a build that numbers its library code as the recorded program did keeps the
/// recorded place in its own record of a replayed fault; a build with any other table keeps none, since
/// its numbers name something else. A statement's fault is the build's own to raise. Catches a fault that
/// the simulator puts into another instance than the device did.
#[test]
fn a_replayed_fault_has_its_place_in_a_build_with_the_recorded_tables() {
    let bytes = sample_with_library(two_families, None);
    let image = Image::parse(&bytes).unwrap();
    let section = |id| image.section_bytes(id).to_vec();
    let recorded = ImageTables {
        types: section(SectionId::Types),
        strings: section(SectionId::Strings),
        library: Some(LibraryTables {
            families: section(SectionId::Families),
            kinds: section(SectionId::Kinds),
            instances: section(SectionId::Instances),
        }),
        ..ImageTables::default()
    };
    let raised = |site, tables: &ImageTables| {
        let fault = CycleFault { code: 1, site };
        replayed_fault(&fault, tables, &image).map(|fault| fault.raised)
    };
    let part = LibraryPart::Operation;
    let site = |instance| CycleFaultSite::Library {
        part,
        family: 1,
        instance,
    };
    let place = |instance| RaisedFault::Library {
        code: 1,
        part,
        family: 1,
        instance,
    };

    assert_eq!(raised(site(0), &recorded), Some(place(Some(0))));
    assert_eq!(raised(site(u32::MAX), &recorded), Some(place(None)));
    let statement = CycleFaultSite::Scan {
        pou: 0,
        statement: 0,
    };
    assert_eq!(raised(statement, &recorded), None);

    type Tables = fn(&mut ImageTables) -> &mut [u8];
    let tables: [Tables; 5] = [
        |tables| &mut tables.types,
        |tables| &mut tables.strings,
        |tables| &mut tables.library.as_mut().unwrap().families,
        |tables| &mut tables.library.as_mut().unwrap().kinds,
        |tables| &mut tables.library.as_mut().unwrap().instances,
    ];
    for (number, table) in tables.into_iter().enumerate() {
        let mut other = recorded.clone();
        let bytes = table(&mut other);
        bytes[bytes.len() - 1] ^= 1;
        assert_eq!(
            raised(site(0), &other),
            Some(RaisedFault::None),
            "table {number}"
        );
    }
}

/// Specification 48 RU-60: the replay ends the cycle with the error that the runtime had: code 16 of
/// library code is a misuse (NX-32), with its own stable code and no invented number, and not the
/// invalid state that it is for the project's compiled code. Catches a simulator that reports another
/// fault than the device did.
#[test]
fn a_recorded_misuse_is_raised_again_as_a_misuse() {
    let error = recorded_library_fault(FaultCode::ModuleInternal as u32);

    assert_eq!(error, RuntimeError::LibraryMisuse(Misuse::default()));
    assert_eq!(error.stable_code().as_str(), "runtime_library_misuse");
    assert_eq!(
        error.to_string(),
        "library code misused a function of the kernel"
    );
    assert_eq!(recorded_library_fault(0), RuntimeError::WatchdogTimeout);
    assert_eq!(
        recorded_library_fault(FaultCode::DivisionByZero as u32),
        RuntimeError::DivisionByZero
    );
}
