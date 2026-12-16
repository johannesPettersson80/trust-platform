//! `trust-runtime tls generate`: the self-signed certificate of a runtime's `tls://` control
//! endpoint (specification 11, 6.8.0b).
//!
//! The command makes a new ECDSA P-256 key and a certificate for it that is valid for ten years from
//! the start of the day before it is made, and that names the computer's host name, `localhost` and
//! the addresses of `--address`. It writes the files that `[runtime.tls]` takes, `cert.pem` and
//! `key.pem` in the project's `.trust-runtime/tls` folder, the key readable by its owner alone on
//! Unix-like systems, and it prints the certificate's SHA-256 sum on a line of its own, so that a
//! client can pin it (`ctl --cert-sha256`). It writes nothing else to the output: its remarks go to
//! the error output.

use std::net::IpAddr;
use std::path::Path;

use anyhow::{bail, Context};
use rcgen::{
    CertificateParams, DistinguishedName, DnType, ExtendedKeyUsagePurpose, KeyPair,
    KeyUsagePurpose, PKCS_ECDSA_P256_SHA256,
};
use time::{Duration, OffsetDateTime, Time};
use trust_runtime::control::endpoint::{
    ensure_endpoint_dir_ignored, write_private_file, ENDPOINT_DIR, ENDPOINT_DIR_GITIGNORE,
};
use trust_runtime::discovery::mdns_host_name;

use crate::cli::TlsAction;

/// The folder of the certificate and the key, in the project's `.trust-runtime` folder.
const TLS_DIR: &str = "tls";
/// The certificate's file.
const CERT_FILE: &str = "cert.pem";
/// The key's file.
const KEY_FILE: &str = "key.pem";
/// The subject of the certificate, which names no one: a client that verifies it pins its sum or
/// checks the names that follow.
const SUBJECT_COMMON_NAME: &str = "truST runtime";

/// Runs `trust-runtime tls`.
pub fn run_tls(action: TlsAction) -> anyhow::Result<()> {
    match action {
        TlsAction::Generate {
            project,
            address,
            force,
        } => generate(&project, &address, force),
    }
}

/// The certificate and key that a run of `tls generate` makes.
struct Generated {
    certificate_pem: String,
    key_pem: String,
    /// The SHA-256 sum of the certificate's DER bytes, 64 lowercase hexadecimal digits.
    sha256: String,
    /// The names of the certificate, as they are listed to the person who runs the command.
    names: Vec<String>,
}

fn generate(project: &Path, addresses: &[String], force: bool) -> anyhow::Result<()> {
    if !project.is_dir() {
        bail!("{} is not a project folder", project.display());
    }
    let folder = project.join(ENDPOINT_DIR).join(TLS_DIR);
    let (cert_path, key_path) = (folder.join(CERT_FILE), folder.join(KEY_FILE));
    refuse_to_replace(&[cert_path.as_path(), key_path.as_path()], force)?;
    let host = computer_host_name();
    let names = certificate_names(host.as_deref(), addresses)?;
    let generated = make_certificate(&names, OffsetDateTime::now_utc())?;
    write_files(&folder, &generated, &cert_path, &key_path)?;
    if let Err(error) = ensure_endpoint_dir_ignored(project, ENDPOINT_DIR_GITIGNORE) {
        eprintln!(
            "warning: the key is in {ENDPOINT_DIR}/{TLS_DIR}, and {}/.gitignore could not be made to \
             list it: {error}",
            project.display()
        );
    }
    eprintln!(
        "wrote {} and {} for {}",
        cert_path.display(),
        key_path.display(),
        generated.names.join(", ")
    );
    eprintln!(
        "name them in runtime.toml: [runtime.tls] mode = \"self-managed\", cert_path = \
         \"{ENDPOINT_DIR}/{TLS_DIR}/{CERT_FILE}\", key_path = \"{ENDPOINT_DIR}/{TLS_DIR}/{KEY_FILE}\""
    );
    eprintln!("the certificate's SHA-256 sum, which `ctl --cert-sha256` pins:");
    outln!("{}", generated.sha256);
    Ok(())
}

/// The computer's host name, when it can be a name of a certificate: a name of ASCII characters
/// alone. Any other name is left out, with a note, and the certificate still serves a client that
/// pins it.
fn computer_host_name() -> Option<String> {
    let name = mdns_host_name();
    if name.is_empty() || !name.is_ascii() {
        eprintln!("warning: the computer's host name is left out of the certificate: {name:?} is not ASCII");
        return None;
    }
    Some(name)
}

/// Refuses to replace a file that exists unless `force` says to.
fn refuse_to_replace(files: &[&Path], force: bool) -> anyhow::Result<()> {
    if force {
        return Ok(());
    }
    for file in files {
        if file.exists() {
            bail!(
                "{} exists; --force replaces the certificate and the key",
                file.display()
            );
        }
    }
    Ok(())
}

/// The names of the certificate: the computer's host name, `localhost` and each address, each once
/// and in that order. An address is an IPv4 or IPv6 address, written without brackets.
fn certificate_names(host: Option<&str>, addresses: &[String]) -> anyhow::Result<Vec<String>> {
    let mut names: Vec<String> = Vec::new();
    let mut add = |name: String| {
        if !names.iter().any(|known| known.eq_ignore_ascii_case(&name)) {
            names.push(name);
        }
    };
    if let Some(host) = host {
        add(host.to_string());
    }
    add("localhost".to_string());
    for text in addresses {
        let address: IpAddr = text.parse().map_err(|_| {
            anyhow::anyhow!("--address takes an IPv4 or IPv6 address, not {text:?}")
        })?;
        add(address.to_string());
    }
    Ok(names)
}

/// The validity of a certificate made at `now`: ten years from the start of the day before, in UTC.
/// A start on 29 February has no day ten years later in most years, and its end is then the days
/// that ten years have, less one or two.
fn validity(now: OffsetDateTime) -> (OffsetDateTime, OffsetDateTime) {
    let not_before = now.replace_time(Time::MIDNIGHT) - Duration::days(1);
    let not_after = not_before
        .replace_year(not_before.year() + 10)
        .unwrap_or_else(|_| not_before + Duration::days(3652));
    (not_before, not_after)
}

/// A new self-signed certificate for `names` with a new ECDSA P-256 key.
fn make_certificate(names: &[String], now: OffsetDateTime) -> anyhow::Result<Generated> {
    let mut params =
        CertificateParams::new(names.to_vec()).context("the names of the certificate")?;
    let mut subject = DistinguishedName::new();
    subject.push(DnType::CommonName, SUBJECT_COMMON_NAME);
    params.distinguished_name = subject;
    (params.not_before, params.not_after) = validity(now);
    // What a TLS server's certificate says it is for: signing the handshake, as a server.
    params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).context("make the key")?;
    let certificate = params.self_signed(&key).context("sign the certificate")?;
    Ok(Generated {
        certificate_pem: certificate.pem(),
        key_pem: key.serialize_pem(),
        sha256: trust_runtime_client::certificate_sha256(certificate.der().as_ref()),
        names: names.to_vec(),
    })
}

/// Writes the key and then the certificate into `folder`, which is made when it is missing and,
/// on Unix-like systems, readable by its owner alone. The key is written owner-only through a
/// file that is renamed over the old one. A certificate that cannot be written takes the key that
/// this run wrote with it, so that no key is left without its certificate.
fn write_files(
    folder: &Path,
    generated: &Generated,
    cert_path: &Path,
    key_path: &Path,
) -> anyhow::Result<()> {
    make_private_folder(folder)?;
    write_private_file(key_path, generated.key_pem.as_bytes())
        .with_context(|| format!("write {}", key_path.display()))?;
    if let Err(error) = std::fs::write(cert_path, generated.certificate_pem.as_bytes()) {
        let _ = std::fs::remove_file(key_path);
        return Err(error).with_context(|| format!("write {}", cert_path.display()));
    }
    Ok(())
}

/// Makes `folder`, and the folders above it that are missing, readable by their owner alone on
/// Unix-like systems.
fn make_private_folder(folder: &Path) -> anyhow::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(folder)
        .with_context(|| format!("create {}", folder.display()))
}
