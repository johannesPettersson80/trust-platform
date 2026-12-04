//! The work on an image upload's signature between scans (specification 44 §5.11): the SHA-512 of
//! the bytes its signature covers, a block at a time as the parts arrive, then, once the upload is
//! complete, the verification of its SLH-DSA signature, a step at a time.

use alloc::vec;
use alloc::vec::Vec;

use trust_runtime_core::crc32;
use trust_runtime_core::deployment::sha256;
use trust_runtime_core::native::image::{
    AreaRecord, CodeImage, EntryRecord, FileRecord, ImageWriter, IoBindRecord, MemoryFigure,
    RetainRecord, SectionId, StmtRecord, SymbolRecord, Target, TaskRecord, TypeRecord,
};
use trust_runtime_core::native::signature::{Prehash, ED25519PH_SLH_DSA, HYBRID_SIGN_BYTES};

use super::tests::{encoded, pattern};
use super::{Complete, TransferId, TransferSession, PART_BYTES};

/// An upload of a program image on a device that trusts keys keeps the SHA-512 of the bytes its
/// signature covers, every byte before `SIGN`, the image's last section, whose offset the section
/// table in the first part names (specification 44 §5.2, §5.11), which the loop builds between
/// scans a block of 128 bytes at a time: a 9,000-byte image with a `SIGN` of 100 bytes arrives in
/// parts at 0, 4,096 and 8,192, a repeat of the first part changes nothing, and the session owes the
/// hash from the last part until every one of the 8,900 signed bytes is hashed: 8,900 / 128 =
/// 69.53, so 70 steps, the last of 68 bytes, and one step more, the first of the verification
/// (specification 44 §5.11), which reads `SIGN` and finds no SLH-DSA signature: these images' header
/// CRC is not theirs, so they are no image. The hash is that of bytes 0 to 8,900 in one block. With
/// the hybrid's `SIGN` of 7,988 bytes, at 9,000 − 7,988 = 1,012, the signed bytes all come in the
/// first part: 1,012 / 128 = 7.9, so 8 steps, then once the upload is complete the step that reads
/// `SIGN`, and the hash is that of bytes 0 to 1,012. A device
/// that trusts no key hashes nothing, and an upload that does not start with the image's magic
/// `TRSTI001`, an image shorter than its header, and one whose table names no `SIGN` keep no hash.
/// Catches a hash that takes `SIGN` or a repeat in, which would refuse every signed online change; a
/// `SIGN` taken as 100 bytes whatever the table says, which would refuse every hybrid-signed online
/// change; a session that hashes on a device that checks no signature, which stalled the C6's scans
/// for 50 ms a part (S5 bench, 25 October 2026); and requests answered while the hash is owed.
#[test]
fn an_image_upload_keeps_the_hash_of_its_signed_bytes() {
    // The image's magic and a pattern, but for the header's section count (1) at 112 and the
    // section table's offset (128) at 116, and the table's one entry at 128: its section's number
    // (`SIGN`, 16), its flags, its offset and its length, the rest of the image.
    let table = |image: &mut Vec<u8>, number: u32, sign: u32| {
        for (at, word) in [(112, 1), (116, 128), (128, number), (132, 0), (136, sign)] {
            image[at..at + 4].copy_from_slice(&word.to_le_bytes());
        }
        image[140..144].copy_from_slice(&(9_000 - sign).to_le_bytes());
    };
    let mut image = b"TRSTI001".to_vec();
    image.extend(pattern(9_000 - 8));
    table(&mut image, 16, 8_900);
    let part = |bytes: &[u8]| (encoded(bytes), crc32::checksum(bytes));
    let upload =
        |session: &mut TransferSession, image: &[u8], steps: bool| -> (TransferId, usize) {
            let id = session
                .begin(9_000, sha256(image))
                .expect("a 9,000-byte upload opens");
            let mut hashed = 0;
            for (offset, end) in [(0, 4_096), (0, 4_096), (4_096, 8_192), (8_192, 9_000)] {
                let (text, crc) = part(&image[offset..end]);
                session
                    .part(id, offset as u64, &text, crc)
                    .expect("the part is taken");
                while steps && end < 9_000 && session.hash_step() {
                    hashed += 1;
                }
            }
            (id, hashed)
        };

    let mut session = TransferSession::new(1, 10_000, 1_000).with_prehash(true);
    let (id, before_last) = upload(&mut session, &image, true);
    // 8,192 bytes had arrived before the last part: 64 blocks.
    assert_eq!(before_last, 64);
    assert!(
        session.hash_owed(),
        "the last part's bytes are not hashed yet"
    );
    let mut steps = 0;
    while session.hash_step() {
        steps += 1;
    }
    // 8,900 − 8,192 = 708 bytes: 5 blocks of 128 and one of 68, then the step that reads `SIGN`.
    assert_eq!(steps, 7);
    assert!(!session.hash_owed());
    let mut expected = Prehash::new();
    expected.update(&image[..8_900]);
    assert!(expected.verify_step(&image), "the step that reads SIGN");
    assert_eq!(
        session.take_complete(id),
        Ok(Complete::Memory(image.clone(), Some(expected.clone())))
    );

    // A request that takes the upload before the loop hashed it gets the same hash.
    let (id, _) = upload(&mut session, &image, false);
    assert_eq!(
        session.take_complete(id),
        Ok(Complete::Memory(image.clone(), Some(expected)))
    );

    let mut hybrid = image.clone();
    table(&mut hybrid, 16, 1_012);
    let (id, steps) = upload(&mut session, &hybrid, true);
    assert_eq!(
        steps, 8,
        "the hybrid's signed bytes, hashed after the first part"
    );
    assert!(session.hash_owed(), "the step that reads SIGN is owed");
    assert!(session.hash_step());
    assert!(!session.hash_step());
    assert!(!session.hash_owed());
    let mut expected = Prehash::new();
    expected.update(&hybrid[..1_012]);
    assert!(expected.verify_step(&hybrid), "the step that reads SIGN");
    assert_eq!(
        session.take_complete(id),
        Ok(Complete::Memory(hybrid, Some(expected)))
    );

    // The table's one entry is the code's (1), not `SIGN`.
    let mut without_sign = image.clone();
    table(&mut without_sign, 1, 8_900);
    let (id, steps) = upload(&mut session, &without_sign, true);
    assert_eq!(steps, 0, "an image without SIGN hashes nothing");
    assert_eq!(
        session.take_complete(id),
        Ok(Complete::Memory(without_sign, None))
    );

    let mut keyless = TransferSession::new(1, 10_000, 1_000);
    let (id, steps) = upload(&mut keyless, &image, true);
    assert_eq!(steps, 0, "a device that trusts no key hashes nothing");
    assert!(!keyless.hash_owed());
    assert_eq!(keyless.take_complete(id), Ok(Complete::Memory(image, None)));

    let short = b"TRSTI001 short".to_vec();
    let id = session
        .begin(short.len() as u64, sha256(&short))
        .expect("a short upload opens");
    let (text, crc) = part(&short);
    session.part(id, 0, &text, crc).expect("the part is taken");
    assert!(!session.hash_owed());
    assert_eq!(session.take_complete(id), Ok(Complete::Memory(short, None)));
}

/// A program image of algorithm 3 whose keys and signatures are zeros: the sections an image must
/// hold, empty (specification 44 §5.3), then `SIGN` of 7,988 bytes, the hybrid's, last (§5.11).
fn hybrid_image() -> Vec<u8> {
    let mut writer = ImageWriter::new(
        Target::this_cpu().unwrap_or(Target::X86_64),
        u16::try_from(trust_plc_abi::INTERFACE_VERSION).expect("a 16-bit interface version"),
    );
    writer.module(CodeImage {
        code: vec![0; 64],
        rodata: Vec::new(),
        rodata_distance: 64,
    });
    writer.table::<EntryRecord>(&[], &[]);
    writer.table::<AreaRecord>(&[], &[]);
    writer.section(SectionId::Init, Vec::new());
    writer.table::<TaskRecord>(&[], &[]);
    writer.table::<IoBindRecord>(&[], &[]);
    writer.table::<SymbolRecord>(&[], &[]);
    writer.table::<TypeRecord>(&[], &[]);
    writer.table::<StmtRecord>(&[], &[]);
    writer.table::<RetainRecord>(&[], &[]);
    writer.table::<FileRecord>(&[], &[]);
    writer.section(SectionId::MemFig, MemoryFigure::default().bytes().to_vec());
    writer.section(SectionId::Strings, Vec::new());
    let mut sign = vec![0; HYBRID_SIGN_BYTES];
    sign[..4].copy_from_slice(&ED25519PH_SLH_DSA.to_le_bytes());
    writer.section(SectionId::Sign, sign);
    writer.finish().expect("the image builds")
}

/// Begins an upload of `image` on `session` and sends its parts, the last too when `last`; returns
/// its id.
fn upload(session: &mut TransferSession, image: &[u8], last: bool) -> TransferId {
    let id = session
        .begin(image.len() as u64, sha256(image))
        .expect("the upload opens");
    let parts = image.len().div_ceil(PART_BYTES);
    for (index, part) in image.chunks(PART_BYTES).enumerate() {
        if index + 1 < parts || last {
            session
                .part(
                    id,
                    (index * PART_BYTES) as u64,
                    &encoded(part),
                    crc32::checksum(part),
                )
                .expect("the part is taken");
        }
    }
    id
}

/// An image upload of algorithm 3 has its SLH-DSA signature verified between scans once the upload
/// is complete and its signed bytes are hashed (specification 44 §5.11): its signed bytes, those
/// before `SIGN`, all come in the first part and are hashed then, a block of 128 bytes a step; no
/// step verifies before the last part arrives; then the session owes a step that reads `SIGN` and
/// 267 that verify, worked out from FIPS 205's parameters (14 FORS trees, the FORS key, and 7
/// layers of 35 WOTS+ chains and a tree root), so the loop holds the requests back until the last.
/// The upload is taken with the hash and the verdict, here that the signature of zeros does not
/// verify, which the online change's check then takes instead of verifying at the boundary; a
/// request that takes the upload before the loop verified it gets the same. Catches a verification
/// left to the check at the boundary, which would stall the scan for its 2,200 compressions of
/// SHA-256; one begun before the upload is complete; and requests answered before it ends.
#[test]
fn an_image_uploads_slh_dsa_signature_is_verified_in_steps_before_it_is_taken() {
    let image = hybrid_image();
    let signed = image.len() - HYBRID_SIGN_BYTES;
    assert!(
        signed < PART_BYTES && image.len() > 2 * PART_BYTES,
        "{}",
        image.len()
    );
    let mut expected = Prehash::new();
    expected.update(&image[..signed]);
    while expected.verify_step(&image) {}

    let mut session = TransferSession::new(1, 20_000, 1_000).with_prehash(true);
    let id = upload(&mut session, &image, false);
    let mut hashed = 0;
    while session.hash_step() {
        hashed += 1;
    }
    assert_eq!(
        hashed,
        signed.div_ceil(128),
        "the signed bytes' blocks, and no verification"
    );
    assert!(!session.hash_work() && !session.hash_owed());
    let last = image.len() / PART_BYTES * PART_BYTES;
    session
        .part(
            id,
            last as u64,
            &encoded(&image[last..]),
            crc32::checksum(&image[last..]),
        )
        .expect("the last part is taken");
    let mut steps = 0;
    while session.hash_owed() {
        assert!(session.hash_step(), "a step while the work is owed");
        steps += 1;
        assert!(steps <= 268, "more than 268 steps");
    }
    assert_eq!(steps, 268, "the step that reads SIGN, then 267");
    assert!(!session.hash_step() && !session.hash_work());
    assert_eq!(
        session.take_complete(id),
        Ok(Complete::Memory(image.clone(), Some(expected.clone())))
    );

    let id = upload(&mut session, &image, true);
    assert_eq!(
        session.take_complete(id),
        Ok(Complete::Memory(image, Some(expected))),
        "taken before the loop verified it"
    );
}
