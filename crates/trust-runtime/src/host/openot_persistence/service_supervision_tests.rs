//! The supervision of the persistence worker (specification 33): a worker that panics faults
//! persistence, and a worker that ends keeps the status it set.

use std::sync::{Arc, Mutex};

use super::{
    spawn_supervised_worker, OpenOtPersistenceState, OpenOtPersistenceStatus, WORKER_PANICKED,
};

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
    assert_eq!(status.last_error.as_deref(), Some(WORKER_PANICKED));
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
