//! The supervision of the persistence worker (specification 33): a worker that panics faults
//! persistence, also the worker that the service starts, and a worker that ends keeps the status it
//! set.

use std::sync::{Arc, Mutex};

use super::{spawn_supervised_worker, OpenOtPersistenceState, OpenOtPersistenceStatus};

/// The error of persistence whose worker a panic stopped, as specification 33 words it.
const STOPPED_ON_A_PANIC: &str =
    "OpenOT persistence worker stopped on an internal error; the runtime's standard error names it";

/// The status of persistence while its worker opens the database.
fn starting() -> OpenOtPersistenceStatus {
    OpenOtPersistenceStatus {
        state: OpenOtPersistenceState::Starting,
        backend: Some("sqlserver".to_string()),
        schema_version: None,
        documents_read: 0,
        documents_committed: 0,
        documents_duplicated: 0,
        remote_pending: 0,
        projection_rows_committed: 0,
        unclassified_event_count: 0,
        reconciled_part_count: 0,
        pending_part_count: 0,
        documents_retried: 0,
        pending: 0,
        rejected: 0,
        unresolved: 0,
        loss_range_count: 0,
        lost_record_count: 0,
        cursor_abs: 0,
        head_abs: 0,
        last_success_time_ns: None,
        last_error: None,
    }
}

/// Specification 33: a defect that stops the persistence worker, a panic in the worker or in a
/// database client, faults persistence and says so. Catches a supervision that lets the panic end
/// the thread with the status still `starting` while persistence stands still, as a SQL Server URL
/// with `TrustServerCertificate=true` did in tiberius's `Config::trust_cert_ca` (checklist G452).
#[test]
fn a_worker_that_panics_faults_persistence() {
    let status = Arc::new(Mutex::new(starting()));
    let worker = spawn_supervised_worker(Arc::clone(&status), || panic!("a defect in the worker"))
        .expect("the worker thread");
    worker
        .join()
        .expect("the supervision ends the thread without a panic");
    let status = status.lock().expect("the status");
    assert_eq!(status.state, OpenOtPersistenceState::Faulted);
    assert_eq!(status.last_error.as_deref(), Some(STOPPED_ON_A_PANIC));
}

/// Specification 33: a panic in the worker that the service starts, here at the worker's first
/// read of the database's settings, faults persistence. Catches a service that starts its worker
/// without the supervision that `a_worker_that_panics_faults_persistence` proves: the panic then
/// ends the thread, and the status stays `starting` while persistence stands still.
#[cfg(feature = "openot-database-influxdb3")]
#[test]
fn a_panic_in_the_worker_that_the_service_starts_faults_persistence() {
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};

    use open_ot_definition::sample_definition;
    use open_ot_shm::SharedRecordPublisher;

    use super::{OpenOtPersistenceService, OpenOtTelemetryConfig};
    use crate::config::{
        OpenOtInfluxDb3PersistenceConfig, OpenOtPersistenceBackend, OpenOtPersistenceConfig,
    };

    let root = trust_test_support::unique_temp_path(&format!(
        "trust-openot-worker-panic-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).expect("root");
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).expect("secure root");
    std::fs::write(
        root.join("openot-definition.json"),
        serde_json::to_vec_pretty(&sample_definition()).expect("serialize definition"),
    )
    .expect("write definition");
    let _publisher =
        SharedRecordPublisher::create(root.join("openot.shm"), 4096).expect("publisher");
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/tls/server-cert.pem"
        ),
        root.join("database-ca.pem"),
    )
    .expect("copy a parseable CA certificate");
    let config = OpenOtTelemetryConfig {
        enabled: true,
        path: "openot.shm".into(),
        persistence: OpenOtPersistenceConfig {
            enabled: true,
            backend: Some(OpenOtPersistenceBackend::InfluxDb3),
            influxdb3: Some(OpenOtInfluxDb3PersistenceConfig {
                host_env: "INFLUX_HOST".into(),
                token_env: "INFLUX_TOKEN".into(),
                database: "trust_logging".into(),
                spool_path: "trust-logging-spool.sqlite3".into(),
                max_bytes: 1_073_741_824,
                ca_cert_path: Some("database-ca.pem".into()),
            }),
            ..OpenOtPersistenceConfig::default()
        },
        ..OpenOtTelemetryConfig::default()
    };
    // The start reads the settings on the caller's thread; the worker reads them again on its own.
    let environment = |name: &str| {
        if std::thread::current().name() == Some("trust-openot-persistence") {
            panic!("a defect in the persistence worker");
        }
        match name {
            "INFLUX_HOST" => Ok("https://127.0.0.1:9".to_string()),
            "INFLUX_TOKEN" => Ok("test-token".to_string()),
            _ => Err(std::env::VarError::NotPresent),
        }
    };
    let mut service = OpenOtPersistenceService::start_with_environment(&config, &root, environment)
        .expect("persistence starts")
        .expect("enabled persistence");
    let deadline = Instant::now() + Duration::from_secs(30);
    while service.status().state == OpenOtPersistenceState::Starting && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    let status = service.status();
    service.shutdown();
    std::fs::remove_dir_all(&root).ok();
    assert_eq!(status.state, OpenOtPersistenceState::Faulted, "{status:?}");
    assert_eq!(status.last_error.as_deref(), Some(STOPPED_ON_A_PANIC));
}

/// Specification 33: a worker that ends on its own, as at shutdown, keeps the status it set.
/// Catches a supervision that faults persistence whenever its worker ends.
#[test]
fn a_worker_that_ends_keeps_its_status() {
    let status = Arc::new(Mutex::new(starting()));
    let worker_status = Arc::clone(&status);
    let worker = spawn_supervised_worker(Arc::clone(&status), move || {
        worker_status.lock().expect("the status").state = OpenOtPersistenceState::Ready;
    })
    .expect("the worker thread");
    worker.join().expect("the worker ends");
    let status = status.lock().expect("the status");
    assert_eq!(status.state, OpenOtPersistenceState::Ready);
    assert_eq!(status.last_error, None);
}
