//! A database server with TLS for one connection, for the tests of the database connections' TLS
//! (specification 11, 6.9.6). It presents a certificate of `tests/fixtures/tls`, each signed with
//! SHA-256 and RSA by the key `server-key.pem` and naming localhost, 127.0.0.1 and ::1:
//! - `server-cert.pem`, valid from 2026 to 2036;
//! - `not-yet-valid-cert.pem`, valid from the year 9000, made with OpenSSL 3.5 as `openssl req
//!   -x509 -key server-key.pem -sha256 -not_before 90000101000000Z -not_after 99991231235959Z`
//!   with the subject `CN=localhost` and the extensions of `server-cert.pem`.
//!
//! `other-host-cert.pem` names `db.plant.example` alone, as subject and subject alternative name,
//! and is valid from 5 December 2026 to 3 December 2036; it was made with OpenSSL 3.5 as `openssl
//! req -x509 -key server-key.pem -sha256 -not_before 20261205000000Z -not_after 20361203000000Z`
//! with the other extensions of `server-cert.pem` (`authorityKeyIdentifier = keyid:always`).
//!
//! `src/io/mqtt/tests/another-authority.pem` holds a certificate of an authority that signed
//! neither, and `two-authorities.pem` that certificate and then `server-cert.pem`.

use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};

/// Starts the server presenting `server-cert.pem`: `before` answers what the client says before
/// its TLS handshake, as PostgreSQL's SSLRequest, the server completes the handshake, and `then`
/// runs over TLS.
pub(super) fn tls_server<T: Send + 'static>(
    before: impl FnOnce(TcpStream) -> Result<TcpStream, String> + Send + 'static,
    then: impl FnOnce(&mut StreamOwned<ServerConnection, TcpStream>) -> Result<T, String>
        + Send
        + 'static,
) -> (SocketAddr, JoinHandle<Result<T, String>>) {
    tls_server_presenting("server-cert.pem", before, then)
}

/// The TLS of a server that presents the fixture certificate `certificate` with the key
/// `server-key.pem`.
pub(super) fn server_config(certificate: &str) -> Arc<ServerConfig> {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls");
    let chain = CertificateDer::pem_file_iter(fixtures.join(certificate))
        .expect("read the server's certificate")
        .collect::<Result<Vec<_>, _>>()
        .expect("parse the server's certificate");
    let key = PrivateKeyDer::from_pem_file(fixtures.join("server-key.pem"))
        .expect("read the server's key");
    Arc::new(
        ServerConfig::builder_with_provider(crate::security::tls_crypto_provider())
            .with_safe_default_protocol_versions()
            .expect("TLS versions")
            .with_no_client_auth()
            .with_single_cert(chain, key)
            .expect("the server's TLS"),
    )
}

/// Starts the server as [`tls_server`] does, presenting the fixture certificate `certificate`.
pub(super) fn tls_server_presenting<T: Send + 'static>(
    certificate: &str,
    before: impl FnOnce(TcpStream) -> Result<TcpStream, String> + Send + 'static,
    then: impl FnOnce(&mut StreamOwned<ServerConnection, TcpStream>) -> Result<T, String>
        + Send
        + 'static,
) -> (SocketAddr, JoinHandle<Result<T, String>>) {
    let config = server_config(certificate);
    let listener = TcpListener::bind("127.0.0.1:0").expect("the server's listener");
    let address = listener.local_addr().expect("the server's address");
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().map_err(|error| error.to_string())?;
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .map_err(|error| error.to_string())?;
        let mut stream = before(stream)?;
        let mut session = ServerConnection::new(config).map_err(|error| error.to_string())?;
        while session.is_handshaking() {
            session
                .complete_io(&mut stream)
                .map_err(|error| format!("the TLS handshake: {error}"))?;
        }
        then(&mut StreamOwned::new(session, stream))
    });
    (address, server)
}

/// What the status names `error` by (specification 33): its message up to the first colon, which
/// is all that the status keeps of it.
pub(super) fn status_context(error: &crate::openot_persistence::PersistenceError) -> &str {
    use crate::openot_persistence::PersistenceError;

    let (PersistenceError::Commit(message) | PersistenceError::Connection(message)) = error else {
        panic!("not the error of a connection: {error:?}");
    };
    message
        .split_once(':')
        .map_or(message.as_str(), |(context, _)| context)
}

/// The result of `server`, also when the client never reached it: a connection of the test's own
/// then ends its wait for a client.
pub(super) fn result_of<T>(
    address: SocketAddr,
    server: JoinHandle<Result<T, String>>,
) -> Result<T, String> {
    let _ = TcpStream::connect(address);
    server.join().expect("the server's thread")
}
