//! The TLS of the SQL Server connection (specification 11, 6.9.6; specification 33), against a
//! server that speaks only what comes before TLS: TDS's PRELOGIN, whose packets then carry the TLS
//! handshake (MS-TDS 2.2.6.5, 3.2.5.1).

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rustls::{ServerConnection, StreamOwned};

use super::super::tls_test_server::{result_of, server_config};
use super::SqlServerDocumentSink;
use crate::openot_persistence::PersistenceError;
use crate::security::client_hello_recorder::{ClientHelloRecorder, OFFERED_GROUPS};

/// The TDS packet type of PRELOGIN, which also carries the TLS handshake (MS-TDS 2.2.3.1.1).
const PRELOGIN: u8 = 0x12;

/// The TDS packet type of a server's answer (MS-TDS 2.2.3.1.1).
const TABULAR_RESULT: u8 = 0x04;

/// The TDS packet type of the client's login, its first packet over TLS (MS-TDS 2.2.3.1.1).
const LOGIN7: u8 = 0x10;

/// A fatal alert in a TLS record, of the description `description` (RFC 8446, 5.1 and 6).
const fn fatal_alert(description: u8) -> [u8; 7] {
    [0x15, 0x03, 0x03, 0x00, 0x02, 0x02, description]
}

/// A fatal `handshake_failure` alert in a TLS record: a server that shares no protocol version or
/// cipher suite with the client ends the handshake with it (RFC 5246, 7.2.2; RFC 8446, 6.2).
const HANDSHAKE_FAILURE: [u8; 7] = fatal_alert(40);

/// A TDS packet of `kind` that holds `payload` and ends its message: the 8-byte header gives the
/// type, the status 1 (end of message), the length with the header, the server process 0, the
/// packet number 1 and the window 0 (MS-TDS 2.2.3.1).
fn tds_packet(kind: u8, payload: &[u8]) -> Vec<u8> {
    let length = u16::try_from(payload.len() + 8).expect("a TDS packet's length");
    let mut packet = vec![kind, 0x01];
    packet.extend_from_slice(&length.to_be_bytes());
    packet.extend_from_slice(&[0, 0, 1, 0]);
    packet.extend_from_slice(payload);
    packet
}

/// The payloads of the TDS packets that carry the client's TLS handshake, each packet's 8-byte
/// header taken off, as SQL Server reads them.
struct TdsPayloads {
    stream: TcpStream,
    left: usize,
}

impl Read for TdsPayloads {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        while self.left == 0 {
            let mut header = [0; 8];
            self.stream.read_exact(&mut header)?;
            self.left = usize::from(u16::from_be_bytes([header[2], header[3]]))
                .checked_sub(8)
                .ok_or(io::ErrorKind::InvalidData)?;
        }
        let wanted = buffer.len().min(self.left);
        let read = self.stream.read(&mut buffer[..wanted])?;
        self.left -= read;
        Ok(read)
    }
}

/// Takes the client's PRELOGIN and answers as a SQL Server that encrypts: the options VERSION
/// (16.0.1000, sub-build 0) and ENCRYPTION, `ENCRYPT_ON`, each named by its token, the offset of its
/// value and the value's length, then the terminator `0xFF` and the values (MS-TDS 2.2.6.5).
fn agree_to_tls(mut stream: TcpStream) -> Result<TdsPayloads, String> {
    let mut header = [0; 8];
    stream
        .read_exact(&mut header)
        .map_err(|error| error.to_string())?;
    if header[0] != PRELOGIN {
        return Err(format!("not a PRELOGIN: packet type {:#04x}", header[0]));
    }
    let length = usize::from(u16::from_be_bytes([header[2], header[3]]));
    let mut prelogin = vec![0; length.saturating_sub(8)];
    stream
        .read_exact(&mut prelogin)
        .map_err(|error| error.to_string())?;
    let answer = [
        0x00, 0x00, 0x0b, 0x00, 0x06, // VERSION, at 11, 6 bytes
        0x01, 0x00, 0x11, 0x00, 0x01, // ENCRYPTION, at 17, 1 byte
        0xff, // the end of the options
        0x10, 0x00, 0x03, 0xe8, 0x00, 0x00, // 16.0.1000, sub-build 0
        0x01, // ENCRYPT_ON
    ];
    stream
        .write_all(&tds_packet(TABULAR_RESULT, &answer))
        .map_err(|error| error.to_string())?;
    Ok(TdsPayloads { stream, left: 0 })
}

/// Ends the TLS handshake with the alert `alert` in a PRELOGIN packet, then waits for the client
/// to close, so that the client reads the alert before the connection ends.
fn refuse_with(alert: [u8; 7]) -> impl FnOnce(TdsPayloads) + Send + 'static {
    move |mut payloads| {
        let _ = payloads.stream.write_all(&tds_packet(PRELOGIN, &alert));
        let _ = io::copy(&mut payloads.stream, &mut io::sink());
    }
}

/// Starts a SQL Server that agrees to TLS ([`agree_to_tls`]) and completes the TLS handshake that
/// PRELOGIN packets carry, presenting the fixture certificate `certificate` (`tls_test_server`).
/// Its result is the type of the first TDS packet that the client then sends over TLS, its login
/// when it accepted the certificate; the server closes the connection after that byte.
fn complete_tls(certificate: &str) -> (SocketAddr, JoinHandle<Result<u8, String>>) {
    let config = server_config(certificate);
    let listener = TcpListener::bind("127.0.0.1:0").expect("the server's listener");
    let address = listener.local_addr().expect("the server's address");
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().map_err(|error| error.to_string())?;
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .map_err(|error| error.to_string())?;
        let mut payloads = agree_to_tls(stream)?;
        let mut session = ServerConnection::new(config).map_err(|error| error.to_string())?;
        // The handshake's messages travel in PRELOGIN packets both ways (MS-TDS 3.2.5.1).
        while session.is_handshaking() {
            if session.wants_write() {
                let mut flight = Vec::new();
                session
                    .write_tls(&mut flight)
                    .map_err(|error| error.to_string())?;
                payloads
                    .stream
                    .write_all(&tds_packet(PRELOGIN, &flight))
                    .map_err(|error| error.to_string())?;
            } else if session
                .read_tls(&mut payloads)
                .map_err(|error| format!("the TLS handshake: {error}"))?
                == 0
            {
                return Err("the client closed the connection in the TLS handshake".to_string());
            } else {
                session
                    .process_new_packets()
                    .map_err(|error| format!("the TLS handshake: {error}"))?;
            }
        }
        // After the handshake, the TLS records travel on the connection itself.
        let mut first = [0];
        StreamOwned::new(session, payloads.stream)
            .read_exact(&mut first)
            .map_err(|error| format!("the client's first packet over TLS: {error}"))?;
        Ok(first[0])
    });
    (address, server)
}

/// Specification 33: a SQL Server URL's `HostNameInCertificate` names the host that the server's
/// certificate must name in place of the connection's host, as Microsoft's SqlClient checks it, and
/// the certificate's chain is still checked against `ca_cert_path`; SqlClient's spelling `Host Name
/// In Certificate` is not read. Each server presents a fixture certificate that `ca_cert_path`
/// holds, so that only the names decide: the client logs in over TLS when the certificate names the
/// host checked, and persistence faults otherwise. Catches a check of the connection's host when
/// the key names another, a check that accepts either host, a client that checks no name, and a
/// refusal of the key, which reaches a server by an address or an alias that its certificate does
/// not name.
#[test]
fn host_name_in_certificate_names_the_host_that_the_certificate_must_name() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls");
    for (certificate, keys, accepted) in [
        // `server-cert.pem` names localhost, 127.0.0.1 and ::1.
        ("server-cert.pem", "", true),
        (
            "server-cert.pem",
            ";HostNameInCertificate=db.plant.example",
            false,
        ),
        // `other-host-cert.pem` names db.plant.example alone.
        ("other-host-cert.pem", "", false),
        (
            "other-host-cert.pem",
            ";HostNameInCertificate=db.plant.example",
            true,
        ),
        (
            "other-host-cert.pem",
            "; hostname in certificate = 'db.plant.example'",
            true,
        ),
        (
            "other-host-cert.pem",
            ";HostNameInCertificate=historian.plant.example",
            false,
        ),
        (
            "other-host-cert.pem",
            ";Host Name In Certificate=db.plant.example",
            false,
        ),
    ] {
        let (address, server) = complete_tls(certificate);
        let url = format!(
            "server=tcp:127.0.0.1,{};user=sa;password=secret;database=master{keys}",
            address.port()
        );
        let opened =
            SqlServerDocumentSink::open(&url, "trust_logging", &fixtures.join(certificate));
        let first = result_of(address, server);
        if accepted {
            assert_eq!(
                first,
                Ok(LOGIN7),
                "{certificate}{keys}: the client logs in over TLS"
            );
        } else {
            assert!(
                matches!(opened, Err(PersistenceError::Commit(_))),
                "{certificate}{keys}: a refused certificate faults persistence: {opened:?}"
            );
            assert!(
                first.is_err(),
                "{certificate}{keys}: nothing over TLS: {first:?}"
            );
        }
    }
}

/// Specification 11, 6.9.6 and specification 33: the SQL Server connection offers the hybrid
/// post-quantum key exchange X25519MLKEM768 first, then X25519, secp256r1 and secp384r1, in the TLS
/// handshake that its PRELOGIN packets carry, and a server that refuses the handshake faults
/// persistence at once. Catches a connection on the platform's own TLS library, whose groups differ
/// from system to system (checklist G449b), and a refusal that tiberius reports as an I/O error of
/// invalid data taken for a lost connection, which persistence would retry until its retries run
/// out.
#[test]
fn the_sql_server_connection_offers_the_hybrid_first_and_a_refused_handshake_is_final() {
    let authority =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/server-cert.pem");
    let recorder = ClientHelloRecorder::start_with(agree_to_tls, refuse_with(HANDSHAKE_FAILURE));
    let url = format!(
        "server=tcp:127.0.0.1,{};user=sa;password=secret;database=master",
        recorder.address().port()
    );
    let Err(error) = SqlServerDocumentSink::open(&url, "trust_logging", &authority) else {
        panic!("the server refuses the TLS handshake");
    };
    assert!(
        matches!(error, PersistenceError::Commit(_)),
        "a refused TLS handshake is final: {error:?}"
    );
    assert_eq!(recorder.offered(), OFFERED_GROUPS);
}

/// Specification 33: SQL Server's client passes on the TLS library's error only as text, so the
/// three TLS failures that the other backends retry fault SQL Server's persistence at once: a server
/// certificate outside its validity, here one valid from the year 9000 that `ca_cert_path` holds;
/// the server's `internal_error` alert; and the alerts of a message that one side cannot decrypt or
/// verify, `bad_record_mac` and `decrypt_error` (RFC 8446, 6.2). Catches a classification that
/// reads tiberius's text to retry them, and a client that takes a certificate that is not valid
/// yet, which would log in over TLS.
#[test]
fn the_tls_failures_that_other_backends_retry_fault_sql_servers_persistence_at_once() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls");
    let (address, server) = complete_tls("not-yet-valid-cert.pem");
    let url = format!(
        "server=tcp:127.0.0.1,{};user=sa;password=secret;database=master",
        address.port()
    );
    let opened = SqlServerDocumentSink::open(
        &url,
        "trust_logging",
        &fixtures.join("not-yet-valid-cert.pem"),
    );
    let first = result_of(address, server);
    assert!(
        matches!(opened, Err(PersistenceError::Commit(_))),
        "a certificate that is not valid yet faults persistence at once: {opened:?}"
    );
    assert!(first.is_err(), "nothing over TLS: {first:?}");
    for (alert, name) in [
        (fatal_alert(80), "internal_error"),
        (fatal_alert(20), "bad_record_mac"),
        (fatal_alert(51), "decrypt_error"),
    ] {
        let recorder = ClientHelloRecorder::start_with(agree_to_tls, refuse_with(alert));
        let url = format!(
            "server=tcp:127.0.0.1,{};user=sa;password=secret;database=master",
            recorder.address().port()
        );
        let Err(error) =
            SqlServerDocumentSink::open(&url, "trust_logging", &fixtures.join("server-cert.pem"))
        else {
            panic!("{name}: the server ends the handshake");
        };
        assert!(
            matches!(error, PersistenceError::Commit(_)),
            "{name}: the alert faults persistence at once: {error:?}"
        );
    }
}

/// Specification 33: a connection lost before the server has answered is retried, in the TLS
/// handshake too. A server that agrees to TLS and closes the connection after the client's
/// ClientHello gives `PersistenceError::Connection`. Catches a classification that takes every I/O
/// error of the handshake for a refusal, which would fault persistence for a server that restarts.
#[test]
fn a_connection_lost_in_the_tls_handshake_is_retried() {
    let authority =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/server-cert.pem");
    let recorder = ClientHelloRecorder::start_with(agree_to_tls, drop);
    let url = format!(
        "server=tcp:127.0.0.1,{};user=sa;password=secret;database=master",
        recorder.address().port()
    );
    let Err(error) = SqlServerDocumentSink::open(&url, "trust_logging", &authority) else {
        panic!("the server closes the connection in the handshake");
    };
    assert!(
        matches!(error, PersistenceError::Connection(_)),
        "a connection lost in the handshake is retried: {error:?}"
    );
    assert_eq!(recorder.offered(), OFFERED_GROUPS);
}

/// A URL of a SQL Server on a port where nothing listens, with `keys` added: a connection that gets
/// as far as the network is refused there, which persistence retries.
fn closed_port_url(keys: &str) -> String {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a free port")
        .port();
    format!("server=tcp:127.0.0.1,{port};user=sa;password=secret;database=master{keys}")
}

/// Specification 33: a connection URL that sets the client's own trust is refused before any
/// connection, which faults persistence: `TrustServerCertificate=true`, or `yes` in any case and
/// with spaces, would trust any certificate, and `TrustServerCertificateCA` a CA file beside
/// `ca_cert_path`. `TrustServerCertificate=false` is accepted, and the connection goes on to the
/// network. The URL is read as the client reads it: a value in quotes, and the last value of a
/// key given twice. Catches the panic of tiberius's `Config::trust_cert_ca` on a URL that trusts
/// any certificate, which stopped the persistence worker without a fault (checklist G452), a URL's
/// CA file trusted beside `ca_cert_path`, a refusal of `TrustServerCertificate=false`, and a check
/// that reads the URL otherwise than the client, by hand: a quoted `true` passed it to the panic,
/// and an earlier `true` that a later `false` replaced refused the URL.
#[test]
fn a_url_that_sets_the_clients_trust_is_refused_before_any_connection() {
    let authority =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/server-cert.pem");
    let trusts_any = "SQL Server connection URL trusts any certificate";
    let names_a_ca = "SQL Server connection URL names a CA file";
    for (keys, refusal) in [
        (";TrustServerCertificate=true", trusts_any),
        ("; trustservercertificate = YES ", trusts_any),
        (";TrustServerCertificate='true'", trusts_any),
        (
            ";TrustServerCertificate=false;TrustServerCertificate=true",
            trusts_any,
        ),
        (";TrustServerCertificateCA=other-ca.pem", names_a_ca),
        (
            ";TrustServerCertificate=false;TrustServerCertificateCA=other-ca.pem",
            names_a_ca,
        ),
    ] {
        let url = closed_port_url(keys);
        let Err(error) = SqlServerDocumentSink::open(&url, "trust_logging", &authority) else {
            panic!("{keys}: no server listens");
        };
        let PersistenceError::Commit(message) = &error else {
            panic!("{keys} faults persistence: {error:?}");
        };
        assert!(
            message.starts_with(&format!("{refusal}: ")),
            "{keys}: {message}"
        );
    }
    for keys in [
        ";TrustServerCertificate=false",
        ";TrustServerCertificate=true;TrustServerCertificate=false",
    ] {
        let url = closed_port_url(keys);
        let Err(error) = SqlServerDocumentSink::open(&url, "trust_logging", &authority) else {
            panic!("{keys}: no server listens");
        };
        assert!(
            matches!(error, PersistenceError::Connection(_)),
            "{keys} goes on to the network: {error:?}"
        );
    }
}
