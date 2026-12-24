//! The settings of what others reach in a runtime, and of what it reaches in others. The servers and
//! the links that the `Add` window offers have their words in the communication catalog.

use super::{group, more, row, Group, ON};

const FILE: &str = "runtime.toml";

/// How a database server proves who it is.
const SERVER_CERTIFICATE: &str = "The PEM file that proves who the server is.";
/// Where the address of a database is, the password in it included.
/// What the group of a database server holds.
const SERVER: &str = "Where the server is and how truST logs in.";
const ADDRESS_IN: &str = "Address is in";
const ADDRESS_VARIABLE: &str =
    "The computer's environment variable with the address and the login of the server.";
const PART_OF_IT: &str = "The part of the database that truST uses.";
const ENCRYPTED: &str = "The connection is always encrypted.";
const TLS: &[super::Choice] = &[
    ("require", "TLS", ""),
    (
        "strict",
        "TLS from the start",
        "Only a new SQL Server takes it.",
    ),
];

pub(super) const GROUPS: &[Group] = &[
    group(
        FILE,
        "runtime.web",
        &[
            row(
                "enabled",
                "On",
                "Serves the operator display and the other pages that a browser opens.",
            ),
            row(
                "listen",
                "Listens at",
                "The address and port for browsers. 0.0.0.0 is every network of this computer.",
            )
            .when("enabled", ON),
            row("auth", "Who may open it", "Who may use the pages.")
                .choices(&[
                    (
                        "local",
                        "A browser on this computer",
                        "Other computers are refused.",
                    ),
                    (
                        "token",
                        "Whoever has the access token",
                        "Also from other computers. The token is under Control access.",
                    ),
                ])
                .when("enabled", ON),
            row(
                "tls",
                "Encrypt",
                "Serves the pages over HTTPS, with the certificate under Encryption.",
            )
            .when("enabled", ON),
            row(
                "hmi",
                "Operators",
                "Who may operate the plant from the display.",
            )
            .when("enabled", ON),
            row(
                "hmi.user",
                "Users",
                "Who can log in. With none, the display only shows values.",
            ),
            row("hmi.user.*.name", "Name", "What the user logs in with."),
            row(
                "hmi.user.*.password",
                "Password",
                "The file keeps only a check sum of it, never the password.",
            ),
            row("hmi.user.*.role", "May", "What the user can do.").choices(&[
                ("viewer", "Look", ""),
                ("operator", "Operate", ""),
                ("engineer", "Operate and change settings", ""),
            ]),
            row(
                "hmi.write",
                "What may be changed",
                "The variables that the display may change. All others are safe from it.",
            ),
            row(
                "hmi.write.*.path",
                "Variable",
                "Such as Loop.Setpoint, or Loop.Tuning.* for everything below it.",
            ),
            row("hmi.write.*.role", "Who", "Who may change it.").choices(&[
                ("operator", "Operators and engineers", ""),
                ("engineer", "Only engineers", ""),
            ]),
            row(
                "hmi.write.*.min",
                "Lowest value",
                "A lower number is refused.",
            ),
            row(
                "hmi.write.*.max",
                "Highest value",
                "A higher number is refused.",
            ),
            more(
                "hmi.idle_minutes",
                "Logs out after",
                "How long a user may do nothing.",
            ),
            more(
                "hmi.session_hours",
                "Longest login",
                "After this time a user logs in again in any case.",
            ),
        ],
    ),
    group(
        FILE,
        "runtime.ads_server",
        &[
            more(
                "allow_clients",
                "Clients from any address",
                "Their AMS Net IDs. For a laboratory only.",
            )
            .when("allow_unpinned_clients", ON),
            more(
                "idle_timeout_ms",
                "Quiet clients leave after",
                "How long a client may say nothing before the server hangs up.",
            ),
            more(
                "read_timeout_ms",
                "Waits for a message",
                "How long the server waits for the rest of a message.",
            ),
            more(
                "min_notification_cycle_ms",
                "Fastest updates",
                "A client gets new values at most this often.",
            ),
            more(
                "max_string_bytes",
                "Longest text",
                "A text variable that can hold more is not published.",
            ),
            more(
                "symbol_namespace",
                "Prefix of the names",
                "Stands before the name of every variable that clients see.",
            ),
            more(
                "unsafe_allow_public_bind",
                "Allow an address on the internet",
                "Never for a real plant: everybody could read and change its variables.",
            ),
        ],
    ),
    group(
        FILE,
        "runtime.openot",
        &[
            row(
                "enabled",
                "On",
                "Writes records that an OpenOT collector on this computer reads.",
            ),
            row("source", "Records", "What the records hold.")
                .choices(&[
                    ("heartbeat", "A sign of life", "One in every cycle."),
                    (
                        "st-fb",
                        "What the program writes",
                        "The records of the blocks that you name.",
                    ),
                ])
                .when("enabled", ON),
            row(
                "producer_instances",
                "Blocks",
                "The blocks of the program that write records, such as Main.Producer.",
            )
            .when("source", &["st-fb"]),
            row(
                "path",
                "File for the collector",
                "The runtime writes what happens into it, and the collector reads it.",
            )
            .when("enabled", ON),
            row(
                "persistence",
                "Database",
                "Where the records are kept for good.",
            )
            .when("enabled", ON),
            row(
                "persistence.enabled",
                "On",
                "Also writes the records into a database.",
            ),
            row("persistence.backend", "Kind", "Which database it is.")
                .choices(&[
                    ("sqlite", "SQLite", "A file on this computer."),
                    ("postgresql", "PostgreSQL", ""),
                    ("timescaledb", "TimescaleDB", ""),
                    ("mysql", "MySQL or MariaDB", ""),
                    ("sqlserver", "Microsoft SQL Server", ""),
                    ("influxdb3", "InfluxDB 3", ""),
                ])
                .when("enabled", ON),
            row("persistence.sqlite", "SQLite", "Where the file is.").when("backend", &["sqlite"]),
            row(
                "persistence.sqlite.path",
                "File",
                "The database. A relative path starts in the runtime's folder.",
            ),
            row("persistence.postgresql", "PostgreSQL", SERVER).when("backend", &["postgresql"]),
            row(
                "persistence.postgresql.connection_url_env",
                ADDRESS_IN,
                ADDRESS_VARIABLE,
            ),
            row(
                "persistence.postgresql.ca_cert_path",
                "CA certificate",
                SERVER_CERTIFICATE,
            ),
            row("persistence.postgresql.schema", "Schema", PART_OF_IT),
            row("persistence.postgresql.tls", "Encryption", ENCRYPTED).choices(TLS),
            row("persistence.timescaledb", "TimescaleDB", SERVER).when("backend", &["timescaledb"]),
            row(
                "persistence.timescaledb.connection_url_env",
                ADDRESS_IN,
                ADDRESS_VARIABLE,
            ),
            row(
                "persistence.timescaledb.ca_cert_path",
                "CA certificate",
                SERVER_CERTIFICATE,
            ),
            row("persistence.timescaledb.schema", "Schema", PART_OF_IT),
            row("persistence.timescaledb.tls", "Encryption", ENCRYPTED).choices(TLS),
            row("persistence.sqlserver", "Microsoft SQL Server", SERVER)
                .when("backend", &["sqlserver"]),
            row(
                "persistence.sqlserver.connection_url_env",
                ADDRESS_IN,
                ADDRESS_VARIABLE,
            ),
            row(
                "persistence.sqlserver.ca_cert_path",
                "CA certificate",
                SERVER_CERTIFICATE,
            ),
            row("persistence.sqlserver.schema", "Schema", PART_OF_IT),
            row("persistence.sqlserver.tls", "Encryption", ENCRYPTED).choices(TLS),
            row("persistence.mysql", "MySQL or MariaDB", SERVER).when("backend", &["mysql"]),
            row(
                "persistence.mysql.connection_url_env",
                ADDRESS_IN,
                ADDRESS_VARIABLE,
            ),
            row(
                "persistence.mysql.ca_cert_path",
                "CA certificate",
                SERVER_CERTIFICATE,
            ),
            row(
                "persistence.mysql.database",
                "Database",
                "The name of the database that truST uses.",
            ),
            row("persistence.mysql.tls", "Encryption", ENCRYPTED)
                .choices(&[("require", "TLS", "")]),
            row("persistence.influxdb3", "InfluxDB 3", SERVER).when("backend", &["influxdb3"]),
            row(
                "persistence.influxdb3.host_env",
                ADDRESS_IN,
                "The computer's environment variable with the address of the server.",
            ),
            row(
                "persistence.influxdb3.token_env",
                "Access token is in",
                "The computer's environment variable with the token of the server.",
            ),
            row(
                "persistence.influxdb3.database",
                "Database",
                "The name of the database that truST uses.",
            ),
            row(
                "persistence.influxdb3.ca_cert_path",
                "CA certificate",
                SERVER_CERTIFICATE,
            ),
            row(
                "persistence.influxdb3.spool_path",
                "Waiting records",
                "The file that keeps them while the server cannot be reached.",
            ),
            row(
                "persistence.influxdb3.max_bytes",
                "Most waiting records",
                "When that file is full, recording stops with a fault.",
            ),
            more(
                "persistence.batch_size",
                "Records at once",
                "At most so many go into the database in one step.",
            )
            .when("enabled", ON),
            more(
                "persistence.flush_interval_ms",
                "Writes every",
                "How long a record waits at most before it is written.",
            )
            .when("enabled", ON),
            more(
                "persistence.queue_capacity",
                "Records that may wait",
                "When more wait, truST reports an error.",
            )
            .when("enabled", ON),
            more(
                "persistence.retry_initial_ms",
                "Tries again after",
                "How long truST waits after the first failure.",
            )
            .when("enabled", ON),
            more(
                "persistence.retry_multiplier",
                "Waits longer each time",
                "The factor by which the wait grows with every failure.",
            )
            .when("enabled", ON),
            more(
                "persistence.retry_max_ms",
                "Longest wait",
                "The wait grows no further than this.",
            )
            .when("enabled", ON),
            more(
                "persistence.retry_max_attempts",
                "Gives up after",
                "So many failures in a row stop the recording with a fault.",
            )
            .when("enabled", ON),
            more(
                "persistence.shutdown_timeout_ms",
                "Time to finish",
                "How long a stopping runtime waits for the last records.",
            )
            .when("enabled", ON),
            more(
                "capacity",
                "Size of the file",
                "When it is full, new records take the place of the oldest.",
            )
            .when("enabled", ON),
            more("fence_mode", "Safety", "How the records are protected.")
                .choices(&[
                    ("fenced", "Normal", ""),
                    ("unfenced", "Only for a test", ""),
                ])
                .when("enabled", ON),
            more(
                "allow_unfenced_for_proof",
                "Allow the test",
                "The unprotected test needs this too.",
            )
            .when("fence_mode", &["unfenced"]),
            more(
                "producer_instance",
                "One block",
                "The older way to name a single block. Use Blocks instead.",
            )
            .when("source", &["st-fb"]),
        ],
    ),
    group(
        FILE,
        "runtime.s7",
        &[
            row(
                "enabled",
                "On",
                "Connects to all Siemens S7 PLCs that are set up here, or to none.",
            ),
            more(
                "config_path",
                "Settings file",
                "The file of the project that holds the connections.",
            ),
        ],
    ),
    group(
        FILE,
        "runtime.enip",
        &[
            row(
                "enabled",
                "On",
                "Connects to all Rockwell Logix controllers that are set up here, or to none.",
            ),
            more(
                "config_path",
                "Settings file",
                "The file of the project that holds the connections.",
            ),
        ],
    ),
    group(
        FILE,
        "runtime.sockets",
        &[
            row(
                "connect",
                "May connect to",
                "The addresses that TCP and UDP blocks of the program reach, such as 192.168.0.9:9100.",
            ),
            row(
                "listen",
                "May listen on",
                "The ports that TCP and UDP blocks of the program open, such as 9100.",
            ),
        ],
    ),
    group(
        FILE,
        "runtime.cloud",
        &[
            row(
                "profile",
                "Rules for",
                "How strict truST is with requests of other runtimes.",
            )
            .choices(&[
                ("dev", "A test at the desk", ""),
                (
                    "plant",
                    "One plant",
                    "The web pages need encryption and the access token.",
                ),
                (
                    "wan",
                    "Several sites",
                    "Other sites may change only what you allow below.",
                ),
            ]),
            row(
                "site",
                "Site",
                "The name of this site. Other sites put it before the name of this runtime.",
            ),
            row(
                "wan",
                "Other sites",
                "What runtimes of other sites may change here.",
            )
            .when("profile", &["wan"]),
            row(
                "wan.allow_write",
                "Allowed changes",
                "Each one names a change and who it may go to. With none, nothing is allowed.",
            ),
            row(
                "wan.allow_write.*.action",
                "Change",
                "cfg_apply for settings, cmd_invoke for commands.",
            ),
            row(
                "wan.allow_write.*.target",
                "Runtimes",
                "Such as site-b/press, or site-b/* for all of a site.",
            ),
            more(
                "links",
                "Links",
                "How two runtimes reach each other.",
            ),
            row(
                "links.transports",
                "Links",
                "The way that each pair of runtimes uses first.",
            ),
            row(
                "links.transports.*.source",
                "From",
                "The runtime at the one end.",
            ),
            row(
                "links.transports.*.target",
                "To",
                "The runtime at the other end.",
            ),
            row(
                "links.transports.*.transport",
                "Over",
                "What carries the link.",
            )
            .choices(&[
                ("realtime", "Shared memory", ""),
                ("zenoh", "Zenoh", ""),
                ("mesh", "truST mesh", ""),
                ("mqtt", "MQTT", ""),
                ("modbus-tcp", "Modbus TCP", ""),
                ("opcua", "OPC UA", ""),
                ("discovery", "Device search", ""),
                ("web", "Web pages", ""),
            ]),
        ],
    ),
];
