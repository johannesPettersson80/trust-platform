//! The signing key of a signer of truST's program images (specification 44 §5.11): an Ed25519 key,
//! alone or with an SLH-DSA-SHA2-128s key, which a key file holds as PKCS#8 PEM documents as OpenSSL
//! writes them, and its signatures over the SHA-512 of a message, with a context: Ed25519ph
//! (RFC 8032 §5.1) and, for a key of both, HashSLH-DSA with SHA-512 (FIPS 205 Algorithm 23) in its
//! deterministic form (FIPS 205 §9.2), so that signing the same bytes again writes the same bytes.
//!
//! The crate stands alone so that the workspace compiles it optimized in every profile (the
//! workspace's `Cargo.toml`, `[profile.dev.package.trust-signer]`, which the test profile inherits;
//! a release build is optimized anyway): Cargo optimizes crate by crate, and the
//! SLH-DSA library's generic code compiles in the crate that names its parameter set, this one.
//! Unoptimized, one signature takes about ten seconds; optimized, with `sha2`, about a third of one
//! (checklist G450c).

use ed25519_dalek::pkcs8::spki::der::pem::LineEnding;
use ed25519_dalek::pkcs8::{EncodePrivateKey as _, PrivateKeyInfoRef, SecretDocument};
use sha2::{Digest as _, Sha512};
use slh_dsa::signature::Keypair as _;
use slh_dsa::{ParameterSet as _, Sha2_128s};
pub use zeroize::Zeroizing;

#[cfg(test)]
mod tests;

/// The bytes of an SLH-DSA-SHA2-128s public key, PK.seed and PK.root (FIPS 205 §9.1).
pub const SLH_DSA_PUBLIC_KEY_BYTES: usize = 32;

/// The DER encoding of SHA-512's object identifier, 2.16.840.1.101.3.4.2.3, which names the
/// pre-hash function in HashSLH-DSA's message M′ (FIPS 205 Algorithm 23).
const SHA512_OID: [u8; 11] = [
    0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03,
];

/// The PEM label of a private key in PKCS#8 (RFC 7468 §10).
const PRIVATE_KEY_LABEL: &str = "PRIVATE KEY";

/// Why a key file holds no signing key, or a key does not sign.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KeyError {
    /// The file holds no Ed25519 key.
    #[error("holds no Ed25519 key in PKCS#8 PEM")]
    NoEd25519,
    /// A PEM document of another label: a public key, a certificate or an encrypted key.
    #[error(
        "holds a PEM document '{0}', where a key file holds only private keys in PKCS#8, unencrypted ('PRIVATE KEY')"
    )]
    Document(String),
    /// A PEM document that does not decode, or a private key that is not PKCS#8.
    #[error("holds a PEM document that is not a private key in PKCS#8")]
    Malformed,
    /// A PEM boundary out of place, at the line it names: indented, damaged, or without its other
    /// half, so that a document would otherwise be passed over as explanatory text.
    #[error("holds a PEM boundary out of place at line {0}: indented, damaged or without its other half")]
    Boundary(usize),
    /// A key of another algorithm, which its object identifier names.
    #[error(
        "holds a key of algorithm {0}, where a key file holds an Ed25519 key, alone or with an SLH-DSA-SHA2-128s key"
    )]
    Algorithm(String),
    /// A second key of one algorithm.
    #[error("holds a second {0} key")]
    SecondKey(&'static str),
    /// A context longer than the 255 bytes of RFC 8032 and FIPS 205.
    #[error("a context of {0} bytes is longer than 255")]
    Context(usize),
    /// The system gave no random bytes for a new key.
    #[error("no random bytes for a key: {0}")]
    Random(String),
    /// A key that does not encode as PKCS#8 PEM.
    #[error("the key does not encode as PKCS#8 PEM")]
    Encoding,
}

/// The signing key of a signer: an Ed25519 key, which signs with Ed25519ph, alone or with an
/// SLH-DSA-SHA2-128s key, which signs with HashSLH-DSA too. Its `Debug` shows its public keys
/// alone, so that no log prints a private key.
pub struct SigningKey {
    ed25519: ed25519_dalek::SigningKey,
    slh_dsa: Option<slh_dsa::SigningKey<Sha2_128s>>,
}

impl std::fmt::Debug for SigningKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SigningKey")
            .field("ed25519_public_key", &hex(&self.ed25519_public_key()))
            .field(
                "slh_dsa_public_key",
                &self.slh_dsa_public_key().map(|public| hex(&public)),
            )
            .finish_non_exhaustive()
    }
}

/// The signatures of a [`SigningKey`] over one SHA-512.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signatures {
    /// The Ed25519ph signature.
    pub ed25519: [u8; 64],
    /// The SLH-DSA-SHA2-128s signature, 7,856 bytes, of a key of both.
    pub slh_dsa: Option<Vec<u8>>,
}

impl SigningKey {
    /// The Ed25519 key of the secret `seed` (RFC 8032 §5.1.5), alone.
    #[must_use]
    pub fn ed25519(seed: &[u8; 32]) -> Self {
        Self {
            ed25519: ed25519_dalek::SigningKey::from_bytes(seed),
            slh_dsa: None,
        }
    }

    /// The Ed25519 key of the secret `seed` with the SLH-DSA-SHA2-128s key of `slh_dsa_seeds`: its
    /// SK.seed, SK.prf and PK.seed, 16 bytes each, from which FIPS 205 Algorithm 18 computes PK.root.
    #[must_use]
    pub fn hybrid(seed: &[u8; 32], slh_dsa_seeds: &[u8; 48]) -> Self {
        let (sk_seed, rest) = slh_dsa_seeds.split_at(16);
        let (sk_prf, pk_seed) = rest.split_at(16);
        Self {
            ed25519: ed25519_dalek::SigningKey::from_bytes(seed),
            // FIPS 205 Algorithm 21, slh_keygen, is Algorithm 18 of random seeds; the library
            // publishes Algorithm 18 for that.
            slh_dsa: Some(slh_dsa::SigningKey::slh_keygen_internal(
                sk_seed, sk_prf, pk_seed,
            )),
        }
    }

    /// A new key of both, of the system's random bytes (RFC 8032 §5.1.5, FIPS 205 Algorithm 21).
    ///
    /// # Errors
    ///
    /// [`KeyError::Random`] when the system gives no random bytes.
    pub fn generate() -> Result<Self, KeyError> {
        let mut seed = Zeroizing::new([0u8; 32]);
        let mut slh_dsa_seeds = Zeroizing::new([0u8; 48]);
        getrandom::fill(seed.as_mut_slice())
            .and_then(|()| getrandom::fill(slh_dsa_seeds.as_mut_slice()))
            .map_err(|error| KeyError::Random(error.to_string()))?;
        Ok(Self::hybrid(&seed, &slh_dsa_seeds))
    }

    /// The key that the PEM documents of `text` hold: an Ed25519 key in PKCS#8, as
    /// `openssl genpkey -algorithm ed25519` writes it, alone or with an SLH-DSA-SHA2-128s key in
    /// PKCS#8, as `openssl genpkey -algorithm SLH-DSA-SHA2-128s` of OpenSSL 3.5 writes it, in either
    /// order. Text outside the documents is explanatory, which RFC 7468 §2 lets a file hold, but a
    /// line in it with five dashes, a boundary indented, damaged or without its other half, makes
    /// the file no key file: passed over, its document would leave a key of both signing with
    /// Ed25519 alone.
    ///
    /// # Errors
    ///
    /// The [`KeyError`] of a file without an Ed25519 key, with a document that is no private key
    /// in PKCS#8, a PEM boundary out of place, a key of another algorithm, or a second key of one
    /// algorithm.
    pub fn from_pem(text: &str) -> Result<Self, KeyError> {
        let mut ed25519 = None;
        let mut slh_dsa = None;
        for document in pem_documents(text)? {
            let (label, der) =
                SecretDocument::from_pem(document).map_err(|_| KeyError::Malformed)?;
            if label != PRIVATE_KEY_LABEL {
                return Err(KeyError::Document(label.to_string()));
            }
            let info =
                PrivateKeyInfoRef::try_from(der.as_bytes()).map_err(|_| KeyError::Malformed)?;
            let algorithm = info.algorithm.oid;
            if algorithm == ed25519_dalek::pkcs8::ALGORITHM_OID {
                if ed25519.is_some() {
                    return Err(KeyError::SecondKey("Ed25519"));
                }
                ed25519 = Some(
                    ed25519_dalek::SigningKey::try_from(info).map_err(|_| KeyError::Malformed)?,
                );
            } else if algorithm == Sha2_128s::ALGORITHM_OID {
                if slh_dsa.is_some() {
                    return Err(KeyError::SecondKey("SLH-DSA-SHA2-128s"));
                }
                slh_dsa = Some(
                    slh_dsa::SigningKey::<Sha2_128s>::try_from(info)
                        .map_err(|_| KeyError::Malformed)?,
                );
            } else {
                return Err(KeyError::Algorithm(algorithm.to_string()));
            }
        }
        Ok(Self {
            ed25519: ed25519.ok_or(KeyError::NoEd25519)?,
            slh_dsa,
        })
    }

    /// The key as a key file holds it: the Ed25519 key's PKCS#8 PEM document, in version 2 with
    /// its public key (RFC 5958) as earlier releases wrote it, then the SLH-DSA key's as OpenSSL
    /// writes it; OpenSSL reads both.
    ///
    /// # Errors
    ///
    /// [`KeyError::Encoding`] for a key that does not encode.
    pub fn to_pem(&self) -> Result<Zeroizing<String>, KeyError> {
        let ed25519 = self
            .ed25519
            .to_pkcs8_pem(LineEnding::LF)
            .map_err(|_| KeyError::Encoding)?;
        let Some(key) = &self.slh_dsa else {
            return Ok(ed25519);
        };
        let slh_dsa = key
            .to_pkcs8_pem(LineEnding::LF)
            .map_err(|_| KeyError::Encoding)?;
        // Room for both first, so that no copy of the key is left behind in a buffer let go.
        let mut text = Zeroizing::new(String::with_capacity(ed25519.len() + slh_dsa.len()));
        text.push_str(&ed25519);
        text.push_str(&slh_dsa);
        Ok(text)
    }

    /// Whether the key holds an SLH-DSA key, so that it signs with both algorithms.
    #[must_use]
    pub fn is_hybrid(&self) -> bool {
        self.slh_dsa.is_some()
    }

    /// The Ed25519 public key.
    #[must_use]
    pub fn ed25519_public_key(&self) -> [u8; 32] {
        self.ed25519.verifying_key().to_bytes()
    }

    /// The SLH-DSA-SHA2-128s public key of a key of both.
    #[must_use]
    pub fn slh_dsa_public_key(&self) -> Option<[u8; SLH_DSA_PUBLIC_KEY_BYTES]> {
        self.slh_dsa
            .as_ref()
            .map(|key| key.verifying_key().to_bytes().into())
    }

    /// The key's signatures, with `context`, of the message whose SHA-512 `prehash` holds: the
    /// Ed25519ph signature, and for a key of both the HashSLH-DSA signature of the same SHA-512.
    ///
    /// # Errors
    ///
    /// [`KeyError::Context`] for a context longer than 255 bytes.
    pub fn sign(&self, prehash: Sha512, context: &[u8]) -> Result<Signatures, KeyError> {
        let length = u8::try_from(context.len()).map_err(|_| KeyError::Context(context.len()))?;
        let digest: [u8; 64] = prehash.clone().finalize().into();
        let ed25519 = self
            .ed25519
            .sign_prehashed(prehash, Some(context))
            .map_err(|_| KeyError::Context(context.len()))?
            .to_bytes();
        // M′ of FIPS 205 Algorithm 23: the pre-hash domain, the context's length, the context,
        // SHA-512's identifier and the digest; no randomizer, so PK.seed takes its place (§9.2).
        let slh_dsa = self.slh_dsa.as_ref().map(|key| {
            key.slh_sign_internal(
                &[&[1, length][..], context, &SHA512_OID[..], &digest[..]],
                None,
            )
            .to_vec()
        });
        Ok(Signatures { ed25519, slh_dsa })
    }
}

/// `bytes` in lowercase hexadecimal digits.
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// The PEM documents of `text`, each from its `-----BEGIN` line to its `-----END` line. A line
/// outside them that holds five dashes, as a boundary does, is a boundary out of place, and so are
/// a `-----BEGIN` line inside a document, an `-----END` line outside one, and a document without
/// its end ([`KeyError::Boundary`], with the line's number, from 1).
fn pem_documents(text: &str) -> Result<Vec<&str>, KeyError> {
    let mut documents = Vec::new();
    let mut begin: Option<(usize, usize)> = None;
    let mut offset = 0;
    for (index, line) in text.split_inclusive('\n').enumerate() {
        let number = index + 1;
        let content = line.trim_end();
        if content.starts_with("-----BEGIN ") {
            if begin.replace((offset, number)).is_some() {
                return Err(KeyError::Boundary(number));
            }
        } else if content.starts_with("-----END ") {
            let (start, _) = begin.take().ok_or(KeyError::Boundary(number))?;
            documents.push(&text[start..offset + line.len()]);
        } else if begin.is_none() && content.contains("-----") {
            return Err(KeyError::Boundary(number));
        }
        offset += line.len();
    }
    if let Some((_, number)) = begin {
        return Err(KeyError::Boundary(number));
    }
    Ok(documents)
}
