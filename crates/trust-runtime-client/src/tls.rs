//! The client's TLS to a `tls://` control endpoint (specification 11, 6.8.0b): the connection, the
//! trust of one pinned certificate, and the trust of the computer's root certificates when nothing
//! is pinned.
//!
//! The client takes the crypto provider that the runtime's own TLS takes, aws-lc-rs, and builds its
//! configuration with it, so that no setting of the process's default provider changes it.

use std::fmt;
use std::io;
use std::net::{SocketAddr, TcpStream};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{
    verify_tls12_signature, verify_tls13_signature, CryptoProvider, WebPkiSupportedAlgorithms,
};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    CertificateError, ClientConfig, ClientConnection, DigitallySignedStruct, Error as TlsError,
    OtherError, RootCertStore, SignatureScheme, StreamOwned,
};
use sha2::{Digest, Sha256};

use crate::connection::loopback_of_unspecified;
use crate::{resolve_socket_addr, ByteStream, ControlError};

/// The SHA-256 sum of the certificate whose DER bytes are `der`, as 64 lowercase hexadecimal
/// digits: the sum that a client pins and that a runtime publishes (specification 11, 6.8.0b).
#[must_use]
pub fn certificate_sha256(der: &[u8]) -> String {
    use std::fmt::Write as _;
    let digest: [u8; 32] = Sha256::digest(der).into();
    digest
        .iter()
        .fold(String::with_capacity(64), |mut text, byte| {
            // Writing into a String cannot fail.
            let _ = write!(text, "{byte:02x}");
            text
        })
}

/// `text` as a certificate's SHA-256 sum: exactly 64 hexadecimal digits of either case, returned as
/// lowercase digits. Anything else, a blank or a space around the digits included, gives `None`.
#[must_use]
pub fn parse_certificate_sha256(text: &str) -> Option<String> {
    (text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| text.to_ascii_lowercase())
}

/// The refusal of a certificate that is not the pinned one. It travels inside the TLS error of the
/// handshake, from where [`handshake_error`] takes it out to say it in the specification's words.
#[derive(Debug)]
struct NotThePinnedCertificate {
    presented: String,
    expected: String,
}

impl fmt::Display for NotThePinnedCertificate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the runtime's certificate is {}, not the expected {}; check the computer before you trust it",
            self.presented, self.expected
        )
    }
}

impl std::error::Error for NotThePinnedCertificate {}

/// Trusts exactly one certificate: the one whose DER bytes have the pinned SHA-256 sum, and checks
/// nothing else of it, as a self-signed certificate needs. The handshake signature is still
/// verified with the provider's algorithms against that certificate's key, so that only a server
/// that holds the key of the pinned certificate completes the handshake.
#[derive(Debug)]
struct PinnedCertificate {
    /// 64 lowercase hexadecimal digits.
    sum: String,
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for PinnedCertificate {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        let presented = certificate_sha256(end_entity.as_ref());
        if presented == self.sum {
            return Ok(ServerCertVerified::assertion());
        }
        Err(TlsError::InvalidCertificate(CertificateError::Other(
            OtherError(Arc::new(NotThePinnedCertificate {
                presented,
                expected: self.sum.clone(),
            })),
        )))
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// The crypto provider of the runtime's own TLS: aws-lc-rs.
fn provider() -> Arc<CryptoProvider> {
    static PROVIDER: OnceLock<Arc<CryptoProvider>> = OnceLock::new();
    PROVIDER
        .get_or_init(|| Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .clone()
}

/// 32 bytes of the crypto provider's secure random source as 64 lowercase hexadecimal digits.
pub(crate) fn random_hex() -> std::io::Result<String> {
    let mut bytes = [0; 32];
    provider()
        .secure_random
        .fill(&mut bytes)
        .map_err(|_| std::io::Error::other("the operating system gives no random bytes"))?;
    Ok(crate::trace::hex(&bytes))
}

/// The certificates that this computer trusts, read once: the system's store on Windows and macOS,
/// and on Linux the files that OpenSSL reads, or those that `SSL_CERT_FILE` and `SSL_CERT_DIR`
/// name. A certificate that rustls cannot read is left out, and a store that cannot be read gives
/// none, so that every certificate is then refused.
fn system_roots() -> Arc<RootCertStore> {
    static ROOTS: OnceLock<Arc<RootCertStore>> = OnceLock::new();
    ROOTS
        .get_or_init(|| {
            let mut roots = RootCertStore::empty();
            roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
            Arc::new(roots)
        })
        .clone()
}

/// The configuration of a connection: one that trusts the pinned certificate alone, or, without a
/// pin, one that verifies the certificate against the computer's roots and the host name.
fn client_config(pin: Option<&str>) -> Result<Arc<ClientConfig>, ControlError> {
    let provider = provider();
    let versions = ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|error| {
            ControlError::transport(format!("build the TLS configuration: {error}"))
        })?;
    let config = match pin {
        Some(sum) => versions
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(PinnedCertificate {
                sum: sum.to_string(),
                algorithms: provider.signature_verification_algorithms,
            }))
            .with_no_client_auth(),
        None => versions
            .with_root_certificates(system_roots())
            .with_no_client_auth(),
    };
    Ok(Arc::new(config))
}

/// The host of `address`, `host:port` or `[ipv6]:port`, without the brackets; `None` when the
/// port is missing or is not a port.
fn host_of(address: &str) -> Option<&str> {
    let (host, port) = address.rsplit_once(':')?;
    port.parse::<u16>().ok()?;
    let host = host
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(host);
    (!host.is_empty()).then_some(host)
}

/// The name that the certificate is checked for: the address itself for an IP address, else the
/// host name.
fn server_name(host: &str) -> Result<ServerName<'static>, ControlError> {
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return Ok(ServerName::from(ip));
    }
    ServerName::try_from(host.to_string())
        .map_err(|_| ControlError::transport(format!("{host} is not a host name or an address")))
}

/// The pinned certificate's refusal that ended a handshake with `error`, if one did.
fn mismatch(error: &io::Error) -> Option<&NotThePinnedCertificate> {
    let TlsError::InvalidCertificate(CertificateError::Other(other)) =
        error.get_ref()?.downcast_ref::<TlsError>()?
    else {
        return None;
    };
    other.0.downcast_ref()
}

/// The SHA-256 sum of the certificate that the server at `address` presents, for the user to
/// compare before it is trusted; `None` where nothing speaks TLS. No certificate has the empty sum
/// that is pinned here, so the handshake ends at the certificate and no request is ever sent.
pub(crate) fn presented_certificate(address: &str, timeout: Duration) -> Option<String> {
    let (name, socket) = dial_target(address).ok()?;
    let mut stream = TcpStream::connect_timeout(&socket, timeout).ok()?;
    stream.set_timeout(timeout).ok()?;
    let mut connection = ClientConnection::new(client_config(Some("")).ok()?, name).ok()?;
    while connection.is_handshaking() {
        if let Err(error) = connection.complete_io(&mut stream) {
            return mismatch(&error).map(|refused| refused.presented.clone());
        }
    }
    None
}

/// The error of a handshake that failed with `error`: the specification's words for a certificate
/// that is not the pinned one, the client's own words for a wait that ran out, and the TLS error
/// otherwise.
fn handshake_error(address: &str, timeout: Duration, error: &io::Error) -> ControlError {
    if let Some(mismatch) = mismatch(error) {
        return ControlError::Transport {
            message: mismatch.to_string(),
            kind: Some(io::ErrorKind::InvalidData),
        };
    }
    let ran_out = matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    );
    // Something accepted the connection, so the wait that ran out is a read that waited out, the
    // kind that a read gives on Unix, and not the `TimedOut` of a connection that nothing accepted:
    // only such a connection tells a runtime that is not running (specification 11, 6.8.0a), while
    // a stop asks again after a read that waited out (6.8.3).
    if ran_out && error.get_ref().is_none() {
        return ControlError::Transport {
            message: format!(
                "no response from tls://{address} within {} ms",
                timeout.as_millis()
            ),
            kind: Some(io::ErrorKind::WouldBlock),
        };
    }
    ControlError::Transport {
        message: format!("the TLS handshake with {address} failed: {error}"),
        kind: Some(error.kind()),
    }
}

/// Where `address` is dialled, and the name that its certificate is checked for: a runtime that
/// listens on every interface at the loopback address of its family (specification 11, 6.8.0b);
/// any other address as it is written, an IP address by itself and a host name by its name.
/// Every message names `address` as it was given (6.8.1).
pub(crate) fn dial_target(
    address: &str,
) -> Result<(ServerName<'static>, SocketAddr), ControlError> {
    let host = host_of(address).ok_or_else(|| {
        ControlError::transport(format!("{address} is not a host name and a port"))
    })?;
    if let Some(loopback) = loopback_of_unspecified(address) {
        return Ok((ServerName::from(loopback.ip()), loopback));
    }
    let name = server_name(host)?;
    let socket = resolve_socket_addr(address)
        .ok_or_else(|| ControlError::transport(format!("{address} is not a socket address")))?;
    Ok((name, socket))
}

/// Connects to `address` and completes the TLS handshake before it returns, so that a certificate
/// that is refused is refused here and no request is written to it. `pin` is the pinned SHA-256
/// sum, 64 lowercase hexadecimal digits; without it the certificate is verified against the
/// computer's roots. Every read and write of the stream waits at most `timeout`.
pub(crate) fn open(
    address: &str,
    timeout: Duration,
    pin: Option<&str>,
) -> Result<Box<dyn ByteStream>, ControlError> {
    let (name, socket) = dial_target(address)?;
    let mut stream =
        TcpStream::connect_timeout(&socket, timeout).map_err(|e| ControlError::io(&e))?;
    stream
        .set_timeout(timeout)
        .map_err(|e| ControlError::io(&e))?;
    let mut connection = ClientConnection::new(client_config(pin)?, name).map_err(|error| {
        ControlError::transport(format!("start the TLS handshake with {address}: {error}"))
    })?;
    while connection.is_handshaking() {
        connection
            .complete_io(&mut stream)
            .map_err(|error| handshake_error(address, timeout, &error))?;
    }
    Ok(Box::new(StreamOwned::new(connection, stream)))
}

impl ByteStream for StreamOwned<ClientConnection, TcpStream> {
    fn set_timeout(&self, timeout: Duration) -> io::Result<()> {
        self.sock.set_timeout(timeout)
    }
}
