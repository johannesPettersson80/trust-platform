//! The failure of a database connection's TLS (specification 33): rustls's refusal of the server,
//! its certificate or its TLS version, or a host name that TLS cannot check. PostgreSQL,
//! TimescaleDB, MySQL and InfluxDB 3 fault persistence at once on one that no retry fixes, as on a
//! reached server that rejects authentication, and retry a lost connection and a failure that can
//! clear without a change of the connection's settings.

use rustls::pki_types::InvalidDnsNameError;
use rustls::{AlertDescription, CertificateError};

/// Whether `cause` is a failure of TLS that no retry fixes. The TLS connectors carry rustls's error
/// inside an I/O error, whose `source` skips it, so the I/O error's own content is looked at too.
/// The error is found by its type, never by its text.
pub(super) fn is_final_tls_failure(cause: &(dyn std::error::Error + 'static)) -> bool {
    fn is_final(error: &(dyn std::error::Error + 'static)) -> bool {
        error.is::<InvalidDnsNameError>()
            || error
                .downcast_ref::<rustls::Error>()
                .is_some_and(|error| !clears_by_itself(error))
    }
    is_final(cause)
        || cause
            .downcast_ref::<std::io::Error>()
            .and_then(std::io::Error::get_ref)
            .is_some_and(|inner| is_final(inner))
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

    use rustls::pki_types::{ServerName, UnixTime};
    use rustls::{AlertDescription, CertificateError};

    use super::is_final_tls_failure;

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
}
