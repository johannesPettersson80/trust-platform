//! Security roles and authorization helpers.

#![allow(missing_docs)]

pub mod pairing;

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};

use crate::config::{TlsConfig, TlsMode};
use crate::error::RuntimeError;

// Roles, the role each control request needs (the operation registry) and the secret comparison
// are shared runtime code (spec 34 ARCH-11). Tools read a request's role here instead of keeping
// a copy of the registry.
pub use trust_runtime_services::access::{
    constant_time_eq, required_role_for_control_request, AccessRole,
};

/// The configuration keys that name a secret value: a credential that read surfaces never return
/// (specification 11, §6.9.7), and that the language server's channel names as credentials
/// (specification 25 §6.4).
pub const SECRET_PARAM_KEYS: [&str; 8] = [
    "password",
    "auth_token",
    "token",
    "credential",
    "credentials",
    "secret",
    "client_secret",
    "private_key",
];

/// The marker that stands for a stored secret where a client reads it, and that keeps the stored
/// value where a client saves it (specification 11, "Fleet endpoint parameters").
pub use crate::io::kept_secrets::SECRET_MARKER;

/// Whether a configuration key names a secret value ([`SECRET_PARAM_KEYS`]). Matched
/// ASCII-case-insensitively.
pub fn is_secret_param_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    SECRET_PARAM_KEYS.contains(&key.as_str())
}

#[derive(Debug, Clone)]
pub struct TlsMaterials {
    pub cert_path: PathBuf,
    pub key_path: PathBuf,
    pub ca_path: Option<PathBuf>,
    pub certificate_pem: Vec<u8>,
    pub private_key_pem: Vec<u8>,
    pub ca_pem: Vec<u8>,
}

impl TlsMaterials {
    #[must_use]
    pub fn tiny_http_ssl_config(&self) -> tiny_http::SslConfig {
        tiny_http::SslConfig {
            certificate: self.certificate_pem.clone(),
            private_key: self.private_key_pem.clone(),
        }
    }
}

pub fn load_tls_materials(
    config: &TlsConfig,
    project_root: Option<&Path>,
) -> Result<Option<TlsMaterials>, RuntimeError> {
    if matches!(config.mode, TlsMode::Disabled) {
        return Ok(None);
    }
    let cert_path = resolve_tls_path(
        config
            .cert_path
            .as_ref()
            .ok_or_else(|| RuntimeError::ControlError("missing tls cert_path".into()))?,
        project_root,
    )?;
    let key_path = resolve_tls_path(
        config
            .key_path
            .as_ref()
            .ok_or_else(|| RuntimeError::ControlError("missing tls key_path".into()))?,
        project_root,
    )?;
    let ca_path = config
        .ca_path
        .as_ref()
        .map(|path| resolve_tls_path(path, project_root))
        .transpose()?;
    let certificate_pem = std::fs::read(&cert_path).map_err(|err| {
        RuntimeError::ControlError(format!("read tls cert '{}': {err}", cert_path.display()).into())
    })?;
    let private_key_pem = std::fs::read(&key_path).map_err(|err| {
        RuntimeError::ControlError(format!("read tls key '{}': {err}", key_path.display()).into())
    })?;
    let ca_pem = if let Some(path) = ca_path.as_ref() {
        std::fs::read(path).map_err(|err| {
            RuntimeError::ControlError(format!("read tls ca '{}': {err}", path.display()).into())
        })?
    } else {
        certificate_pem.clone()
    };

    Ok(Some(TlsMaterials {
        cert_path,
        key_path,
        ca_path,
        certificate_pem,
        private_key_pem,
        ca_pem,
    }))
}

pub fn rustls_server_config(
    materials: &TlsMaterials,
) -> Result<Arc<rustls::ServerConfig>, RuntimeError> {
    let certs = parse_pem_certs(&materials.certificate_pem, "tls certificate")?;
    let key = parse_pem_key(&materials.private_key_pem, "tls private key")?;
    let config = rustls::ServerConfig::builder_with_provider(tls_crypto_provider())
        .with_safe_default_protocol_versions()
        .map_err(|err| {
            RuntimeError::ControlError(format!("build tls server config: {err}").into())
        })?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|err| {
            RuntimeError::ControlError(format!("build tls server config: {err}").into())
        })?;
    Ok(Arc::new(config))
}

/// The SHA-256 sum of the certificate that a runtime presents, the first of `materials`' certificate
/// file, as 64 lowercase hexadecimal digits: the sum that a `tls://` control endpoint publishes in
/// the endpoint file and that a client pins (specification 11, 6.8.0b).
pub fn certificate_sha256(materials: &TlsMaterials) -> Result<String, RuntimeError> {
    let certs = parse_pem_certs(&materials.certificate_pem, "tls certificate")?;
    Ok(trust_runtime_client::certificate_sha256(certs[0].as_ref()))
}

pub fn rustls_client_config(
    materials: &TlsMaterials,
) -> Result<Arc<rustls::ClientConfig>, RuntimeError> {
    let certs = parse_pem_certs(&materials.ca_pem, "tls ca certificate")?;
    let mut roots = rustls::RootCertStore::empty();
    for cert in certs {
        roots.add(cert).map_err(|err| {
            RuntimeError::ControlError(format!("invalid tls ca certificate: {err}").into())
        })?;
    }
    let config = rustls::ClientConfig::builder_with_provider(tls_crypto_provider())
        .with_safe_default_protocol_versions()
        .map_err(|err| {
            RuntimeError::ControlError(format!("build tls client config: {err}").into())
        })?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

/// The provider of every rustls configuration that truST builds: aws-lc-rs, whose key exchange
/// offers the hybrid post-quantum X25519MLKEM768 first, then X25519, secp256r1 and secp384r1
/// (specification 11, 6.9.6). Each configuration names it, so that none depends on the process's
/// default provider, which a library may have installed as another one.
pub fn tls_crypto_provider() -> Arc<rustls::crypto::CryptoProvider> {
    static PROVIDER: OnceLock<Arc<rustls::crypto::CryptoProvider>> = OnceLock::new();
    PROVIDER
        .get_or_init(|| Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .clone()
}

/// The certificates that this computer's system trusts, read once per process with
/// rustls-native-certs: the system's certificate store on Windows and macOS, and on Linux the files
/// that OpenSSL reads, or those that `SSL_CERT_FILE` and `SSL_CERT_DIR` name. PostgreSQL trusts
/// them beside its CA file, and the language server's connection to the simulator trusts them
/// alone (specification 11, 6.9.6). A certificate that rustls cannot read is left out, and a store
/// that cannot be read gives none.
pub fn system_root_certificates() -> &'static rustls::RootCertStore {
    static ROOTS: OnceLock<rustls::RootCertStore> = OnceLock::new();
    ROOTS.get_or_init(|| {
        let mut roots = rustls::RootCertStore::empty();
        roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
        roots
    })
}

/// The TLS settings of an HTTPS request that truST makes with ureq: rustls with
/// [`tls_crypto_provider`], and the public roots unless the caller names others.
pub fn https_tls_config() -> ureq::tls::TlsConfigBuilder {
    ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(tls_crypto_provider())
}

/// An agent with ureq's defaults but for its TLS, which [`https_tls_config`] gives.
pub fn https_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(https_tls_config().build())
        .build()
        .into()
}

/// Installs aws-lc-rs as the process's rustls crypto provider, unless one is installed, for the
/// libraries that build their TLS configurations with the process's provider: Zenoh, which installs
/// ring as that provider when it opens a TLS connection before anything else installed one, and
/// SQL Server's (specification 11, 6.9.6).
pub(crate) fn ensure_rustls_crypto_provider() -> Result<(), RuntimeError> {
    static INSTALL_RESULT: OnceLock<Result<(), String>> = OnceLock::new();
    let result = INSTALL_RESULT.get_or_init(|| {
        if rustls::crypto::CryptoProvider::get_default().is_some() {
            return Ok(());
        }
        rustls::crypto::aws_lc_rs::default_provider()
            .install_default()
            .map_err(|_| "install default rustls crypto provider (aws-lc-rs)".to_string())
    });
    result
        .as_ref()
        .map_err(|message| RuntimeError::ControlError(message.clone().into()))
        .map(|_| ())
}

fn resolve_tls_path(path: &Path, project_root: Option<&Path>) -> Result<PathBuf, RuntimeError> {
    if path.is_absolute() {
        return Ok(path.to_path_buf());
    }
    let root = project_root.ok_or_else(|| {
        RuntimeError::ControlError("relative tls path requires project root".into())
    })?;
    Ok(root.join(path))
}

fn parse_pem_certs(pem: &[u8], label: &str) -> Result<Vec<CertificateDer<'static>>, RuntimeError> {
    let certs = CertificateDer::pem_slice_iter(pem)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| RuntimeError::ControlError(format!("parse {label}: {err}").into()))?;
    if certs.is_empty() {
        return Err(RuntimeError::ControlError(
            format!("parse {label}: no certificates found").into(),
        ));
    }
    Ok(certs)
}

fn parse_pem_key(pem: &[u8], label: &str) -> Result<PrivateKeyDer<'static>, RuntimeError> {
    PrivateKeyDer::from_pem_slice(pem)
        .map_err(|err| RuntimeError::ControlError(format!("parse {label}: {err}").into()))
}

#[cfg(test)]
#[path = "contract_tests.rs"]
mod contract_tests;

/// The key exchange groups that the runtime's TLS clients offer, as a test listener reads them
/// (specification 11, 6.9.6).
#[cfg(test)]
pub(crate) mod client_hello_recorder {
    include!("../../../../../tests/support/client_hello_recorder.rs");
}
