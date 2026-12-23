//! The values of the settings of fixed choices of `runtime.toml` and `io.toml`, each with what it
//! means, which the hover of the file lists (specification 25 §12.2). The schema takes each list
//! into its setting's `oneOf`, and a test beside the runtime's checks of the settings ties each
//! list to the check that the runtime makes of the setting's value
//! (`parser/validation/runtime/values_tests.rs`).

use super::Choice;

/// `runtime.control.mode`.
pub(crate) const CONTROL_MODE: [Choice; 2] = [
    Choice::new(
        "production",
        "`pause` and `resume` act on the resource's scheduler, and the debug surface is off unless \
         `debug_enabled = true`.",
    ),
    Choice::new(
        "debug",
        "For development: `pause` holds the scan at its next statement, and `debug_enabled` \
         defaults to `true`.",
    ),
];

/// `runtime.log.level`, from the fewest messages to the most.
pub(crate) const LOG_LEVEL: [Choice; 5] = [
    Choice::new("error", "Errors only, the fewest messages."),
    Choice::new("warn", "Errors and warnings.").also(&["warning"]),
    Choice::new("info", "Errors, warnings and information."),
    Choice::new("debug", "All of these, and details for finding a fault."),
    Choice::new("trace", "Everything, the most messages."),
];

/// `runtime.retain.mode`.
pub(crate) const RETAIN_MODE: [Choice; 2] = [
    Choice::new("none", "Keeps nothing across a restart."),
    Choice::new(
        "file",
        "Saves the `RETAIN` variables to the file at `path`, and reads them back at the start.",
    ),
];

/// `runtime.watchdog.action`.
pub(crate) const WATCHDOG_ACTION: [Choice; 3] = [
    Choice::new(
        "halt",
        "Drives the outputs to the safe values of `[[io.safe_state]]`, if any, and halts the \
         resource.",
    ),
    Choice::new(
        "safe_halt",
        "The same as `halt`: drives the outputs to the safe values of `[[io.safe_state]]`, if \
         any, and halts the resource.",
    ),
    Choice::new(
        "restart",
        "Restarts the program, at most three times in a row. When no restart follows, drives the \
         outputs to the safe values of `[[io.safe_state]]`, if any, and halts the resource.",
    ),
];

/// `runtime.watchdog.hang_action`.
pub(crate) const HANG_ACTION: [Choice; 2] = [
    Choice::new(
        "fault",
        "Records a watchdog fault and keeps serving the control plane, which then refuses \
         `pause`, `resume` and `restart` until the process restarts.",
    ),
    Choice::new(
        "abort",
        "Ends the process with status 70, so that a service manager can restart it.",
    ),
];

/// `runtime.fault.policy`.
pub(crate) const FAULT_POLICY: [Choice; 3] = [
    Choice::new("halt", "Halts the resource."),
    Choice::new(
        "safe_halt",
        "Drives the outputs to the safe values of `[[io.safe_state]]`, then halts the resource.",
    ),
    Choice::new(
        "restart",
        "Restarts the program, at most three times in a row. When no restart follows, drives the \
         outputs to the safe values of `[[io.safe_state]]`, if any, and halts the resource.",
    ),
];

/// `runtime.web.auth`.
pub(crate) const WEB_AUTH: [Choice; 2] = [
    Choice::new(
        "local",
        "Admits a browser on the runtime's own computer without a credential when it opens \
         `localhost` or a loopback address.",
    ),
    Choice::new(
        "token",
        "Every client sends the token in the `X-Trust-Token` header. Needs \
         `[runtime.control] auth_token`.",
    ),
];

/// `runtime.tls.mode`.
pub(crate) const TLS_MODE: [Choice; 3] = [
    Choice::new("disabled", "TLS is off."),
    Choice::new("self-managed", "A certificate and key that you supply.").also(&["self_managed"]),
    Choice::new(
        "provisioned",
        "A certificate from your site's PKI. Also needs `ca_path`.",
    ),
];

/// `runtime.mesh.role`.
pub(crate) const MESH_ROLE: [Choice; 3] = [
    Choice::new("peer", "Listens on `listen` and connects to `connect`."),
    Choice::new("client", "Only connects to `connect`."),
    Choice::new(
        "router",
        "Listens on `listen` and connects to `connect`, as a Zenoh router. Needs \
         `plugin_versions`.",
    ),
];

/// `runtime.cloud.profile`.
pub(crate) const CLOUD_PROFILE: [Choice; 3] = [
    Choice::new("dev", "For local development."),
    Choice::new(
        "plant",
        "For a secure plant or site deployment. Needs `[runtime.web] auth = \"token\"` and \
         `tls = true`, or Runtime Cloud actions are denied.",
    ),
    Choice::new(
        "wan",
        "For several sites, with explicit write rules. Needs `[runtime.web] auth = \"token\"` \
         and `tls = true`, or Runtime Cloud actions are denied.",
    ),
];

/// `runtime.cloud.links.transports[].transport`.
pub(crate) const CLOUD_TRANSPORT: [Choice; 8] = [
    Choice::new("realtime", "A low-latency shared-memory or real-time link."),
    Choice::new("zenoh", "The Zenoh-based mesh."),
    Choice::new("mesh", "A generic mesh transport."),
    Choice::new("mqtt", "An MQTT broker."),
    Choice::new("modbus-tcp", "Modbus TCP.").also(&["modbus_tcp"]),
    Choice::new("opcua", "OPC UA."),
    Choice::new("discovery", "The discovery and control path."),
    Choice::new("web", "The web and control proxy."),
];

/// `runtime.realtime.scheduler`.
pub(crate) const SCHEDULER: [Choice; 3] = [
    Choice::new("other", "The normal time-sharing policy, `SCHED_OTHER`."),
    Choice::new(
        "fifo",
        "The real-time policy `SCHED_FIFO`, first in, first out.",
    ),
    Choice::new("rr", "The real-time policy `SCHED_RR`, round-robin.")
        .also(&["round-robin", "round_robin"]),
];

/// `runtime.openot.fence_mode`.
pub(crate) const OPENOT_FENCE: [Choice; 2] = [
    Choice::new("fenced", "For product use."),
    Choice::new(
        "unfenced",
        "For controlled proof runs only. Needs `allow_unfenced_for_proof = true`.",
    ),
];

/// `runtime.openot.source`.
pub(crate) const OPENOT_SOURCE: [Choice; 2] = [
    Choice::new(
        "heartbeat",
        "Publishes a runtime heartbeat record on every scan.",
    ),
    Choice::new(
        "st-fb",
        "Publishes the records that the ST producer function blocks named in \
         `producer_instances` emit.",
    ),
];

/// `runtime.openot.persistence.backend`.
pub(crate) const PERSISTENCE_BACKEND: [Choice; 6] = [
    Choice::new(
        "sqlite",
        "SQLite, set in `[runtime.openot.persistence.sqlite]`.",
    ),
    Choice::new(
        "postgresql",
        "PostgreSQL, set in `[runtime.openot.persistence.postgresql]`.",
    ),
    Choice::new(
        "timescaledb",
        "TimescaleDB, set in `[runtime.openot.persistence.timescaledb]`.",
    ),
    Choice::new(
        "mysql",
        "MySQL, set in `[runtime.openot.persistence.mysql]`.",
    ),
    Choice::new(
        "sqlserver",
        "Microsoft SQL Server, set in `[runtime.openot.persistence.sqlserver]`.",
    ),
    Choice::new(
        "influxdb3",
        "InfluxDB 3, set in `[runtime.openot.persistence.influxdb3]`.",
    ),
];

/// `tls` of `[runtime.openot.persistence.postgresql]`, `.timescaledb]` and `.sqlserver]`, which
/// share one table.
pub(crate) const REMOTE_SQL_TLS: [Choice; 2] = [
    Choice::new("require", "The connection uses TLS."),
    Choice::new("strict", "TDS 8.0 strict encryption, for SQL Server only."),
];

/// `tls` of `[runtime.openot.persistence.mysql]`.
pub(crate) const MYSQL_TLS: [Choice; 1] = [Choice::new(
    "require",
    "The connection uses TLS, the only value.",
)];

/// `runtime.observability.mode`.
pub(crate) const RECORDING_MODE: [Choice; 2] = [
    Choice::new("all", "Records every variable."),
    Choice::new(
        "allowlist",
        "Records only the variables that match `include`.",
    ),
];

/// An OPC UA security policy: `[runtime.opcua] security_policy`, and a connection's in
/// `opcua_client.toml`. The check takes it in any case and without its `-` and `_`.
pub(crate) const OPCUA_SECURITY_POLICY: [Choice; 3] = [
    Choice::new("none", "No security. Only with `security_mode = \"none\"`."),
    Choice::new(
        "basic256sha256",
        "Basic256Sha256. With `security_mode` `sign` or `sign_and_encrypt`.",
    )
    .also(&["Basic256Sha256"]),
    Choice::new(
        "aes128sha256rsaoaep",
        "Aes128_Sha256_RsaOaep. With `security_mode` `sign` or `sign_and_encrypt`.",
    )
    .also(&["Aes128_Sha256_RsaOaep"]),
];

/// An OPC UA message security mode: `[runtime.opcua] security_mode`, and a connection's in
/// `opcua_client.toml`. The check takes it in any case and without its `-` and `_`.
pub(crate) const OPCUA_SECURITY_MODE: [Choice; 3] = [
    Choice::new(
        "none",
        "Messages are neither signed nor encrypted. Only with `security_policy = \"none\"`.",
    ),
    Choice::new("sign", "Messages are signed."),
    Choice::new("sign_and_encrypt", "Messages are signed and encrypted.").also(&["SignAndEncrypt"]),
];

/// A driver of `io.toml`, by its name: `[[io.drivers]] name`.
pub(crate) const IO_DRIVER_NAME: [Choice; 10] = [
    Choice::new(
        "analog",
        "Analog inputs and outputs in millivolts: a chip's ADC, or Linux IIO.",
    ),
    Choice::new(
        "can",
        "CAN frames to and from the process image: a chip's CAN controller, or Linux SocketCAN.",
    ),
    Choice::new(
        "counter",
        "Pulse and encoder counters: a chip's counters, or the Linux counter subsystem.",
    ),
    Choice::new("ethercat", "An EtherCAT master, or its mock adapter.")
        .also(&["ether-cat", "ecat"]),
    Choice::new("gpio", "The GPIO lines of the computer or the chip."),
    Choice::new(
        "loopback",
        "Feeds the outputs back into the inputs, without a device.",
    ),
    Choice::new("modbus-tcp", "A Modbus TCP client.").also(&["modbus_tcp"]),
    Choice::new("mqtt", "Values to and from the topics of an MQTT broker.").also(&["mqtt-tcp"]),
    Choice::new(
        "pwm",
        "PWM outputs, with a duty in hundredths of a percent: a chip's PWM, or Linux sysfs PWM.",
    ),
    Choice::new(
        "simulated",
        "No hardware: the runtime runs without physical I/O.",
    )
    .also(&["sim", "noop"]),
];

/// `[io] driver`: a driver, by its name, or `none`.
pub(crate) const IO_DRIVER: [Choice; 11] = {
    let [analog, can, counter, ethercat, gpio, loopback, modbus, mqtt, pwm, simulated] =
        IO_DRIVER_NAME;
    [
        analog,
        can,
        counter,
        ethercat,
        gpio,
        loopback,
        modbus,
        mqtt,
        pwm,
        simulated,
        Choice::new("none", "No driver: the project runs without one."),
    ]
};
