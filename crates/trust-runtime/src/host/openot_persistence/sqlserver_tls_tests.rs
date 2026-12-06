//! The TLS of the SQL Server connection (specification 11, 6.9.6; specification 33), against a
//! server that speaks only what comes before TLS: TDS's PRELOGIN, whose packets then carry the TLS
//! handshake (MS-TDS 2.2.6.5, 3.2.5.1).

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rustls::{ServerConnection, StreamOwned};

use super::super::tls_test_server::{result_of, server_config};
use super::SqlServerDocumentSink;
use crate::config::{
    OpenOtPersistenceBackend, OpenOtPersistenceConfig, OpenOtSqlServerPersistenceConfig,
    OpenOtSqlServerTlsMode,
};
use crate::openot_persistence::{OpenOtDocumentSink, PersistenceError};
use crate::security::client_hello_recorder::{ClientHelloRecorder, OFFERED_GROUPS};

/// The TDS packet type of PRELOGIN, which also carries the TLS handshake (MS-TDS 2.2.3.1.1).
const PRELOGIN: u8 = 0x12;

/// The TDS packet type of a server's answer (MS-TDS 2.2.3.1.1).
const TABULAR_RESULT: u8 = 0x04;

/// The TDS packet type of the client's login, its first packet over TLS (MS-TDS 2.2.3.1.1).
const LOGIN7: u8 = 0x10;

/// The values of PRELOGIN's ENCRYPTION option (MS-TDS 2.2.6.5): the login encrypted and nothing
/// after it, every packet encrypted, nothing encrypted, and every packet encrypted or none sent.
const ENCRYPT_OFF: u8 = 0x00;
const ENCRYPT_ON: u8 = 0x01;
const ENCRYPT_NOT_SUP: u8 = 0x02;
const ENCRYPT_REQ: u8 = 0x03;

/// The summary of the refusal of a URL whose `Encrypt` the client cannot read, before its colon:
/// letters, spaces and a hyphen, which the persistence status keeps (specification 33).
const ENCRYPT_UNREAD: &str = "SQL Server connection URL sets an Encrypt value that cannot be \
     read - leave Encrypt out and set tls";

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

/// Takes the client's PRELOGIN and answers as a SQL Server that encrypts, with `ENCRYPT_ON`
/// ([`prelogin_answer`]).
fn agree_to_tls(mut stream: TcpStream) -> Result<TdsPayloads, String> {
    read_prelogin(&mut stream)?;
    stream
        .write_all(&prelogin_answer(ENCRYPT_ON))
        .map_err(|error| error.to_string())?;
    Ok(TdsPayloads { stream, left: 0 })
}

/// Reads the client's PRELOGIN packet and gives its payload.
fn read_prelogin(stream: &mut TcpStream) -> Result<Vec<u8>, String> {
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
    Ok(prelogin)
}

/// A SQL Server's answer to PRELOGIN: the options VERSION (16.0.1000, sub-build 0) and ENCRYPTION,
/// `encryption`, each named by its token, the offset of its value and the value's length, then the
/// terminator `0xFF` and the values (MS-TDS 2.2.6.5).
fn prelogin_answer(encryption: u8) -> Vec<u8> {
    let answer = [
        0x00, 0x00, 0x0b, 0x00, 0x06, // VERSION, at 11, 6 bytes
        0x01, 0x00, 0x11, 0x00, 0x01, // ENCRYPTION, at 17, 1 byte
        0xff, // the end of the options
        0x10, 0x00, 0x03, 0xe8, 0x00, 0x00, // 16.0.1000, sub-build 0
        encryption,
    ];
    tds_packet(TABULAR_RESULT, &answer)
}

/// The ENCRYPTION value of the PRELOGIN payload `prelogin`, whose options each give a token, the
/// offset of the value and its length, up to the terminator `0xFF` (MS-TDS 2.2.6.5).
fn requested_encryption(prelogin: &[u8]) -> Option<u8> {
    let mut options = prelogin;
    while let [token, offset_high, offset_low, _, _, rest @ ..] = options {
        match token {
            0xff => return None,
            0x01 => {
                let offset = u16::from_be_bytes([*offset_high, *offset_low]);
                return prelogin.get(usize::from(offset)).copied();
            }
            _ => options = rest,
        }
    }
    None
}

/// What a SQL Server that declines encryption saw of the client.
#[derive(Debug, PartialEq)]
struct Declined {
    /// The ENCRYPTION value of the client's PRELOGIN.
    requested: Option<u8>,
    /// The type of the client's next packet, `None` when the client closed the connection instead.
    next_packet: Option<u8>,
}

/// Starts a SQL Server that declines encryption: it answers the client's PRELOGIN with the
/// ENCRYPTION value `answer`, and its result is what it then saw of the client ([`Declined`]).
fn decline_encryption(answer: u8) -> (SocketAddr, JoinHandle<Result<Declined, String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("the server's listener");
    let address = listener.local_addr().expect("the server's address");
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().map_err(|error| error.to_string())?;
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .map_err(|error| error.to_string())?;
        let requested = requested_encryption(&read_prelogin(&mut stream)?);
        stream
            .write_all(&prelogin_answer(answer))
            .map_err(|error| error.to_string())?;
        let mut next = [0];
        let sent = match stream.read(&mut next) {
            Ok(sent) => sent,
            // A client that drops the connection may reset it rather than close it.
            Err(error) if error.kind() == io::ErrorKind::ConnectionReset => 0,
            Err(error) => return Err(format!("the client's next packet: {error}")),
        };
        Ok(Declined {
            requested,
            next_packet: (sent == 1).then_some(next[0]),
        })
    });
    (address, server)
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
        let opened = SqlServerDocumentSink::open(
            &url,
            "trust_logging",
            &fixtures.join(certificate),
            OpenOtSqlServerTlsMode::Require,
        );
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
    let Err(error) = SqlServerDocumentSink::open(
        &url,
        "trust_logging",
        &authority,
        OpenOtSqlServerTlsMode::Require,
    ) else {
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
        OpenOtSqlServerTlsMode::Require,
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
        let Err(error) = SqlServerDocumentSink::open(
            &url,
            "trust_logging",
            &fixtures.join("server-cert.pem"),
            OpenOtSqlServerTlsMode::Require,
        ) else {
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
    let Err(error) = SqlServerDocumentSink::open(
        &url,
        "trust_logging",
        &authority,
        OpenOtSqlServerTlsMode::Require,
    ) else {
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
        let Err(error) = SqlServerDocumentSink::open(
            &url,
            "trust_logging",
            &authority,
            OpenOtSqlServerTlsMode::Require,
        ) else {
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
        let Err(error) = SqlServerDocumentSink::open(
            &url,
            "trust_logging",
            &authority,
            OpenOtSqlServerTlsMode::Require,
        ) else {
            panic!("{keys}: no server listens");
        };
        assert!(
            matches!(error, PersistenceError::Connection(_)),
            "{keys} goes on to the network: {error:?}"
        );
    }
}

/// What a SQL Server of TDS 8.0's strict encryption saw of a client's connection: the ALPN
/// protocols and key exchange groups that the ClientHello offered, the TLS version, group and ALPN
/// protocol negotiated, and the type of the first TDS packet over TLS.
#[derive(Debug, PartialEq, Eq)]
struct StrictHandshake {
    offered_alpn: Vec<Vec<u8>>,
    offered_groups: Vec<rustls::NamedGroup>,
    version: Option<rustls::ProtocolVersion>,
    group: Option<rustls::NamedGroup>,
    alpn: Option<Vec<u8>>,
    first_packet: u8,
}

/// Starts a SQL Server of TDS 8.0's strict encryption (MS-TDS 3.2.5.1): it reads the ClientHello
/// first on the connection, with no PRELOGIN before it, and completes the handshake with TLS 1.2 or
/// 1.3, the groups of truST's own provider, X25519MLKEM768 among them, the ALPN protocol `tds/8.0`
/// and the fixture certificate `certificate` (`tls_test_server`). It closes the connection after
/// the first byte that the client sends over TLS.
fn strict_tls(certificate: &str) -> (SocketAddr, JoinHandle<Result<StrictHandshake, String>>) {
    let mut config = (*server_config(certificate)).clone();
    config.alpn_protocols = vec![b"tds/8.0".to_vec()];
    let config = Arc::new(config);
    let listener = TcpListener::bind("127.0.0.1:0").expect("the server's listener");
    let address = listener.local_addr().expect("the server's address");
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().map_err(|error| error.to_string())?;
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .map_err(|error| error.to_string())?;
        let mut acceptor = rustls::server::Acceptor::default();
        let accepted = loop {
            if acceptor
                .read_tls(&mut stream)
                .map_err(|error| format!("the ClientHello: {error}"))?
                == 0
            {
                return Err("the client closed the connection before its ClientHello".into());
            }
            match acceptor.accept() {
                Ok(Some(accepted)) => break accepted,
                Ok(None) => {}
                Err((error, _)) => {
                    return Err(format!("no ClientHello first on the connection: {error}"));
                }
            }
        };
        let hello = accepted.client_hello();
        let offered_alpn = hello
            .alpn()
            .map(|protocols| protocols.map(<[u8]>::to_vec).collect())
            .unwrap_or_default();
        let offered_groups = hello.named_groups().unwrap_or_default().to_vec();
        let mut session = accepted
            .into_connection(config)
            .map_err(|(error, _)| format!("the TLS handshake: {error}"))?;
        while session.is_handshaking() {
            session
                .complete_io(&mut stream)
                .map_err(|error| format!("the TLS handshake: {error}"))?;
        }
        let version = session.protocol_version();
        let group = session
            .negotiated_key_exchange_group()
            .map(|group| group.name());
        let alpn = session.alpn_protocol().map(<[u8]>::to_vec);
        let mut first = [0];
        StreamOwned::new(session, stream)
            .read_exact(&mut first)
            .map_err(|error| format!("the client's first packet over TLS: {error}"))?;
        Ok(StrictHandshake {
            offered_alpn,
            offered_groups,
            version,
            group,
            alpn,
            first_packet: first[0],
        })
    });
    (address, server)
}

/// Specification 33 and specification 11, 6.9.6: under `tls = "strict"` the SQL Server connection
/// speaks TDS 8.0's strict encryption. Its TLS handshake comes first on the connection, with no
/// PRELOGIN before it, and offers the ALPN protocol `tds/8.0` and the hybrid post-quantum key
/// exchange X25519MLKEM768 first, so that a server of TLS 1.3 and the hybrid negotiates both; its
/// PRELOGIN then travels over TLS. The URL's `Encrypt=false` changes none of it. Catches a strict
/// mode that does not reach the client, which would send PRELOGIN first, a URL's `Encrypt` that
/// overrides the configuration, and a client without `tds/8.0`, which a SQL Server does not take
/// for a strict connection.
#[test]
fn strict_encryption_opens_with_tls_1_3_and_the_hybrid_before_prelogin() {
    let authority =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/server-cert.pem");
    let (address, server) = strict_tls("server-cert.pem");
    let url = format!(
        "server=tcp:127.0.0.1,{};user=sa;password=secret;database=master;Encrypt=false",
        address.port()
    );
    let opened = SqlServerDocumentSink::open(
        &url,
        "trust_logging",
        &authority,
        OpenOtSqlServerTlsMode::Strict,
    );
    let handshake = result_of(address, server);
    assert!(
        opened.is_err(),
        "the server closes the connection after the client's first packet"
    );
    assert_eq!(
        handshake,
        Ok(StrictHandshake {
            offered_alpn: vec![b"tds/8.0".to_vec()],
            offered_groups: OFFERED_GROUPS.to_vec(),
            version: Some(rustls::ProtocolVersion::TLSv1_3),
            group: Some(rustls::NamedGroup::X25519MLKEM768),
            alpn: Some(b"tds/8.0".to_vec()),
            first_packet: PRELOGIN,
        })
    );
}

/// Specification 33: the SQL Server table's `tls` reaches the connection that the sink factory
/// opens: under `strict` the connection opens with the TLS handshake. Catches a factory that opens
/// every SQL Server connection with `require`, whose PRELOGIN a strict server refuses.
#[test]
fn the_tables_tls_reaches_the_connection_that_the_factory_opens() {
    let authority =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/server-cert.pem");
    let (address, server) = strict_tls("server-cert.pem");
    let url = format!(
        "server=tcp:127.0.0.1,{};user=sa;password=secret;database=master",
        address.port()
    );
    let config = OpenOtPersistenceConfig {
        enabled: true,
        backend: Some(OpenOtPersistenceBackend::SqlServer),
        sqlserver: Some(OpenOtSqlServerPersistenceConfig {
            connection_url_env: "TRUST_TEST_OPENOT_SQLSERVER_STRICT_URL".into(),
            schema: "trust_logging".into(),
            tls: OpenOtSqlServerTlsMode::Strict,
            ca_cert_path: Some(authority),
        }),
        ..OpenOtPersistenceConfig::default()
    };
    let opened = OpenOtDocumentSink::open_with_environment(&config, Path::new("/"), &[], &|_| {
        Ok(url.clone())
    });
    let handshake = result_of(address, server);
    assert!(
        opened.is_err(),
        "the server closes the connection after the client's first packet"
    );
    assert_eq!(
        handshake.map(|handshake| (handshake.alpn, handshake.first_packet)),
        Ok((Some(b"tds/8.0".to_vec()), PRELOGIN))
    );
}

/// Specification 33: the configuration's `tls` sets the encryption, so a URL whose `Encrypt` the
/// client cannot read, SqlClient's `Strict`, `Mandatory` and `Optional` among them, is refused
/// before any connection with a message that names `tls`, which faults persistence; a URL whose
/// `Encrypt` it reads, `true`, `false`, `yes` or `no` in any case, or `DANGER_PLAINTEXT`, goes on
/// to the network. The URL is read as the client reads it: the last value of a key given twice. A
/// URL that the client cannot read for another reason keeps the client's own refusal. Catches the
/// client's own refusal of `Encrypt`, which names a feature of the client library, a refusal of a
/// value that the client reads, and a refusal that blames `Encrypt` for another key.
#[test]
fn a_url_encrypt_that_the_client_cannot_read_is_refused_with_the_tls_key() {
    let authority =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/server-cert.pem");
    for tls in [
        OpenOtSqlServerTlsMode::Require,
        OpenOtSqlServerTlsMode::Strict,
    ] {
        for keys in [
            ";Encrypt=Strict",
            "; encrypt = mandatory ",
            ";Encrypt=Optional",
            ";Encrypt=true;Encrypt=strict",
        ] {
            let url = closed_port_url(keys);
            let Err(error) = SqlServerDocumentSink::open(&url, "trust_logging", &authority, tls)
            else {
                panic!("{keys}, {tls:?}: no server listens");
            };
            let PersistenceError::Commit(message) = &error else {
                panic!("{keys}, {tls:?} faults persistence: {error:?}");
            };
            assert!(
                message.starts_with(&format!("{ENCRYPT_UNREAD}: ")),
                "{keys}, {tls:?}: {message}"
            );
        }
        for keys in [
            ";Encrypt=true",
            ";Encrypt=FALSE",
            "; encrypt = no ",
            ";Encrypt=DANGER_PLAINTEXT",
            ";Encrypt=strict;Encrypt=yes",
        ] {
            let url = closed_port_url(keys);
            let Err(error) = SqlServerDocumentSink::open(&url, "trust_logging", &authority, tls)
            else {
                panic!("{keys}, {tls:?}: no server listens");
            };
            assert!(
                matches!(error, PersistenceError::Connection(_)),
                "{keys}, {tls:?} goes on to the network: {error:?}"
            );
        }
        let url = closed_port_url(";Encrypt=true;TrustServerCertificate=maybe");
        let Err(PersistenceError::Commit(message)) =
            SqlServerDocumentSink::open(&url, "trust_logging", &authority, tls)
        else {
            panic!("{tls:?}: a URL that the client cannot read faults persistence");
        };
        assert!(
            message.starts_with("SQL Server parse connection string: "),
            "{tls:?}: {message}"
        );
    }
}

/// Specification 33: under `tls = "require"` a SQL Server connection is encrypted whatever the
/// URL's `Encrypt` says. The client reads `Encrypt=false` as the login encrypted and nothing after
/// it, and `Encrypt=DANGER_PLAINTEXT` as nothing encrypted (MS-TDS 2.2.6.5, `ENCRYPT_OFF` and
/// `ENCRYPT_NOT_SUP`); under `require` its PRELOGIN asks `ENCRYPT_REQ` all the same, and a server
/// that declines, answering `ENCRYPT_OFF` or `ENCRYPT_NOT_SUP`, faults persistence and is sent
/// nothing more. Catches a URL's `Encrypt` that sets the encryption under `require`: with `false`
/// the client would encrypt the login only, and with `DANGER_PLAINTEXT` it would send the login,
/// its password among it, unencrypted.
#[test]
fn a_url_encrypt_that_turns_encryption_off_leaves_require_encrypted() {
    let authority =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/server-cert.pem");
    for (keys, answer) in [
        (";Encrypt=false", ENCRYPT_OFF),
        (";Encrypt=DANGER_PLAINTEXT", ENCRYPT_NOT_SUP),
    ] {
        let (address, server) = decline_encryption(answer);
        let url = format!(
            "server=tcp:127.0.0.1,{};user=sa;password=secret;database=master{keys}",
            address.port()
        );
        let opened = SqlServerDocumentSink::open(
            &url,
            "trust_logging",
            &authority,
            OpenOtSqlServerTlsMode::Require,
        );
        let exchange = result_of(address, server);
        assert_eq!(
            exchange,
            Ok(Declined {
                requested: Some(ENCRYPT_REQ),
                next_packet: None,
            }),
            "{keys}"
        );
        assert!(
            matches!(opened, Err(PersistenceError::Commit(_))),
            "{keys}: a server that declines encryption faults persistence: {:?}",
            opened.err()
        );
    }
}

/// Specification 33: the persistence status keeps the summary of the refusal of a URL whose
/// `Encrypt` the client cannot read, the words before its colon. Catches a summary with a character
/// that the status's redaction refuses, which left the operator "operation failed" and no reason.
#[cfg(unix)]
#[test]
fn the_status_keeps_the_summary_of_an_encrypt_refusal() {
    use super::super::service_error::redacted_error;

    let authority =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/server-cert.pem");
    let url = closed_port_url(";Encrypt=Mandatory");
    let Err(error) = SqlServerDocumentSink::open(
        &url,
        "trust_logging",
        &authority,
        OpenOtSqlServerTlsMode::Require,
    ) else {
        panic!("no server listens");
    };
    assert_eq!(
        redacted_error(&error),
        format!("selected OpenOT persistence backend operation failed: {ENCRYPT_UNREAD}")
    );
}
