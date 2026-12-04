//! Signing a program image (specification 44 §5.11): the project's key, or the user's own, which
//! the first signing creates of an Ed25519 and an SLH-DSA key, readable by its owner alone, and
//! which no tool prints, fills the image's `SIGN` section with the Ed25519ph signature, and for a
//! key of both the HashSLH-DSA signature too, over the SHA-512 of every byte before it, then checks
//! the image as a device would against the key's own public keys; and the keys this computer
//! trusts, from the `device.toml` of truST's configuration folder.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

use serde::Deserialize;
use sha2::{Digest as _, Sha512};
use trust_runtime_core::native::image::Image;
use trust_runtime_core::native::signature::{
    check, reserve_sign, TrustedKey, CONTEXT, ED25519PH, ED25519PH_SLH_DSA, HYBRID_SIGN_BYTES,
    SIGN_BYTES,
};
use trust_signer::{SigningKey, Zeroizing};

use super::settings::signing_key_setting;
use super::NativeError;

/// The file of the user's own signing key in truST's configuration folder.
const USER_KEY_FILE: &str = "signing-key.pem";

/// The file of a computer's device settings in truST's configuration folder.
const DEVICE_FILE: &str = "device.toml";

/// truST's configuration folder of the user: `$XDG_CONFIG_HOME/trust`, else `~/.config/trust`, on
/// Linux; `~/Library/Application Support/trust` on macOS; `%APPDATA%\trust` on Windows.
#[must_use]
pub fn config_folder() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(|folder| PathBuf::from(folder).join("trust"))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join("Library/Application Support/trust"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|folder| !folder.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
            .map(|folder| folder.join("trust"))
    }
}

/// The signing key of the project in folder `root`: the key file `[signing] key` of its settings
/// names, which must exist, or else the user's own key, created on first use.
///
/// # Errors
///
/// [`NativeError::Signing`] for a key file that cannot be read or is no key file (see
/// [`read_key`]), a user without a configuration folder, or a key that cannot be created.
pub fn project_key(root: &Path) -> Result<SigningKey, NativeError> {
    match signing_key_setting(root)? {
        Some(path) => read_key(&path),
        None => user_key(),
    }
}

/// The user's own signing key, `signing-key.pem` in truST's configuration folder, which the first
/// call creates of both keys. A key file that an earlier release created holds an Ed25519 key
/// alone, and stays so: no tool rewrites a key file, since a key copied to several computers would
/// get another SLH-DSA key on each (specification 44 §5.11).
///
/// # Errors
///
/// As [`project_key`].
pub fn user_key() -> Result<SigningKey, NativeError> {
    let path = config_folder()
        .ok_or_else(|| {
            NativeError::Signing(String::from(
                "the user has no configuration folder for a signing key",
            ))
        })?
        .join(USER_KEY_FILE);
    if path.is_file() {
        return read_key(&path);
    }
    // Two builds may make the key at once: the one that links its file second reads the first's.
    create_key(&path).or_else(|error| {
        if path.is_file() {
            read_key(&path)
        } else {
            Err(error)
        }
    })
}

/// The signing key of the key file at `path` (specification 44 §5.11): an Ed25519 key in PKCS#8
/// PEM, alone or with an SLH-DSA-SHA2-128s key in PKCS#8 PEM.
///
/// # Errors
///
/// [`NativeError::Signing`] for a file that cannot be read or is no key file, naming the file and
/// what it holds.
pub fn read_key(path: &Path) -> Result<SigningKey, NativeError> {
    // The file's text is wiped when it is let go, as the key's own buffers are.
    let text = std::fs::read_to_string(path)
        .map(Zeroizing::new)
        .map_err(|error| NativeError::Signing(format!("{}: {error}", path.display())))?;
    SigningKey::from_pem(&text)
        .map_err(|error| NativeError::Signing(format!("{} {error}", path.display())))
}

/// A new signing key of both, an Ed25519 and an SLH-DSA-SHA2-128s key, in a new key file at
/// `path`, readable by its owner alone; a file that exists is never replaced. The key is written
/// whole into a file of this call beside `path`, on disk, and linked to `path` only then, so
/// that no reader, and no crash, leaves half a key there.
///
/// # Errors
///
/// [`NativeError::Signing`] when the system gives no random bytes, the file cannot be written, or
/// `path` exists.
pub fn create_key(path: &Path) -> Result<SigningKey, NativeError> {
    let failed =
        |error: std::io::Error| NativeError::Signing(format!("{}: {error}", path.display()));
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let key = SigningKey::generate().map_err(|error| NativeError::Signing(error.to_string()))?;
    let pem = key
        .to_pem()
        .map_err(|error| NativeError::Signing(format!("the new key: {error}")))?;
    let written = written_file(path);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let linked = options
        .open(&written)
        .and_then(|mut file| {
            std::io::Write::write_all(&mut file, pem.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| std::fs::hard_link(&written, path));
    let _ = std::fs::remove_file(&written);
    linked.map_err(failed)?;
    Ok(key)
}

/// The file that a call of [`create_key`] writes its new key to, beside `path`: of this process and
/// of this call, so that two calls never write, or remove, one file, two threads of a process
/// among them.
fn written_file(path: &Path) -> PathBuf {
    static CALLS: AtomicU64 = AtomicU64::new(0);
    let mut name = path.as_os_str().to_os_string();
    name.push(format!(
        ".{}.{}.new",
        std::process::id(),
        CALLS.fetch_add(1, Ordering::Relaxed)
    ));
    PathBuf::from(name)
}

/// Signs `image` with `key` in place (specification 44 §5.11): its `SIGN` section, made as long as
/// the key's algorithm needs at the end of the image, takes the algorithm, the public keys and the
/// signatures, with the image's context, over the SHA-512 of every byte before the section: the
/// Ed25519ph signature, algorithm 2, for an Ed25519 key alone, and with the HashSLH-DSA signature,
/// algorithm 3, for a key of both. The signed image is then checked as a device checks it, against
/// the key's own public keys, so that no image leaves here that a device trusting the key refuses.
///
/// # Errors
///
/// [`NativeError::Image`] for bytes that are no image, or an image without a `SIGN` section at its
/// end; [`NativeError::Signing`] for a key whose signature does not verify under its own public
/// keys, as one whose key file's SLH-DSA public key is damaged.
pub fn sign(image: &mut Vec<u8>, key: &SigningKey) -> Result<(), NativeError> {
    let slh_dsa_key = key.slh_dsa_public_key();
    let (algorithm, length) = if slh_dsa_key.is_some() {
        (ED25519PH_SLH_DSA, HYBRID_SIGN_BYTES)
    } else {
        (ED25519PH, SIGN_BYTES)
    };
    let start =
        reserve_sign(image, length).map_err(|error| NativeError::Image(error.to_string()))?;
    let signatures = key
        .sign(Sha512::new_with_prefix(&image[..start]), CONTEXT)
        .map_err(|error| NativeError::Image(format!("the image cannot be signed: {error}")))?;
    // The algorithm, the Ed25519 key, for algorithm 3 the SLH-DSA key, the Ed25519ph signature,
    // and for algorithm 3 the SLH-DSA signature.
    let mut content = Vec::with_capacity(length);
    content.extend_from_slice(&algorithm.to_le_bytes());
    content.extend_from_slice(&key.ed25519_public_key());
    content.extend_from_slice(slh_dsa_key.as_ref().map_or(&[][..], |public| &public[..]));
    content.extend_from_slice(&signatures.ed25519);
    content.extend_from_slice(signatures.slh_dsa.as_deref().unwrap_or_default());
    if content.len() != length {
        return Err(NativeError::Image(format!(
            "a signature of {} bytes does not fill SIGN's {length}",
            content.len()
        )));
    }
    image[start..].copy_from_slice(&content);
    let own = TrustedKey::Signer {
        ed25519: key.ed25519_public_key(),
        slh_dsa: slh_dsa_key,
    };
    let signed = Image::parse(image).map_err(|error| NativeError::Image(error.to_string()))?;
    check(&signed, &[own]).map_err(|_| {
        NativeError::Signing(String::from(
            "the image signed with this key does not verify under the key's own public keys, so no \
             device that trusts the key would admit it: the key file is damaged",
        ))
    })
}

/// The public key of `key` as a device's list of trusted keys takes it (specification 44 §5.11):
/// 64 hexadecimal digits, the Ed25519 public key, for an Ed25519 key alone, and 128, the Ed25519
/// public key and then the SLH-DSA public key, for a key of both.
#[must_use]
pub fn trusted_key_text(key: &SigningKey) -> String {
    let mut text = hex::encode(key.ed25519_public_key());
    if let Some(public) = key.slh_dsa_public_key() {
        text.push_str(&hex::encode(public));
    }
    text
}

/// The part of `device.toml` a computer reads.
#[derive(Default, Deserialize)]
struct DeviceFile {
    #[serde(default)]
    signing: DeviceSigning,
}

#[derive(Default, Deserialize)]
struct DeviceSigning {
    #[serde(default)]
    trusted_keys: Vec<String>,
}

/// The keys `[signing] trusted_keys` of the device settings file at `path` names, each 64
/// hexadecimal digits, an Ed25519 public key, or 128, the same signer's Ed25519 and SLH-DSA public
/// keys (specification 44 §5.11); none without the file.
///
/// # Errors
///
/// [`NativeError::Signing`] for a file that cannot be read, is not TOML, or names a key that is
/// not 64 or 128 hexadecimal digits.
pub fn trusted_keys_in(path: &Path) -> Result<Vec<TrustedKey>, NativeError> {
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let invalid = |detail: String| NativeError::Signing(format!("{}: {detail}", path.display()));
    let text = std::fs::read_to_string(path).map_err(|error| invalid(error.to_string()))?;
    let file: DeviceFile = toml::from_str(&text).map_err(|error| invalid(error.to_string()))?;
    file.signing
        .trusted_keys
        .iter()
        .map(|text| {
            TrustedKey::parse(text.trim()).ok_or_else(|| {
                invalid(format!(
                    "the trusted key '{text}' is not 64 or 128 hexadecimal digits"
                ))
            })
        })
        .collect()
}

/// The keys this computer trusts (specification 44 §5.11): those of the `device.toml` in truST's
/// configuration folder of the user that runs trust-runtime, read once; none without the file.
///
/// # Errors
///
/// [`NativeError::Signing`] for a file that cannot be read or a key it names that is not one, every
/// time it is asked, so that a computer whose trust cannot be read admits no image.
pub fn computer_trusted_keys() -> Result<&'static [TrustedKey], NativeError> {
    static TRUSTED: OnceLock<Result<&'static [TrustedKey], String>> = OnceLock::new();
    TRUSTED
        .get_or_init(|| {
            let keys = match config_folder() {
                Some(folder) => trusted_keys_in(&folder.join(DEVICE_FILE)),
                None => Ok(Vec::new()),
            };
            keys.map(|keys| &*Box::leak(keys.into_boxed_slice()))
                .map_err(|error| error.to_string())
        })
        .clone()
        .map_err(NativeError::Signing)
}

#[cfg(test)]
#[path = "signing/tests.rs"]
mod tests;
