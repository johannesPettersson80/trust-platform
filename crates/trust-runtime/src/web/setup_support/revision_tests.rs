//! A configuration revision is the lowercase hexadecimal HMAC-SHA-256 of the file's text under a key
//! that the runtime draws from the operating system's secure random source and keeps only in memory
//! (specification 11, configuration revisions), so that a revision given beside a text whose secrets
//! are redacted lets no client test a guess of a secret.

use rand::TryRng;
use sha2::{Digest, Sha256};

use super::*;

/// An `io.toml` text with an MQTT password, which a read gives redacted.
const WITH_PASSWORD: &str =
    "[io]\ndriver = \"mqtt\"\n\n[io.params]\nbroker = \"127.0.0.1:1883\"\npassword = \"hunter2\"\n";

/// A random source that fills every byte with one value, so that the key is known.
struct FillRng(u8);

impl TryRng for FillRng {
    type Error = std::io::Error;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        Ok(u32::from(self.0))
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        Ok(u64::from(self.0))
    }

    fn try_fill_bytes(&mut self, destination: &mut [u8]) -> Result<(), Self::Error> {
        destination.fill(self.0);
        Ok(())
    }
}

/// A random source with no entropy: every request fails.
struct FailingRng;

impl TryRng for FailingRng {
    type Error = std::io::Error;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        Err(std::io::Error::other("entropy unavailable"))
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        Err(std::io::Error::other("entropy unavailable"))
    }

    fn try_fill_bytes(&mut self, _destination: &mut [u8]) -> Result<(), Self::Error> {
        Err(std::io::Error::other("entropy unavailable"))
    }
}

/// The plain SHA-256 of `text` in lowercase hexadecimal: the revision before checklist G526.
fn plain_sha256(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

/// A revision is HMAC-SHA-256 in lowercase hexadecimal: RFC 4231's test cases 1 (a key of twenty
/// 0x0b bytes, "Hi There") and 2 (the key "Jefe", "what do ya want for nothing?"). Wrong behaviour
/// caught: another hash, the key left out, or uppercase digits.
#[test]
fn a_revision_is_the_hmac_sha256_of_the_text_under_the_key() {
    assert_eq!(
        keyed_revision(&[0x0b; 20], "Hi There"),
        "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
    );
    assert_eq!(
        keyed_revision(b"Jefe", "what do ya want for nothing?"),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
}

/// The revision that the web interface gives is not the text's plain SHA-256, which a client with
/// the redacted text could compute for each guess of the password, and the same text keeps its
/// revision while the runtime runs. Wrong behaviour caught (G526): the plain SHA-256, under which
/// the empty text's revision was e3b0c442...b855.
#[test]
fn a_revision_is_not_the_texts_plain_sha256_and_names_one_text() {
    for text in ["", WITH_PASSWORD] {
        let revision = text_revision(text);
        assert_ne!(revision, plain_sha256(text), "{text:?}");
        assert_eq!(revision.len(), 64, "{revision}");
        assert!(
            revision
                .chars()
                .all(|digit| digit.is_ascii_digit() || ('a'..='f').contains(&digit)),
            "{revision}"
        );
        assert_eq!(text_revision(text), revision, "{text:?}");
    }
    assert_ne!(
        text_revision(""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

/// A change of any one byte of the text, the password's among them, gives another revision, and
/// no two of those texts share one. Wrong behaviour caught: a revision of the redacted text or of
/// the configuration as rendered, which a change of the password or of a comment leaves as it was.
#[test]
fn a_revision_changes_with_every_byte_of_the_text_secrets_included() {
    let mut revisions = std::collections::BTreeSet::from([text_revision(WITH_PASSWORD)]);
    for index in 0..WITH_PASSWORD.len() {
        let mut changed = WITH_PASSWORD.as_bytes().to_vec();
        changed[index] = if changed[index] == b'#' { b'!' } else { b'#' };
        let changed = String::from_utf8(changed).expect("ASCII stays UTF-8");
        assert!(
            revisions.insert(text_revision(&changed)),
            "byte {index} changed: {changed:?}"
        );
    }
    assert_eq!(revisions.len(), WITH_PASSWORD.len() + 1);
}

/// The revision key is 32 bytes of the operating system's secure random source: here a source that
/// gives only 0xa5. Wrong behaviour caught: a shorter key, or one that is not drawn from the source.
#[test]
fn a_revision_key_is_32_bytes_of_the_random_source() {
    assert_eq!(
        revision_key_from(&mut FillRng(0xa5)).expect("a key"),
        [0xa5; 32]
    );
}

/// A random source that fails gives no key, and so refuses a web server's start, with the cause.
/// Wrong behaviour caught: a key of zero bytes, the same in every run, which a client could use to
/// compute every revision itself.
#[test]
fn a_random_source_that_fails_gives_no_revision_key() {
    let error = revision_key_from(&mut FailingRng).expect_err("no key");
    assert_eq!(
        error.to_string(),
        "control error 'operating-system secure random source failed: entropy unavailable'"
    );
}
