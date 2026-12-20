//! Specification 44 §§5.2–5.3. Keep the existing format readable even if
//! the compiler and reader change together.

use super::*;

/// A format 6 container, independent of ImageWriter. Its fourteen required
/// sections are empty, so this exercises parsing only. Real programs go
/// through admission and execution in the native online change tests.
fn legacy_container(flags: u32) -> [u8; 384] {
    let mut bytes = [0; 384];
    bytes[..8].copy_from_slice(b"TRSTI001");
    bytes[12..16].copy_from_slice(&384u32.to_le_bytes());
    bytes[16..18].copy_from_slice(&6u16.to_le_bytes());
    // Interface 9 introduced the reference layout of §7.3 in format 6.
    bytes[18..20].copy_from_slice(&9u16.to_le_bytes());
    bytes[20..24].copy_from_slice(&3u32.to_le_bytes());
    bytes[112..116].copy_from_slice(&14u32.to_le_bytes());
    bytes[116..120].copy_from_slice(&128u32.to_le_bytes());
    bytes[120..124].copy_from_slice(&flags.to_le_bytes());
    // 128 + 14 × 16 = 352. The next 64-byte code boundary is 384.
    for (entry, id) in bytes[128..352]
        .as_chunks_mut::<16>()
        .0
        .iter_mut()
        .zip((1u32..=13).chain([15]))
    {
        entry[..4].copy_from_slice(&id.to_le_bytes());
        entry[8..12].copy_from_slice(&384u32.to_le_bytes());
    }
    let crc = crate::crc32::checksum(&bytes[12..352]);
    bytes[8..12].copy_from_slice(&crc.to_le_bytes());
    bytes
}

#[test]
fn legacy_profile_images_remain_readable() {
    // Release and wall clock bits are independent of conversion selection.
    for flags in 0..=7 {
        let bytes = legacy_container(flags);
        let image = Image::parse(&bytes).expect("a format 6 image");
        let expected = if flags < 4 {
            ConversionProfile::Iec
        } else {
            ConversionProfile::Codesys
        };
        assert_eq!(
            image.header().conversion_profile(),
            expected,
            "flags {flags}"
        );
    }
}
