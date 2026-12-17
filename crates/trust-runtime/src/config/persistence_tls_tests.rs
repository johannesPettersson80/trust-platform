//! `tls` of the remote SQL backends' tables (specification 33): `require` for each, and for SQL
//! Server also `strict`, TDS 8.0's strict encryption.

use super::parser::parse_runtime_toml_from_text;
use super::tests::runtime_toml;
use super::{OpenOtSqlServerTlsMode, RuntimeConfig};
use crate::error::RuntimeError;

/// The runtime configuration with persistence to `backend`, whose table gives `tls` the value
/// `value`.
fn parse_with_tls(backend: &str, value: &str) -> Result<RuntimeConfig, RuntimeError> {
    let name = if backend == "mysql" {
        "database"
    } else {
        "schema"
    };
    let text = format!(
        "{}\n[runtime.openot]\nenabled = true\npath = \"openot.shm\"\n[runtime.openot.persistence]\nenabled = true\nbackend = \"{backend}\"\n\
         \n[runtime.openot.persistence.{backend}]\nconnection_url_env = \"TRUST_OPENOT_DATABASE_URL\"\n{name} = \"trust_logging\"\ntls = \"{value}\"\nca_cert_path = \"certs/openot-database-ca.pem\"\n",
        runtime_toml()
    );
    parse_runtime_toml_from_text(&text, "runtime.toml")
}

/// Specification 33: SQL Server's `tls` is `require`, encrypted TDS 7.4, or `strict`, TDS 8.0's
/// strict encryption, in any case; any other value is refused with the two that it takes. Catches
/// a `strict` read as `require`, which would connect without the strict encryption asked for, and
/// a SQL Server table that refuses `strict`.
#[test]
fn sql_servers_tls_is_require_or_strict() {
    for (value, expected) in [
        ("require", OpenOtSqlServerTlsMode::Require),
        ("strict", OpenOtSqlServerTlsMode::Strict),
        ("Strict", OpenOtSqlServerTlsMode::Strict),
    ] {
        let config = parse_with_tls("sqlserver", value)
            .unwrap_or_else(|error| panic!("tls = \"{value}\": {error}"));
        let table = config
            .openot
            .persistence
            .sqlserver
            .expect("the SQL Server table");
        assert_eq!(table.tls, expected, "tls = \"{value}\"");
    }
    let error = parse_with_tls("sqlserver", "verify").expect_err("an unknown mode");
    assert!(
        error.to_string().contains(
            "invalid runtime.openot.persistence.sqlserver.tls 'verify': expected \"require\" or \"strict\""
        ),
        "{error}"
    );
}

/// Specification 33: `strict` is SQL Server's alone. PostgreSQL, TimescaleDB and MySQL take
/// `require`, and refuse `strict` with the value that they take. Catches a `strict` that the other
/// backends accept, which would change nothing on their connections.
#[test]
fn the_other_remote_sql_backends_refuse_strict() {
    for backend in ["postgresql", "timescaledb", "mysql"] {
        parse_with_tls(backend, "require")
            .unwrap_or_else(|error| panic!("{backend}, tls = \"require\": {error}"));
        let error = parse_with_tls(backend, "strict").expect_err("strict is SQL Server's");
        assert!(
            error.to_string().contains(&format!(
                "invalid runtime.openot.persistence.{backend}.tls 'strict': expected \"require\""
            )),
            "{error}"
        );
    }
}
