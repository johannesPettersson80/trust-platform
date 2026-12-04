//! The signing key of specification 44 §5.11, against RFC 8032's and NIST's vectors and the key
//! files of OpenSSL 3.5.5.

use sha2::{Digest as _, Sha256, Sha512};

use super::{KeyError, SigningKey};

/// An Ed25519 key, `openssl genpkey -algorithm ed25519`.
const ED25519_PEM: &str = include_str!("fixtures/ed25519.pem");
/// Its public key, `openssl pkey -pubout`.
const ED25519_PUBLIC_PEM: &str = include_str!("fixtures/ed25519-public.pem");
/// An SLH-DSA-SHA2-128s key, `openssl genpkey -algorithm SLH-DSA-SHA2-128s`.
const SLH_DSA_PEM: &str = include_str!("fixtures/slh-dsa-sha2-128s.pem");
/// An SLH-DSA-SHA2-128f key, SLH-DSA's fast parameter set, `openssl genpkey -algorithm
/// SLH-DSA-SHA2-128f`.
const SLH_DSA_128F_PEM: &str = include_str!("fixtures/slh-dsa-sha2-128f.pem");
/// An encrypted Ed25519 key, `openssl genpkey -algorithm ed25519 -aes-256-cbc` of OpenSSL 3.5.7.
const ED25519_ENCRYPTED_PEM: &str = include_str!("fixtures/ed25519-encrypted.pem");

/// The public keys of the fixtures, as `openssl pkey -pubout` gives them.
const ED25519_PUBLIC: &str = "155e5fa620602eeb53afc0988353decbdd323d4abda3709fa62c2cf37a430877";
const SLH_DSA_PUBLIC: &str = "ca77d7d1abd338ec2f536297eb97f3af5fa0a590c5b696bd6fdc98c00c5838da";

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hexadecimal digits"))
        .collect()
}

fn hex_text(bytes: &[u8]) -> String {
    super::hex(bytes)
}

/// RFC 8032 §7.3, the test vector of Ed25519ph: the key of its secret has its public key and signs
/// "abc", with no context, as the RFC gives; a key of Ed25519 alone makes no SLH-DSA signature, and
/// its `Debug` shows its public key and not its secret. Catches a signer of pure Ed25519 or of
/// Ed25519ctx instead of Ed25519ph, a prehash of other bytes, and a `Debug` that logs the secret.
#[test]
fn an_ed25519_key_signs_rfc_8032s_ed25519ph_vector() {
    let seed: [u8; 32] = hex("833fe62409237b9d62ec77587520911e9a759cec1d19755b7da901b96dca3d42")
        .try_into()
        .expect("32 bytes");
    let key = SigningKey::ed25519(&seed);
    assert_eq!(
        hex_text(&key.ed25519_public_key()),
        "ec172b93ad5e563bf4932c70e1245034c35467ef2efd4d64ebf819683467e2bf"
    );
    assert!(!key.is_hybrid());
    assert_eq!(key.slh_dsa_public_key(), None);
    let shown = format!("{key:?}");
    assert!(
        shown.contains("ec172b93ad5e563bf4932c70e1245034") && !shown.contains("833fe62409237b9d"),
        "{shown}"
    );
    let signatures = key
        .sign(Sha512::new_with_prefix(b"abc"), b"")
        .expect("it signs");
    assert_eq!(
        hex_text(&signatures.ed25519),
        "98a70222f0b8121aa9d30f813d683f809e462b469c7ff87639499bb94e6dae41\
         31f85042463c2a355a2003d062adf5aaa10b8c61e636062aaad11c2a26083406"
    );
    assert_eq!(signatures.slh_dsa, None);
}

/// FIPS 205, through NIST's vector 164 of HashSLH-DSA with SHA-512, deterministic: the key of its
/// seeds computes its PK.root (Algorithm 18) and signs the SHA-512 of its message, with its context
/// of 255 bytes, into NIST's signature, byte for byte; the Ed25519ph signature beside it verifies
/// over the same SHA-512 and context. Catches an M′ without the pre-hash domain byte, the context's
/// length or SHA-512's identifier; a pure SLH-DSA signature; a hedged one, whose randomizer is
/// random where the deterministic form takes PK.seed; another parameter set; and halves that sign
/// different hashes.
#[test]
fn a_key_of_both_signs_nists_vector_164() {
    let line = include_str!("fixtures/nist_siggen_164.txt")
        .lines()
        .find(|line| !line.starts_with('#') && !line.is_empty())
        .expect("the vector");
    let fields: Vec<Vec<u8>> = line.split(' ').map(hex).collect();
    let [private, context, message, signature] = &fields[..] else {
        panic!("the vector has four fields");
    };
    let seeds: [u8; 48] = private[..48]
        .try_into()
        .expect("SK.seed, SK.prf and PK.seed");
    let key = SigningKey::hybrid(&[7; 32], &seeds);
    assert!(key.is_hybrid());
    assert_eq!(
        key.slh_dsa_public_key().map(Vec::from),
        Some(private[32..].to_vec()),
        "PK.seed and PK.root"
    );
    let signatures = key
        .sign(Sha512::new_with_prefix(message), context)
        .expect("it signs");
    let made = signatures.slh_dsa.expect("an SLH-DSA signature");
    assert_eq!(made.len(), 7_856);
    assert!(
        made == *signature,
        "the signature leaves NIST's at byte {:?}",
        made.iter()
            .zip(signature)
            .position(|(ours, nist)| ours != nist)
    );
    ed25519_dalek::VerifyingKey::from_bytes(&key.ed25519_public_key())
        .expect("a public key")
        .verify_prehashed(
            Sha512::new_with_prefix(message),
            Some(context),
            &ed25519_dalek::Signature::from_bytes(&signatures.ed25519),
        )
        .expect("the Ed25519ph signature verifies over the same SHA-512");
}

/// Specification 44 §5.11: a key file of OpenSSL's two documents, an Ed25519 key and an
/// SLH-DSA-SHA2-128s key, in either order and with explanatory text around them (RFC 7468 §2), is a
/// key of both, whose public keys are those OpenSSL gives. The file of such a key holds the Ed25519
/// key first, in PKCS#8 version 2 with its public key (RFC 5958), which OpenSSL 3.5.5 reads to the
/// same public key, then OpenSSL's SLH-DSA document byte for byte, and reads back as the same key;
/// a file of the Ed25519 key alone is that key alone. Catches a reader that takes only the first
/// document, one that refuses OpenSSL's encoding of SLH-DSA, and a writer of another SLH-DSA
/// encoding or of a file that does not read back.
#[test]
fn openssls_key_files_read_back_as_openssl_wrote_them() {
    let both = format!("{ED25519_PEM}{SLH_DSA_PEM}");
    let key = SigningKey::from_pem(&both).expect("a key of both");
    assert!(key.is_hybrid());
    assert_eq!(hex_text(&key.ed25519_public_key()), ED25519_PUBLIC);
    assert_eq!(
        key.slh_dsa_public_key().map(|public| hex_text(&public)),
        Some(SLH_DSA_PUBLIC.to_string())
    );
    let written = key.to_pem().expect("it encodes");
    assert!(
        written.starts_with("-----BEGIN PRIVATE KEY-----\n") && written.ends_with(SLH_DSA_PEM),
        "{}",
        written.as_str()
    );
    let read = SigningKey::from_pem(&written).expect("the written file reads");
    assert_eq!(read.ed25519_public_key(), key.ed25519_public_key());
    assert_eq!(read.slh_dsa_public_key(), key.slh_dsa_public_key());

    let reversed =
        format!("A signer's two keys.\n{SLH_DSA_PEM}\n{ED25519_PEM}Made with OpenSSL 3.5.\n");
    let key = SigningKey::from_pem(&reversed).expect("either order");
    assert_eq!(hex_text(&key.ed25519_public_key()), ED25519_PUBLIC);
    assert_eq!(
        key.slh_dsa_public_key().map(|public| hex_text(&public)),
        Some(SLH_DSA_PUBLIC.to_string())
    );

    let windows = both.replace('\n', "\r\n");
    let key = SigningKey::from_pem(&windows).expect("a file with Windows line ends");
    assert_eq!(hex_text(&key.ed25519_public_key()), ED25519_PUBLIC);
    assert_eq!(
        key.slh_dsa_public_key().map(|public| hex_text(&public)),
        Some(SLH_DSA_PUBLIC.to_string()),
        "the SLH-DSA key of a file with Windows line ends, as Command Prompt's >> appends it"
    );

    let alone = SigningKey::from_pem(ED25519_PEM).expect("an Ed25519 key");
    assert!(!alone.is_hybrid());
    let read = SigningKey::from_pem(&alone.to_pem().expect("it encodes")).expect("it reads");
    assert_eq!(read.ed25519_public_key(), alone.ed25519_public_key());
    assert!(!read.is_hybrid());
}

/// Specification 44 §5.11: a file without an Ed25519 key, with a second key of one algorithm, with
/// a document that is no private key, with a key of another algorithm, SLH-DSA's fast parameter
/// set among them, with a broken document, or with a PEM boundary out of place, is no key file, and
/// says why, naming the boundary's line: the Ed25519 fixture takes lines 1 to 3, so the next
/// document begins at line 4. Catches a reader that drops a file's SLH-DSA key and signs with
/// Ed25519 alone while its owner expects both, as it did with a document whose boundary was
/// indented or damaged, passed over as explanatory text; a second key that silently wins; and
/// SLH-DSA-SHA2-128f taken for 128s, whose signature no device verifies.
#[test]
fn a_file_of_other_documents_or_keys_is_no_key_file() {
    let cases = [
        ("an empty file", String::new(), KeyError::NoEd25519),
        (
            "an SLH-DSA key alone",
            SLH_DSA_PEM.to_string(),
            KeyError::NoEd25519,
        ),
        (
            "two Ed25519 keys",
            format!("{ED25519_PEM}{ED25519_PEM}"),
            KeyError::SecondKey("Ed25519"),
        ),
        (
            "two SLH-DSA keys",
            format!("{ED25519_PEM}{SLH_DSA_PEM}{SLH_DSA_PEM}"),
            KeyError::SecondKey("SLH-DSA-SHA2-128s"),
        ),
        (
            "a public key",
            format!("{ED25519_PEM}{ED25519_PUBLIC_PEM}"),
            KeyError::Document(String::from("PUBLIC KEY")),
        ),
        (
            "an encrypted key",
            format!("{ED25519_PEM}{ED25519_ENCRYPTED_PEM}"),
            KeyError::Document(String::from("ENCRYPTED PRIVATE KEY")),
        ),
        (
            "an SLH-DSA-SHA2-128f key",
            format!("{ED25519_PEM}{SLH_DSA_128F_PEM}"),
            KeyError::Algorithm(String::from("2.16.840.1.101.3.4.3.21")),
        ),
        (
            "a document without its end",
            ED25519_PEM.replace("-----END PRIVATE KEY-----\n", ""),
            KeyError::Boundary(1),
        ),
        (
            "an SLH-DSA document indented, as pasted into a message",
            format!("{ED25519_PEM}  {}", SLH_DSA_PEM.replace('\n', "\n  ")),
            KeyError::Boundary(4),
        ),
        (
            "an SLH-DSA document whose BEGIN lost a dash",
            format!(
                "{ED25519_PEM}{}",
                SLH_DSA_PEM.replacen("-----BEGIN", "----BEGIN", 1)
            ),
            KeyError::Boundary(4),
        ),
        (
            "a second BEGIN inside a document",
            format!(
                "{}{SLH_DSA_PEM}",
                ED25519_PEM.replace("-----END PRIVATE KEY-----\n", "")
            ),
            KeyError::Boundary(3),
        ),
        (
            "an END before any BEGIN",
            format!("-----END PRIVATE KEY-----\n{ED25519_PEM}"),
            KeyError::Boundary(1),
        ),
        (
            "a document whose base64 is broken",
            ED25519_PEM.replacen("MC4C", "M*4C", 1),
            KeyError::Malformed,
        ),
    ];
    for (what, text, expected) in cases {
        assert_eq!(SigningKey::from_pem(&text).err(), Some(expected), "{what}");
    }
}

/// RFC 8032 §5.1.5 and FIPS 205 Algorithm 21: a new key is of both, of fresh random bytes, so that
/// two new keys differ, and its file reads back as the same key. Catches a new key of Ed25519 alone,
/// against specification 44 §5.11, and a key of fixed seeds.
#[test]
fn a_new_key_is_of_both_and_its_file_reads_back() {
    let first = SigningKey::generate().expect("a key");
    let second = SigningKey::generate().expect("a key");
    assert!(first.is_hybrid());
    assert_ne!(first.ed25519_public_key(), second.ed25519_public_key());
    assert_ne!(first.slh_dsa_public_key(), second.slh_dsa_public_key());
    let read = SigningKey::from_pem(&first.to_pem().expect("it encodes")).expect("it reads");
    assert_eq!(read.ed25519_public_key(), first.ed25519_public_key());
    assert_eq!(read.slh_dsa_public_key(), first.slh_dsa_public_key());
}

/// RFC 8032 §5.1 and FIPS 205 Algorithm 23 bound a context at 255 bytes: a key signs with a context
/// of 255 bytes and refuses one of 256. Catches a context whose length wraps in the one byte M′
/// gives it.
#[test]
fn a_context_longer_than_255_bytes_is_refused() {
    let key = SigningKey::hybrid(&[1; 32], &[2; 48]);
    assert!(key.sign(Sha512::new(), &[0; 255]).is_ok());
    assert_eq!(
        key.sign(Sha512::new(), &[0; 256]).err(),
        Some(KeyError::Context(256))
    );
}

/// FIPS 205 Algorithm 23 with the context that truST signs images with, `truST program image`
/// (specification 44 §5.11), 19 bytes where NIST's vector 164 has 255: the key of that vector's
/// seeds signs the SHA-512 of `abc` into the signature that OpenSSL 3.5.7 makes of the same M′,
/// built by hand (`openssl pkeyutl -sign -rawin -pkeyopt message-encoding:0 -pkeyopt
/// deterministic:1`), whose SHA-256 is pinned here; the same route gives NIST's own signature of
/// vector 164 byte for byte. Catches a context's length or bytes put into M′ wrongly below 255
/// bytes, which every other implementation would refuse.
#[test]
fn a_key_of_both_signs_with_the_image_context_as_openssl_does() {
    let line = include_str!("fixtures/nist_siggen_164.txt")
        .lines()
        .find(|line| !line.starts_with('#') && !line.is_empty())
        .expect("the vector");
    let private = hex(line.split(' ').next().expect("the private key"));
    let seeds: [u8; 48] = private[..48]
        .try_into()
        .expect("SK.seed, SK.prf and PK.seed");
    let key = SigningKey::hybrid(&[7; 32], &seeds);
    let signatures = key
        .sign(Sha512::new_with_prefix(b"abc"), b"truST program image")
        .expect("it signs");
    let made = signatures.slh_dsa.expect("an SLH-DSA signature");
    assert_eq!(made.len(), 7_856);
    assert_eq!(
        hex_text(&Sha256::digest(&made)),
        "c27c0fcef52c480436c25bf824fb201168943b1f206a3c1bc5cc6221581ce407"
    );
}
