//! The TLS of the PostgreSQL connection, which TimescaleDB's shares (specification 11, 6.9.6;
//! specification 33), against servers that speak only what the tests need of PostgreSQL's protocol:
//! the SSLRequest, answered with `S`, and for SCRAM the first message of its authentication.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};

use super::PostgreSqlDocumentSink;
use crate::openot_persistence::PersistenceError;
use crate::security::client_hello_recorder::{ClientHelloRecorder, OFFERED_GROUPS};

/// A fatal `handshake_failure` alert in a TLS record: a server that shares no protocol version or
/// cipher suite with the client ends the handshake with it (RFC 5246, 7.2.2; RFC 8446, 6.2).
const HANDSHAKE_FAILURE: [u8; 7] = [0x15, 0x03, 0x03, 0x00, 0x02, 0x02, 0x28];

/// Takes the client's SSLRequest, the length 8 and the code 80877103, and agrees to TLS with `S`
/// (PostgreSQL's protocol, "SSL Session Encryption").
fn agree_to_tls(mut stream: TcpStream) -> Result<TcpStream, String> {
    let mut request = [0; 8];
    stream
        .read_exact(&mut request)
        .map_err(|error| error.to_string())?;
    if request != [0, 0, 0, 8, 0x04, 0xd2, 0x16, 0x2f] {
        return Err(format!("not an SSLRequest: {request:?}"));
    }
    stream.write_all(b"S").map_err(|error| error.to_string())?;
    Ok(stream)
}

/// Refuses the TLS handshake with [`HANDSHAKE_FAILURE`], then waits for the client to close, so that
/// the client reads the alert before the connection ends.
fn refuse(mut stream: TcpStream) {
    let _ = stream.write_all(&HANDSHAKE_FAILURE);
    let _ = io::copy(&mut stream, &mut io::sink());
}

/// A PostgreSQL server with TLS for one connection: it agrees to TLS, completes the handshake with
/// the test certificate, which names 127.0.0.1 and is signed with SHA-256 and RSA, and then runs
/// `then` over TLS.
fn tls_server<T: Send + 'static>(
    then: impl FnOnce(&mut StreamOwned<ServerConnection, TcpStream>) -> Result<T, String>
        + Send
        + 'static,
) -> (SocketAddr, JoinHandle<Result<T, String>>) {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls");
    let chain = CertificateDer::pem_file_iter(fixtures.join("server-cert.pem"))
        .expect("read the server's certificate")
        .collect::<Result<Vec<_>, _>>()
        .expect("parse the server's certificate");
    let key = PrivateKeyDer::from_pem_file(fixtures.join("server-key.pem"))
        .expect("read the server's key");
    let config = Arc::new(
        ServerConfig::builder_with_provider(crate::security::tls_crypto_provider())
            .with_safe_default_protocol_versions()
            .expect("TLS versions")
            .with_no_client_auth()
            .with_single_cert(chain, key)
            .expect("the server's TLS"),
    );
    let listener = TcpListener::bind("127.0.0.1:0").expect("the server's listener");
    let address = listener.local_addr().expect("the server's address");
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().map_err(|error| error.to_string())?;
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .map_err(|error| error.to_string())?;
        let mut stream = agree_to_tls(stream)?;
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

/// The result of `server`, also when the client never reached it: a connection of the test's own
/// then ends its wait for a client.
fn result_of<T>(address: SocketAddr, server: JoinHandle<Result<T, String>>) -> Result<T, String> {
    let _ = TcpStream::connect(address);
    server.join().expect("the server's thread")
}

/// Specification 11, 6.9.6 and specification 33: the PostgreSQL connection offers the hybrid
/// post-quantum key exchange X25519MLKEM768 first, then X25519, secp256r1 and secp384r1, and a
/// server that refuses its TLS handshake faults persistence at once. Catches a connection on the
/// platform's own TLS library, whose groups differ from system to system (checklist G449b), and a
/// refusal that rustls reports inside an I/O error taken for a lost connection, which persistence
/// would retry until its retries run out.
#[test]
fn the_postgresql_connection_offers_the_hybrid_first_and_a_refused_handshake_is_final() {
    let authority =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/server-cert.pem");
    let recorder = ClientHelloRecorder::start_with(agree_to_tls, refuse);
    let url = format!(
        "postgresql://trust:secret@{}/trust_logging?sslmode=require",
        recorder.address()
    );
    let Err(error) = PostgreSqlDocumentSink::open(&url, "trust_logging", &authority) else {
        panic!("the server refuses the TLS handshake");
    };
    assert!(
        matches!(error, PersistenceError::Commit(_)),
        "a refused TLS handshake is final: {error:?}"
    );
    assert_eq!(recorder.offered(), OFFERED_GROUPS);
}

/// Specification 33: persistence requires authenticated TLS, so the connection requires TLS whatever
/// its URL's `sslmode` says. A server that answers the SSLRequest with `N`, as a server without TLS
/// does and as anyone between could, faults persistence at once, and the client sends it nothing
/// more. Catches the URL's default, `prefer`, which goes on without TLS and sends the login in plain
/// text: the server then reads the client's StartupMessage.
#[test]
fn a_server_that_refuses_tls_faults_persistence_whatever_the_urls_sslmode() {
    let authority =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/server-cert.pem");
    for sslmode in ["", "?sslmode=prefer", "?sslmode=require"] {
        let listener = TcpListener::bind("127.0.0.1:0").expect("the server's listener");
        let address = listener.local_addr().expect("the server's address");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().map_err(|error| error.to_string())?;
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .map_err(|error| error.to_string())?;
            let mut request = [0; 8];
            stream
                .read_exact(&mut request)
                .map_err(|error| error.to_string())?;
            stream.write_all(b"N").map_err(|error| error.to_string())?;
            // What the client sends after the refusal: nothing, as it closes the connection.
            let mut after = [0; 64];
            stream.read(&mut after).map_err(|error| error.to_string())
        });
        let url = format!("postgresql://trust:secret@{address}/trust_logging{sslmode}");
        let opened = PostgreSqlDocumentSink::open(&url, "trust_logging", &authority);
        assert!(
            matches!(opened, Err(PersistenceError::Commit(_))),
            "`{sslmode}`: a server without TLS is final: {opened:?}"
        );
        assert_eq!(
            result_of(address, server),
            Ok(0),
            "`{sslmode}`: the client sends nothing without TLS"
        );
    }
}

/// Specification 33: a connection URL with `sslmode=disable` asks for no TLS, which persistence
/// requires, so it is refused before any connection, with the reason. Catches a URL that is
/// connected without TLS, or with TLS forced over the user's own setting without a word: either
/// connects to the port, where nothing listens, and reports a lost connection instead.
#[test]
fn a_url_that_disables_tls_is_refused_before_any_connection() {
    let authority =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/server-cert.pem");
    let closed = TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a port that nothing listens on");
    let url = format!("postgresql://trust:secret@{closed}/trust_logging?sslmode=disable");
    let Err(PersistenceError::Commit(message)) =
        PostgreSqlDocumentSink::open(&url, "trust_logging", &authority)
    else {
        panic!("a URL that disables TLS is refused");
    };
    assert_eq!(
        message,
        "PostgreSQL connection URL disables TLS: persistence requires TLS, so `sslmode` may be left \
         out or be `prefer` or `require`"
    );
}

/// Specification 33: a connection lost before the server has answered is retried, in the TLS
/// handshake too. A server that agrees to TLS and closes the connection after the client's
/// ClientHello gives `PersistenceError::Connection`. Catches a classification that takes every
/// error of the handshake for a refusal, which would fault persistence for a server that restarts.
#[test]
fn a_connection_lost_in_the_tls_handshake_is_retried() {
    let authority =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/server-cert.pem");
    let recorder = ClientHelloRecorder::start_with(agree_to_tls, drop);
    let url = format!(
        "postgresql://trust:secret@{}/trust_logging?sslmode=require",
        recorder.address()
    );
    let Err(error) = PostgreSqlDocumentSink::open(&url, "trust_logging", &authority) else {
        panic!("the server closes the connection in the handshake");
    };
    assert!(
        matches!(error, PersistenceError::Connection(_)),
        "a connection lost in the handshake is retried: {error:?}"
    );
    assert_eq!(recorder.offered(), OFFERED_GROUPS);
}

/// Specification 11, 6.9.6: the connection trusts every certificate of its CA file. A file that
/// holds another authority first and the server's certificate after it verifies the server, whose
/// TLS handshake completes. Catches a CA file read for its first certificate alone, as the
/// platform's TLS library read it.
#[test]
fn the_connection_trusts_every_certificate_of_its_ca_file() {
    let (address, server) = tls_server(|_| Ok(()));
    let url = format!("postgresql://trust:secret@{address}/trust_logging?sslmode=require");
    let authorities =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/io/mqtt/tests/two-authorities.pem");
    let opened = PostgreSqlDocumentSink::open(&url, "trust_logging", &authorities);
    assert!(opened.is_err(), "the server closes after the handshake");
    assert_eq!(result_of(address, server), Ok(()));
}

/// Specification 11, 6.9.6: a server that offers SCRAM-SHA-256-PLUS gets it, bound to its
/// certificate: the client's first SASL message names the mechanism and opens with the GS2 header
/// `p=tls-server-end-point,,` (RFC 5802, 7; RFC 5929, 4). Catches a TLS stream that gives no
/// channel binding, whose client falls back to SCRAM-SHA-256 with the header `n,,`, so that a
/// server whose certificate an attacker could present would not be told apart.
#[test]
fn scram_authentication_is_bound_to_the_servers_certificate() {
    let (address, server) = tls_server(|tls| {
        // StartupMessage: its length, which counts itself, then the rest.
        let mut length = [0; 4];
        tls.read_exact(&mut length)
            .map_err(|error| error.to_string())?;
        let mut startup = vec![0; (u32::from_be_bytes(length) as usize).saturating_sub(4)];
        tls.read_exact(&mut startup)
            .map_err(|error| error.to_string())?;
        // AuthenticationSASL: `R`, its length, 10, then the mechanisms, each ended by a zero byte,
        // and a zero byte.
        let mechanisms = b"SCRAM-SHA-256-PLUS\0SCRAM-SHA-256\0\0";
        let mut message = vec![b'R'];
        message.extend_from_slice(&(8 + mechanisms.len() as u32).to_be_bytes());
        message.extend_from_slice(&10_u32.to_be_bytes());
        message.extend_from_slice(mechanisms);
        tls.write_all(&message).map_err(|error| error.to_string())?;
        tls.flush().map_err(|error| error.to_string())?;
        // SASLInitialResponse: `p`, its length, the mechanism ended by a zero byte, the length of
        // the client's first message, then that message.
        let mut header = [0; 5];
        tls.read_exact(&mut header)
            .map_err(|error| error.to_string())?;
        if header[0] != b'p' {
            return Err(format!(
                "not a SASLInitialResponse: {:?}",
                header[0] as char
            ));
        }
        let length = u32::from_be_bytes([header[1], header[2], header[3], header[4]]) as usize;
        let mut body = vec![0; length.saturating_sub(4)];
        tls.read_exact(&mut body)
            .map_err(|error| error.to_string())?;
        let end = body
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(body.len());
        let mechanism = String::from_utf8_lossy(&body[..end]).into_owned();
        let first = String::from_utf8_lossy(body.get(end + 5..).unwrap_or_default()).into_owned();
        Ok((mechanism, first))
    });
    let url = format!("postgresql://trust:secret@{address}/trust_logging?sslmode=require");
    let authority =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/server-cert.pem");
    let opened = PostgreSqlDocumentSink::open(&url, "trust_logging", &authority);
    assert!(opened.is_err(), "the server ends the authentication");
    let (mechanism, first) = result_of(address, server).expect("the client's first SASL message");
    assert_eq!(mechanism, "SCRAM-SHA-256-PLUS");
    assert!(
        first.starts_with("p=tls-server-end-point,,"),
        "the client's first message: {first}"
    );
}

/// Specification 11, 6.9.6: a CA file that holds no certificate is refused before any connection,
/// as one that cannot be parsed is. Catches an empty file that would leave only the certificates
/// that the system trusts.
#[test]
fn a_ca_file_without_a_certificate_is_refused() {
    for pem in [&b""[..], &b"not a certificate\n"[..]] {
        let Err(PersistenceError::Commit(message)) = super::postgresql_tls(pem) else {
            panic!("a CA file without a certificate is refused");
        };
        assert_eq!(
            message,
            "PostgreSQL parse CA certificate: the file holds no certificate"
        );
    }
}
