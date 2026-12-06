//! The CA file of a database connection (specification 33): the certificates that signed the
//! database server's certificate. A file that holds no certificate, a section that cannot be read
//! and a certificate that rustls cannot take as a trust anchor fault persistence, as no retry fixes
//! them.

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::CertificateDer;
use rustls::RootCertStore;

/// The certificates of the PEM CA file `ca_pem`, one for each `CERTIFICATE` section, each of which
/// rustls takes as a trust anchor. The error says why the file is refused.
pub(super) fn ca_certificates(ca_pem: &[u8]) -> Result<Vec<CertificateDer<'static>>, String> {
    let certificates = CertificateDer::pem_slice_iter(ca_pem)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    if certificates.is_empty() {
        return Err("the file holds no certificate".to_owned());
    }
    check_trust_anchors(&certificates)?;
    Ok(certificates)
}

/// Refuses `certificates` unless rustls takes each of them as a trust anchor. A connection's trust
/// store would otherwise leave such a certificate out without a word, or refuse it only when the
/// connection reaches a server.
pub(super) fn check_trust_anchors(certificates: &[CertificateDer<'_>]) -> Result<(), String> {
    let mut roots = RootCertStore::empty();
    certificates.iter().try_for_each(|certificate| {
        roots
            .add(certificate.clone())
            .map_err(|error| error.to_string())
    })
}
