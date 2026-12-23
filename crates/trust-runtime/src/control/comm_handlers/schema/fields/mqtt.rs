//! The fields of an `mqtt` connection's form (specification 32 §2): the driver's parameters with its
//! own bounds, so that the form takes every setting the driver runs with.

use serde_json::json;
use trust_runtime_services::io_drivers::mqtt::MqttParams;

use super::{
    advanced, asked, endpoint_field, field, number_field, on_error_field, optional, secret,
    toml_integer, visible_when_eq, with_port, CommFieldSchema,
};

/// A setting of the encryption, which the driver refuses without it.
fn encrypted(field: CommFieldSchema) -> CommFieldSchema {
    visible_when_eq(optional(field), "tls", true)
}

pub(in crate::control::comm_handlers::schema) fn mqtt_fields() -> Vec<CommFieldSchema> {
    vec![
        with_port(
            asked(
                endpoint_field(
                    "broker",
                    "Address",
                    "127.0.0.1:1883",
                    "The broker's IP address or name. Its port is 1883 unless you add another.",
                ),
                "192.168.0.10",
            ),
            1883,
        ),
        field(
            "topic_in",
            "Topic to read",
            "string",
            json!("trust/io/in"),
            true,
            "Its messages become the inputs of the program.",
        ),
        field(
            "topic_out",
            "Topic to write",
            "string",
            json!("trust/io/out"),
            true,
            "The outputs of the program are sent here.",
        ),
        optional(field(
            "username",
            "User name",
            "string",
            json!(""),
            false,
            "Only for a broker that asks for a login.",
        )),
        optional(secret(field(
            "password",
            "Password",
            "secret",
            serde_json::Value::Null,
            false,
            "Belongs to the user name. A saved one is not shown.",
        ))),
        field(
            "tls",
            "Encrypt",
            "boolean",
            json!(false),
            false,
            "The broker must offer it, most often at port 8883, and truST needs its CA certificate.",
        ),
        encrypted(field(
            "tls_ca_path",
            "CA certificate",
            "path",
            json!(""),
            false,
            "The PEM file on the runtime's computer that proves who the broker is. Encrypt needs it.",
        )),
        field(
            "allow_insecure_remote",
            "Allow it without encryption",
            "boolean",
            json!(false),
            false,
            "Others on the network can then read the values and the password.",
        ),
        advanced(optional(field(
            "client_id",
            "Client ID",
            "string",
            json!(""),
            false,
            "The name that the broker knows this runtime by. Left empty, the runtime makes one.",
        ))),
        advanced(number_field(
            "reconnect_ms",
            "Reconnects after (ms)",
            500,
            toml_integer(MqttParams::RECONNECT_MS_RANGE.0),
            toml_integer(MqttParams::RECONNECT_MS_RANGE.1),
            "How long the runtime waits before it tries again.",
        )),
        advanced(number_field(
            "keep_alive_s",
            "Checks the connection every (s)",
            5,
            i64::from(MqttParams::KEEP_ALIVE_S_RANGE.0),
            i64::from(MqttParams::KEEP_ALIVE_S_RANGE.1),
            "How often the runtime and the broker make sure that the other is still there.",
        )),
        advanced(on_error_field(
            "What the program does when the broker does not answer, a message does not fit, or a \
             value is too old.",
        )),
        advanced(encrypted(field(
            "tls_client_cert_path",
            "Client certificate",
            "path",
            json!(""),
            false,
            "Only for a broker that wants a certificate from this runtime. A PEM file on the \
             runtime's computer.",
        ))),
        advanced(encrypted(field(
            "tls_client_key_path",
            "Client key",
            "path",
            json!(""),
            false,
            "The private key of the client certificate. A PEM file on the runtime's computer.",
        ))),
        advanced(encrypted(field(
            "tls_alpn",
            "Protocol names (ALPN)",
            "json_array",
            json!([]),
            false,
            "For a broker that shares its port with other services.",
        ))),
        advanced(number_field(
            "stale_after_ms",
            "Too old after (ms)",
            0,
            toml_integer(MqttParams::STALE_AFTER_MS_RANGE.0),
            toml_integer(MqttParams::STALE_AFTER_MS_RANGE.1),
            "An input whose last message is older counts as a failure. 0 keeps the last value.",
        )),
    ]
}
