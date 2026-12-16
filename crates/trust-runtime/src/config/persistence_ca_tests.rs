//! `ca_cert_path` of the network backends' tables (specification 33, "Backend tables"): each table
//! must give it, and the file is refused without it when it is read, as the runtime cannot start
//! the backend without the CA certificate that signed the server's.

use super::parser::parse_runtime_toml_from_text;
use super::tests::runtime_toml;

/// Each network backend's table without `ca_cert_path` is refused when the file is read, with
/// `runtime.openot.persistence.<backend>.ca_cert_path is required`, so that `trust-runtime
/// validate` and `check`, and the editor's check of the open file, refuse it as the start does.
/// Wrong behaviour caught: a file that `validate` reported as ok and that then failed to start.
#[test]
fn a_network_backend_without_its_ca_certificate_is_refused_when_the_file_is_read() {
    let remote = "connection_url_env = \"TRUST_OPENOT_DATABASE_URL\"\nschema = \"trust_logging\"\n\
                  tls = \"require\"";
    for (backend, table) in [
        ("postgresql", remote),
        ("timescaledb", remote),
        (
            "mysql",
            "connection_url_env = \"TRUST_OPENOT_DATABASE_URL\"\ndatabase = \"trust_logging\"\n\
             tls = \"require\"",
        ),
        ("sqlserver", remote),
        (
            "influxdb3",
            "host_env = \"TRUST_OPENOT_INFLUX_HOST\"\ntoken_env = \"TRUST_OPENOT_INFLUX_TOKEN\"\n\
             database = \"trust_logging\"\nspool_path = \"history/trust-logging-influx-spool.sqlite3\"\n\
             max_bytes = 1048576",
        ),
    ] {
        let text = format!(
            "{}\n[runtime.openot]\nenabled = true\npath = \"openot.shm\"\n\
             [runtime.openot.persistence]\nenabled = true\nbackend = \"{backend}\"\n\
             \n[runtime.openot.persistence.{backend}]\n{table}\n",
            runtime_toml()
        );
        let error = parse_runtime_toml_from_text(&text, "runtime.toml")
            .expect_err("a backend's table without its ca_cert_path");
        let expected = format!("runtime.openot.persistence.{backend}.ca_cert_path is required");
        assert!(
            error.to_string().contains(&expected),
            "{backend}: {error}"
        );
    }
}
