use super::*;

#[test]
fn initial_http_transport_failure_is_retryable_connection_error() {
    let transport = std::thread::scope(|scope| {
        // Keep the fixture inside the scope so panic cleanup closes the connection
        // before the scope joins its HTTP caller.
        let endpoint = super::super::transport_failure_fixture::TransportFailureEndpoint::new()
            .expect("own unavailable local endpoint");
        let address = endpoint.address();
        let request = scope.spawn(move || {
            ureq::get(&format!("http://{address}/health"))
                .call()
                .expect_err("disconnected peer must fail the real health request")
        });
        let connection = endpoint.wait_for_request();
        connection
            .shutdown(std::net::Shutdown::Both)
            .expect("close observed health request");
        drop(connection);
        request.join().expect("join health request")
    });

    let classified = http_error("initial health request")(transport);

    assert!(
        matches!(classified, PersistenceError::Connection(_)),
        "initial transport failure must consume the reconnect policy: {classified}"
    );
}

#[test]
fn initial_http_status_failure_remains_permanent() {
    let classified = http_error("initial health request")(ureq::Error::StatusCode(401));

    assert!(matches!(classified, PersistenceError::Commit(_)));
}

#[test]
fn reopening_generation_1_spool_reapplies_connection_local_durability_pragmas() {
    static CASE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let root = trust_test_support::unique_temp_path(&format!(
        "trust-logging-spool-reopen-{}-{}",
        std::process::id(),
        CASE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&root).expect("create isolated spool directory");
    let path = root.join("spool.sqlite3");
    {
        let connection = Connection::open(&path).expect("create spool");
        initialize_spool_schema(&connection).expect("initialize spool");
    }
    let reopened = Connection::open(&path).expect("reopen spool");
    reopened
        .execute_batch(
            "PRAGMA foreign_keys=OFF; PRAGMA synchronous=NORMAL; PRAGMA journal_mode=DELETE;",
        )
        .expect("simulate connection-local defaults before validation");
    initialize_spool_schema(&reopened).expect("validate reopened spool");
    let foreign_keys: u32 = reopened
        .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
        .expect("read foreign-key mode");
    let synchronous: u32 = reopened
        .query_row("PRAGMA synchronous", [], |row| row.get(0))
        .expect("read synchronous mode");
    let journal_mode: String = reopened
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .expect("read journal mode");
    assert_eq!(
        foreign_keys, 1,
        "foreign keys must be enabled per connection"
    );
    assert_eq!(synchronous, 2, "spool durability requires synchronous=FULL");
    assert_eq!(journal_mode, "wal", "spool durability requires WAL mode");
    drop(reopened);
    std::fs::remove_dir_all(root).expect("remove isolated spool directory");
}

#[test]
fn generation_1_spool_with_changed_index_fails_closed() {
    static CASE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let root = trust_test_support::unique_temp_path(&format!(
        "trust-logging-spool-contract-{}-{}",
        std::process::id(),
        CASE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&root).expect("create isolated spool directory");
    let path = root.join("spool.sqlite3");
    let connection = Connection::open(&path).expect("open isolated spool");
    initialize_spool_schema(&connection).expect("initialize spool");
    connection
        .execute_batch("DROP INDEX logging_delivery_spool_pending;")
        .expect("damage required generation-1 index");

    let error = initialize_spool_schema(&connection)
        .expect_err("changed generation-1 index must fail closed");
    assert!(
        error
            .to_string()
            .contains("incompatible pre-release spool schema"),
        "unexpected compatibility error: {error}"
    );
    drop(connection);
    std::fs::remove_dir_all(root).expect("remove isolated spool directory");
}

/// Specification 11, 6.9.6: the connection to InfluxDB 3 offers the hybrid post-quantum key
/// exchange X25519MLKEM768 first, then X25519, secp256r1 and secp384r1. Its first request, the
/// health check of `open`, goes to a listener that records its ClientHello and closes the
/// connection, which specification 33 retries as any lost connection. Catches a connection made
/// with ureq's own TLS settings, which take rustls's ring provider in a process that installed
/// none, and so offer X25519, secp256r1 and secp384r1 only, and a classification that takes every
/// I/O error of the handshake for a refusal.
#[test]
fn the_influxdb3_connection_offers_the_hybrid_post_quantum_key_exchange_first() {
    use crate::security::client_hello_recorder::{ClientHelloRecorder, OFFERED_GROUPS};

    let root = trust_test_support::unique_temp_path(&format!(
        "trust-influxdb3-post-quantum-{}",
        std::process::id()
    ));
    let authority =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/server-cert.pem");
    let recorder = ClientHelloRecorder::start();
    let opened = InfluxDb3DocumentSink::open(
        &format!("https://{}", recorder.address()),
        "token",
        "plant",
        &root.join("spool/spool.sqlite3"),
        &authority,
    );
    assert!(
        matches!(opened, Err(PersistenceError::Connection(_))),
        "a connection lost in the handshake is retried: {opened:?}"
    );
    assert_eq!(recorder.offered(), OFFERED_GROUPS);
    std::fs::remove_dir_all(root).expect("remove isolated spool directory");
}

/// Specification 11, 6.9.6: the connection trusts every certificate of its CA file. A file that
/// holds another authority first and the server's certificate after it verifies the server, whose
/// TLS handshake completes. Catches a CA file read for its first certificate alone.
#[test]
fn the_connection_trusts_every_certificate_of_its_ca_file() {
    use super::super::tls_test_server::{result_of, tls_server};

    let root = trust_test_support::unique_temp_path(&format!(
        "trust-influxdb3-two-authorities-{}",
        std::process::id()
    ));
    let authorities =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/io/mqtt/tests/two-authorities.pem");
    let (address, server) = tls_server(Ok, |_| Ok(()));
    let opened = InfluxDb3DocumentSink::open(
        &format!("https://{address}"),
        "token",
        "plant",
        &root.join("spool/spool.sqlite3"),
        &authorities,
    );
    assert!(opened.is_err(), "the server closes after the handshake");
    assert_eq!(result_of(address, server), Ok(()));
    std::fs::remove_dir_all(root).expect("remove isolated spool directory");
}

/// Specification 33: a server that refuses the TLS handshake faults persistence at once, as one
/// that rejects the token does, instead of being retried as a lost connection, with a status that
/// names the refusal. Catches the refusal, which reaches ureq inside an I/O error, taken for a lost
/// connection, which persistence would retry until its retries run out, and a status that names
/// only the request (checklist G449f).
#[test]
fn a_refused_tls_handshake_faults_persistence() {
    use crate::security::client_hello_recorder::{ClientHelloRecorder, OFFERED_GROUPS};
    use std::io::Write;

    /// A fatal `handshake_failure` alert in a TLS record (RFC 5246, 7.2.2; RFC 8446, 6.2).
    const HANDSHAKE_FAILURE: [u8; 7] = [0x15, 0x03, 0x03, 0x00, 0x02, 0x02, 0x28];

    let root = trust_test_support::unique_temp_path(&format!(
        "trust-influxdb3-refused-tls-{}",
        std::process::id()
    ));
    let authority =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/server-cert.pem");
    let recorder = ClientHelloRecorder::start_with(Ok::<_, String>, |mut stream| {
        let _ = stream.write_all(&HANDSHAKE_FAILURE);
        let _ = std::io::copy(&mut stream, &mut std::io::sink());
    });
    let opened = InfluxDb3DocumentSink::open(
        &format!("https://{}", recorder.address()),
        "token",
        "plant",
        &root.join("spool/spool.sqlite3"),
        &authority,
    );
    assert!(
        matches!(opened, Err(PersistenceError::Commit(_))),
        "a refused TLS handshake is final: {opened:?}"
    );
    assert_eq!(
        opened
            .as_ref()
            .err()
            .map(super::super::tls_test_server::status_context),
        Some("InfluxDB 3 TLS handshake refused by the server")
    );
    assert_eq!(recorder.offered(), OFFERED_GROUPS);
    std::fs::remove_dir_all(root).expect("remove isolated spool directory");
}

/// Specification 11, 6.9.6 and specification 33: a CA file that holds no certificate faults
/// persistence, as PostgreSQL's does. Catches an empty trust store, with which no server would be
/// verified and every connection would fail as a refused certificate.
#[test]
fn a_ca_file_without_a_certificate_is_refused() {
    for pem in [&b""[..], &b"not a certificate\n"[..]] {
        let Err(PersistenceError::Commit(message)) = super::tls_agent(pem) else {
            panic!("a CA file without a certificate is refused");
        };
        assert_eq!(
            message,
            "InfluxDB 3 parse CA certificate: the file holds no certificate"
        );
    }
}

/// Specification 11, 6.9.6 and specification 33: a CA file with a certificate section that rustls
/// cannot take as a trust anchor faults persistence, as PostgreSQL's does, also beside a
/// certificate that it can take. Catches the section left out of the trust store without a word,
/// as ureq leaves it, after which the server's certificate would be refused only when the
/// connection reaches the server, or never if the other certificate signed it.
#[test]
fn a_ca_file_section_that_is_not_a_certificate_is_refused() {
    let certificate = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/server-cert.pem"),
    )
    .expect("the fixture certificate");
    let not_a_certificate = b"-----BEGIN CERTIFICATE-----\naGVsbG8=\n-----END CERTIFICATE-----\n";
    for pem in [
        not_a_certificate.to_vec(),
        [certificate, not_a_certificate.to_vec()].concat(),
    ] {
        let Err(PersistenceError::Commit(message)) = super::tls_agent(&pem) else {
            panic!("a CA file with a section that is not a certificate is refused");
        };
        assert!(
            message.starts_with("InfluxDB 3 parse CA certificate: ")
                && message != "InfluxDB 3 parse CA certificate: the file holds no certificate",
            "{message}"
        );
    }
}

/// Specification 33: a server certificate that the connection refuses faults persistence at once,
/// with a status that names why. The CA file holds another authority's certificate, which did not
/// sign the server's. Catches a classification that faults on the server's refusal alone and
/// retries the client's own refusal of the certificate until persistence's retries run out, and a
/// status that names only the request (checklist G449f).
#[test]
fn a_server_certificate_that_the_connection_refuses_faults_persistence() {
    use super::super::tls_test_server::{result_of, status_context, tls_server};

    let root = trust_test_support::unique_temp_path(&format!(
        "trust-influxdb3-refused-certificate-{}",
        std::process::id()
    ));
    let authority =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/io/mqtt/tests/another-authority.pem");
    let (address, server) = tls_server(Ok, |_| Ok(()));
    let opened = InfluxDb3DocumentSink::open(
        &format!("https://{address}"),
        "token",
        "plant",
        &root.join("spool/spool.sqlite3"),
        &authority,
    );
    assert!(
        matches!(opened, Err(PersistenceError::Commit(_))),
        "a refused certificate is final: {opened:?}"
    );
    assert_eq!(
        opened.as_ref().err().map(status_context),
        Some("InfluxDB 3 TLS certificate issuer not trusted")
    );
    assert!(
        result_of(address, server).is_err(),
        "the client ends the handshake"
    );
    std::fs::remove_dir_all(root).expect("remove isolated spool directory");
}

/// Specification 33: a server certificate that is not yet valid is retried, as the PLC may set its
/// clock only after it starts, with a status that says why. The server presents a certificate valid
/// from the year 9000, which the CA file holds. Catches a classification that faults persistence on
/// a certificate refused for the time alone, which a later attempt accepts once the clock is set,
/// and a status that names only the request (checklist G449f).
#[test]
fn a_server_certificate_not_yet_valid_is_retried() {
    use super::super::tls_test_server::{result_of, status_context, tls_server_presenting};

    let root = trust_test_support::unique_temp_path(&format!(
        "trust-influxdb3-not-yet-valid-{}",
        std::process::id()
    ));
    let certificate =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/not-yet-valid-cert.pem");
    let (address, server) = tls_server_presenting("not-yet-valid-cert.pem", Ok, |_| Ok(()));
    let opened = InfluxDb3DocumentSink::open(
        &format!("https://{address}"),
        "token",
        "plant",
        &root.join("spool/spool.sqlite3"),
        &certificate,
    );
    assert!(
        matches!(opened, Err(PersistenceError::Connection(_))),
        "a certificate not yet valid is retried: {opened:?}"
    );
    assert_eq!(
        opened.as_ref().err().map(status_context),
        Some("InfluxDB 3 TLS certificate not yet valid")
    );
    assert!(
        result_of(address, server).is_err(),
        "the client ends the handshake"
    );
    std::fs::remove_dir_all(root).expect("remove isolated spool directory");
}
