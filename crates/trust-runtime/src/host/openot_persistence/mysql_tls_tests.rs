//! The TLS of the MySQL connection (specification 11, 6.9.6; specification 33), against servers that
//! speak only what comes before TLS in MySQL's connection phase: the server's greeting, a
//! HandshakeV10 packet, and the client's SSLRequest, after which the TLS handshake runs on the
//! connection.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::CertificateDer;

use super::super::tls_test_server::{result_of, status_context, tls_server};
use super::MySqlDocumentSink;
use crate::openot_persistence::PersistenceError;
use crate::security::client_hello_recorder::{ClientHelloRecorder, OFFERED_GROUPS};

/// A fatal `handshake_failure` alert in a TLS record: a server that shares no protocol version or
/// cipher suite with the client ends the handshake with it (RFC 5246, 7.2.2; RFC 8446, 6.2).
const HANDSHAKE_FAILURE: [u8; 7] = [0x15, 0x03, 0x03, 0x00, 0x02, 0x02, 0x28];

/// The capability flag `CLIENT_PROTOCOL_41`, which the client requires of every server.
const PROTOCOL_41: u32 = 0x0000_0200;
/// The capability flag `CLIENT_SSL`, with which a server offers TLS.
const SSL: u32 = 0x0000_0800;
/// The capability flag `CLIENT_SECURE_CONNECTION`: the greeting carries the scramble's second part.
const SECURE_CONNECTION: u32 = 0x0000_8000;
/// The capability flag `CLIENT_PLUGIN_AUTH`: the greeting names its authentication plugin.
const PLUGIN_AUTH: u32 = 0x0008_0000;

/// A MySQL packet: its payload's length in three bytes, least significant first, its sequence
/// number, then the payload.
fn packet(sequence: u8, payload: &[u8]) -> Vec<u8> {
    let length = u32::try_from(payload.len())
        .expect("a packet's length")
        .to_le_bytes();
    let mut packet = vec![length[0], length[1], length[2], sequence];
    packet.extend_from_slice(payload);
    packet
}

/// The server's greeting with the capability flags `capabilities`: the protocol version 10, the
/// server's version, the connection's id, the scramble's first 8 bytes and a zero, the flags' lower
/// half, the character set utf8mb4 (255), the status `SERVER_STATUS_AUTOCOMMIT`, the flags' upper
/// half, the scramble's length 21, 10 reserved bytes, the scramble's other 12 bytes and a zero, and
/// the authentication plugin's name.
fn greeting(capabilities: u32) -> Vec<u8> {
    let flags = capabilities.to_le_bytes();
    let mut payload = vec![10];
    payload.extend_from_slice(b"8.4.0\0");
    payload.extend_from_slice(&1_u32.to_le_bytes());
    payload.extend_from_slice(b"abcdefgh\0");
    payload.extend_from_slice(&flags[..2]);
    payload.push(255);
    payload.extend_from_slice(&2_u16.to_le_bytes());
    payload.extend_from_slice(&flags[2..]);
    payload.push(21);
    payload.extend_from_slice(&[0; 10]);
    payload.extend_from_slice(b"ijklmnopqrst\0");
    payload.extend_from_slice(b"caching_sha2_password\0");
    packet(0, &payload)
}

/// Greets the client as a MySQL server that offers TLS and takes its SSLRequest: the packet of
/// sequence 1 whose 32 bytes open with the client's capability flags, `CLIENT_SSL` among them.
fn agree_to_tls(mut stream: TcpStream) -> Result<TcpStream, String> {
    stream
        .write_all(&greeting(
            PROTOCOL_41 | SSL | SECURE_CONNECTION | PLUGIN_AUTH,
        ))
        .map_err(|error| error.to_string())?;
    let mut header = [0; 4];
    stream
        .read_exact(&mut header)
        .map_err(|error| error.to_string())?;
    let mut request = [0; 32];
    stream
        .read_exact(&mut request)
        .map_err(|error| error.to_string())?;
    let flags = u32::from_le_bytes([request[0], request[1], request[2], request[3]]);
    if header != [32, 0, 0, 1] || flags & SSL == 0 {
        return Err(format!("not an SSLRequest: {header:?}, flags {flags:#x}"));
    }
    Ok(stream)
}

/// Refuses the TLS handshake with [`HANDSHAKE_FAILURE`] and closes its side of the connection, as a
/// server does after a fatal alert (RFC 8446, 6.2), then reads what the client still sends until the
/// client closes too, so that no unread data turns the close into a reset before the client has read
/// the alert.
fn refuse(mut stream: TcpStream) {
    let _ = stream.write_all(&HANDSHAKE_FAILURE);
    let _ = stream.shutdown(Shutdown::Write);
    let _ = io::copy(&mut stream, &mut io::sink());
}

fn authority() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/server-cert.pem")
}

/// The MQTT tests' certificate file `name`: `another-authority.pem`, a certificate of an authority
/// that did not sign the server's, or `two-authorities.pem`, that certificate and then the server's.
fn mqtt_fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/io/mqtt/tests")
        .join(name)
}

/// The URL of a port that nothing listens on, whose refused connection persistence retries.
fn closed_port_url() -> String {
    let address = TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a closed port");
    format!("mysql://trust:secret@{address}/trust_logging")
}

fn test_directory(name: &str) -> PathBuf {
    let root = trust_test_support::unique_temp_path(&format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("the test's directory");
    root
}

/// Specification 11, 6.9.6 and specification 33: the MySQL connection offers the hybrid
/// post-quantum key exchange X25519MLKEM768 first, then X25519, secp256r1 and secp384r1, and a
/// server that refuses its TLS handshake faults persistence at once, with a status that names the
/// refusal. Catches a refusal that the mysql crate reports inside its packet codec's I/O error and
/// counts as a connectivity error, which persistence would retry until its retries run out, and a
/// status that names only the step (checklist G449f).
#[test]
fn the_mysql_connection_offers_the_hybrid_first_and_a_refused_handshake_is_final() {
    let recorder = ClientHelloRecorder::start_with(agree_to_tls, refuse);
    let url = format!("mysql://trust:secret@{}/trust_logging", recorder.address());
    let Err(error) = MySqlDocumentSink::open(&url, "trust_logging", &authority()) else {
        panic!("the server refuses the TLS handshake");
    };
    assert!(
        matches!(error, PersistenceError::Commit(_)),
        "a refused TLS handshake is final: {error:?}"
    );
    assert_eq!(
        status_context(&error),
        "MySQL TLS handshake refused by the server"
    );
    assert_eq!(recorder.offered(), OFFERED_GROUPS);
}

/// Specification 33: a connection lost before the server has answered is retried, in the TLS
/// handshake too. A server that closes the connection after the client's ClientHello gives
/// `PersistenceError::Connection`. Catches a classification that takes every I/O error of the
/// handshake for a refusal, which would fault persistence for a server that restarts.
#[test]
fn a_connection_lost_in_the_tls_handshake_is_retried() {
    let recorder = ClientHelloRecorder::start_with(agree_to_tls, drop);
    let url = format!("mysql://trust:secret@{}/trust_logging", recorder.address());
    let Err(error) = MySqlDocumentSink::open(&url, "trust_logging", &authority()) else {
        panic!("the server closes the connection in the handshake");
    };
    assert!(
        matches!(error, PersistenceError::Connection(_)),
        "a connection lost in the handshake is retried: {error:?}"
    );
    assert_eq!(recorder.offered(), OFFERED_GROUPS);
}

/// Specification 33: a CA file that holds no certificate, a PEM section that cannot be read, or a
/// certificate that rustls cannot take as a trust anchor faults persistence before any connection,
/// as PostgreSQL's does. Catches an empty file, with which the mysql crate would trust only the
/// authorities built into it; a malformed PEM section, which the crate reports as an I/O error that
/// it counts as a connectivity error, retried until persistence's retries run out; and a section
/// that holds no certificate, or a file without certificate sections, which the crate takes for one
/// DER certificate, both of which the crate refuses only after a server answers. The URL names a
/// closed port, so a check left to the crate would end in a refused connection, which is retried.
#[test]
fn a_ca_file_without_a_readable_certificate_faults_before_any_connection() {
    let url = closed_port_url();
    let root = test_directory("trust-mysql-ca-file");
    let malformed = b"-----BEGIN CERTIFICATE-----\n!!!!\n-----END CERTIFICATE-----\n";
    let not_a_certificate = b"-----BEGIN CERTIFICATE-----\naGVsbG8=\n-----END CERTIFICATE-----\n";
    let certificate_then_malformed = [
        std::fs::read(authority()).expect("the fixture certificate"),
        malformed.to_vec(),
    ]
    .concat();
    for (name, content) in [
        ("empty.pem", &b""[..]),
        ("malformed.pem", &malformed[..]),
        (
            "certificate-then-malformed.pem",
            &certificate_then_malformed[..],
        ),
        ("not-a-certificate.pem", &not_a_certificate[..]),
        ("no-sections.pem", &b"not a certificate\n"[..]),
    ] {
        let path = root.join(name);
        std::fs::write(&path, content).expect("write the CA file");
        let Err(PersistenceError::Commit(message)) =
            MySqlDocumentSink::open(&url, "trust_logging", &path)
        else {
            panic!("the CA file {name} faults persistence");
        };
        assert!(
            message.starts_with("MySQL parse CA certificate: "),
            "{name}: {message}"
        );
    }
    std::fs::remove_dir_all(root).expect("remove the test's directory");
}

/// Specification 33: persistence requires TLS, so a server whose greeting does not offer it faults
/// persistence at once, as PostgreSQL's does, with a status that says so, and the client sends it
/// no login: at most the COM_QUIT with which the mysql crate leaves a connection. Catches the driver
/// error that the mysql crate counts as a connectivity error, which persistence would retry until
/// its retries run out, and a status that names only the step (checklist G449f).
#[test]
fn a_server_without_tls_faults_persistence() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("the server's listener");
    let address = listener.local_addr().expect("the server's address");
    let server = thread::spawn(move || -> Result<Vec<u8>, String> {
        let (mut stream, _) = listener.accept().map_err(|error| error.to_string())?;
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .map_err(|error| error.to_string())?;
        stream
            .write_all(&greeting(PROTOCOL_41 | SECURE_CONNECTION | PLUGIN_AUTH))
            .map_err(|error| error.to_string())?;
        // What the client sends after the greeting, until it closes the connection.
        let mut after = Vec::new();
        stream
            .read_to_end(&mut after)
            .map_err(|error| error.to_string())?;
        Ok(after)
    });
    let url = format!("mysql://trust:secret@{address}/trust_logging");
    let opened = MySqlDocumentSink::open(&url, "trust_logging", &authority());
    assert!(
        matches!(opened, Err(PersistenceError::Commit(_))),
        "a server without TLS is final: {opened:?}"
    );
    assert_eq!(
        opened.as_ref().err().map(status_context),
        Some("MySQL server without TLS")
    );
    let _ = TcpStream::connect(address);
    let after = server
        .join()
        .expect("the server's thread")
        .expect("what the client sent");
    assert!(
        !after
            .windows(b"trust".len())
            .any(|window| window == b"trust"),
        "the client sends its login without TLS: {after:?}"
    );
}

/// Specification 33 and the mysql crate: a CA file without certificate sections is one DER
/// certificate, as the crate reads it, so a DER certificate passes the check of the file and the
/// connection goes on to the server. The URL names a closed port, whose refused connection is
/// retried. Catches a check that refuses a CA file that the crate takes.
#[test]
fn a_ca_file_of_one_der_certificate_is_taken_as_the_mysql_crate_takes_it() {
    let url = closed_port_url();
    let root = test_directory("trust-mysql-der-ca-file");
    let path = root.join("authority.der");
    let certificate = CertificateDer::from_pem_file(authority()).expect("the fixture certificate");
    std::fs::write(&path, certificate.as_ref()).expect("write the CA file");
    let opened = MySqlDocumentSink::open(&url, "trust_logging", &path);
    assert!(
        matches!(opened, Err(PersistenceError::Connection(_))),
        "a DER CA file goes on to the connection: {opened:?}"
    );
    std::fs::remove_dir_all(root).expect("remove the test's directory");
}

/// Specification 11, 6.9.6: the MySQL connection trusts every certificate of its CA file. A file
/// that holds another authority's certificate first and the server's after it verifies the server,
/// whose TLS handshake completes. Catches a CA file read for its first certificate alone.
#[test]
fn the_mysql_connection_trusts_every_certificate_of_its_ca_file() {
    let (address, server) = tls_server(agree_to_tls, |_| Ok(()));
    let url = format!("mysql://trust:secret@{address}/trust_logging");
    let opened =
        MySqlDocumentSink::open(&url, "trust_logging", &mqtt_fixture("two-authorities.pem"));
    assert!(opened.is_err(), "the server closes after the handshake");
    assert_eq!(result_of(address, server), Ok(()));
}

/// Specification 33: a server certificate that the MySQL connection refuses faults persistence at
/// once, with a status that names why. The CA file holds another authority's certificate, which did
/// not sign the server's. Catches a classification that faults on the server's refusal alone and
/// retries the client's own refusal of the certificate until persistence's retries run out, and a
/// status that names only the step (checklist G449f).
#[test]
fn a_server_certificate_that_the_mysql_connection_refuses_faults_persistence() {
    let (address, server) = tls_server(agree_to_tls, |_| Ok(()));
    let url = format!("mysql://trust:secret@{address}/trust_logging");
    let opened = MySqlDocumentSink::open(
        &url,
        "trust_logging",
        &mqtt_fixture("another-authority.pem"),
    );
    assert!(
        matches!(opened, Err(PersistenceError::Commit(_))),
        "a refused certificate is final: {opened:?}"
    );
    assert_eq!(
        opened.as_ref().err().map(status_context),
        Some("MySQL TLS certificate issuer not trusted")
    );
    assert!(
        result_of(address, server).is_err(),
        "the client ends the handshake"
    );
}
