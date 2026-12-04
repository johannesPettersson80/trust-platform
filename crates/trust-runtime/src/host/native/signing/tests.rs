//! The signing keys and the trusted keys of specification 44 §5.11.

use super::*;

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
