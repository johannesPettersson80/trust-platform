//! A device's check of an image's signature (specification 44 §5.11, §10.2 step 4).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use ed25519_dalek::{Signer as _, SigningKey};
use sha2::Sha512;

use super::*;
use crate::native::image::{Image, SectionId, Target};
use crate::native::program::tests::{output_bit, writer_with};

/// The test image of the program tests with a `SIGN` section of `bytes` zeros.
fn with_sign(bytes: usize) -> Vec<u8> {
    let mut writer = writer_with(0, 100, 50, Target::X86_64, output_bit(), 0, 0);
    writer.section(SectionId::Sign, vec![0; bytes]);
    writer.finish().expect("the image writes")
}

/// The test image with `SIGN` reserved, unsigned.
fn reserved() -> Vec<u8> {
    with_sign(SIGN_BYTES)
}

/// Where `SIGN` starts in `bytes`: the end of the bytes a signature covers.
fn sign_start(bytes: &[u8]) -> usize {
    Image::parse(bytes)
        .expect("the image parses")
        .section(SectionId::Sign)
        .expect("a SIGN section")
        .offset as usize
}

/// `bytes` with `SIGN` holding `algorithm`, the public key of `key` and `signature`.
fn with_claim(
    mut bytes: Vec<u8>,
    algorithm: u32,
    key: &SigningKey,
    signature: [u8; 64],
) -> Vec<u8> {
    let start = sign_start(&bytes);
    bytes[start..start + 4].copy_from_slice(&algorithm.to_le_bytes());
    bytes[start + 4..start + 36].copy_from_slice(key.verifying_key().as_bytes());
    bytes[start + 36..start + SIGN_BYTES].copy_from_slice(&signature);
    bytes
}

/// `bytes` signed by the key of `seed` with `context`: Ed25519ph over the SHA-512 of every byte
/// before `SIGN`; with the key, trusted alone.
fn signed_with(bytes: Vec<u8>, seed: u8, context: &[u8]) -> (Vec<u8>, TrustedKey) {
    let key = SigningKey::from_bytes(&[seed; 32]);
    let start = sign_start(&bytes);
    let signature = key
        .sign_prehashed(Sha512::new_with_prefix(&bytes[..start]), Some(context))
        .expect("the context fits");
    (
        with_claim(bytes, ED25519PH, &key, signature.to_bytes()),
        public(seed),
    )
}

/// `bytes` signed by the key of `seed`, as a tool that deploys signs (specification 44 §5.11).
fn signed(bytes: Vec<u8>, seed: u8) -> (Vec<u8>, TrustedKey) {
    signed_with(bytes, seed, CONTEXT)
}

/// The public key of the key of `seed`, trusted alone.
fn public(seed: u8) -> TrustedKey {
    TrustedKey::Signer {
        ed25519: SigningKey::from_bytes(&[seed; 32])
            .verifying_key()
            .to_bytes(),
        slh_dsa: None,
    }
}

fn check_bytes(bytes: &[u8], trusted: &[TrustedKey]) -> Result<(), SignatureError> {
    check(&Image::parse(bytes).expect("the image parses"), trusted)
}

/// Specification 44 §5.11: a device that trusts no key admits an image without `SIGN`, one whose
/// `SIGN` is reserved and unsigned, and one signed by any key; a device that trusts a key admits
/// only an image that key signed, and refuses an unsigned one and one another key signed. Catches a
/// device with a list that admits an unsigned image or a stranger's, and one without a list that
/// refuses an unsigned image, which development needs.
#[test]
fn a_device_admits_what_its_trusted_keys_allow() {
    let without = crate::native::program::tests::image(0, 100, 50, Target::X86_64);
    assert_eq!(check_bytes(&without, &[]), Ok(()));
    assert_eq!(check_bytes(&reserved(), &[]), Ok(()));
    let (image, key) = signed(reserved(), 7);
    assert_eq!(check_bytes(&image, &[]), Ok(()));
    assert_eq!(check_bytes(&image, &[key]), Ok(()));
    assert_eq!(check_bytes(&image, &[public(8), key]), Ok(()));
    assert_eq!(
        check_bytes(&image, &[public(8)]),
        Err(SignatureError::Untrusted)
    );
    assert_eq!(
        check_bytes(&reserved(), &[key]),
        Err(SignatureError::Untrusted)
    );
    assert_eq!(
        check_bytes(&without, &[key]),
        Err(SignatureError::Untrusted)
    );
}

/// Specification 44 §5.11: a byte changed after signing, here one of the module's code, which the
/// header's CRC does not cover, fails the signature on a device that trusts the signer; a device
/// that trusts another key refuses the signer before it verifies; a device that trusts no key
/// checks no signature, so it admits the image, as it would admit the same image re-signed or
/// unsigned. A `SIGN` of another length, or naming an algorithm other than 0 or 2, is malformed on
/// every device. Catches a signature that covers less than every byte before `SIGN`, an unknown
/// algorithm taken as unsigned, and a device without a list that spends a signature check (0.85 s
/// for a 90 KB image on the ESP32-C6) that proves nothing the record's hash does not.
#[test]
fn a_changed_byte_or_a_malformed_section_is_refused() {
    let (mut image, key) = signed(reserved(), 7);
    let code = Image::parse(&image)
        .expect("the image parses")
        .section(SectionId::Code)
        .expect("CODE")
        .offset as usize;
    image[code] ^= 0x01;
    assert_eq!(check_bytes(&image, &[key]), Err(SignatureError::Invalid));
    assert_eq!(
        check_bytes(&image, &[public(8)]),
        Err(SignatureError::Untrusted)
    );
    assert_eq!(check_bytes(&image, &[]), Ok(()));

    let mut unknown = reserved();
    let start = Image::parse(&unknown)
        .expect("the image parses")
        .section(SectionId::Sign)
        .expect("SIGN")
        .offset as usize;
    unknown[start] = 7;
    assert_eq!(check_bytes(&unknown, &[]), Err(SignatureError::Malformed));
    assert_eq!(
        check_bytes(&unknown, &[key]),
        Err(SignatureError::Malformed)
    );
    assert_eq!(
        check_bytes(&with_sign(SIGN_BYTES - 1), &[]),
        Err(SignatureError::Malformed)
    );
}

/// RFC 8032 §7.3, the Ed25519ph test "abc": its secret key gives its public key, and signs the
/// SHA-512 of `abc` with the empty context to its signature, byte for byte (computed again from the
/// RFC's definitions in Python before it was pinned here). The kernel's check uses this primitive with
/// the context `truST program image` (19 bytes), so an image signed with the empty context, or
/// signed in the pure Ed25519 of 0.20 under algorithm 1, is refused. Catches a check that verifies
/// another scheme than RFC 8032's Ed25519ph, a context left out, and the old algorithm still taken.
#[test]
fn the_signature_is_rfc_8032_ed25519ph_with_the_image_context() {
    let decode = |text: &str| -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
            .collect()
    };
    let secret: [u8; 32] =
        decode("833fe62409237b9d62ec77587520911e9a759cec1d19755b7da901b96dca3d42")
            .try_into()
            .expect("32 bytes");
    let key = SigningKey::from_bytes(&secret);
    assert_eq!(
        key.verifying_key().to_bytes().to_vec(),
        decode("ec172b93ad5e563bf4932c70e1245034c35467ef2efd4d64ebf819683467e2bf")
    );
    let signature = key
        .sign_prehashed(Sha512::new_with_prefix(b"abc"), None)
        .expect("signs");
    assert_eq!(
        signature.to_bytes().to_vec(),
        decode(concat!(
            "98a70222f0b8121aa9d30f813d683f809e462b469c7ff87639499bb94e6dae41",
            "31f85042463c2a355a2003d062adf5aaa10b8c61e636062aaad11c2a26083406"
        ))
    );
    assert_eq!(CONTEXT, b"truST program image");
    assert_eq!(CONTEXT.len(), 19);

    let (empty_context, key_7) = signed_with(reserved(), 7, b"");
    assert_eq!(
        check_bytes(&empty_context, &[key_7]),
        Err(SignatureError::Invalid)
    );
    let pure_key = SigningKey::from_bytes(&[7; 32]);
    let bytes = reserved();
    let pure = pure_key.sign(&bytes[..sign_start(&bytes)]).to_bytes();
    let pure_image = with_claim(bytes, 1, &pure_key, pure);
    assert_eq!(
        check_bytes(&pure_image, &[key_7]),
        Err(SignatureError::Malformed)
    );
    let (image, _) = signed(reserved(), 7);
    assert_eq!(check_bytes(&image, &[key_7]), Ok(()));
}

/// A prehash that a device builds part by part, here from three uneven parts of the bytes before
/// `SIGN`, admits the image as hashing the whole does; a prehash that misses the last byte, or that
/// hashed one byte changed, fails the signature; a device that trusts no key admits the image
/// whatever the prehash. Catches a check that ignores the prehash it is given (it would spend the
/// hashing again), and one that takes a prehash of other bytes.
#[test]
fn a_prehash_built_part_by_part_admits_as_hashing_the_whole_does() {
    let (image, key) = signed(reserved(), 7);
    let start = sign_start(&image);
    let parsed = Image::parse(&image).expect("the image parses");
    let mut parts = Prehash::new();
    parts.update(&image[..1]);
    parts.update(&image[1..start / 2]);
    parts.update(&image[start / 2..start]);
    assert_eq!(check_prehashed(&parsed, &[key], parts), Ok(()));

    let mut short = Prehash::new();
    short.update(&image[..start - 1]);
    assert_eq!(
        check_prehashed(&parsed, &[key], short.clone()),
        Err(SignatureError::Invalid)
    );
    let mut changed = image[..start].to_vec();
    changed[start / 2] ^= 0x01;
    let mut other = Prehash::new();
    other.update(&changed);
    assert_eq!(
        check_prehashed(&parsed, &[key], other),
        Err(SignatureError::Invalid)
    );
    assert_eq!(check_prehashed(&parsed, &[], short), Ok(()));
}

/// Specification 44 §5.11: a device whose list holds an entry it cannot read, such as a later
/// firmware's key form, admits no image: neither one that a key it reads signed, with algorithm 2
/// or 3, nor an unsigned one, one without `SIGN` or one whose `SIGN` is malformed, with a prehash
/// or without, and the refusal names the entry. Catches a device that skips the entry and admits by
/// the keys it reads, or with none checks no signature, and a refusal for another reason, which
/// would hide why every program is refused.
#[test]
fn a_device_that_cannot_read_an_entry_of_its_list_admits_no_image() {
    const WHY: &str = "signing.trusted_keys: '0a' is not 64 or 128 hexadecimal digits";
    let unreadable = TrustedKey::Unreadable(WHY);
    let (image, key) = signed(reserved(), 7);
    let (both, pair) = hybrid();
    let without = crate::native::program::tests::image(0, 100, 50, Target::X86_64);
    let mut malformed = image.clone();
    let start = sign_start(&malformed);
    malformed[start] = 9;
    let refused = Err(SignatureError::Unreadable(WHY));
    for (bytes, trusted) in [
        (&image, [key, unreadable]),
        (&image, [unreadable, key]),
        (&both, [pair, unreadable]),
        (&reserved(), [unreadable, unreadable]),
        (&without, [key, unreadable]),
        (&malformed, [key, unreadable]),
    ] {
        assert_eq!(check_bytes(bytes, &trusted), refused);
    }
    let parsed = Image::parse(&image).expect("the image parses");
    let mut prehash = Prehash::new();
    prehash.update(&image[..sign_start(&image)]);
    assert_eq!(check_prehashed(&parsed, &[key], prehash.clone()), Ok(()));
    assert_eq!(
        check_prehashed(&parsed, &[key, unreadable], prehash),
        refused
    );
    assert_eq!(
        crate::native::program::Refusal::Signature(SignatureError::Unreadable(WHY)).to_string(),
        format!("the device admits no program, since it cannot read its trusted keys: {WHY}")
    );
}

/// The DER encoding of SHA-512's object identifier, 2.16.840.1.101.3.4.2.3 (RFC 5754 §2.4, FIPS
/// 205 Algorithm 25), written here from the standards, not taken from the code under test.
const SHA512_OID: [u8; 11] = [
    0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03,
];

/// The test image signed with algorithm 3 by the Ed25519 key of seed 7 and an SLH-DSA-SHA2-128s
/// key, as specification 44 §5.11 defines it: both sign the SHA-512 of every byte before `SIGN`,
/// Ed25519ph with the context `truST program image`, and SLH-DSA as FIPS 205's HashSLH-DSA with
/// SHA-512, its message M′ = 1, the context's length, the context, SHA-512's identifier and the
/// hash (Algorithm 23), signed by slh-dsa 0.2.0's internal signing in its deterministic form; with
/// the signer's pair of keys, trusted together. Signed once in a process, as SLH-DSA-SHA2-128s
/// signs slowly.
fn hybrid() -> (Vec<u8>, TrustedKey) {
    static HYBRID: std::sync::OnceLock<(Vec<u8>, TrustedKey)> = std::sync::OnceLock::new();
    HYBRID
        .get_or_init(|| {
            use ::slh_dsa::signature::Keypair as _;
            let mut bytes = with_sign(HYBRID_SIGN_BYTES);
            let start = sign_start(&bytes);
            let ed25519 = SigningKey::from_bytes(&[7; 32]);
            let ed25519_signature = ed25519
                .sign_prehashed(Sha512::new_with_prefix(&bytes[..start]), Some(CONTEXT))
                .expect("the context fits")
                .to_bytes();
            let slh_dsa = ::slh_dsa::SigningKey::<::slh_dsa::Sha2_128s>::slh_keygen_internal(
                &[1; 16], &[2; 16], &[3; 16],
            );
            let digest: [u8; 64] = Sha512::new_with_prefix(&bytes[..start]).finalize().into();
            let context_length = [1, u8::try_from(CONTEXT.len()).expect("a short context")];
            let slh_dsa_signature = slh_dsa
                .slh_sign_internal(&[&context_length, CONTEXT, &SHA512_OID, &digest], None)
                .to_bytes();
            let slh_dsa_key: [u8; 32] = slh_dsa
                .verifying_key()
                .to_bytes()
                .as_slice()
                .try_into()
                .expect("32 bytes");
            let sign = &mut bytes[start..];
            sign[..4].copy_from_slice(&ED25519PH_SLH_DSA.to_le_bytes());
            sign[4..36].copy_from_slice(ed25519.verifying_key().as_bytes());
            sign[36..68].copy_from_slice(&slh_dsa_key);
            sign[68..132].copy_from_slice(&ed25519_signature);
            sign[132..].copy_from_slice(&slh_dsa_signature);
            let pair = TrustedKey::Signer {
                ed25519: ed25519.verifying_key().to_bytes(),
                slh_dsa: Some(slh_dsa_key),
            };
            (bytes, pair)
        })
        .clone()
}

/// The Ed25519 key alone of a signer's pair of keys.
fn ed25519_alone(pair: TrustedKey) -> TrustedKey {
    match pair {
        TrustedKey::Signer { ed25519, .. } => TrustedKey::Signer {
            ed25519,
            slh_dsa: None,
        },
        TrustedKey::Unreadable(_) => pair,
    }
}

/// Where the SLH-DSA key, the Ed25519ph signature and the SLH-DSA signature start in an image's
/// `SIGN` of algorithm 3 (specification 44 §5.11): after the algorithm (4) and the Ed25519 key (32),
/// then after the SLH-DSA key (32), then after the Ed25519ph signature (64).
const SLH_DSA_KEY_AT: usize = 36;
const ED25519_SIGNATURE_AT: usize = 68;
const SLH_DSA_SIGNATURE_AT: usize = 132;

/// Specification 44 §5.11: an image of algorithm 3 is admitted by a device that trusts its signer's
/// pair of keys, by one that trusts the signer's Ed25519 key alone, the transition, and by one that
/// trusts no key, and refused by one that trusts another signer; also when its prehash is built part
/// by part, as an upload's is. A device that trusts the pair refuses the same signer's image of
/// algorithm 2, which Ed25519ph alone signs, and an image of algorithm 3 that names another SLH-DSA
/// key, before it verifies; a device that trusts the Ed25519 key alone admits the image of
/// algorithm 2. Catches a pair that admits Ed25519ph alone, which a quantum computer could forge,
/// an Ed25519 key that refuses its signer's hybrid images, which would stop the transition, and a
/// device that does not judge the SLH-DSA key.
#[test]
fn a_hybrid_image_is_admitted_as_its_keys_are_trusted() {
    let (image, pair) = hybrid();
    let alone = ed25519_alone(pair);
    assert_eq!(check_bytes(&image, &[pair]), Ok(()), "the pair");
    assert_eq!(
        check_bytes(&image, &[alone]),
        Ok(()),
        "the Ed25519 key alone"
    );
    assert_eq!(check_bytes(&image, &[]), Ok(()), "no key");
    assert_eq!(
        check_bytes(&image, &[public(8)]),
        Err(SignatureError::Untrusted),
        "another signer"
    );
    let start = sign_start(&image);
    let parsed = Image::parse(&image).expect("the image parses");
    let mut parts = Prehash::new();
    parts.update(&image[..start / 3]);
    parts.update(&image[start / 3..start]);
    assert_eq!(
        check_prehashed(&parsed, &[pair], parts),
        Ok(()),
        "prehashed"
    );

    let (classic, _) = signed(reserved(), 7);
    assert_eq!(
        check_bytes(&classic, &[pair]),
        Err(SignatureError::Untrusted),
        "algorithm 2 on a device that trusts the pair"
    );
    assert_eq!(
        check_bytes(&classic, &[alone]),
        Ok(()),
        "algorithm 2, the key alone"
    );

    let mut other_key = image.clone();
    other_key[start + SLH_DSA_KEY_AT] ^= 0x01;
    assert_eq!(
        check_bytes(&other_key, &[pair]),
        Err(SignatureError::Untrusted),
        "another SLH-DSA key, the pair trusted"
    );
    assert_eq!(
        check_bytes(&other_key, &[alone]),
        Err(SignatureError::Invalid),
        "another SLH-DSA key, the Ed25519 key alone trusted: its signature does not verify"
    );
}

/// Specification 44 §5.11: an image of algorithm 3 is signed only when both its signatures verify,
/// so one bit changed in its SLH-DSA signature, in its Ed25519ph signature or in its code fails it on
/// a device that trusts the pair and on one that trusts the Ed25519 key alone. A `SIGN` whose length
/// is not its algorithm's, 7,988 bytes for algorithm 3, 100 for algorithm 2 and either for algorithm
/// 0, is malformed on every device; an unsigned `SIGN` of 7,988 bytes, which a build reserves for a
/// key with both halves, is unsigned. Catches a check that verifies one signature of the two, which
/// a forger who breaks either algorithm would pass, a length taken from another algorithm, and an
/// unsigned image refused for the room its build left for the signature.
#[test]
fn both_signatures_of_a_hybrid_image_must_verify() {
    let (image, pair) = hybrid();
    let alone = ed25519_alone(pair);
    let start = sign_start(&image);
    let code = Image::parse(&image)
        .expect("the image parses")
        .section(SectionId::Code)
        .expect("CODE")
        .offset as usize;
    let mut accepted = Vec::new();
    for (what, at) in [
        ("the SLH-DSA signature", start + SLH_DSA_SIGNATURE_AT + 100),
        ("the Ed25519ph signature", start + ED25519_SIGNATURE_AT + 10),
        ("the code", code),
    ] {
        let mut changed = image.clone();
        changed[at] ^= 0x01;
        for (trust, key) in [("the pair", pair), ("the key alone", alone)] {
            let checked = check_bytes(&changed, &[key]);
            if checked != Err(SignatureError::Invalid) {
                accepted.push(format!("{what} changed, {trust} trusted: {checked:?}"));
            }
        }
    }
    assert!(accepted.is_empty(), "not refused as invalid: {accepted:#?}");

    let mut short = with_sign(SIGN_BYTES);
    let short_start = sign_start(&short);
    short[short_start..short_start + 4].copy_from_slice(&ED25519PH_SLH_DSA.to_le_bytes());
    assert_eq!(
        check_bytes(&short, &[]),
        Err(SignatureError::Malformed),
        "3 in 100 bytes"
    );
    let mut long = with_sign(HYBRID_SIGN_BYTES);
    let long_start = sign_start(&long);
    assert_eq!(check_bytes(&long, &[]), Ok(()), "0 in 7,988 bytes, no key");
    assert_eq!(
        check_bytes(&long, &[pair]),
        Err(SignatureError::Untrusted),
        "0 in 7,988 bytes, a key"
    );
    long[long_start..long_start + 4].copy_from_slice(&ED25519PH.to_le_bytes());
    assert_eq!(
        check_bytes(&long, &[]),
        Err(SignatureError::Malformed),
        "2 in 7,988 bytes"
    );
}

/// Specification 44 §5.11: a device verifies an image's SLH-DSA signature between scans in steps,
/// one that reads `SIGN` and 267 that verify, worked out from FIPS 205's parameters: 14 FORS trees,
/// the FORS key, and for each of 7 layers 35 WOTS+ chains and the tree's root; the image's check
/// then admits it. An image of algorithm 2 takes the step that reads `SIGN` alone, and its check
/// verifies its Ed25519ph signature. Catches a verification that is not stepped, which would hold
/// the loop for all of its 2,200 compressions of SHA-256, and steps that never end.
#[test]
fn a_device_verifies_an_images_slh_dsa_signature_in_steps() {
    let (image, pair) = hybrid();
    let start = sign_start(&image);
    let mut prehash = Prehash::new();
    prehash.update(&image[..start]);
    let mut steps = 0;
    while prehash.verify_step(&image) {
        steps += 1;
        assert!(steps <= 268, "more than 268 steps");
    }
    assert_eq!(steps, 268, "the step that reads SIGN, then 267");
    assert!(!prehash.verify_step(&image), "done");
    let parsed = Image::parse(&image).expect("the image parses");
    assert_eq!(check_prehashed(&parsed, &[pair], prehash), Ok(()));

    let (classic, key) = signed(reserved(), 7);
    let start = sign_start(&classic);
    let mut prehash = Prehash::new();
    prehash.update(&classic[..start]);
    assert!(prehash.verify_step(&classic), "the step that reads SIGN");
    assert!(!prehash.verify_step(&classic), "and no other");
    let parsed = Image::parse(&classic).expect("the image parses");
    assert_eq!(check_prehashed(&parsed, &[key], prehash), Ok(()));
}

/// Specification 44 §5.11: the check takes the verdict that the device reached between scans and
/// does not verify the SLH-DSA signature again, but only a verdict on the image's own SLH-DSA key
/// and the same hash. A verdict that the signature did not verify, reached over a copy whose
/// signature had one bit changed, refuses the image with its valid signature; a verdict that the
/// signature verified does not admit an image that names another SLH-DSA key, though the device
/// trusts that key with the same Ed25519 key; and a verdict reached over part of the signed bytes is
/// not taken once the prehash holds them all. Catches a check that verifies again, which would stall
/// the scan at an online change's boundary for the whole verification; a verdict taken for a key
/// that never signed the image, which would admit a forgery; and one taken for other bytes.
#[test]
fn the_check_takes_the_devices_verdict_on_the_same_key_and_hash_alone() {
    let (image, pair) = hybrid();
    let start = sign_start(&image);
    let verified_over = |bytes: &[u8]| {
        let mut prehash = Prehash::new();
        prehash.update(&bytes[..start]);
        while prehash.verify_step(bytes) {}
        prehash
    };
    let parsed = Image::parse(&image).expect("the image parses");

    let mut changed = image.clone();
    changed[start + SLH_DSA_SIGNATURE_AT + 100] ^= 0x01;
    assert_eq!(
        check_prehashed(&parsed, &[pair], verified_over(&changed)),
        Err(SignatureError::Invalid),
        "the verdict on the changed copy"
    );

    let mut other_key = image.clone();
    other_key[start + SLH_DSA_KEY_AT] ^= 0x01;
    let TrustedKey::Signer { ed25519, .. } = pair else {
        panic!("a signer's pair of keys");
    };
    let other_pair = TrustedKey::Signer {
        ed25519,
        slh_dsa: Some(
            other_key[start + SLH_DSA_KEY_AT..start + ED25519_SIGNATURE_AT]
                .try_into()
                .expect("32 bytes"),
        ),
    };
    assert_eq!(
        check_prehashed(
            &Image::parse(&other_key).expect("the image parses"),
            &[other_pair],
            verified_over(&image),
        ),
        Err(SignatureError::Invalid),
        "the verdict on the signer's key, for an image that names another"
    );

    let mut prehash = Prehash::new();
    prehash.update(&image[..start / 2]);
    while prehash.verify_step(&image) {}
    prehash.update(&image[start / 2..start]);
    assert_eq!(
        check_prehashed(&parsed, &[pair], prehash),
        Ok(()),
        "a verdict on part of the signed bytes"
    );
}

/// Specification 44 §5.11: a trusted key is written as 64 hexadecimal digits, an Ed25519 public key,
/// or 128, an Ed25519 public key and the same signer's SLH-DSA-SHA2-128s public key, in either
/// case; any other length or a character that is not a hexadecimal digit is no key. Catches a key
/// split at the wrong place, a pair taken for one key, and a text of another length taken.
#[test]
fn a_trusted_key_is_64_or_128_hexadecimal_digits() {
    let ed25519 = "00".repeat(31) + "fF";
    let slh_dsa = "1".repeat(64);
    let mut ed25519_bytes = [0u8; 32];
    ed25519_bytes[31] = 0xff;
    assert_eq!(
        TrustedKey::parse(&ed25519),
        Some(TrustedKey::Signer {
            ed25519: ed25519_bytes,
            slh_dsa: None
        })
    );
    assert_eq!(
        TrustedKey::parse(&(ed25519.clone() + &slh_dsa)),
        Some(TrustedKey::Signer {
            ed25519: ed25519_bytes,
            slh_dsa: Some([0x11; 32])
        })
    );
    for text in [
        String::new(),
        "0".repeat(63),
        "0".repeat(65),
        "0".repeat(127),
        "0".repeat(129),
        "0".repeat(63) + "g",
        "0".repeat(127) + " ",
        "+".repeat(64),
    ] {
        assert_eq!(TrustedKey::parse(&text), None, "{text:?}");
    }
}

/// Specification 44 §5.2, §5.3 and §5.11: where the signed bytes end is read from the start of an
/// image, as a device that receives it in parts learns it from the first part: the offset of `SIGN`
/// that the section table names, for a `SIGN` of 100 bytes and for the hybrid's 7,988, from a prefix
/// that ends with `SIGN`'s entry's offset; nothing from a prefix one byte shorter, from an image
/// without `SIGN`, or from bytes without the image's magic. Catches an end taken from the image's
/// length less 100, which a hybrid image would break, and a table read past the bytes that arrived.
#[test]
fn the_signed_bytes_end_where_the_section_table_places_sign() {
    for sign in [SIGN_BYTES, HYBRID_SIGN_BYTES] {
        let bytes = with_sign(sign);
        let word = |at: usize| {
            usize::try_from(u32::from_le_bytes(
                bytes[at..at + 4].try_into().expect("4 bytes"),
            ))
            .expect("a word")
        };
        // The header's section count at 112 and the table's offset at 116; entries of 16 bytes,
        // the section's number first and its offset at 8.
        let entry = (0..word(112))
            .map(|index| word(116) + index * 16)
            .find(|at| word(*at) == 16)
            .expect("SIGN's entry");
        assert_eq!(sign_start(&bytes) + sign, bytes.len(), "SIGN is last");
        assert_eq!(
            signed_end(&bytes[..entry + 12]),
            Some(sign_start(&bytes)),
            "a SIGN of {sign} bytes"
        );
        assert_eq!(signed_end(&bytes[..entry + 11]), None, "{sign}, cut");
    }
    let without = crate::native::program::tests::image(0, 100, 50, Target::X86_64);
    assert_eq!(signed_end(&without), None, "no SIGN");
    let mut other = with_sign(SIGN_BYTES);
    other[0] ^= 0x01;
    assert_eq!(signed_end(&other), None, "another magic");
}

/// Specification 44 §5.11: a tool that signs with an algorithm of another length first makes `SIGN`
/// that long, at the end of the image, with the image's length, `SIGN`'s entry and the CRC to
/// match: lengthening the build's 100 bytes gives, byte for byte, the image the writer writes with a
/// `SIGN` of 7,988 zeros, and shortening it again gives the build's image back; a signed `SIGN` of
/// the same length becomes zeros, unsigned. An image without `SIGN`, one with a byte after it, and a
/// length the header cannot say are refused, the image left as it was. Catches a header length or
/// table entry not set, a CRC not computed again, which every device refuses, a signature left in
/// place, and a `SIGN` moved or grown in the middle of the image.
#[test]
fn a_tool_makes_sign_as_long_as_its_algorithm_as_the_writer_would() {
    let built = reserved();
    let hybrid = with_sign(HYBRID_SIGN_BYTES);
    let mut image = built.clone();
    assert_eq!(
        reserve_sign(&mut image, HYBRID_SIGN_BYTES),
        Ok(sign_start(&built))
    );
    assert!(image == hybrid, "lengthened as the writer would write it");
    assert_eq!(reserve_sign(&mut image, SIGN_BYTES), Ok(sign_start(&built)));
    assert!(image == built, "shortened back to the build's image");

    let start = sign_start(&built);
    image[start..].fill(0xAA);
    reserve_sign(&mut image, SIGN_BYTES).expect("a signed SIGN of its length");
    assert!(image == built, "a signature made zeros");

    let mut without = crate::native::program::tests::image(0, 100, 50, Target::X86_64);
    let before = without.clone();
    assert_eq!(
        reserve_sign(&mut without, SIGN_BYTES),
        Err(ImageError::MissingSection(SectionId::Sign))
    );
    assert!(without == before, "no SIGN, unchanged");

    let mut trailing = built.clone();
    trailing.push(0);
    let length = u32::try_from(trailing.len()).expect("a length");
    trailing[12..16].copy_from_slice(&length.to_le_bytes());
    let table_end = {
        let header = *Image::parse(&built).expect("the image").header();
        header.section_table as usize + header.section_count as usize * 16
    };
    let crc = crate::crc32::checksum(&trailing[12..table_end]);
    trailing[8..12].copy_from_slice(&crc.to_le_bytes());
    let before = trailing.clone();
    assert_eq!(
        reserve_sign(&mut trailing, SIGN_BYTES),
        Err(ImageError::SignNotLast)
    );
    assert!(trailing == before, "a byte after SIGN, unchanged");

    let mut long = built.clone();
    assert!(matches!(
        reserve_sign(&mut long, u32::MAX as usize),
        Err(ImageError::Length { .. })
    ));
    assert!(long == built, "too long, unchanged");
}
