//! The failure of a database connection's TLS, which no retry fixes (specification 33): rustls's
//! refusal of the server, its certificate or its TLS version, or a host name that TLS cannot check.
//! PostgreSQL, TimescaleDB, MySQL and InfluxDB 3 fault persistence at once on it, as on a reached
//! server that rejects authentication, where a lost connection is retried.

/// Whether `cause` is a failure of TLS. The TLS connectors carry rustls's error inside an I/O error,
/// whose `source` skips it, so the I/O error's own content is looked at too. The error is found by
/// its type, never by its text.
pub(super) fn is_tls_failure(cause: &(dyn std::error::Error + 'static)) -> bool {
    fn tls(error: &(dyn std::error::Error + 'static)) -> bool {
        error.is::<rustls::Error>() || error.is::<rustls::pki_types::InvalidDnsNameError>()
    }
    tls(cause)
        || cause
            .downcast_ref::<std::io::Error>()
            .and_then(std::io::Error::get_ref)
            .is_some_and(|inner| tls(inner))
}
