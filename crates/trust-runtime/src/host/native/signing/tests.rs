//! The signing keys and the trusted keys of specification 44 §5.11.

use trust_runtime_core::native::image::{ImageWriter, SectionId, Target, TABLE_PREFIX_BYTES};

use super::*;

/// An image as the build writes it before signing: every section an image must have, an empty
/// table, and `SIGN` unsigned, 100 bytes (specification 44 §5.2, §5.11).
fn unsigned_image() -> Vec<u8> {
    let mut writer = ImageWriter::new(
        Target::X86_64,
        u16::try_from(trust_plc_abi::INTERFACE_VERSION).unwrap_or(u16::MAX),
    );
    for id in SectionId::ALL.into_iter().filter(|id| id.required()) {
        writer.section(id, vec![0; TABLE_PREFIX_BYTES]);
    }
    writer.section(SectionId::Sign, vec![0; SIGN_BYTES]);
    writer.finish().expect("the image writes")
}

/// A new, empty folder of its own, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = trust_test_support::unique_temp_path(&format!(
            "trust-signing-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        std::fs::create_dir_all(&path).expect("a test folder");
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Specification 44 §5.11: a new key is of both, an Ed25519 key and an SLH-DSA-SHA2-128s key, two
/// PKCS#8 PEM documents, readable by its owner alone on Unix, which reads back as the same keys; a
/// file that exists is never replaced. Catches a new key of Ed25519 alone, a key file others can
/// read, a format `openssl` does not write, and a second key over the first, which would orphan
/// every image the first signed.
#[test]
fn a_new_key_is_of_both_its_owners_alone_and_reads_back() {
    let folder = Folder::new("create");
    let path = folder.0.join("keys").join("signing-key.pem");
    let key = create_key(&path).expect("the key is made");
    assert!(key.is_hybrid(), "a new key is of both");
    let text = std::fs::read_to_string(&path).expect("the key file");
    assert!(
        text.starts_with("-----BEGIN PRIVATE KEY-----"),
        "{}",
        text.lines().next().unwrap_or("")
    );
    assert_eq!(
        text.matches("-----BEGIN PRIVATE KEY-----").count(),
        2,
        "two documents"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path)
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
    let read = read_key(&path).expect("the key reads");
    assert_eq!(read.ed25519_public_key(), key.ed25519_public_key());
    assert_eq!(read.slh_dsa_public_key(), key.slh_dsa_public_key());
    assert_eq!(
        trusted_key_text(&read).len(),
        128,
        "a device lists both keys"
    );
    assert!(
        create_key(&path).is_err(),
        "an existing key is never replaced"
    );
    let kept = read_key(&path).expect("the first key stays");
    assert_eq!(kept.ed25519_public_key(), key.ed25519_public_key());
    assert_eq!(kept.slh_dsa_public_key(), key.slh_dsa_public_key());
}

/// Specification 44 §5.11: a project that names its key, relative to its folder, signs with that
/// key, which must exist: a missing named key is an error naming its path, never a new key in the
/// project folder. Catches a key made where a shared project would carry it.
#[test]
fn a_project_signs_with_the_key_it_names() {
    let project = Folder::new("project");
    std::fs::write(
        project.0.join("trust-lsp.toml"),
        "[signing]\nkey = \"keys/site.pem\"\n",
    )
    .expect("the settings");
    let missing = project_key(&project.0).expect_err("a named key must exist");
    assert!(missing.to_string().contains("site.pem"), "{missing}");
    assert!(
        !project.0.join("keys").exists(),
        "no key is made in the project"
    );
    let key = create_key(&project.0.join("keys").join("site.pem")).expect("the site key");
    let named = project_key(&project.0).expect("the named key");
    assert_eq!(named.ed25519_public_key(), key.ed25519_public_key());
    assert_eq!(named.slh_dsa_public_key(), key.slh_dsa_public_key());
}

/// Specification 44 §5.11: a computer trusts the keys of `[signing] trusted_keys` in its
/// `device.toml`, each 64 hexadecimal digits, an Ed25519 public key, or 128, the same signer's
/// Ed25519 and SLH-DSA public keys; without the file it trusts none, and a key of other digits is an
/// error. Catches a malformed key skipped silently, which would leave the device trusting fewer
/// keys than its owner wrote, or none at all, and a pair read as one key or not read.
#[test]
fn a_computer_trusts_the_keys_of_its_device_file() {
    let folder = Folder::new("device");
    let path = folder.0.join("device.toml");
    assert_eq!(trusted_keys_in(&path).expect("no file"), Vec::new());
    std::fs::write(
        &path,
        format!(
            "[signing]\ntrusted_keys = [\"{}\", \"{}\"]\n",
            "11".repeat(32),
            "AB".repeat(32) + &"cd".repeat(32)
        ),
    )
    .expect("the device file");
    assert_eq!(
        trusted_keys_in(&path).expect("two keys"),
        vec![
            TrustedKey::Signer {
                ed25519: [0x11; 32],
                slh_dsa: None
            },
            TrustedKey::Signer {
                ed25519: [0xAB; 32],
                slh_dsa: Some([0xCD; 32])
            }
        ]
    );
    for wrong in ["1234".to_string(), "11".repeat(33), "zz".repeat(32)] {
        std::fs::write(&path, format!("[signing]\ntrusted_keys = [\"{wrong}\"]\n"))
            .expect("the device file");
        let error = trusted_keys_in(&path).expect_err("a wrong key");
        assert!(
            error
                .to_string()
                .contains("is not 64 or 128 hexadecimal digits"),
            "{error}"
        );
    }
}

/// Specification 44 §5.11: a key of both signs with algorithm 3, its `SIGN` 7,988 bytes, and an
/// Ed25519 key alone with algorithm 2, 100 bytes, and the check a device runs admits each image
/// against the digits that the build reports for its key. Catches the parts of `SIGN` written in
/// another order, which no device verifies, here without the toolchain that the end-to-end tests
/// of `native_signing` need.
#[test]
fn a_device_admits_what_each_key_signs_against_the_digits_it_reports() {
    let keys = [
        (
            SigningKey::hybrid(&[0x42; 32], &[0x24; 48]),
            ED25519PH_SLH_DSA,
            HYBRID_SIGN_BYTES,
        ),
        (SigningKey::ed25519(&[0x42; 32]), ED25519PH, SIGN_BYTES),
    ];
    for (key, algorithm, length) in keys {
        let mut image = unsigned_image();
        sign(&mut image, &key).expect("it signs");
        let parsed = Image::parse(&image).expect("the signed image parses");
        let section = parsed.section(SectionId::Sign).expect("a SIGN section");
        let start = usize::try_from(section.offset).expect("an offset");
        assert_eq!(usize::try_from(section.length).ok(), Some(length));
        assert_eq!(image[start..start + 4], algorithm.to_le_bytes());
        let trusted = TrustedKey::parse(&trusted_key_text(&key)).expect("the digits parse");
        assert_eq!(check(&parsed, &[trusted]), Ok(()), "algorithm {algorithm}");
    }
}

/// Specification 44 §5.11: a key file whose SLH-DSA public key does not belong to its private key,
/// here with the last base64 digit of its SLH-DSA document changed, which changes the last byte of
/// PK.root (FIPS 205 §9.1; the document's 84 bytes of DER take 112 digits and no padding), still
/// reads as a key of both, but what it signs verifies under no public key it reports, so the tool
/// refuses the image, as every device would. Catches a build that reports the key's 128 digits as
/// trusted and writes an image that every device then refuses.
#[test]
fn a_key_file_whose_slh_dsa_public_key_is_damaged_signs_nothing() {
    let file = SigningKey::hybrid(&[0x42; 32], &[0x24; 48])
        .to_pem()
        .expect("the key encodes");
    let end = file
        .rfind("\n-----END PRIVATE KEY-----")
        .expect("the SLH-DSA document ends the file");
    let last = file[..end].chars().last().expect("a base64 digit");
    assert_ne!(last, '=', "no padding");
    let changed = if last == 'A' { 'B' } else { 'A' };
    let damaged = format!("{}{changed}{}", &file[..end - 1], &file[end..]);
    let key = SigningKey::from_pem(&damaged).expect("the damaged file reads as a key of both");
    assert!(key.is_hybrid());
    let mut image = unsigned_image();
    match sign(&mut image, &key) {
        Err(NativeError::Signing(message)) => assert_eq!(
            message,
            "the image signed with this key does not verify under the key's own public keys, so \
             no device that trusts the key would admit it: the key file is damaged"
        ),
        other => panic!("{other:?}"),
    }
}

/// Two calls of one process write their new keys to files of their own, beside the key file,
/// before linking them to it. Catches a file named by the process alone, which two first builds in
/// one process shared: the second's `create_new` failed, its clean-up removed the first's file, and
/// neither made the key.
#[test]
fn each_new_key_is_written_to_a_file_of_its_own() {
    let path = Path::new("folder").join(USER_KEY_FILE);
    let first = written_file(&path);
    let second = written_file(&path);
    assert_ne!(first, second);
    for file in [first, second] {
        assert_eq!(file.parent(), path.parent());
        let name = file
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        assert!(name.starts_with("signing-key.pem."), "{name}");
    }
}
