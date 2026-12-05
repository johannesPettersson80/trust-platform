//! The signature of a program image (specification 44 §5.11): the `SIGN` section, with its
//! algorithm, the signer's public keys and its Ed25519ph signature, or its Ed25519ph and SLH-DSA
//! signatures, over the SHA-512 of every byte before the section, and a device's check of it
//! against the keys it trusts (§10.2, step 4).

use alloc::boxed::Box;
use alloc::vec::Vec;

use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest as _, Sha512};

use super::image::{Image, ImageError, SectionId, MAGIC, SECTION_ENTRY_BYTES};

pub mod slh_dsa;

/// The bytes of `SIGN` of algorithm [`ED25519PH`], and of an unsigned `SIGN` reserved for it: the
/// algorithm (4), the public key (32) and the signature (64).
pub const SIGN_BYTES: usize = 100;

/// The bytes of `SIGN` of algorithm [`ED25519PH_SLH_DSA`], and of an unsigned `SIGN` reserved for
/// it: the algorithm (4), the Ed25519 public key (32), the SLH-DSA-SHA2-128s public key (32), the
/// Ed25519ph signature (64) and the SLH-DSA signature (7,856), 7,988 in all.
pub const HYBRID_SIGN_BYTES: usize =
    4 + 32 + slh_dsa::PUBLIC_KEY_BYTES + 64 + slh_dsa::SIGNATURE_BYTES;

/// The algorithm of an image that no key signed: the build reserves `SIGN` so that a tool that
/// deploys signs it in place.
pub const UNSIGNED: u32 = 0;

/// Ed25519ph (RFC 8032 §5.1) with the context [`CONTEXT`]. Algorithm 1, the pure Ed25519 of
/// specification 44 0.20, is malformed.
pub const ED25519PH: u32 = 2;

/// Ed25519ph and SLH-DSA-SHA2-128s, HashSLH-DSA with SHA-512 (FIPS 205 Algorithm 25), both with the
/// context [`CONTEXT`] over the same SHA-512: an image of this algorithm is signed only when both
/// signatures verify, so that it stays signed while either holds, against a quantum computer too
/// (specification 44 §5.11).
pub const ED25519PH_SLH_DSA: u32 = 3;

/// An entry of the list of keys that a device trusts (specification 44 §5.11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustedKey {
    /// A signer's Ed25519 public key alone, which trusts the images it signs with algorithm 2 or 3,
    /// or with the signer's SLH-DSA-SHA2-128s public key, which trusts only the images of algorithm
    /// 3 that both keys sign.
    Signer {
        /// The Ed25519 public key.
        ed25519: [u8; 32],
        /// The SLH-DSA-SHA2-128s public key of a signer trusted only with both keys.
        slh_dsa: Option<[u8; slh_dsa::PUBLIC_KEY_BYTES]>,
    },
    /// An entry the device cannot read, with why, such as a key form of a later firmware: a device
    /// whose list holds one admits no image, since a list read in part could trust fewer signers
    /// than its owner set, or none, and then check no signature.
    Unreadable(&'static str),
}

impl TrustedKey {
    /// The key that `text` writes in hexadecimal digits: 64, an Ed25519 public key, or 128, an
    /// Ed25519 public key followed by the same signer's SLH-DSA-SHA2-128s public key; `None` for
    /// any other text.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        if text.len() != 64 && text.len() != 128 {
            return None;
        }
        let mut bytes = [0u8; 64];
        let (pairs, _) = text.as_bytes().as_chunks::<2>();
        for (byte, [high, low]) in bytes.iter_mut().zip(pairs) {
            let digit = |c: &u8| char::from(*c).to_digit(16);
            *byte = u8::try_from(digit(high)? * 16 + digit(low)?).ok()?;
        }
        let mut ed25519 = [0u8; 32];
        ed25519.copy_from_slice(&bytes[..32]);
        let slh_dsa = (text.len() == 128).then(|| {
            let mut key = [0u8; slh_dsa::PUBLIC_KEY_BYTES];
            key.copy_from_slice(&bytes[32..]);
            key
        });
        Some(Self::Signer { ed25519, slh_dsa })
    }

    /// Whether this key trusts an image whose `SIGN` claims `claim`: its Ed25519 key is the
    /// image's, and so is its SLH-DSA key when it has one. An entry the device cannot read trusts
    /// none.
    fn trusts(&self, claim: &Claim<'_>) -> bool {
        match self {
            Self::Signer { ed25519, slh_dsa } => {
                *ed25519 == claim.key
                    && match slh_dsa {
                        None => true,
                        Some(key) => claim.slh_dsa.as_ref().is_some_and(|part| part.key == *key),
                    }
            }
            Self::Unreadable(_) => false,
        }
    }
}

/// The context of an image's signature, so that it is never taken for a signature over anything
/// else the same key signs (specification 44 §5.11).
pub const CONTEXT: &[u8] = b"truST program image";

/// The SHA-512 of the bytes an image's signature covers, every byte before `SIGN`, which a device
/// builds as an upload's parts arrive, and for an image of algorithm 3 the device's verification of
/// its SLH-DSA signature over that hash, which it runs in steps between scans
/// ([`Prehash::verify_step`]), so that its check pays only for the Ed25519ph signature's arithmetic
/// (specification 44 §5.11).
///
/// The hash's state and the verification's lie in the heap, so that a value that holds a prehash
/// stays small.
#[derive(Clone, Default)]
pub struct Prehash {
    hash: Box<Sha512>,
    /// The verification of the image's SLH-DSA signature, which [`Prehash::verify_step`] runs.
    slh_dsa: SlhDsaWork,
}

impl Prehash {
    /// The hash of no bytes.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `bytes`, the next bytes of the image.
    pub fn update(&mut self, bytes: &[u8]) {
        self.hash.update(bytes);
    }

    /// Takes the next step of the verification of the SLH-DSA signature of `image`, the image whose
    /// signed bytes this prehash hashed, over their hash, and returns whether there was a step
    /// (specification 44 §5.11). The first step reads the image's `SIGN` and begins the
    /// verification, and 267 more verify, the longest of them a layer's tree root, about 19
    /// compressions of SHA-256. An image with no SLH-DSA signature, of another algorithm, unsigned,
    /// malformed or no image at all, takes the first step alone, and its check judges it. The
    /// verification does not judge the signer: the check does, and takes the verdict only for the
    /// image's SLH-DSA key and this prehash's hash, so that a prehash given more bytes after the
    /// verification began is checked by verifying the signature again.
    pub fn verify_step(&mut self, image: &[u8]) -> bool {
        match &mut self.slh_dsa {
            SlhDsaWork::NotBegun => {
                self.slh_dsa = SlhDsaWork::begin(&self.hash, image);
                true
            }
            SlhDsaWork::Running(running) => {
                let signature = image
                    .get(running.at..running.at.saturating_add(slh_dsa::SIGNATURE_BYTES))
                    .unwrap_or_default();
                if let Some(verified) = running.verification.step(signature) {
                    let verdict = Verdict {
                        key: running.key,
                        digest: running.digest,
                        verified,
                    };
                    self.slh_dsa = SlhDsaWork::Done(Some(Box::new(verdict)));
                }
                true
            }
            SlhDsaWork::Done(_) => false,
        }
    }

    /// Whether the verification that [`Prehash::verify_step`] runs is done, so that it takes no
    /// further step.
    #[must_use]
    pub fn verification_done(&self) -> bool {
        self.outcome().is_some()
    }

    /// The verification's outcome once it is done: its verdict, or `None` for an image with no
    /// SLH-DSA signature; `None` while it has not begun or is under way.
    fn outcome(&self) -> Option<Option<Verdict>> {
        match &self.slh_dsa {
            SlhDsaWork::Done(verdict) => Some(verdict.as_deref().copied()),
            _ => None,
        }
    }
}

impl core::fmt::Debug for Prehash {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Prehash")
            .field("slh_dsa", &self.outcome())
            .finish_non_exhaustive()
    }
}

/// Two prehashes are equal when they hashed the same bytes so far and hold the same outcome of the
/// SLH-DSA signature's verification.
impl PartialEq for Prehash {
    fn eq(&self, other: &Self) -> bool {
        (*self.hash).clone().finalize() == (*other.hash).clone().finalize()
            && self.outcome() == other.outcome()
    }
}

impl Eq for Prehash {}

/// The verification of an image's SLH-DSA signature that a device runs between scans. Its large
/// states lie in the heap, so that a prehash stays small.
#[derive(Clone, Default)]
enum SlhDsaWork {
    /// Not begun.
    #[default]
    NotBegun,
    /// Under way.
    Running(Box<Running>),
    /// Done: its verdict, or `None` for an image with no SLH-DSA signature.
    Done(Option<Box<Verdict>>),
}

/// A verification under way, of the signature by `key` over `digest` that lies at `at` in the image.
#[derive(Clone)]
struct Running {
    key: [u8; slh_dsa::PUBLIC_KEY_BYTES],
    digest: [u8; 64],
    at: usize,
    verification: slh_dsa::Verification,
}

impl SlhDsaWork {
    /// The verification of the SLH-DSA signature of `image` over `hash`, the hash of its signed
    /// bytes; done at once, with no verdict, for an image with no SLH-DSA signature.
    fn begin(hash: &Sha512, image: &[u8]) -> Self {
        let claim = Image::parse(image)
            .ok()
            .and_then(|parsed| claim(&parsed).ok().flatten());
        let Some(Claim {
            slh_dsa: Some(part),
            start,
            ..
        }) = claim
        else {
            return Self::Done(None);
        };
        let digest: [u8; 64] = hash.clone().finalize().into();
        match slh_dsa::Verification::prehashed(&part.key, &digest, CONTEXT, part.signature) {
            Some(verification) => Self::Running(Box::new(Running {
                key: part.key,
                digest,
                at: start + SLH_DSA_SIGNATURE_AT,
                verification,
            })),
            None => Self::Done(Some(Box::new(Verdict {
                key: part.key,
                digest,
                verified: false,
            }))),
        }
    }
}

/// Whether the SLH-DSA signature by `key` over `digest` verified, as a device found between scans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Verdict {
    key: [u8; slh_dsa::PUBLIC_KEY_BYTES],
    digest: [u8; 64],
    verified: bool,
}

/// Where the bytes that `SIGN` signs end in a program image whose first bytes are `prefix`: the
/// offset of `SIGN` that the section table names (specification 44 §5.2, §5.11); `None` when
/// `prefix` does not start with the image's magic or does not hold the whole section table, or the
/// table names no `SIGN`. A device that receives an image learns from it, before the image's last
/// bytes arrive, which bytes to hash; the image's check later parses the whole image, and a hash of
/// other bytes fails its signature.
#[must_use]
pub fn signed_end(prefix: &[u8]) -> Option<usize> {
    if !prefix.starts_with(&MAGIC) {
        return None;
    }
    let word = |at: usize| -> Option<u32> {
        let bytes = prefix.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?))
    };
    // The header's section count and the section table's offset (§5.2), then the table's entries
    // of 16 bytes: the section's number, its flags, its offset and its length (§5.3).
    let count = word(112)?;
    let table = usize::try_from(word(116)?).ok()?;
    for index in 0..usize::try_from(count).ok()? {
        let entry = table.checked_add(index.checked_mul(SECTION_ENTRY_BYTES)?)?;
        if SectionId::from_raw(word(entry)?) == Some(SectionId::Sign) {
            return usize::try_from(word(entry.checked_add(8)?)?).ok();
        }
    }
    None
}

/// Makes `SIGN` of the program image `image` an unsigned section of `length` bytes at the end of
/// the image, and sets the image's length (§5.2), `SIGN`'s length in the section table and the CRC
/// to match (specification 44 §5.11): a tool does so before it signs with an algorithm of that
/// length, [`SIGN_BYTES`] for algorithm 2 and [`HYBRID_SIGN_BYTES`] for algorithm 3. Returns where
/// `SIGN` starts, the end of the bytes a signature signs.
///
/// # Errors
///
/// The [`ImageError`] of bytes that are no image, of an image without `SIGN`
/// ([`ImageError::MissingSection`]) or with bytes after it ([`ImageError::SignNotLast`]), and
/// [`ImageError::Length`] for an image longer than its header can say; the image is left as it was.
pub fn reserve_sign(image: &mut Vec<u8>, length: usize) -> Result<usize, ImageError> {
    let (start, entry, table_end) = {
        let parsed = Image::parse(image)?;
        let section = parsed
            .section(SectionId::Sign)
            .ok_or(ImageError::MissingSection(SectionId::Sign))?;
        if u64::from(section.offset) + u64::from(section.length) != image.len() as u64 {
            return Err(ImageError::SignNotLast);
        }
        let header = parsed.header();
        let table = usize::try_from(header.section_table).map_err(|_| ImageError::SectionTable)?;
        let count = usize::try_from(header.section_count).map_err(|_| ImageError::SectionTable)?;
        // The table's entries of 16 bytes, the section's number first, its length at 12 (§5.3).
        let entry = (0..count)
            .map(|index| table + index * SECTION_ENTRY_BYTES)
            .find(|&at| image.get(at..at + 4) == Some(&(SectionId::Sign as u32).to_le_bytes()[..]))
            .ok_or(ImageError::MissingSection(SectionId::Sign))?;
        let start = usize::try_from(section.offset)
            .map_err(|_| ImageError::SectionBounds(SectionId::Sign))?;
        (start, entry, table + count * SECTION_ENTRY_BYTES)
    };
    let total = start.saturating_add(length);
    let (Ok(declared), Ok(section_length)) = (u32::try_from(total), u32::try_from(length)) else {
        return Err(ImageError::Length {
            declared: u32::MAX,
            actual: total,
        });
    };
    image.truncate(start);
    image.resize(total, 0);
    image[12..16].copy_from_slice(&declared.to_le_bytes());
    image[entry + 12..entry + 16].copy_from_slice(&section_length.to_le_bytes());
    let crc = crate::crc32::checksum(&image[12..table_end]);
    image[8..12].copy_from_slice(&crc.to_le_bytes());
    Ok(start)
}

/// Why a device refuses an image's signature (§10.2, step 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignatureError {
    /// `SIGN` has another length or names an algorithm the kernel does not verify.
    Malformed,
    /// The signature does not verify over the image's bytes.
    Invalid,
    /// The device trusts keys, and the image is unsigned or signed by a key it does not trust.
    Untrusted,
    /// The device's list holds an entry it cannot read, named here, and it admits no image.
    Unreadable(&'static str),
}

/// Checks the signature of `image` against the keys `trusted` the device trusts (specification 44
/// §5.11): a malformed `SIGN` is refused on every device; a device that trusts no key checks nothing
/// more, because with no key to trust a signature proves nothing that the record's hash (§10.2,
/// step 1) does not; a device that trusts keys admits only an image signed by one of them whose
/// signature verifies over every byte before `SIGN`, and judges the key before it verifies; a
/// device whose list holds an entry it cannot read admits no image.
///
/// # Errors
///
/// The [`SignatureError`] of a list the device cannot read, a malformed section, a signer the
/// device does not trust, or a signature that does not verify.
pub fn check(image: &Image<'_>, trusted: &[TrustedKey]) -> Result<(), SignatureError> {
    check_with(image, trusted, None)
}

/// [`check`] with `prehash`, which the device built of `image` as its bytes arrived, so that the
/// check does not hash them again and, for an image of algorithm 3, takes the prehash's verdict on
/// the SLH-DSA signature instead of verifying it, when the verdict is on the image's own SLH-DSA key
/// and over the same hash (specification 44 §5.11).
///
/// The check takes `prehash` to be the device's own work over these very bytes, its hash over every
/// byte before `SIGN` and its verdict over the SLH-DSA signature in `SIGN`, and cannot tell one
/// built of other bytes: a prehash of other signed bytes fails the signatures that the signer made
/// over the image's own, but that of a copy with the same signed bytes and another SLH-DSA signature
/// carries the copy's verdict. A caller passes only the prehash it built of the bytes it checks.
///
/// # Errors
///
/// As [`check`].
pub fn check_prehashed(
    image: &Image<'_>,
    trusted: &[TrustedKey],
    prehash: Prehash,
) -> Result<(), SignatureError> {
    check_with(image, trusted, Some(prehash))
}

/// [`check`], hashing the signed bytes unless `prehash` holds their hash.
fn check_with(
    image: &Image<'_>,
    trusted: &[TrustedKey],
    prehash: Option<Prehash>,
) -> Result<(), SignatureError> {
    if let Some(why) = trusted.iter().find_map(|key| match key {
        TrustedKey::Unreadable(why) => Some(*why),
        TrustedKey::Signer { .. } => None,
    }) {
        return Err(SignatureError::Unreadable(why));
    }
    let claim = claim(image)?;
    if trusted.is_empty() {
        return Ok(());
    }
    let Some(claim) = claim.filter(|claim| trusted.iter().any(|key| key.trusts(claim))) else {
        return Err(SignatureError::Untrusted);
    };
    let (prehash, verdict) = match prehash {
        Some(prehash) => {
            let verdict = prehash.outcome().flatten();
            (*prehash.hash, verdict)
        }
        None => {
            let bytes = image
                .bytes()
                .get(..claim.start)
                .ok_or(SignatureError::Malformed)?;
            (Sha512::new_with_prefix(bytes), None)
        }
    };
    // Both signatures of algorithm 3 sign this one hash.
    let digest: Option<[u8; 64]> = claim
        .slh_dsa
        .as_ref()
        .map(|_| prehash.clone().finalize().into());
    VerifyingKey::from_bytes(&claim.key)
        .and_then(|key| {
            key.verify_prehashed_strict(
                prehash,
                Some(CONTEXT),
                &Signature::from_bytes(&claim.signature),
            )
        })
        .map_err(|_| SignatureError::Invalid)?;
    match (&claim.slh_dsa, digest) {
        (Some(part), Some(digest)) if !slh_dsa_verifies(part, &digest, verdict) => {
            Err(SignatureError::Invalid)
        }
        _ => Ok(()),
    }
}

/// Whether the SLH-DSA signature `part` verifies over `digest`: the verdict that the device reached
/// between scans when it is on the same key and hash (§5.11), and otherwise the verification itself.
fn slh_dsa_verifies(part: &SlhDsaClaim<'_>, digest: &[u8; 64], verdict: Option<Verdict>) -> bool {
    match verdict {
        Some(verdict) if verdict.key == part.key && verdict.digest == *digest => verdict.verified,
        _ => slh_dsa::verify_prehashed(&part.key, digest, CONTEXT, part.signature),
    }
}

/// What the `SIGN` of a signed image claims.
struct Claim<'i> {
    /// The signer's Ed25519 public key.
    key: [u8; 32],
    /// The Ed25519ph signature.
    signature: [u8; 64],
    /// The SLH-DSA half of an image of algorithm 3.
    slh_dsa: Option<SlhDsaClaim<'i>>,
    /// Where `SIGN` starts: the end of the signed bytes.
    start: usize,
}

/// Where the SLH-DSA signature starts in `SIGN` of algorithm 3: after the algorithm (4), the Ed25519
/// key (32), the SLH-DSA key and the Ed25519ph signature (64).
const SLH_DSA_SIGNATURE_AT: usize = 36 + slh_dsa::PUBLIC_KEY_BYTES + 64;

/// The SLH-DSA-SHA2-128s public key and signature of an image of algorithm 3.
struct SlhDsaClaim<'i> {
    key: [u8; slh_dsa::PUBLIC_KEY_BYTES],
    signature: &'i [u8],
}

/// What `SIGN` of `image` claims; `None` for an image without `SIGN` or with `SIGN` unsigned, which
/// a build reserves at either length. A `SIGN` whose length is not its algorithm's is malformed.
fn claim<'i>(image: &Image<'i>) -> Result<Option<Claim<'i>>, SignatureError> {
    let Some(section) = image.section(SectionId::Sign) else {
        return Ok(None);
    };
    let content = image.section_bytes(SectionId::Sign);
    let Some(&[a, b, c, d]) = content.first_chunk::<4>() else {
        return Err(SignatureError::Malformed);
    };
    let algorithm = u32::from_le_bytes([a, b, c, d]);
    // The keys and signatures after the algorithm: the Ed25519 key, then for algorithm 3 the
    // SLH-DSA key, then the Ed25519ph signature, then for algorithm 3 the SLH-DSA signature.
    let hybrid = match (algorithm, content.len()) {
        (UNSIGNED, SIGN_BYTES | HYBRID_SIGN_BYTES) => return Ok(None),
        (ED25519PH, SIGN_BYTES) => false,
        (ED25519PH_SLH_DSA, HYBRID_SIGN_BYTES) => true,
        _ => return Err(SignatureError::Malformed),
    };
    let mut key = [0u8; 32];
    key.copy_from_slice(&content[4..36]);
    let after_keys = if hybrid {
        36 + slh_dsa::PUBLIC_KEY_BYTES
    } else {
        36
    };
    let mut signature = [0u8; 64];
    signature.copy_from_slice(&content[after_keys..after_keys + 64]);
    let slh_dsa = hybrid.then(|| {
        let mut slh_key = [0u8; slh_dsa::PUBLIC_KEY_BYTES];
        slh_key.copy_from_slice(&content[36..after_keys]);
        SlhDsaClaim {
            key: slh_key,
            signature: &content[SLH_DSA_SIGNATURE_AT..],
        }
    });
    let start = usize::try_from(section.offset).map_err(|_| SignatureError::Malformed)?;
    Ok(Some(Claim {
        key,
        signature,
        slh_dsa,
        start,
    }))
}

#[cfg(test)]
#[path = "signature/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "signature/lock_tests.rs"]
mod lock_tests;
