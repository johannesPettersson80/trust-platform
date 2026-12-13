//! The guest's process-image copies (specification 44 §5.6.1).

use crate::guest::{publish, sample, Binding};
use crate::{FaultCode, AREA_INPUTS, AREA_MARKERS, AREA_OUTPUTS};

#[must_use]
fn bind(image: u8, byte: u32, variable: u32, width: u8, bit: u8, millis: bool) -> Binding {
    Binding {
        image,
        byte,
        variable,
        width,
        bit,
        millis,
    }
}

/// `sample` copies inputs and markers only; an output or an ignored marker would fill the wrong
/// places.
#[test]
fn sample_uses_inputs_and_markers_only() {
    let mut data = [0u8; 16];
    data[..3].copy_from_slice(&[0x05, 0x80, 0xAA]);
    let bindings = [
        bind(AREA_INPUTS, 0, 8, 0, 0, false),
        bind(AREA_MARKERS, 1, 9, 0, 7, false),
    ];
    sample(&mut data, &bindings).unwrap();
    assert_eq!(&data[8..10], &[1, 1]);
    assert_eq!(data[2], 0xAA);
    let outputs = [bind(AREA_OUTPUTS, 2, 10, 0, 0, false)];
    assert_eq!(sample(&mut data, &outputs), Err(FaultCode::ModuleInternal));
    assert_eq!(data[10], 0);
}

/// Publishing a bit sets or clears just that bit, leaving its neighbors.
#[test]
fn publish_preserves_neighboring_bits() {
    let mut data = [0u8; 16];
    data[1] = 0b1010_0001;
    data[8] = 1;
    let bindings = [bind(AREA_MARKERS, 1, 8, 0, 3, false)];
    publish(&mut data, &bindings).unwrap();
    assert_eq!(data[1], 0b1010_1001);
    data[8] = 0;
    publish(&mut data, &bindings).unwrap();
    assert_eq!(data[1], 0b1010_0001);
}

/// Each raw width copies its own 1, 2, 4 or 8 little-endian bytes both ways; a wrong width or a
/// reversed byte would differ.
#[test]
fn scalars_round_trip() {
    let mut data = [0u8; 32];
    data[..8].copy_from_slice(&[0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0]);
    let bindings = [
        bind(AREA_MARKERS, 0, 16, 1, 0, false),
        bind(AREA_MARKERS, 1, 18, 2, 0, false),
        bind(AREA_MARKERS, 3, 20, 4, 0, false),
        bind(AREA_MARKERS, 7, 24, 8, 0, false),
    ];
    sample(&mut data, &bindings).unwrap();
    assert_eq!(
        &data[16..32],
        &[
            0x12, 0x00, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00,
        ]
    );
    data[16] = 0xA1;
    data[18..20].copy_from_slice(&[0xB2, 0xC3]);
    data[20..24].copy_from_slice(&[0xD4, 0xD5, 0xD6, 0xD7]);
    data[24..32].copy_from_slice(&[0xE8, 0xE9, 0xEA, 0xEB, 0xEC, 0xED, 0xEE, 0xEF]);
    publish(&mut data, &bindings).unwrap();
    assert_eq!(
        &data[..15],
        &[
            0xA1, 0xB2, 0xC3, 0xD4, 0xD5, 0xD6, 0xD7, 0xE8, 0xE9, 0xEA, 0xEB, 0xEC, 0xED, 0xEE,
            0xEF,
        ]
    );
}

/// The time codec scales milliseconds to nanoseconds, truncates on publish and refuses a negative
/// duration.
#[test]
fn milliseconds_are_checked_and_truncated() {
    let mut data = [0u8; 24];
    data[..4].copy_from_slice(&[0x40, 0x42, 0x0F, 0x00]);
    let sampled = [bind(AREA_INPUTS, 0, 8, 4, 0, true)];
    sample(&mut data, &sampled).unwrap();
    assert_eq!(
        &data[8..16],
        &[0x00, 0x10, 0xA5, 0xD4, 0xE8, 0x00, 0x00, 0x00]
    );
    let published = [bind(AREA_OUTPUTS, 0, 8, 4, 0, true)];
    data[8..16].copy_from_slice(&[0x60, 0xE3, 0x16, 0x00, 0x00, 0x00, 0x00, 0x00]);
    publish(&mut data, &published).unwrap();
    assert_eq!(&data[..4], &[1, 0, 0, 0]);
    data[..4].copy_from_slice(&[0xAA; 4]);
    data[8..16].copy_from_slice(&[0xFF; 8]);
    assert_eq!(publish(&mut data, &published), Err(FaultCode::Overflow));
    assert_eq!(&data[..4], &[0xAA; 4]);
}

/// A malformed binding after a valid one never lets the valid copy run first.
#[test]
fn invalid_late_binding_never_changes_destinations() {
    let mut data = [0u8; 16];
    data[0] = 0x01;
    let sampled = [
        bind(AREA_INPUTS, 0, 8, 1, 0, false),
        bind(AREA_INPUTS, 1, 9, 3, 0, false),
    ];
    assert_eq!(sample(&mut data, &sampled), Err(FaultCode::ModuleInternal));
    assert_eq!(&data[8..10], &[0, 0]);
    data[8] = 0x5A;
    let before = data;
    let published = [
        bind(AREA_OUTPUTS, 0, 8, 1, 0, false),
        bind(AREA_OUTPUTS, 0, 0, 1, 0, false),
    ];
    assert_eq!(
        publish(&mut data, &published),
        Err(FaultCode::ModuleInternal)
    );
    assert_eq!(data, before);
}

/// The first copy would turn the second binding's valid time into a negative one by
/// overwriting its sign byte. Check the whole layout before publishing even one byte.
#[test]
fn an_image_must_not_cover_another_bindings_typed_source() {
    let mut data = [0u8; 24];
    data[8] = 0x80;
    let bindings = [
        bind(AREA_OUTPUTS, 23, 8, 1, 0, false),
        bind(AREA_OUTPUTS, 0, 16, 4, 0, true),
    ];
    let before = data;
    assert_eq!(
        publish(&mut data, &bindings),
        Err(FaultCode::ModuleInternal)
    );
    assert_eq!(data, before);
}

/// A late duration overflow never commits earlier outputs; exactly `u32::MAX` publishes.
#[test]
fn publication_overflow_does_not_commit_earlier_outputs() {
    let mut data = [0u8; 24];
    data[8] = 0x5A;
    let bindings = [
        bind(AREA_OUTPUTS, 0, 8, 1, 0, false),
        bind(AREA_OUTPUTS, 4, 16, 4, 0, true),
    ];
    data[16..24].copy_from_slice(&[0xFF; 8]);
    assert_eq!(publish(&mut data, &bindings), Err(FaultCode::Overflow));
    assert_eq!(data[0], 0);
    assert_eq!(&data[4..8], &[0, 0, 0, 0]);
    data[16..24].copy_from_slice(&[0x00, 0x00, 0x00, 0x00, 0x40, 0x42, 0x0F, 0x00]);
    assert_eq!(publish(&mut data, &bindings), Err(FaultCode::Overflow));
    assert_eq!(data[0], 0);
    assert_eq!(&data[4..8], &[0, 0, 0, 0]);
    data[16..24].copy_from_slice(&[0xC0, 0xBD, 0xF0, 0xFF, 0x3F, 0x42, 0x0F, 0x00]);
    publish(&mut data, &bindings).unwrap();
    assert_eq!(data[0], 0x5A);
    assert_eq!(&data[4..8], &[0xFF, 0xFF, 0xFF, 0xFF]);
}
