//! What the image's tables name for a fault of library code (specification 44 NX-32), on the sample
//! image of the image tests: `sockets` of `Comm`, whose one kind is `TcpClient`, with
//! `Weigher.Client` and with `Weigher.Logger`, a `LogClient` that extends `TcpClient`.

use super::*;
use crate::native::image::sample_with_library;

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
