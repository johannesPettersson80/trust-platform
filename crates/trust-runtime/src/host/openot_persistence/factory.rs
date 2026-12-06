use std::path::Path;

use crate::config::{OpenOtPersistenceBackend, OpenOtPersistenceConfig};

#[cfg(feature = "openot-database-influxdb3")]
use super::InfluxDb3DocumentSink;
#[cfg(feature = "openot-database-mysql")]
use super::MySqlDocumentSink;
#[cfg(feature = "openot-database-postgresql")]
use super::PostgreSqlDocumentSink;
#[cfg(feature = "openot-database-sqlserver")]
use super::SqlServerDocumentSink;
#[cfg(feature = "openot-database-sqlite")]
use super::SqliteDocumentSink;
#[cfg(feature = "openot-database-timescaledb")]
use super::TimescaleDbDocumentSink;
use super::{CommitOutcome, DocumentSink, MaintenanceOutcome, PersistenceBatch, PersistenceError};

/// Exactly one concrete sink selected by `runtime.openot.persistence.backend`.
#[derive(Debug)]
pub enum OpenOtDocumentSink {
    /// Local SQLite adapter.
    #[cfg(feature = "openot-database-sqlite")]
    Sqlite(SqliteDocumentSink),
    /// Remote PostgreSQL adapter.
    #[cfg(feature = "openot-database-postgresql")]
    PostgreSql(PostgreSqlDocumentSink),
    /// TimescaleDB adapter with a verified hypertable.
    #[cfg(feature = "openot-database-timescaledb")]
    TimescaleDb(TimescaleDbDocumentSink),
    /// Shared MySQL/MariaDB adapter.
    #[cfg(feature = "openot-database-mysql")]
    MySql(MySqlDocumentSink),
    /// Microsoft SQL Server/Azure SQL adapter, boxed: on Windows its client is about twice the size of the
    /// next-largest sink.
    #[cfg(feature = "openot-database-sqlserver")]
    SqlServer(Box<SqlServerDocumentSink>),
    /// InfluxDB 3 adapter with mandatory local spool.
    #[cfg(feature = "openot-database-influxdb3")]
    InfluxDb3(InfluxDb3DocumentSink),
}

#[cfg(not(all(
    feature = "openot-database-sqlite",
    feature = "openot-database-postgresql",
    feature = "openot-database-timescaledb",
    feature = "openot-database-mysql",
    feature = "openot-database-sqlserver",
    feature = "openot-database-influxdb3"
)))]
fn backend_unavailable(backend: &str) -> PersistenceError {
    PersistenceError::BackendUnavailable(format!(
        "runtime.openot.persistence.backend '{backend}' is not compiled into this binary"
    ))
}

impl OpenOtDocumentSink {
    /// Resolves only the selected backend's required secret-bearing environment variables.
    #[cfg(unix)]
    pub(crate) fn validate_required_environment(
        config: &OpenOtPersistenceConfig,
        environment: &dyn Fn(&str) -> Result<String, std::env::VarError>,
    ) -> Result<(), PersistenceError> {
        let backend = config.backend.ok_or_else(|| {
            PersistenceError::InvalidConfig(
                "runtime.openot.persistence.backend is required".to_string(),
            )
        })?;
        let required = match backend {
            OpenOtPersistenceBackend::Sqlite => Vec::new(),
            OpenOtPersistenceBackend::PostgreSql => vec![config
                .postgresql
                .as_ref()
                .ok_or_else(|| {
                    PersistenceError::InvalidConfig(
                        "runtime.openot.persistence.postgresql is required".to_string(),
                    )
                })?
                .connection_url_env
                .as_str()],
            OpenOtPersistenceBackend::TimescaleDb => vec![config
                .timescaledb
                .as_ref()
                .ok_or_else(|| {
                    PersistenceError::InvalidConfig(
                        "runtime.openot.persistence.timescaledb is required".to_string(),
                    )
                })?
                .connection_url_env
                .as_str()],
            OpenOtPersistenceBackend::MySql => vec![config
                .mysql
                .as_ref()
                .ok_or_else(|| {
                    PersistenceError::InvalidConfig(
                        "runtime.openot.persistence.mysql is required".to_string(),
                    )
                })?
                .connection_url_env
                .as_str()],
            OpenOtPersistenceBackend::SqlServer => vec![config
                .sqlserver
                .as_ref()
                .ok_or_else(|| {
                    PersistenceError::InvalidConfig(
                        "runtime.openot.persistence.sqlserver is required".to_string(),
                    )
                })?
                .connection_url_env
                .as_str()],
            OpenOtPersistenceBackend::InfluxDb3 => {
                let influx = config.influxdb3.as_ref().ok_or_else(|| {
                    PersistenceError::InvalidConfig(
                        "runtime.openot.persistence.influxdb3 is required".to_string(),
                    )
                })?;
                vec![influx.host_env.as_str(), influx.token_env.as_str()]
            }
        };
        for name in required {
            let value = environment(name).map_err(|_| {
                PersistenceError::InvalidConfig(format!("environment variable '{name}' is not set"))
            })?;
            if value.is_empty() {
                return Err(PersistenceError::InvalidConfig(format!(
                    "environment variable '{name}' is empty"
                )));
            }
        }
        Ok(())
    }

    /// Rejects a configured adapter that was omitted from this runtime binary.
    #[cfg(unix)]
    pub(crate) fn validate_backend_available(
        config: &OpenOtPersistenceConfig,
    ) -> Result<(), PersistenceError> {
        let backend = config.backend.ok_or_else(|| {
            PersistenceError::InvalidConfig(
                "runtime.openot.persistence.backend is required".to_string(),
            )
        })?;
        match backend {
            #[cfg(feature = "openot-database-sqlite")]
            OpenOtPersistenceBackend::Sqlite => Ok(()),
            #[cfg(not(feature = "openot-database-sqlite"))]
            OpenOtPersistenceBackend::Sqlite => Err(backend_unavailable("sqlite")),
            #[cfg(feature = "openot-database-postgresql")]
            OpenOtPersistenceBackend::PostgreSql => Ok(()),
            #[cfg(not(feature = "openot-database-postgresql"))]
            OpenOtPersistenceBackend::PostgreSql => Err(backend_unavailable("postgresql")),
            #[cfg(feature = "openot-database-timescaledb")]
            OpenOtPersistenceBackend::TimescaleDb => Ok(()),
            #[cfg(not(feature = "openot-database-timescaledb"))]
            OpenOtPersistenceBackend::TimescaleDb => Err(backend_unavailable("timescaledb")),
            #[cfg(feature = "openot-database-mysql")]
            OpenOtPersistenceBackend::MySql => Ok(()),
            #[cfg(not(feature = "openot-database-mysql"))]
            OpenOtPersistenceBackend::MySql => Err(backend_unavailable("mysql")),
            #[cfg(feature = "openot-database-sqlserver")]
            OpenOtPersistenceBackend::SqlServer => Ok(()),
            #[cfg(not(feature = "openot-database-sqlserver"))]
            OpenOtPersistenceBackend::SqlServer => Err(backend_unavailable("sqlserver")),
            #[cfg(feature = "openot-database-influxdb3")]
            OpenOtPersistenceBackend::InfluxDb3 => Ok(()),
            #[cfg(not(feature = "openot-database-influxdb3"))]
            OpenOtPersistenceBackend::InfluxDb3 => Err(backend_unavailable("influxdb3")),
        }
    }

    #[cfg(unix)]
    pub(crate) fn schema_version(&mut self) -> Result<u32, PersistenceError> {
        match *self {
            #[cfg(feature = "openot-database-sqlite")]
            Self::Sqlite(ref mut sink) => sink.schema_version(),
            #[cfg(feature = "openot-database-postgresql")]
            Self::PostgreSql(ref mut sink) => sink.schema_version(),
            #[cfg(feature = "openot-database-timescaledb")]
            Self::TimescaleDb(ref mut sink) => sink.schema_version(),
            #[cfg(feature = "openot-database-mysql")]
            Self::MySql(ref mut sink) => sink.schema_version(),
            #[cfg(feature = "openot-database-sqlserver")]
            Self::SqlServer(ref mut sink) => sink.schema_version(),
            #[cfg(feature = "openot-database-influxdb3")]
            Self::InfluxDb3(ref mut sink) => sink.schema_version(),
        }
    }

    /// Validates and opens only the explicitly selected adapter.
    pub fn open(
        config: &OpenOtPersistenceConfig,
        bundle_root: &Path,
    ) -> Result<Self, PersistenceError> {
        Self::open_with_definitions(config, bundle_root, &[])
    }

    pub(crate) fn open_with_definitions(
        config: &OpenOtPersistenceConfig,
        bundle_root: &Path,
        definitions: &[open_ot_definition::DefinitionFile],
    ) -> Result<Self, PersistenceError> {
        Self::open_with_environment(config, bundle_root, definitions, &|name| {
            std::env::var(name)
        })
    }

    pub(super) fn open_with_environment(
        config: &OpenOtPersistenceConfig,
        _bundle_root: &Path,
        _definitions: &[open_ot_definition::DefinitionFile],
        environment: &dyn Fn(&str) -> Result<String, std::env::VarError>,
    ) -> Result<Self, PersistenceError> {
        // SQLite-only compositions do not resolve secret-bearing variables.
        let _ = environment;
        if !config.enabled {
            return Err(PersistenceError::InvalidConfig(
                "runtime.openot.persistence is disabled".to_string(),
            ));
        }
        let backend = config.backend.ok_or_else(|| {
            PersistenceError::InvalidConfig(
                "runtime.openot.persistence.backend is required".to_string(),
            )
        })?;
        match backend {
            #[cfg(feature = "openot-database-sqlite")]
            OpenOtPersistenceBackend::Sqlite => {
                let sqlite = config.sqlite.as_ref().ok_or_else(|| {
                    PersistenceError::InvalidConfig(
                        "runtime.openot.persistence.sqlite is required".to_string(),
                    )
                })?;
                let path = written_sqlite_file(_bundle_root, &sqlite.path, "SQLite")?;
                SqliteDocumentSink::open_with_definitions(&path, _definitions.to_vec())
                    .map(Self::Sqlite)
            }
            #[cfg(not(feature = "openot-database-sqlite"))]
            OpenOtPersistenceBackend::Sqlite => Err(backend_unavailable("sqlite")),
            #[cfg(feature = "openot-database-postgresql")]
            OpenOtPersistenceBackend::PostgreSql => {
                let postgresql = config.postgresql.as_ref().ok_or_else(|| {
                    PersistenceError::InvalidConfig(
                        "runtime.openot.persistence.postgresql is required".to_string(),
                    )
                })?;
                let connection_url =
                    environment(postgresql.connection_url_env.as_str()).map_err(|_| {
                        PersistenceError::InvalidConfig(format!(
                            "environment variable '{}' is not set",
                            postgresql.connection_url_env
                        ))
                    })?;
                let ca_cert_path = postgresql.ca_cert_path.as_ref().ok_or_else(|| {
                    PersistenceError::InvalidConfig(
                        "runtime.openot.persistence.postgresql.ca_cert_path is required"
                            .to_string(),
                    )
                })?;
                let ca_cert_path = if ca_cert_path.is_absolute() {
                    ca_cert_path.clone()
                } else {
                    _bundle_root.join(ca_cert_path)
                };
                PostgreSqlDocumentSink::open_with_definitions(
                    &connection_url,
                    postgresql.schema.as_str(),
                    &ca_cert_path,
                    _definitions.to_vec(),
                )
                .map(Self::PostgreSql)
            }
            #[cfg(not(feature = "openot-database-postgresql"))]
            OpenOtPersistenceBackend::PostgreSql => Err(backend_unavailable("postgresql")),
            #[cfg(feature = "openot-database-timescaledb")]
            OpenOtPersistenceBackend::TimescaleDb => {
                let timescaledb = config.timescaledb.as_ref().ok_or_else(|| {
                    PersistenceError::InvalidConfig(
                        "runtime.openot.persistence.timescaledb is required".to_string(),
                    )
                })?;
                let connection_url =
                    environment(timescaledb.connection_url_env.as_str()).map_err(|_| {
                        PersistenceError::InvalidConfig(format!(
                            "environment variable '{}' is not set",
                            timescaledb.connection_url_env
                        ))
                    })?;
                let ca_cert_path = timescaledb.ca_cert_path.as_ref().ok_or_else(|| {
                    PersistenceError::InvalidConfig(
                        "runtime.openot.persistence.timescaledb.ca_cert_path is required"
                            .to_string(),
                    )
                })?;
                let ca_cert_path = if ca_cert_path.is_absolute() {
                    ca_cert_path.clone()
                } else {
                    _bundle_root.join(ca_cert_path)
                };
                TimescaleDbDocumentSink::open_with_definitions(
                    &connection_url,
                    timescaledb.schema.as_str(),
                    &ca_cert_path,
                    _definitions.to_vec(),
                )
                .map(Self::TimescaleDb)
            }
            #[cfg(not(feature = "openot-database-timescaledb"))]
            OpenOtPersistenceBackend::TimescaleDb => Err(backend_unavailable("timescaledb")),
            #[cfg(feature = "openot-database-mysql")]
            OpenOtPersistenceBackend::MySql => {
                let mysql = config.mysql.as_ref().ok_or_else(|| {
                    PersistenceError::InvalidConfig(
                        "runtime.openot.persistence.mysql is required".to_string(),
                    )
                })?;
                let connection_url =
                    environment(mysql.connection_url_env.as_str()).map_err(|_| {
                        PersistenceError::InvalidConfig(format!(
                            "environment variable '{}' is not set",
                            mysql.connection_url_env
                        ))
                    })?;
                let ca_cert_path = mysql.ca_cert_path.as_ref().ok_or_else(|| {
                    PersistenceError::InvalidConfig(
                        "runtime.openot.persistence.mysql.ca_cert_path is required".to_string(),
                    )
                })?;
                let ca_cert_path = if ca_cert_path.is_absolute() {
                    ca_cert_path.clone()
                } else {
                    _bundle_root.join(ca_cert_path)
                };
                MySqlDocumentSink::open_with_definitions(
                    &connection_url,
                    mysql.database.as_str(),
                    &ca_cert_path,
                    _definitions.to_vec(),
                )
                .map(Self::MySql)
            }
            #[cfg(not(feature = "openot-database-mysql"))]
            OpenOtPersistenceBackend::MySql => Err(backend_unavailable("mysql")),
            #[cfg(feature = "openot-database-sqlserver")]
            OpenOtPersistenceBackend::SqlServer => {
                let sqlserver = config.sqlserver.as_ref().ok_or_else(|| {
                    PersistenceError::InvalidConfig(
                        "runtime.openot.persistence.sqlserver is required".to_string(),
                    )
                })?;
                let connection_url =
                    environment(sqlserver.connection_url_env.as_str()).map_err(|_| {
                        PersistenceError::InvalidConfig(format!(
                            "environment variable '{}' is not set",
                            sqlserver.connection_url_env
                        ))
                    })?;
                let ca_cert_path = sqlserver.ca_cert_path.as_ref().ok_or_else(|| {
                    PersistenceError::InvalidConfig(
                        "runtime.openot.persistence.sqlserver.ca_cert_path is required".to_string(),
                    )
                })?;
                let ca_cert_path = if ca_cert_path.is_absolute() {
                    ca_cert_path.clone()
                } else {
                    _bundle_root.join(ca_cert_path)
                };
                SqlServerDocumentSink::open_with_definitions(
                    &connection_url,
                    sqlserver.schema.as_str(),
                    &ca_cert_path,
                    sqlserver.tls,
                    _definitions.to_vec(),
                )
                .map(|sink| Self::SqlServer(Box::new(sink)))
            }
            #[cfg(not(feature = "openot-database-sqlserver"))]
            OpenOtPersistenceBackend::SqlServer => Err(backend_unavailable("sqlserver")),
            #[cfg(feature = "openot-database-influxdb3")]
            OpenOtPersistenceBackend::InfluxDb3 => {
                open_influxdb3(config, _bundle_root, _definitions, environment).map(Self::InfluxDb3)
            }
            #[cfg(not(feature = "openot-database-influxdb3"))]
            OpenOtPersistenceBackend::InfluxDb3 => Err(backend_unavailable("influxdb3")),
        }
    }

    #[cfg(all(test, feature = "openot-real-database-tests"))]
    pub(crate) fn storage_bytes(&mut self) -> Result<u64, PersistenceError> {
        match *self {
            #[cfg(feature = "openot-database-sqlite")]
            Self::Sqlite(ref mut sink) => sink.storage_bytes(),
            #[cfg(feature = "openot-database-postgresql")]
            Self::PostgreSql(ref mut sink) => sink.storage_bytes(),
            #[cfg(feature = "openot-database-timescaledb")]
            Self::TimescaleDb(ref mut sink) => sink.storage_bytes(),
            #[cfg(feature = "openot-database-mysql")]
            Self::MySql(ref mut sink) => sink.storage_bytes(),
            #[cfg(feature = "openot-database-sqlserver")]
            Self::SqlServer(ref mut sink) => sink.storage_bytes(),
            #[cfg(feature = "openot-database-influxdb3")]
            Self::InfluxDb3(ref mut sink) => sink.spool_logical_bytes(),
        }
    }
}

#[cfg(feature = "openot-database-influxdb3")]
fn open_influxdb3(
    config: &OpenOtPersistenceConfig,
    bundle_root: &Path,
    definitions: &[open_ot_definition::DefinitionFile],
    environment: &dyn Fn(&str) -> Result<String, std::env::VarError>,
) -> Result<InfluxDb3DocumentSink, PersistenceError> {
    let influx = config.influxdb3.as_ref().ok_or_else(|| {
        PersistenceError::InvalidConfig(
            "runtime.openot.persistence.influxdb3 is required".to_string(),
        )
    })?;
    let required_env = |name: &str| {
        environment(name).map_err(|_| {
            PersistenceError::InvalidConfig(format!("environment variable '{name}' is not set"))
        })
    };
    let host = required_env(influx.host_env.as_str())?;
    let token = required_env(influx.token_env.as_str())?;
    let resolve = |path: &Path| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            bundle_root.join(path)
        }
    };
    let spool = written_sqlite_file(bundle_root, &influx.spool_path, "InfluxDB 3 spool")?;
    let ca = influx.ca_cert_path.as_ref().ok_or_else(|| {
        PersistenceError::InvalidConfig(
            "runtime.openot.persistence.influxdb3.ca_cert_path is required".to_string(),
        )
    })?;
    InfluxDb3DocumentSink::open_bounded_with_definitions(
        &host,
        &token,
        influx.database.as_str(),
        &spool,
        &resolve(ca),
        influx.max_bytes,
        definitions.to_vec(),
    )
}

impl DocumentSink for OpenOtDocumentSink {
    fn maintenance_status(&mut self) -> Result<MaintenanceOutcome, PersistenceError> {
        match *self {
            #[cfg(feature = "openot-database-sqlite")]
            Self::Sqlite(ref mut sink) => sink.maintenance_status(),
            #[cfg(feature = "openot-database-postgresql")]
            Self::PostgreSql(ref mut sink) => sink.maintenance_status(),
            #[cfg(feature = "openot-database-timescaledb")]
            Self::TimescaleDb(ref mut sink) => sink.maintenance_status(),
            #[cfg(feature = "openot-database-mysql")]
            Self::MySql(ref mut sink) => sink.maintenance_status(),
            #[cfg(feature = "openot-database-sqlserver")]
            Self::SqlServer(ref mut sink) => sink.maintenance_status(),
            #[cfg(feature = "openot-database-influxdb3")]
            Self::InfluxDb3(ref mut sink) => sink.maintenance_status(),
        }
    }

    fn maintenance(&mut self) -> Result<usize, PersistenceError> {
        match *self {
            #[cfg(feature = "openot-database-sqlite")]
            Self::Sqlite(ref mut sink) => sink.maintenance(),
            #[cfg(feature = "openot-database-postgresql")]
            Self::PostgreSql(ref mut sink) => sink.maintenance(),
            #[cfg(feature = "openot-database-timescaledb")]
            Self::TimescaleDb(ref mut sink) => sink.maintenance(),
            #[cfg(feature = "openot-database-mysql")]
            Self::MySql(ref mut sink) => sink.maintenance(),
            #[cfg(feature = "openot-database-sqlserver")]
            Self::SqlServer(ref mut sink) => sink.maintenance(),
            #[cfg(feature = "openot-database-influxdb3")]
            Self::InfluxDb3(ref mut sink) => sink.maintenance(),
        }
    }

    fn load_checkpoint(
        &mut self,
        _buffer_id: u32,
        _run_id: u64,
    ) -> Result<Option<super::PersistenceCheckpoint>, PersistenceError> {
        match *self {
            #[cfg(feature = "openot-database-sqlite")]
            Self::Sqlite(ref mut sink) => sink.load_checkpoint(_buffer_id, _run_id),
            #[cfg(feature = "openot-database-postgresql")]
            Self::PostgreSql(ref mut sink) => sink.load_checkpoint(_buffer_id, _run_id),
            #[cfg(feature = "openot-database-timescaledb")]
            Self::TimescaleDb(ref mut sink) => sink.load_checkpoint(_buffer_id, _run_id),
            #[cfg(feature = "openot-database-mysql")]
            Self::MySql(ref mut sink) => sink.load_checkpoint(_buffer_id, _run_id),
            #[cfg(feature = "openot-database-sqlserver")]
            Self::SqlServer(ref mut sink) => sink.load_checkpoint(_buffer_id, _run_id),
            #[cfg(feature = "openot-database-influxdb3")]
            Self::InfluxDb3(ref mut sink) => sink.load_checkpoint(_buffer_id, _run_id),
        }
    }

    fn commit(&mut self, _batch: &PersistenceBatch) -> Result<CommitOutcome, PersistenceError> {
        match *self {
            #[cfg(feature = "openot-database-sqlite")]
            Self::Sqlite(ref mut sink) => sink.commit(_batch),
            #[cfg(feature = "openot-database-postgresql")]
            Self::PostgreSql(ref mut sink) => sink.commit(_batch),
            #[cfg(feature = "openot-database-timescaledb")]
            Self::TimescaleDb(ref mut sink) => sink.commit(_batch),
            #[cfg(feature = "openot-database-mysql")]
            Self::MySql(ref mut sink) => sink.commit(_batch),
            #[cfg(feature = "openot-database-sqlserver")]
            Self::SqlServer(ref mut sink) => sink.commit(_batch),
            #[cfg(feature = "openot-database-influxdb3")]
            Self::InfluxDb3(ref mut sink) => sink.commit(_batch),
        }
    }
}

/// The files SQLite keeps beside a database, which move with it: its write-ahead log, its shared
/// memory index and its rollback journal.
#[cfg(any(
    feature = "openot-database-sqlite",
    feature = "openot-database-influxdb3"
))]
const SQLITE_COMPANIONS: [&str; 3] = ["-wal", "-shm", "-journal"];

/// A SQLite file that the persistence writes, the database or the InfluxDB spool, at `configured`
/// (specification 33): in the folder of the runtime's files, the store folder for a runtime started
/// on a program store's `current` link (specification 11 §6.8.0a), and moved there with its
/// companion files when an earlier version left it in the `current` bundle. Its folder is made the
/// way the persistence makes a database's folder, before the move, which would otherwise make it
/// with the process's umask.
#[cfg(any(
    feature = "openot-database-sqlite",
    feature = "openot-database-influxdb3"
))]
fn written_sqlite_file(
    bundle_root: &Path,
    configured: &Path,
    backend: &str,
) -> Result<std::path::PathBuf, PersistenceError> {
    super::contracts::ensure_private_parent(
        &crate::runtime_files::runtime_file_path(bundle_root, configured),
        backend,
    )?;
    crate::runtime_files::prepare_runtime_file(bundle_root, configured, &SQLITE_COMPANIONS).map_err(
        |error| PersistenceError::Commit(format!("{backend} move to the store folder: {error}")),
    )
}

#[cfg(all(test, feature = "openot-database-sqlite"))]
#[path = "factory_store_tests.rs"]
mod store_tests;
