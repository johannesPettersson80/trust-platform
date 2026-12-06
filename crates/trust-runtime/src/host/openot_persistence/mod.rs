//! Backend-neutral host contracts for OpenOT document persistence.

#[cfg(any(
    feature = "openot-database-postgresql",
    feature = "openot-database-timescaledb",
    feature = "openot-database-mysql",
    feature = "openot-database-influxdb3",
))]
mod ca_file;
mod consumer;
mod contracts;
mod factory;
#[cfg(any(
    test,
    feature = "openot-database-sqlite",
    feature = "openot-database-postgresql",
    feature = "openot-database-timescaledb",
    feature = "openot-database-mysql",
    feature = "openot-database-sqlserver",
    feature = "openot-database-influxdb3",
))]
mod identity;
#[cfg(feature = "openot-database-influxdb3")]
mod influxdb3;
#[cfg(feature = "openot-database-influxdb3")]
mod influxdb3_read_model;
#[cfg(feature = "openot-database-mysql")]
mod mysql;
#[cfg(feature = "openot-database-mysql")]
mod mysql_read_model;
#[cfg(any(
    feature = "openot-database-postgresql",
    feature = "openot-database-timescaledb"
))]
mod postgres_read_model;
#[cfg(any(
    feature = "openot-database-postgresql",
    feature = "openot-database-timescaledb"
))]
mod postgresql;
#[cfg(any(
    feature = "openot-database-sqlite",
    feature = "openot-database-postgresql",
    feature = "openot-database-timescaledb",
    feature = "openot-database-mysql",
    feature = "openot-database-sqlserver",
    feature = "openot-database-influxdb3",
))]
mod projection;
#[cfg(any(
    feature = "openot-database-sqlite",
    feature = "openot-database-postgresql",
    feature = "openot-database-timescaledb",
    feature = "openot-database-mysql",
    feature = "openot-database-sqlserver",
    feature = "openot-database-influxdb3",
))]
mod projection_domains;
#[cfg(any(
    feature = "openot-database-sqlite",
    feature = "openot-database-postgresql",
    feature = "openot-database-timescaledb",
    feature = "openot-database-mysql",
    feature = "openot-database-sqlserver",
    feature = "openot-database-influxdb3",
))]
mod schema_contract;
mod service;
#[cfg(unix)]
mod service_error;
mod source;
#[cfg(feature = "openot-database-sqlite")]
mod sqlite;
#[cfg(feature = "openot-database-sqlite")]
mod sqlite_read_model;
#[cfg(feature = "openot-database-sqlserver")]
mod sqlserver;
#[cfg(feature = "openot-database-sqlserver")]
mod sqlserver_read_model;
#[cfg(feature = "openot-database-timescaledb")]
mod timescaledb;
#[cfg(any(
    feature = "openot-database-postgresql",
    feature = "openot-database-timescaledb",
    feature = "openot-database-mysql",
    feature = "openot-database-influxdb3",
))]
mod tls_failure;
#[cfg(all(
    test,
    any(
        feature = "openot-database-postgresql",
        feature = "openot-database-timescaledb",
        feature = "openot-database-mysql",
        feature = "openot-database-sqlserver",
        feature = "openot-database-influxdb3",
    )
))]
mod tls_test_server;
mod worker;

#[cfg(all(test, feature = "openot-database-influxdb3"))]
mod transport_failure_fixture;

pub use consumer::OpenOtPersistenceConsumer;
pub use contracts::{
    CommitOutcome, DocumentSink, MaintenanceOutcome, PersistenceBatch, PersistenceCheckpoint,
    PersistenceError,
};
pub use factory::OpenOtDocumentSink;
#[cfg(feature = "openot-database-influxdb3")]
pub use influxdb3::InfluxDb3DocumentSink;
#[cfg(feature = "openot-database-mysql")]
pub use mysql::MySqlDocumentSink;
#[cfg(any(
    feature = "openot-database-postgresql",
    feature = "openot-database-timescaledb"
))]
pub use postgresql::PostgreSqlDocumentSink;
pub use service::{OpenOtPersistenceService, OpenOtPersistenceState, OpenOtPersistenceStatus};
#[cfg(unix)]
pub use source::SharedMemoryOpenOtSource;
#[cfg(unix)]
pub(crate) use source::SharedMemoryOpenOtSourceObserver;
#[cfg(feature = "openot-database-sqlite")]
pub use sqlite::SqliteDocumentSink;
#[cfg(feature = "openot-database-sqlserver")]
pub use sqlserver::SqlServerDocumentSink;
#[cfg(feature = "openot-database-timescaledb")]
pub use timescaledb::TimescaleDbDocumentSink;
pub use worker::{
    OpenOtDocumentSource, OpenOtPersistenceWorker, OpenOtPersistenceWorkerStatus, OpenOtSourcePoll,
};

#[cfg(test)]
mod contract_tests;
