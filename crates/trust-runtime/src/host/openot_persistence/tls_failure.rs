//! The failure of a database connection's TLS (specification 33): rustls's refusal of the server,
//! its certificate or its TLS version, or a host name that TLS cannot check. PostgreSQL,
//! TimescaleDB, MySQL and InfluxDB 3 fault persistence at once on one that no retry fixes, as on a
//! reached server that rejects authentication, and retry a lost connection and a failure that can
//! clear without a change of the connection's settings. Their status names the failure.

use std::error::Error;
use std::io;

use rustls::pki_types::InvalidDnsNameError;
use rustls::{AlertDescription, CertificateError};

/// Whether `cause` is a failure of TLS that no retry fixes. The error is found by its type, never
/// by its text.
pub(super) fn is_final_tls_failure(cause: &(dyn Error + 'static)) -> bool {
    with_io_content(cause).any(|error| {
        error.is::<InvalidDnsNameError>()
            || error
                .downcast_ref::<rustls::Error>()
                .is_some_and(|error| !clears_by_itself(error))
    })
}

/// The TLS failure that `error` or one of its sources is, as the status names it after the
/// backend's name (specification 33), or `None` where none of them is one. The failure is found by
/// its type, never by its text, which may hold the server's name or address.
pub(super) fn tls_failure_reason(error: &(dyn Error + 'static)) -> Option<&'static str> {
    std::iter::successors(Some(error), |&error| error.source())
        .flat_map(with_io_content)
        .find_map(|error| {
            if error.is::<InvalidDnsNameError>() {
                return Some("host name not valid for TLS");
            }
            error.downcast_ref::<rustls::Error>().map(reason)
        })
}

/// `cause`, then the error that it holds when it is an I/O error: the TLS connectors carry rustls's
/// error inside an I/O error, whose `source` skips it.
fn with_io_content<'e>(
    cause: &'e (dyn Error + 'static),
) -> impl Iterator<Item = &'e (dyn Error + 'static)> {
    let content = cause
        .downcast_ref::<io::Error>()
        .and_then(io::Error::get_ref)
        .map(|inner| inner as &(dyn Error + 'static));
    std::iter::once(cause).chain(content)
}

/// The failure that rustls's `error` is, as the status names it.
fn reason(error: &rustls::Error) -> &'static str {
    match error {
        rustls::Error::InvalidCertificate(certificate) => certificate_reason(certificate),
        rustls::Error::AlertReceived(AlertDescription::InternalError) => {
            "TLS server internal error"
        }
        rustls::Error::AlertReceived(
            AlertDescription::BadRecordMac | AlertDescription::DecryptError,
        )
        | rustls::Error::DecryptError => "TLS message corrupted",
        rustls::Error::AlertReceived(_) => "TLS handshake refused by the server",
        rustls::Error::PeerIncompatible(_) => {
            "TLS server offers no supported version or cipher suite"
        }
        _ => "TLS handshake failed",
    }
}

/// Why rustls refused the server's certificate, as the status names it. rustls passes the
/// certificate rules that it has no error of its own for on as the error of its certificate
/// library, webpki, which is the same version as rustls's.
fn certificate_reason(error: &CertificateError) -> &'static str {
    match error {
        CertificateError::UnknownIssuer => "TLS certificate issuer not trusted",
        CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
            "TLS certificate does not name the host"
        }
        CertificateError::Expired | CertificateError::ExpiredContext { .. } => {
            "TLS certificate expired"
        }
        CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. } => {
            "TLS certificate not yet valid"
        }
        CertificateError::BadSignature => "TLS certificate signature invalid",
        CertificateError::UnsupportedSignatureAlgorithmContext { .. }
        | CertificateError::UnsupportedSignatureAlgorithmForPublicKeyContext { .. } => {
            "TLS certificate signature algorithm not supported"
        }
        CertificateError::InvalidPurpose | CertificateError::InvalidPurposeContext { .. } => {
            "TLS certificate not for server authentication"
        }
        CertificateError::BadEncoding => "TLS certificate malformed",
        CertificateError::Other(other) => match other.0.downcast_ref::<webpki::Error>() {
            Some(webpki::Error::CaUsedAsEndEntity) => "TLS certificate is a CA certificate",
            Some(webpki::Error::UnsupportedCertVersion) => "TLS certificate is not version 3",
            _ => "TLS certificate refused",
        },
        _ => "TLS certificate refused",
    }
}

/// Whether a later attempt can succeed after `error` without a change of the connection's settings
/// (RFC 8446, 6.2):
///
/// - a server certificate that is not yet valid or has expired, which the PLC's clock decides: a
///   PLC that sets its clock only after it starts (from NTP) refuses it until then;
/// - the server's `internal_error` alert, a failure of the server that is not about the
///   connection;
/// - a message that one side cannot decrypt or verify, as when it was corrupted in the network:
///   rustls's `DecryptError` and the server's `bad_record_mac` and `decrypt_error` alerts. A
///   `bad_record_mac` "should never be observed in communication between proper implementations,
///   except when messages were corrupted in the network"; the client presents no certificate, so a
///   `decrypt_error` concerns the handshake's own messages.
fn clears_by_itself(error: &rustls::Error) -> bool {
    matches!(
        error,
        rustls::Error::InvalidCertificate(
            CertificateError::NotValidYet
                | CertificateError::NotValidYetContext { .. }
                | CertificateError::Expired
                | CertificateError::ExpiredContext { .. }
        ) | rustls::Error::AlertReceived(
            AlertDescription::InternalError
                | AlertDescription::BadRecordMac
                | AlertDescription::DecryptError
        ) | rustls::Error::DecryptError
    )
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::time::Duration;

    use std::path::Path;
    use std::sync::Arc;

    use rustls::client::danger::ServerCertVerifier;
    use rustls::client::WebPkiServerVerifier;
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
    use rustls::{AlertDescription, CertificateError, OtherError, PeerIncompatible};

    use super::{is_final_tls_failure, tls_failure_reason};

    /// `error` as the TLS connectors report it: inside an I/O error of kind `InvalidData`.
    fn inside_io(error: rustls::Error) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidData, error)
    }

    fn time(seconds: u64) -> UnixTime {
        UnixTime::since_unix_epoch(Duration::from_secs(seconds))
    }

    /// Specification 33: the server's refusal of the handshake, the client's refusal of the
    /// server's certificate and a host name that TLS cannot check fault persistence at once,
    /// whether rustls's error comes alone or inside an I/O error. Catches a classification that
    /// retries one of them, or that finds rustls's error only outside an I/O error.
    #[test]
    fn a_refusal_that_no_retry_fixes_is_final() {
        let refusals = [
            rustls::Error::AlertReceived(AlertDescription::HandshakeFailure),
            rustls::Error::AlertReceived(AlertDescription::ProtocolVersion),
            rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer),
            rustls::Error::InvalidCertificate(CertificateError::NotValidForName),
            rustls::Error::InvalidCertificate(CertificateError::BadSignature),
        ];
        for refusal in refusals {
            assert!(is_final_tls_failure(&refusal), "{refusal:?}");
            assert!(
                is_final_tls_failure(&inside_io(refusal.clone())),
                "{refusal:?}"
            );
        }
        let host_name = ServerName::try_from("not a host name").expect_err("an invalid name");
        assert!(is_final_tls_failure(&host_name));
    }

    /// Specification 33: a certificate that is not yet valid or has expired, the server's
    /// `internal_error` alert and a message that one side cannot decrypt or verify are retried, as
    /// the PLC may set its clock after it starts, the server may recover and a message corrupted in
    /// the network arrives whole the next time. Catches a classification that faults persistence on
    /// any of them.
    #[test]
    fn a_failure_that_clears_by_itself_is_retried() {
        let retried = [
            rustls::Error::InvalidCertificate(CertificateError::NotValidYet),
            rustls::Error::InvalidCertificate(CertificateError::NotValidYetContext {
                time: time(1_000),
                not_before: time(2_000),
            }),
            rustls::Error::InvalidCertificate(CertificateError::Expired),
            rustls::Error::InvalidCertificate(CertificateError::ExpiredContext {
                time: time(2_000),
                not_after: time(1_000),
            }),
            rustls::Error::AlertReceived(AlertDescription::InternalError),
            rustls::Error::DecryptError,
            rustls::Error::AlertReceived(AlertDescription::BadRecordMac),
            rustls::Error::AlertReceived(AlertDescription::DecryptError),
        ];
        for failure in retried {
            assert!(!is_final_tls_failure(&failure), "{failure:?}");
            assert!(
                !is_final_tls_failure(&inside_io(failure.clone())),
                "{failure:?}"
            );
        }
    }

    /// Specification 33: a connection lost during the handshake is retried. Its I/O error holds no
    /// rustls error. Catches a classification that takes every I/O error of a handshake for a
    /// refusal.
    #[test]
    fn a_lost_connection_is_not_a_tls_failure() {
        let lost = [
            io::Error::new(io::ErrorKind::UnexpectedEof, "tls handshake eof"),
            io::Error::from(io::ErrorKind::ConnectionReset),
        ];
        for error in lost {
            assert!(!is_final_tls_failure(&error), "{error:?}");
        }
    }

    /// rustls's errors with the names that specification 33 gives them in the status.
    fn named_failures() -> Vec<(rustls::Error, &'static str)> {
        let certificate = rustls::Error::InvalidCertificate;
        let from_webpki = |error: webpki::Error| {
            certificate(CertificateError::Other(OtherError(Arc::new(error))))
        };
        vec![
            (
                certificate(CertificateError::UnknownIssuer),
                "TLS certificate issuer not trusted",
            ),
            (
                certificate(CertificateError::NotValidForName),
                "TLS certificate does not name the host",
            ),
            (
                certificate(CertificateError::Expired),
                "TLS certificate expired",
            ),
            (
                certificate(CertificateError::ExpiredContext {
                    time: time(2_000),
                    not_after: time(1_000),
                }),
                "TLS certificate expired",
            ),
            (
                certificate(CertificateError::NotValidYet),
                "TLS certificate not yet valid",
            ),
            (
                certificate(CertificateError::BadSignature),
                "TLS certificate signature invalid",
            ),
            (
                certificate(CertificateError::UnsupportedSignatureAlgorithmContext {
                    signature_algorithm_id: Vec::new(),
                    supported_algorithms: Vec::new(),
                }),
                "TLS certificate signature algorithm not supported",
            ),
            (
                certificate(CertificateError::InvalidPurpose),
                "TLS certificate not for server authentication",
            ),
            (
                certificate(CertificateError::BadEncoding),
                "TLS certificate malformed",
            ),
            (
                from_webpki(webpki::Error::CaUsedAsEndEntity),
                "TLS certificate is a CA certificate",
            ),
            (
                from_webpki(webpki::Error::UnsupportedCertVersion),
                "TLS certificate is not version 3",
            ),
            (
                from_webpki(webpki::Error::EndEntityUsedAsCa),
                "TLS certificate refused",
            ),
            (
                certificate(CertificateError::Revoked),
                "TLS certificate refused",
            ),
            (
                rustls::Error::AlertReceived(AlertDescription::InternalError),
                "TLS server internal error",
            ),
            (
                rustls::Error::AlertReceived(AlertDescription::BadRecordMac),
                "TLS message corrupted",
            ),
            (
                rustls::Error::AlertReceived(AlertDescription::DecryptError),
                "TLS message corrupted",
            ),
            (rustls::Error::DecryptError, "TLS message corrupted"),
            (
                rustls::Error::AlertReceived(AlertDescription::HandshakeFailure),
                "TLS handshake refused by the server",
            ),
            (
                rustls::Error::AlertReceived(AlertDescription::ProtocolVersion),
                "TLS handshake refused by the server",
            ),
            (
                rustls::Error::PeerIncompatible(PeerIncompatible::ServerDoesNotSupportTls12Or13),
                "TLS server offers no supported version or cipher suite",
            ),
            (
                rustls::Error::General("a failure".to_owned()),
                "TLS handshake failed",
            ),
        ]
    }

    /// Specification 33: the status names each TLS failure by the type of rustls's error, whether
    /// it comes alone or inside the I/O error that the TLS connectors report it in, and an error
    /// that is no TLS failure gets no name. Catches a failure named by its text, named as another
    /// is, or looked for outside an I/O error only.
    #[test]
    fn each_tls_failure_is_named_by_its_type() {
        for (failure, name) in named_failures() {
            assert_eq!(tls_failure_reason(&failure), Some(name), "{failure:?}");
            assert_eq!(
                tls_failure_reason(&inside_io(failure.clone())),
                Some(name),
                "{failure:?}"
            );
        }
        let host_name = ServerName::try_from("not a host name").expect_err("an invalid name");
        assert_eq!(
            tls_failure_reason(&host_name),
            Some("host name not valid for TLS")
        );
        let lost = io::Error::new(io::ErrorKind::UnexpectedEof, "tls handshake eof");
        assert_eq!(tls_failure_reason(&lost), None);
    }

    /// Specification 33: rustls's verifier refuses the test certificates with the errors that the
    /// status names. `another-authority.pem` is the certificate of an authority (`CA:TRUE`) for
    /// `another-broker`, which did not sign `server-cert.pem`, a certificate for localhost.
    /// Catches a webpki other than rustls's, whose errors rustls's verifier passes on as its
    /// `Other` error and the status then cannot name, and a change of the errors that the verifier
    /// gives.
    #[test]
    fn the_verifiers_refusals_are_named() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let read = |path: &str| CertificateDer::from_pem_file(manifest.join(path)).expect(path);
        let another = "src/io/mqtt/tests/another-authority.pem";
        let server = "tests/fixtures/tls/server-cert.pem";
        let not_yet_valid = "tests/fixtures/tls/not-yet-valid-cert.pem";
        let refusals = [
            (
                another,
                another,
                "another-broker",
                "TLS certificate is a CA certificate",
            ),
            (
                server,
                another,
                "localhost",
                "TLS certificate issuer not trusted",
            ),
            (
                server,
                server,
                "db.plant.example",
                "TLS certificate does not name the host",
            ),
            (
                not_yet_valid,
                server,
                "localhost",
                "TLS certificate not yet valid",
            ),
        ];
        for (presented, authority, host, name) in refusals {
            let mut roots = rustls::RootCertStore::empty();
            roots.add(read(authority)).expect(authority);
            let verifier = WebPkiServerVerifier::builder_with_provider(
                Arc::new(roots),
                crate::security::tls_crypto_provider(),
            )
            .build()
            .expect("the verifier");
            let host_name = ServerName::try_from(host).expect(host);
            let Err(error) = verifier.verify_server_cert(
                &read(presented),
                &[],
                &host_name,
                &[],
                UnixTime::now(),
            ) else {
                panic!("{presented} for {host} must be refused");
            };
            assert_eq!(
                tls_failure_reason(&error),
                Some(name),
                "{presented} for {host}: {error:?}"
            );
        }
    }

    /// Specification 33: the status keeps each name of a TLS failure, behind the longest backend
    /// name, and leaves out what follows it. Catches a name with a character that the status's
    /// redaction refuses, which would leave the status without a reason.
    #[cfg(unix)]
    #[test]
    fn the_status_keeps_each_name() {
        use super::super::service_error::redacted_error;
        use crate::openot_persistence::PersistenceError;

        let names = named_failures()
            .into_iter()
            .map(|(_, name)| name)
            .chain(["host name not valid for TLS"]);
        for name in names {
            let error = PersistenceError::Commit(format!("InfluxDB 3 {name}: the detail"));
            assert_eq!(
                redacted_error(&error),
                format!("selected OpenOT persistence backend operation failed: InfluxDB 3 {name}")
            );
        }
    }
}
