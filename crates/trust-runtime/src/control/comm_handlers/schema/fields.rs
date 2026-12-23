use serde_json::json;
use trust_runtime_services::io_drivers::modbus::ModbusTcpParams;

use super::{CommFieldSchema, OPENOT_RING_MAX_BYTES};

mod board_io;
mod modbus_identity;
mod mqtt;
mod plc;

pub(super) use board_io::{analog_fields, can_fields, counter_fields, pwm_fields};
pub(super) use mqtt::mqtt_fields;
pub(super) use plc::{enip_fields, s7_fields};

fn field(
    id: &'static str,
    label: &'static str,
    field_type: &'static str,
    default: serde_json::Value,
    required: bool,
    help: &'static str,
) -> CommFieldSchema {
    CommFieldSchema {
        id,
        label,
        field_type,
        required,
        advanced: false,
        kept: false,
        secret: false,
        help,
        default,
        example: None,
        validation: None,
        options: None,
        suggestions: Vec::new(),
        option_labels: None,
        visible_when: None,
        list: None,
    }
}

fn endpoint_field(
    id: &'static str,
    label: &'static str,
    default: &'static str,
    help: &'static str,
) -> CommFieldSchema {
    let mut field = field(id, label, "endpoint", json!(default), true, help);
    field.validation = Some(json!({ "kind": "host_port" }));
    field
}

fn socket_addr_field(
    id: &'static str,
    label: &'static str,
    default: &'static str,
    help: &'static str,
) -> CommFieldSchema {
    let mut field = field(id, label, "endpoint", json!(default), true, help);
    field.validation = Some(json!({ "kind": "socket_addr" }));
    field
}

/// A driver's bound as the integer of a TOML table, which holds at most `i64::MAX`.
fn toml_integer(bound: u64) -> i64 {
    i64::try_from(bound).unwrap_or(i64::MAX)
}

fn number_field(
    id: &'static str,
    label: &'static str,
    default: i64,
    min: i64,
    max: i64,
    help: &'static str,
) -> CommFieldSchema {
    let mut field = field(id, label, "number", json!(default), true, help);
    field.validation = Some(json!({ "kind": "integer_range", "min": min, "max": max }));
    field
}

fn enum_field(
    id: &'static str,
    label: &'static str,
    default: &'static str,
    options: Vec<&'static str>,
    help: &'static str,
) -> CommFieldSchema {
    let mut field = field(id, label, "enum", json!(default), true, help);
    field.options = Some(options);
    field
}

/// What a driver's error does to the program.
fn on_error_field(help: &'static str) -> CommFieldSchema {
    enum_field(
        "on_error",
        "When it fails",
        "fault",
        vec!["fault", "warn", "ignore"],
        help,
    )
}

fn boolean_field(
    id: &'static str,
    label: &'static str,
    default: bool,
    help: &'static str,
) -> CommFieldSchema {
    field(id, label, "boolean", json!(default), false, help)
}

/// A field that only the user can fill, with an example of what it takes. A new list of this kind
/// starts empty.
fn asked(mut field: CommFieldSchema, example: &'static str) -> CommFieldSchema {
    field.example = Some(example);
    field
}

/// An address whose port is `port` when the user types none.
fn with_port(mut field: CommFieldSchema, port: u16) -> CommFieldSchema {
    if let Some(validation) = &mut field.validation {
        validation["default_port"] = json!(port);
    }
    field
}

fn advanced(mut field: CommFieldSchema) -> CommFieldSchema {
    field.advanced = true;
    field
}

/// A setting that counts only for a connection as older projects have it, so that the form of a new one
/// does not ask for it.
fn kept(mut field: CommFieldSchema) -> CommFieldSchema {
    field.kept = true;
    advanced(field)
}

fn secret(mut field: CommFieldSchema) -> CommFieldSchema {
    field.secret = true;
    field.default = serde_json::Value::Null;
    field
}

fn optional(mut field: CommFieldSchema) -> CommFieldSchema {
    field.required = false;
    field
}

/// A field that counts only while the field `field_id` has the value `value`.
fn visible_when_eq(
    mut field: CommFieldSchema,
    field_id: &'static str,
    value: impl Into<serde_json::Value>,
) -> CommFieldSchema {
    field.visible_when = Some(json!({ "field": field_id, "equals": value.into() }));
    field
}

fn string_array_field(
    id: &'static str,
    label: &'static str,
    default: serde_json::Value,
    help: &'static str,
) -> CommFieldSchema {
    field(id, label, "json_array", default, false, help)
}

fn json_object_field(
    id: &'static str,
    label: &'static str,
    default: serde_json::Value,
    help: &'static str,
) -> CommFieldSchema {
    field(id, label, "json_object", default, false, help)
}

pub(super) fn modbus_fields() -> Vec<CommFieldSchema> {
    let mut fields = vec![
        with_port(
            asked(
                socket_addr_field(
                    "address",
                    "Address",
                    "127.0.0.1:502",
                    "The device's IP address. Its port is 502 unless you add another.",
                ),
                "192.168.0.10",
            ),
            502,
        ),
        number_field(
            "unit_id",
            "Unit ID",
            1,
            0,
            255,
            "The device's own number, from its communication settings. Mostly 1.",
        ),
        field(
            "input_points",
            "The program reads",
            "json_array",
            json!([]),
            false,
            "The values that the program gets from the device.",
        ),
        field(
            "output_points",
            "The program writes",
            "json_array",
            json!([]),
            false,
            "The values that the program sets in the device.",
        ),
        kept(number_field(
            "input_start",
            "First input register",
            0,
            0,
            65535,
            "Where the registers start that the runtime reads into its inputs.",
        )),
        kept(number_field(
            "output_start",
            "First output register",
            0,
            0,
            65535,
            "Where the registers start that the runtime writes its outputs to.",
        )),
        advanced(number_field(
            "timeout_ms",
            "Timeout (ms)",
            500,
            i64::from(ModbusTcpParams::TIMEOUT_MS_RANGE.0),
            i64::from(ModbusTcpParams::TIMEOUT_MS_RANGE.1),
            "How long the runtime waits for an answer.",
        )),
        advanced(on_error_field(
            "What the program does when the device does not answer.",
        )),
    ];
    fields.extend(modbus_identity::expected_identity_fields());
    fields
}

pub(super) fn ethercat_fields() -> Vec<CommFieldSchema> {
    vec![
        asked(
            field(
                "adapter",
                "Network port",
                "string",
                json!("mock"),
                true,
                "The port that the EtherCAT cable goes into.",
            ),
            "eth0",
        ),
        field(
            "modules",
            "Terminals",
            "json_array",
            json!([
                { "model": "EK1100" },
                { "model": "EL1008", "channels": 8 },
                { "model": "EL2008", "channels": 8 }
            ]),
            false,
            "In their order on the cable, the coupler first.",
        ),
        advanced(number_field(
            "timeout_ms",
            "Timeout (ms)",
            250,
            1,
            60000,
            "How long the runtime waits for an answer.",
        )),
        advanced(number_field(
            "cycle_warn_ms",
            "Warn above (ms)",
            5,
            1,
            60000,
            "Warns when an EtherCAT cycle takes longer than this.",
        )),
        advanced(on_error_field(
            "What the program does when EtherCAT reports an error.",
        )),
        visible_when_eq(
            advanced(field(
                "mock_inputs",
                "Practice inputs",
                "json_array",
                json!([]),
                false,
                "What the inputs read without hardware, cycle by cycle, such as 01 or 0A FF.",
            )),
            "adapter",
            "mock",
        ),
        // A new bus has a variable for every channel.
        kept(string_array_field(
            "selected_channels",
            "Channels of the program",
            json!([]),
            "The channels that are variables of the program.",
        )),
    ]
}

pub(super) fn gpio_fields() -> Vec<CommFieldSchema> {
    vec![
        advanced(enum_field(
            "backend",
            "Linux interface",
            "libgpiod",
            vec!["libgpiod", "sysfs"],
            "How truST reaches the pins. Only an old Linux needs sysfs.",
        )),
        advanced(visible_when_eq(
            field(
                "chip",
                "GPIO chip",
                "path",
                json!("/dev/gpiochip0"),
                false,
                "The device file of the pins. It is /dev/gpiochip0 on a Raspberry Pi.",
            ),
            "backend",
            "libgpiod",
        )),
        advanced(visible_when_eq(
            field(
                "sysfs_base",
                "Sysfs folder",
                "path",
                json!("/sys/class/gpio"),
                false,
                "Where an old Linux keeps its pins. It is /sys/class/gpio on nearly every one.",
            ),
            "backend",
            "sysfs",
        )),
        asked(
            field(
                "inputs",
                "Inputs",
                "json_array",
                json!([{ "address": "%IX0.0", "line": 17 }]),
                false,
                "Which pin each input reads. 17 is GPIO17 on a Raspberry Pi.",
            ),
            "17",
        ),
        asked(
            field(
                "outputs",
                "Outputs",
                "json_array",
                json!([{ "address": "%QX0.0", "line": 27 }]),
                false,
                "Which pin each output switches. 27 is GPIO27 on a Raspberry Pi.",
            ),
            "27",
        ),
    ]
}

pub(super) fn simulated_fields() -> Vec<CommFieldSchema> {
    sampled_fields(false)
}

pub(super) fn loopback_fields() -> Vec<CommFieldSchema> {
    sampled_fields(true)
}

fn sampled_fields(loopback: bool) -> Vec<CommFieldSchema> {
    use crate::io::sampled::{modes, DEFAULT_PERIOD_MS, MAX_BITS, MAX_PERIOD_MS};

    let options = modes(loopback);
    let [inputs, outputs, period, mode] = if loopback {
        [
            "How many inputs get a copy, from %IX0.0 on.",
            "How many outputs are copied, from %QX0.0 on.",
            "How often the outputs are copied, when that is not done in every cycle.",
            "When the outputs are copied to the inputs.",
        ]
    } else {
        [
            "How many inputs there are, from %IX0.0 on.",
            "How many outputs there are, from %QX0.0 on.",
            "How often the inputs change.",
            "What the inputs do. You can set them by hand in Live Values.",
        ]
    };
    vec![
        number_field("input_count", "Inputs", 8, 0, MAX_BITS, inputs),
        number_field("output_count", "Outputs", 8, 0, MAX_BITS, outputs),
        advanced(number_field(
            "scan_period_ms",
            "Every (ms)",
            DEFAULT_PERIOD_MS,
            1,
            MAX_PERIOD_MS,
            period,
        )),
        enum_field(
            "mode",
            if loopback { "Copies" } else { "The inputs" },
            options[0],
            options,
            mode,
        ),
    ]
}

pub(super) fn opcua_fields() -> Vec<CommFieldSchema> {
    vec![
        optional(field(
            "username",
            "User name",
            "string",
            json!(""),
            false,
            "What a client logs in with. Left empty, a saved one is kept.",
        )),
        optional(secret(field(
            "password",
            "Password",
            "secret",
            serde_json::Value::Null,
            false,
            "Belongs to the user name. Left empty, a saved one is kept.",
        ))),
        boolean_field(
            "allow_anonymous",
            "Allow clients without a login",
            false,
            "Everybody who reaches this runtime can then read its variables.",
        ),
        string_array_field(
            "expose",
            "Variables",
            json!([]),
            "Names such as TankLevel or Main.Speed, or a pattern such as Main.*. With none, every \
             variable can be read.",
        ),
        advanced(boolean_field(
            "enabled",
            "On",
            true,
            "Whether the runtime starts the server.",
        )),
        advanced(with_port(
            endpoint_field(
                "listen",
                "Listens at",
                "0.0.0.0:4840",
                "The address and port that clients connect to. 0.0.0.0 is every network of this \
                 computer.",
            ),
            4840,
        )),
        advanced(field(
            "endpoint_path",
            "Path",
            "string",
            json!("/"),
            true,
            "The end of the server's address. It starts with '/'.",
        )),
        advanced(field(
            "namespace_uri",
            "Namespace",
            "string",
            json!("urn:trust:runtime"),
            true,
            "The name under which clients find the variables.",
        )),
        advanced(number_field(
            "publish_interval_ms",
            "Publishes every (ms)",
            250,
            1,
            60000,
            "How often a client that subscribes gets new values, unless it asks for another time.",
        )),
        advanced(number_field(
            "max_nodes",
            "Most variables",
            128,
            1,
            100000,
            "The server publishes at most this many.",
        )),
        advanced(enum_field(
            "security_policy",
            "Encryption",
            "basic256sha256",
            vec!["basic256sha256", "aes128sha256rsaoaep", "none"],
            "What a client must use. None sends everything readable, the password included.",
        )),
        advanced(enum_field(
            "security_mode",
            "Messages are",
            "sign_and_encrypt",
            vec!["sign_and_encrypt", "sign", "none"],
            "Signed messages cannot be changed on their way, encrypted ones cannot be read.",
        )),
        advanced(boolean_field(
            "remove_login",
            "Remove the saved login",
            false,
            "Saves the server without the user name and password that the project holds for it.",
        )),
    ]
}

pub(super) fn opcua_client_fields() -> Vec<CommFieldSchema> {
    vec![
        advanced(boolean_field(
            "enabled",
            "On",
            true,
            "Connects to all OPC UA servers that are set up here, or to none.",
        )),
        advanced(optional(field(
            "config_path",
            "Settings file",
            "path",
            json!("opcua_client.toml"),
            false,
            "The file of the project that holds the connections.",
        ))),
        advanced(number_field(
            "poll_interval_ms",
            "Reads every (ms)",
            250,
            10,
            60000,
            "How often the tags are read. A shorter time costs more network traffic.",
        )),
        field(
            "connections",
            "Connections",
            "json_array",
            json!([]),
            false,
            "OPC UA client connection entries. Enabling the client requires at least one connection with selected nodes. A connection's saved user name and password are not shown here; left out, they are kept while its name and server stay the same, and its password while its security does too.",
        ),
    ]
}

pub(super) fn openot_fields() -> Vec<CommFieldSchema> {
    vec![
        advanced(boolean_field(
            "enabled",
            "On",
            true,
            "Whether the runtime publishes telemetry.",
        )),
        field(
            "path",
            "File for the collector",
            "path",
            json!("openot.shm"),
            true,
            "Local file used by the OpenOT collector.",
        ),
        number_field(
            "capacity",
            "Size of the file (bytes)",
            4096,
            1,
            OPENOT_RING_MAX_BYTES,
            "The size of the shared-memory ring, in bytes. When it is full, the newest records take \
             the place of the oldest.",
        ),
        enum_field(
            "fence_mode",
            "Safety",
            "fenced",
            vec!["fenced", "unfenced"],
            "Keep fenced unless an OpenOT test explicitly requires unfenced mode.",
        ),
        boolean_field(
            "allow_unfenced_for_proof",
            "Allow the test",
            false,
            "Only enable when an OpenOT test requires unfenced mode.",
        ),
        enum_field(
            "source",
            "Records",
            "heartbeat",
            vec!["heartbeat", "st-fb"],
            "Heartbeat publishes runtime status; ST producer publishes values from selected ST blocks.",
        ),
        string_array_field(
            "producer_instances",
            "Blocks",
            json!([]),
            "ST block paths such as Main.Producer when the telemetry source is ST producer.",
        ),
    ]
}

pub(super) fn discovery_fields() -> Vec<CommFieldSchema> {
    vec![
        advanced(boolean_field(
            "enabled",
            "On",
            true,
            "Whether the runtime takes part in the search.",
        )),
        field(
            "service_name",
            "Name in the search",
            "string",
            json!("truST"),
            true,
            "What the search on other computers calls this runtime.",
        ),
        boolean_field(
            "advertise",
            "Can be found",
            true,
            "Whether this runtime answers a search.",
        ),
        string_array_field(
            "interfaces",
            "Network ports",
            json!([]),
            "Optional network interface names. Empty lets the runtime choose.",
        ),
        optional(field(
            "host_group",
            "Group",
            "string",
            json!(""),
            false,
            "Optional grouping label for runtime cloud/fleet views.",
        )),
    ]
}

pub(super) fn mesh_fields() -> Vec<CommFieldSchema> {
    vec![
        string_array_field(
            "connect",
            "Connects to",
            json!([]),
            "The addresses of the other runtimes, such as 192.168.0.21:5200.",
        ),
        optional(secret(field(
            "auth_token",
            "Shared secret",
            "secret",
            serde_json::Value::Null,
            false,
            "Give every runtime the same one. Without it, everybody who reaches this computer can \
             join.",
        ))),
        // What the names name, as `runtime.toml`'s settings describe them (specification 25 §12.6):
        // variables of the program, not topics.
        string_array_field(
            "publish",
            "Gives to the others",
            json!([]),
            "Variables of this program that the other runtimes can use, such as P1.LampOut.",
        ),
        json_object_field(
            "subscribe",
            "Takes from the others",
            json!({}),
            "Their variable, such as PlcB:P1.LampOut, and the variable of this program that gets \
             its value.",
        ),
        advanced(boolean_field(
            "enabled",
            "On",
            true,
            "Whether the runtime takes part in the mesh.",
        )),
        advanced(enum_field(
            "role",
            "Role",
            "peer",
            vec!["peer", "client", "router"],
            "A peer takes connections and makes its own, a client only makes its own, and a router \
             also passes on what others send.",
        )),
        advanced(with_port(
            endpoint_field(
                "listen",
                "Listens at",
                "0.0.0.0:5200",
                "The address and port that the others connect to. 0.0.0.0 is every network of this \
                 computer.",
            ),
            5200,
        )),
        advanced(boolean_field(
            "tls",
            "Encrypt",
            false,
            "Encrypts the connections with the certificate of the runtime's TLS settings.",
        )),
        advanced(field(
            "zenohd_version",
            "Zenohd version",
            "string",
            json!("1.7.2"),
            true,
            "The version of Zenoh that you deploy. The mesh starts only with a 1.7 version.",
        )),
        advanced(json_object_field(
            "plugin_versions",
            "Plugin versions",
            json!({}),
            "The Zenoh plugins that you deploy with a router, each with its version. A router needs at \
             least one.",
        )),
    ]
}

pub(super) fn realtime_fields() -> Vec<CommFieldSchema> {
    vec![
        boolean_field(
            "enabled",
            "On",
            true,
            "Check whether the selected host can meet the realtime requirements below.",
        ),
        boolean_field(
            "require_preempt_rt_kernel",
            "Needs a real-time kernel",
            false,
            "Require a Linux kernel with PREEMPT_RT enabled before realtime startup.",
        ),
        boolean_field(
            "lock_memory",
            "Keep it in memory",
            false,
            "Ask the runtime to lock memory at startup to avoid paging delays.",
        ),
        enum_field(
            "scheduler",
            "Processor time",
            "fifo",
            vec!["fifo", "rr", "other"],
            "Linux scheduler policy requested for realtime operation.",
        ),
        number_field(
            "priority",
            "Priority",
            70,
            0,
            99,
            "Realtime scheduler priority.",
        ),
        string_array_field(
            "cpu_affinity",
            "Processor cores",
            json!([]),
            "CPU indexes to reserve for realtime work.",
        ),
        boolean_field(
            "strict",
            "Stop on a warning",
            false,
            "Treat warnings as startup failures.",
        ),
    ]
}

pub(super) fn runtime_cloud_fields() -> Vec<CommFieldSchema> {
    vec![
        enum_field(
            "profile",
            "Rules for",
            "dev",
            vec!["dev", "plant", "wan"],
            "Federation policy profile for this runtime.",
        ),
        string_array_field(
            "wan_allow_write",
            "Allowed WAN writes",
            json!([]),
            "Optional objects with action and target for write actions across sites.",
        ),
        string_array_field(
            "link_transports",
            "Preferred link transports",
            json!([]),
            "Optional objects with source, target, and transport for runtime-to-runtime links.",
        ),
    ]
}

pub(super) fn ads_fields() -> Vec<CommFieldSchema> {
    vec![
        advanced(boolean_field(
            "enabled",
            "On",
            true,
            "Connects to all TwinCAT controllers that are set up here, or to none.",
        )),
        advanced(optional(field(
            "config_path",
            "Settings file",
            "path",
            json!("ads.toml"),
            false,
            "The file of the project that holds the connections.",
        ))),
        advanced(number_field(
            "worker_tick_interval_ms",
            "Works every (ms)",
            20,
            1,
            60000,
            "How often the runtime reads, writes and reconnects. A shorter time costs more \
             processor time.",
        )),
        field(
            "connections",
            "Connections",
            "json_array",
            json!([]),
            false,
            "ADS connection entries. Enabling ADS requires at least one connection with at least one selected point.",
        ),
    ]
}

pub(super) fn ads_server_fields() -> Vec<CommFieldSchema> {
    vec![
        asked(
            field(
                "listen",
                "Listens at",
                "string",
                json!("127.0.0.1"),
                true,
                "The IP address that the runtime's computer has in the network of the TwinCAT PLC.",
            ),
            "192.168.0.5",
        ),
        field(
            "clients",
            "Who may connect",
            "json_array",
            json!([]),
            false,
            "Each TwinCAT PLC with its AMS Net ID and its IP address. Nobody else gets an answer.",
        ),
        string_array_field(
            "expose",
            "Variables",
            json!(["global.*"]),
            "The global variables that a client can read, or a pattern such as global.*.",
        ),
        boolean_field(
            "writes_enabled",
            "Allow writes",
            false,
            "Clients may then change the variables that you name next.",
        ),
        string_array_field(
            "writable",
            "Variables that may be written",
            json!([]),
            "Those of the variables above that a client may change.",
        ),
        advanced(boolean_field(
            "enabled",
            "On",
            true,
            "Whether the runtime starts the server.",
        )),
        advanced(optional(field(
            "ams_net_id",
            "AMS Net ID",
            "string",
            json!(""),
            false,
            "The runtime's own ADS address. Left empty, it is this computer's address with .1.1.",
        ))),
        advanced(number_field(
            "ads_port",
            "ADS port",
            851,
            1,
            65535,
            "The port that a client asks for.",
        )),
        advanced(boolean_field(
            "insecure_transport",
            "Allow it without encryption",
            true,
            "ADS cannot be encrypted, so everybody in the network can read along. The server starts \
             only when this is on.",
        )),
        advanced(boolean_field(
            "allow_unpinned_clients",
            "Allow clients from any address",
            false,
            "For a laboratory only: a client then needs no IP address in the list.",
        )),
        advanced(number_field(
            "max_symbols",
            "Most variables",
            4096,
            1,
            1_000_000,
            "The server publishes at most this many.",
        )),
        advanced(number_field(
            "max_clients",
            "Most clients",
            32,
            1,
            10000,
            "How many clients may be connected at the same time.",
        )),
        advanced(number_field(
            "max_subscriptions_per_client",
            "Most subscriptions of a client",
            1024,
            1,
            1_000_000,
            "How many variables one client may follow.",
        )),
        advanced(number_field(
            "max_total_subscriptions",
            "Most subscriptions",
            8192,
            1,
            10_000_000,
            "How many variables all clients together may follow.",
        )),
        advanced(number_field(
            "max_frame_bytes",
            "Largest message (bytes)",
            1_048_576,
            1024,
            64 * 1024 * 1024,
            "A longer message is refused.",
        )),
        advanced(number_field(
            "max_sumup_items",
            "Most values in one request",
            256,
            1,
            65535,
            "A request for more values at once is refused.",
        )),
        advanced(number_field(
            "max_write_bytes",
            "Largest write (bytes)",
            262_144,
            1,
            64 * 1024 * 1024,
            "A longer write is refused.",
        )),
    ]
}
