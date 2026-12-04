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
/// health check of `open`, goes to a listener that records its ClientHello. Catches a connection
/// made with ureq's own TLS settings, which take rustls's ring provider in a process that installed
/// none, and so offer X25519, secp256r1 and secp384r1 only.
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
    assert!(opened.is_err(), "the listener answers nothing");
    assert_eq!(recorder.offered(), OFFERED_GROUPS);
    std::fs::remove_dir_all(root).expect("remove isolated spool directory");
}
