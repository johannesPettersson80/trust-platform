//! The verification of an SLH-DSA-SHA2-128s signature (FIPS 205; specification 44 §5.11).

use alloc::{format, string::String, vec, vec::Vec};

use sha2::{Digest as _, Sha512};

use super::{verify_prehashed, Verification, PUBLIC_KEY_BYTES, SIGNATURE_BYTES};

/// A NIST ACVP vector of SLH-DSA-SHA2-128s (`slh_dsa_acvp.txt`).
struct Vector {
    name: String,
    /// HashSLH-DSA with SHA-512 (FIPS 205 Algorithm 25), or the internal verification
    /// (Algorithm 20) of the message M′.
    hash: bool,
    verifies: bool,
    public_key: [u8; PUBLIC_KEY_BYTES],
    context: Vec<u8>,
    message: Vec<u8>,
    signature: Vec<u8>,
}

impl Vector {
    /// Whether the verifier accepts the vector's signature.
    fn check(&self) -> bool {
        if self.hash {
            verify_prehashed(
                &self.public_key,
                &Sha512::digest(&self.message).into(),
                &self.context,
                &self.signature,
            )
        } else {
            Verification::internal(&self.public_key, &[&self.message], &self.signature)
                .is_some_and(|verification| verification.finish(&self.signature))
        }
    }
}

fn hex(text: &str) -> Vec<u8> {
    if text == "-" {
        return Vec::new();
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hexadecimal digits"))
        .collect()
}

fn vectors() -> Vec<Vector> {
    include_str!("slh_dsa_acvp.txt")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let fields: Vec<&str> = line.split(' ').collect();
            let [file, id, interface, verifies, reason, key, context, message, signature] =
                fields[..]
            else {
                panic!("a vector has nine fields: {line:.60}");
            };
            Vector {
                name: format!("{file} {id} ({reason})"),
                hash: interface == "hash",
                verifies: verifies == "valid",
                public_key: hex(key).try_into().expect("a 32-byte public key"),
                context: hex(context),
                message: hex(message),
                signature: hex(signature),
            }
        })
        .collect()
}

/// A valid vector of HashSLH-DSA with SHA-512, the form of a program image's signature: NIST's
/// deterministic signature 164.
fn valid_hash_vector() -> Vector {
    vectors()
        .into_iter()
        .find(|vector| vector.name.starts_with("siggen 164"))
        .expect("vector 164")
}

/// FIPS 205, through NIST's vectors: the valid signatures verify, HashSLH-DSA with SHA-512 among
/// them, deterministic (164) and hedged (486), and the modified ones are refused: a changed
/// randomizer R, FORS signature, hypertree signature or message, and HashSLH-DSA over a changed
/// message (277). Catches a verifier that departs from FIPS 205 anywhere, in the compressed
/// address, the tweakable hash, H_msg, the digits of the FORS leaves or the WOTS+ checksum, the
/// trees' indices or HashSLH-DSA's message, which refuses a valid signature, and one that skips a
/// part of the signature, which accepts a changed one.
#[test]
fn each_nist_vector_verifies_as_nist_expects() {
    let vectors = vectors();
    assert_eq!(vectors.len(), 9, "the fixture's vectors");
    let wrong: Vec<String> = vectors
        .iter()
        .filter(|vector| vector.check() != vector.verifies)
        .map(|vector| format!("{}: expected verifies = {}", vector.name, vector.verifies))
        .collect();
    assert!(wrong.is_empty(), "vectors decided wrongly: {wrong:#?}");
}

/// The verification runs in 267 steps, worked out from FIPS 205's parameters for
/// SLH-DSA-SHA2-128s: one for each of the k = 14 FORS trees, one for the FORS public key, then for
/// each of the d = 7 layers one for each of its len = 35 WOTS+ chains and one for its tree's root.
/// Each step but the last answers `None`, and the last, and every step after it, the result. A step
/// given bytes of another length than the signature's ends the verification unverified. Catches a
/// verification that ends before its last layer, or that runs a stage twice or not at all, which a
/// whole verification of a valid signature would not show, and a step that reads past short bytes.
#[test]
fn a_verification_takes_one_step_a_tree_a_chain_and_a_root() {
    let vector = valid_hash_vector();
    let digest: [u8; 64] = Sha512::digest(&vector.message).into();
    let mut verification = Verification::prehashed(
        &vector.public_key,
        &digest,
        &vector.context,
        &vector.signature,
    )
    .expect("a well-formed signature");
    let mut steps = 1;
    while verification.step(&vector.signature).is_none() {
        steps += 1;
        assert!(steps <= 267, "more than 267 steps");
    }
    assert_eq!(steps, 267, "the steps of one verification");
    assert_eq!(
        verification.step(&vector.signature),
        Some(true),
        "the result, asked again"
    );

    let mut short = Verification::prehashed(
        &vector.public_key,
        &digest,
        &vector.context,
        &vector.signature,
    )
    .expect("a well-formed signature");
    assert_eq!(
        short.step(&vector.signature[..100]),
        Some(false),
        "short bytes"
    );
    assert_eq!(short.step(&vector.signature), Some(false), "ended");
}

/// A signature one byte short or long, and a context longer than FIPS 205's 255 bytes, do not
/// verify (FIPS 205 Algorithms 20 and 25, line 1). Catches a verifier that reads past the end of a
/// short signature or ignores a long one's last byte.
#[test]
fn a_signature_of_another_length_or_a_longer_context_does_not_verify() {
    let vector = valid_hash_vector();
    let digest: [u8; 64] = Sha512::digest(&vector.message).into();
    let key = &vector.public_key;
    let short = &vector.signature[..SIGNATURE_BYTES - 1];
    let mut long = vector.signature.clone();
    long.push(0);
    assert!(
        !verify_prehashed(key, &digest, &vector.context, short),
        "one byte short"
    );
    assert!(
        !verify_prehashed(key, &digest, &vector.context, &long),
        "one byte long"
    );
    assert!(
        !verify_prehashed(key, &digest, &[0; 256], &vector.signature),
        "a context of 256 bytes"
    );
}

/// A valid signature with one bit changed in any of its parts is refused: R, a FORS secret and a
/// FORS authentication node of the first and the last tree, and in each of the seven layers the
/// first and the last WOTS+ chain and the first and the last node of its authentication path; and
/// so is the signature under another context, another digest, or a public key with another seed
/// or root. Catches a verifier that leaves out any tree, layer, chain, path node or key half, which
/// NIST's four modified vectors would not all show.
#[test]
fn a_change_to_any_part_of_a_valid_signature_is_refused() {
    let vector = valid_hash_vector();
    let digest: [u8; 64] = Sha512::digest(&vector.message).into();
    let verifies =
        |key: &[u8; PUBLIC_KEY_BYTES], digest: &[u8; 64], context: &[u8], signature: &[u8]| {
            verify_prehashed(key, digest, context, signature)
        };
    assert!(
        verifies(
            &vector.public_key,
            &digest,
            &vector.context,
            &vector.signature
        ),
        "the signature as NIST made it"
    );
    // (where, what): R; FORS tree 0's secret and its first authentication node; FORS tree 13's
    // secret and its last node; then each layer's first chain, last chain, first and last path node.
    let mut changes = vec![
        (0, String::from("R")),
        (16, String::from("FORS tree 0, its secret")),
        (32, String::from("FORS tree 0, its first path node")),
        (16 + 13 * 208, String::from("FORS tree 13, its secret")),
        (
            16 + 14 * 208 - 16,
            String::from("FORS tree 13, its last path node"),
        ),
    ];
    for layer in 0..7 {
        let at = 2928 + layer * 704;
        changes.push((at, format!("layer {layer}, chain 0")));
        changes.push((at + 34 * 16, format!("layer {layer}, chain 34")));
        changes.push((at + 35 * 16, format!("layer {layer}, path node 0")));
        changes.push((at + 43 * 16, format!("layer {layer}, path node 8")));
    }
    let mut accepted: Vec<String> = changes
        .iter()
        .filter(|(at, _)| {
            let mut signature = vector.signature.clone();
            signature[*at] ^= 1;
            verifies(&vector.public_key, &digest, &vector.context, &signature)
        })
        .map(|(_, what)| what.clone())
        .collect();
    let mut other_digest = digest;
    other_digest[63] ^= 1;
    let mut other_context = vector.context.clone();
    other_context[0] ^= 1;
    let mut other_seed = vector.public_key;
    other_seed[0] ^= 1;
    let mut other_root = vector.public_key;
    other_root[31] ^= 1;
    for (what, accepted_too) in [
        (
            "another digest",
            verifies(
                &vector.public_key,
                &other_digest,
                &vector.context,
                &vector.signature,
            ),
        ),
        (
            "another context",
            verifies(
                &vector.public_key,
                &digest,
                &other_context,
                &vector.signature,
            ),
        ),
        (
            "another key seed",
            verifies(&other_seed, &digest, &vector.context, &vector.signature),
        ),
        (
            "another key root",
            verifies(&other_root, &digest, &vector.context, &vector.signature),
        ),
    ] {
        if accepted_too {
            accepted.push(String::from(what));
        }
    }
    assert!(
        accepted.is_empty(),
        "changed signatures accepted: {accepted:#?}"
    );
}
