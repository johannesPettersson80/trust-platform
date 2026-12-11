//! Each value list of `runtime.toml` and `io.toml` (`config/values.rs`) and of the runtime HMI's
//! roles, against the check that the runtime makes of its setting's value (specification 25
//! §12.2): the check takes each value and each of its other spellings, also in capitals and with
//! spaces around it, to the variant of its own place, and refuses a value of none of them. Each
//! list of variants is written out by hand, and a match on each enumeration of the runtime's own
//! fails to compile when a variant is added, so that its value is added to the list too.

use smol_str::SmolStr;

use super::*;
use crate::config::choices::tie_mismatch;
use crate::config::values;
use crate::hmi::access::config::{user_role, write_role, USER_ROLES, WRITE_ROLES};
use crate::opcua::{OpcUaMessageSecurityMode, OpcUaSecurityPolicy};
use crate::security::AccessRole;
use trust_runtime_core::deployment::LogLevel;

/// Asserts that `check` and `list`, the values of `setting`, agree, as the file writes the values
/// and in capitals with spaces around them.
fn tied<T: PartialEq + std::fmt::Debug, E>(
    setting: &str,
    list: &[Choice],
    check: impl Fn(&str) -> Result<T, E>,
    variants: &[T],
) {
    assert_eq!(tie_mismatch(list, &check, variants), None, "{setting}");
    let shouted = |text: &str| check(&format!(" {} ", text.to_ascii_uppercase()));
    assert_eq!(
        tie_mismatch(list, shouted, variants),
        None,
        "{setting}, in capitals with spaces"
    );
}

/// The control mode, the log's level, what retain keeps, and what the watchdog and the fault
/// policy do. Wrong behaviour caught: a hover that offers a value that the runtime refuses, such as
/// `warning` if `warn` lost its other spelling, or that leaves out one that it takes.
#[test]
fn the_control_log_retain_watchdog_and_fault_values_are_those_that_the_runtime_takes() {
    let _ = |mode: ControlMode| match mode {
        ControlMode::Production | ControlMode::Debug => (),
    };
    tied(
        "runtime.control.mode",
        &values::CONTROL_MODE,
        ControlMode::parse,
        &[ControlMode::Production, ControlMode::Debug],
    );
    tied(
        "runtime.log.level",
        &values::LOG_LEVEL,
        |text| LogLevel::parse(text).ok_or(()),
        &[
            LogLevel::Error,
            LogLevel::Warn,
            LogLevel::Info,
            LogLevel::Debug,
            LogLevel::Trace,
        ],
    );
    tied(
        "runtime.retain.mode",
        &values::RETAIN_MODE,
        RetainMode::parse,
        &[RetainMode::None, RetainMode::File],
    );
    tied(
        "runtime.watchdog.action",
        &values::WATCHDOG_ACTION,
        WatchdogAction::parse,
        &[
            WatchdogAction::Halt,
            WatchdogAction::SafeHalt,
            WatchdogAction::Restart,
        ],
    );
    let _ = |action: HangAction| match action {
        HangAction::Fault | HangAction::Abort => (),
    };
    tied(
        "runtime.watchdog.hang_action",
        &values::HANG_ACTION,
        HangAction::parse,
        &[HangAction::Fault, HangAction::Abort],
    );
    tied(
        "runtime.fault.policy",
        &values::FAULT_POLICY,
        FaultPolicy::parse,
        &[
            FaultPolicy::Halt,
            FaultPolicy::SafeHalt,
            FaultPolicy::Restart,
        ],
    );
}

/// The web server's authentication, the TLS mode, the HMI's roles, the mesh's role, Runtime
/// Cloud's profile and transports, and the scan thread's scheduler. The HMI parses `admin` as a
/// role but refuses it for a user and for a write rule, so neither list offers it. Wrong behaviour
/// caught: a hover that offers `admin`, or `self_managed` that the runtime no longer takes.
#[test]
fn the_web_tls_hmi_mesh_cloud_and_scheduler_values_are_those_that_the_runtime_takes() {
    let _ = |auth: WebAuthMode| match auth {
        WebAuthMode::Local | WebAuthMode::Token => (),
    };
    tied(
        "runtime.web.auth",
        &values::WEB_AUTH,
        WebAuthMode::parse,
        &[WebAuthMode::Local, WebAuthMode::Token],
    );
    let _ = |mode: TlsMode| match mode {
        TlsMode::Disabled | TlsMode::SelfManaged | TlsMode::Provisioned => (),
    };
    tied(
        "runtime.tls.mode",
        &values::TLS_MODE,
        TlsMode::parse,
        &[
            TlsMode::Disabled,
            TlsMode::SelfManaged,
            TlsMode::Provisioned,
        ],
    );
    tied(
        "runtime.web.hmi.user.role",
        &USER_ROLES,
        |text| user_role(text).ok_or(()),
        &[
            AccessRole::Viewer,
            AccessRole::Operator,
            AccessRole::Engineer,
        ],
    );
    tied(
        "runtime.web.hmi.write.role",
        &WRITE_ROLES,
        |text| write_role(text).ok_or(()),
        &[AccessRole::Operator, AccessRole::Engineer],
    );
    let _ = |role: MeshRole| match role {
        MeshRole::Peer | MeshRole::Client | MeshRole::Router => (),
    };
    tied(
        "runtime.mesh.role",
        &values::MESH_ROLE,
        MeshRole::parse,
        &[MeshRole::Peer, MeshRole::Client, MeshRole::Router],
    );
    let _ = |profile: RuntimeCloudProfile| match profile {
        RuntimeCloudProfile::Dev | RuntimeCloudProfile::Plant | RuntimeCloudProfile::Wan => (),
    };
    tied(
        "runtime.cloud.profile",
        &values::CLOUD_PROFILE,
        RuntimeCloudProfile::parse,
        &[
            RuntimeCloudProfile::Dev,
            RuntimeCloudProfile::Plant,
            RuntimeCloudProfile::Wan,
        ],
    );
    use RuntimeCloudPreferredTransport as Transport;
    let _ = |transport: Transport| match transport {
        Transport::Realtime
        | Transport::Zenoh
        | Transport::Mesh
        | Transport::Mqtt
        | Transport::ModbusTcp
        | Transport::OpcUa
        | Transport::Discovery
        | Transport::Web => (),
    };
    tied(
        "runtime.cloud.links.transports.transport",
        &values::CLOUD_TRANSPORT,
        Transport::parse,
        &[
            Transport::Realtime,
            Transport::Zenoh,
            Transport::Mesh,
            Transport::Mqtt,
            Transport::ModbusTcp,
            Transport::OpcUa,
            Transport::Discovery,
            Transport::Web,
        ],
    );
    tied(
        "runtime.realtime.scheduler",
        &values::SCHEDULER,
        LinuxRtSchedulerPolicy::parse,
        &[
            LinuxRtSchedulerPolicy::Other,
            LinuxRtSchedulerPolicy::Fifo,
            LinuxRtSchedulerPolicy::RoundRobin,
        ],
    );
}

/// OpenOT's fence mode, source, database and TLS, what the history records, and OPC UA's
/// security. The table of PostgreSQL, TimescaleDB and SQL Server is one, so its `tls` lists SQL
/// Server's `strict` too, which the other two refuse. Wrong behaviour caught: a backend that the
/// runtime takes missing from the hover, or `strict` offered as the only TLS value of MySQL.
#[test]
fn the_openot_recording_and_opcua_values_are_those_that_the_runtime_takes() {
    use OpenOtPersistenceBackend as Backend;
    let _ = |mode: OpenOtTelemetryFenceMode| match mode {
        OpenOtTelemetryFenceMode::Fenced | OpenOtTelemetryFenceMode::Unfenced => (),
    };
    tied(
        "runtime.openot.fence_mode",
        &values::OPENOT_FENCE,
        OpenOtTelemetryFenceMode::parse,
        &[
            OpenOtTelemetryFenceMode::Fenced,
            OpenOtTelemetryFenceMode::Unfenced,
        ],
    );
    let _ = |source: OpenOtTelemetrySource| match source {
        OpenOtTelemetrySource::Heartbeat | OpenOtTelemetrySource::StFb => (),
    };
    tied(
        "runtime.openot.source",
        &values::OPENOT_SOURCE,
        OpenOtTelemetrySource::parse,
        &[
            OpenOtTelemetrySource::Heartbeat,
            OpenOtTelemetrySource::StFb,
        ],
    );
    let _ = |backend: Backend| match backend {
        Backend::Sqlite
        | Backend::PostgreSql
        | Backend::TimescaleDb
        | Backend::MySql
        | Backend::SqlServer
        | Backend::InfluxDb3 => (),
    };
    tied(
        "runtime.openot.persistence.backend",
        &values::PERSISTENCE_BACKEND,
        Backend::parse,
        &[
            Backend::Sqlite,
            Backend::PostgreSql,
            Backend::TimescaleDb,
            Backend::MySql,
            Backend::SqlServer,
            Backend::InfluxDb3,
        ],
    );
    tied(
        "runtime.openot.persistence.sqlserver.tls",
        &values::REMOTE_SQL_TLS,
        OpenOtSqlServerTlsMode::parse,
        &[
            OpenOtSqlServerTlsMode::Require,
            OpenOtSqlServerTlsMode::Strict,
        ],
    );
    assert!(OpenOtPersistenceTlsMode::parse("require").is_ok());
    assert!(OpenOtPersistenceTlsMode::parse("strict").is_err());
    tied(
        "runtime.openot.persistence.mysql.tls",
        &values::MYSQL_TLS,
        OpenOtPersistenceTlsMode::parse,
        &[OpenOtPersistenceTlsMode::Require],
    );
    tied(
        "runtime.observability.mode",
        &values::RECORDING_MODE,
        recording_mode,
        &[RecordingMode::All, RecordingMode::Allowlist],
    );
    tied(
        "runtime.opcua.security_policy",
        &values::OPCUA_SECURITY_POLICY,
        |text| OpcUaSecurityPolicy::parse(text).ok_or(()),
        &[
            OpcUaSecurityPolicy::None,
            OpcUaSecurityPolicy::Basic256Sha256,
            OpcUaSecurityPolicy::Aes128Sha256RsaOaep,
        ],
    );
    tied(
        "runtime.opcua.security_mode",
        &values::OPCUA_SECURITY_MODE,
        |text| OpcUaMessageSecurityMode::parse(text).ok_or(()),
        &[
            OpcUaMessageSecurityMode::None,
            OpcUaMessageSecurityMode::Sign,
            OpcUaMessageSecurityMode::SignAndEncrypt,
        ],
    );
}

/// The drivers of `io.toml` are those of the runtime's registry, by their names and other names,
/// and `[io] driver` also takes `none`. Wrong behaviour caught: a driver added to the registry
/// that the hover does not offer, or an alias such as `ecat` that the hover names wrongly.
#[test]
fn the_drivers_are_those_of_the_runtimes_registry() {
    let registry = crate::io::IoDriverRegistry::default_registry();
    let listed: Vec<&str> = values::IO_DRIVER_NAME
        .iter()
        .map(|choice| choice.value)
        .collect();
    let mut registered = registry.canonical_driver_names();
    registered.sort_unstable();
    assert_eq!(registered, listed, "the list is the registry's, A to Z");
    let names: Vec<SmolStr> = listed.into_iter().map(SmolStr::new).collect();
    tied(
        "io.drivers.name",
        &values::IO_DRIVER_NAME,
        |text| registry.canonical_name(text).ok_or(()),
        &names,
    );
    let mut with_none = names.clone();
    with_none.push(SmolStr::new("none"));
    tied(
        "io.driver",
        &values::IO_DRIVER,
        |text| {
            registry
                .canonical_name(text)
                .or_else(|| crate::io::is_nonphysical_driver(text).then(|| SmolStr::new("none")))
                .ok_or(())
        },
        &with_none,
    );
}
