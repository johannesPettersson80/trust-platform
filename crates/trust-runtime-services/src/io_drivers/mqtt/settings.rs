//! The description of each setting of the `mqtt` driver's `params` table in `io.toml`, as a JSON
//! Schema, for the language server's hover (specification 14 §6.6.12; specification 25 §12.2).
//! The keys are those that [`MqttParams`](super::MqttParams) reads, which a test ties to the
//! schema, and the descriptions follow specification 32 §2 to §9.

use alloc::format;

use serde_json::{json, Map, Value};

/// What a topic of the driver must be (specification 32 §7).
const EXACT_TOPIC: &str = "an exact topic: not empty, at most 65535 bytes, and without the \
                           wildcards `+` and `#` and control characters";

/// The JSON Schema of the `mqtt` driver's settings: each key that the driver reads, the kind of
/// value it takes, whether a table must give it, and what it does.
#[must_use]
pub fn settings_schema() -> Value {
    let mut properties = Map::new();
    for group in [session(), tls(), exchange()] {
        if let Value::Object(group) = group {
            properties.extend(group);
        }
    }
    json!({
        "type": "object",
        "required": ["broker"],
        "properties": properties
    })
}

/// The settings of the broker, the login and the session (specification 32 §2, §3 and §8).
fn session() -> Value {
    json!({
        "broker": {
            "type": "string",
            "description": "The broker's host and port, `host:port`, after an optional \
                scheme: `mqtt://` or `tcp://` for a plain connection, `mqtts://` or `ssl://` \
                for TLS, such as `mqtt://127.0.0.1:1883`. An IPv6 address goes in brackets, \
                such as `[fd00::5]:1883`, and the port is 1 to 65535. With TLS the broker's \
                certificate must name this host; a plain connection to a broker other than \
                `localhost`, `127.0.0.1` and `::1` needs `allow_insecure_remote`. A user name \
                and a password go in `username` and `password`, not here."
        },
        "allow_insecure_remote": {
            "type": "boolean",
            "description": "Whether the driver may connect without TLS to a broker other than \
                `localhost`, `127.0.0.1` and `::1`, where anyone on the network can read and \
                change the messages. Absent: `false`."
        },
        "client_id": {
            "type": "string",
            "description": "The client identifier that the driver connects with, at most \
                65535 bytes and without U+0000; `\"\"` asks the broker to assign one, which a \
                broker may refuse. Absent: `trust-runtime-` and the runtime's process id on a \
                computer, such as \
                `trust-runtime-4711`, and `trust-runtime-c6` on an ESP32-C6."
        },
        "username": {
            "type": "string",
            "description": "The user name that the driver logs in with: not empty, at most \
                65535 bytes and without U+0000. Only together with `password`. Absent: no \
                login."
        },
        "password": {
            "type": "string",
            "description": "The password of `username`, at most 65535 bytes; `\"\"` for a \
                broker that takes the user name alone. Only together with `username`. \
                Absent: no login."
        },
        "reconnect_ms": {
            "type": "integer",
            "description": "How long the driver waits after a failed connection or a lost \
                session before it connects again, in milliseconds; 0 is read as 1. Absent: \
                500."
        },
        "keep_alive_s": {
            "type": "integer",
            "description": "How often, in seconds, the driver pings the broker, 0 to 65535; \
                0 is read as 1. A ping that the broker has not answered by the next loses the \
                connection, and a broker that receives nothing for one and a half times as \
                long ends the session. Absent: 5."
        },
        "on_error": {
            "type": "string",
            "description": "What a failure does, such as a lost connection, a stale input, a \
                message that does not convert, or a publish that fails or comes too late: \
                `fault` faults the resource, and `warn` (also written `warning`) and `ignore` \
                keep it running with the driver's health degraded. Absent: `fault`."
        }
    })
}

/// The settings of TLS (specification 32 §3).
fn tls() -> Value {
    json!({
        "tls": {
            "type": "boolean",
            "description": "Whether the connection uses TLS. An `mqtts://` or `ssl://` broker \
                uses TLS without it, and `false` is refused with one. Absent: TLS exactly \
                when the broker's scheme is `mqtts://` or `ssl://`."
        },
        "tls_ca_path": {
            "type": "string",
            "description": "The PEM file of the certificate authorities that the driver \
                trusts for the broker's certificate, and no other. Required with TLS, and \
                only with TLS."
        },
        "tls_client_cert_path": {
            "type": "string",
            "description": "For mutual TLS, the PEM file with the client's certificate, then \
                any intermediate certificates. Only with TLS, and only together with \
                `tls_client_key_path`. Absent: no client certificate."
        },
        "tls_client_key_path": {
            "type": "string",
            "description": "For mutual TLS, the PEM file with the client's private key, as \
                PKCS#8, PKCS#1 (RSA) or SEC1 (EC). Only with TLS, and only together with \
                `tls_client_cert_path`. Absent: no client certificate."
        },
        "tls_alpn": {
            "type": "array",
            "items": { "type": "string" },
            "description": "The protocol names that TLS offers the broker by ALPN, for a \
                broker that needs one, each not empty. Only with TLS; an empty list does \
                nothing. Absent: none."
        }
    })
}

/// The settings of what the driver exchanges: the raw topics, the mappings, the typed points and
/// Sparkplug B (specification 32 §4, §5, §7 to §9).
fn exchange() -> Value {
    json!({
        "topic_in": {
            "type": "string",
            "description": format!(
                "The topic whose newest message the runtime copies into the input image while \
                 `mappings` is absent, `input_points` is empty and Sparkplug B is off: \
                 {EXACT_TOPIC}. Absent: `trust/io/in`."
            )
        },
        "topic_out": {
            "type": "string",
            "description": format!(
                "The topic that the runtime publishes the output image to while `mappings` is \
                 absent and `output_points` is empty: {EXACT_TOPIC}. Absent: `trust/io/out`."
            )
        },
        "stale_after_ms": {
            "type": "integer",
            "description": "How old, in milliseconds, the driver's last accepted input message, \
                or its subscription before the first, may be before its inputs are stale; a \
                message on any of its input topics renews them all. For topics that publish \
                cyclically or a heartbeat; 0 keeps the last values however old they are. \
                Absent: 0."
        },
        "mappings": {
            "type": "array",
            "items": mapping(),
            "description": "Program variables that the runtime exchanges with topics, each \
                with its `tag`, `topic` and `direction`: a `read` mapping becomes an input \
                point and a `write` mapping an output point, each with a text payload. Given, \
                even empty, it turns `topic_in` and `topic_out` off. Absent: none."
        },
        "input_points": {
            "type": "array",
            "items": point("input"),
            "description": "Topics whose messages the runtime converts into places of the \
                input image, each with its own type, payload format and scaling, in place of \
                `topic_in`. No two share a topic or a bit of the image. Absent: none."
        },
        "output_points": {
            "type": "array",
            "items": point("output"),
            "description": "Places of the output image that the runtime publishes to topics, \
                each with its own type, payload format and scaling, in place of `topic_out`; \
                with Sparkplug B they are the node's metrics. No two share a topic or a bit of \
                the image. Absent: none."
        },
        "sparkplug": sparkplug()
    })
}

/// The schema of an entry of `mappings` (specification 32 §5).
fn mapping() -> Value {
    json!({
        "type": "object",
        "required": ["direction", "tag", "topic"],
        "properties": {
            "tag": {
                "type": "string",
                "description": "The program variable, by its full name, such as \
                    `MainInstance.Green`: one variable of a program instance, of type `BOOL`, \
                    `INT`, `UINT`, `WORD`, `DINT`, `UDINT`, `DWORD` or `REAL`, a subrange of one \
                    of them, or an enumeration of 16 or 32 bits."
            },
            "topic": {
                "type": "string",
                "description": format!(
                    "The topic of the variable's messages: {EXACT_TOPIC}, and not the topic of \
                     another point of the mapping's direction."
                )
            },
            "direction": {
                "type": "string",
                "description": "`write` publishes the variable's value to the broker, as an \
                    output point does; `read` sets the variable from the broker's messages, as an \
                    input point does, and is not taken with Sparkplug B."
            }
        }
    })
}

/// The schema of a point of `input_points`, which the runtime converts into the `input` image, or
/// of `output_points`, which it publishes from the `output` image.
fn point(image: &str) -> Value {
    let input = image == "input";
    let scaling = if input {
        "the image holds the message's value × `scale` + `offset`"
    } else {
        "the message gets (the image's value − `offset`) / `scale`"
    };
    let topic = if input {
        format!("The topic whose messages give the point's value: {EXACT_TOPIC}.")
    } else {
        format!(
            "The topic that the point's value is published to: {EXACT_TOPIC}. With Sparkplug B \
             the value goes in the node's NDATA message instead, and the topic names the metric \
             where `metric_name` is absent."
        )
    };
    let mut schema = json!({
        "type": "object",
        "required": ["data_type", "image_offset", "topic"],
        "properties": {
            "topic": {
                "type": "string",
                "description": topic
            },
            "image_offset": {
                "type": "integer",
                "description": format!(
                    "The byte of the {image} image where the point's value starts."
                )
            },
            "image_bit": {
                "type": "integer",
                "description": "The bit of a `bool` point in its byte, 0 to 7: required for a \
                    `bool` point, and refused for any other."
            },
            "data_type": {
                "type": "string",
                "description": "The point's type, in any case: `bool` (also written \
                    `boolean`), `u16` (`uint16`, `word`), `i16` (`int16`, `int`), `u32` \
                    (`uint32`, `dword`), `i32` (`int32`, `dint`) or `f32` (`real`, `float`)."
            },
            "payload_format": {
                "type": "string",
                "description": "How a message carries the value, in any case and with `-` for \
                    `_`: `text` (also written `string`), `json`, or the value's bytes, least \
                    significant first with `binary_le` (`little_endian`, `le`) or most \
                    significant first with `binary_be` (`big_endian`, `be`). Absent: `text`."
            },
            "scale": {
                "type": "number",
                "description": format!(
                    "The factor of the point's value: {scaling}. Finite and not 0, and not for a \
                     `bool` point. Absent: 1."
                )
            },
            "offset": {
                "type": "number",
                "description": format!(
                    "The offset of the point's value: {scaling}. Finite, and not for a `bool` \
                     point. Absent: 0."
                )
            }
        }
    });
    if !input && let Some(properties) = schema["properties"].as_object_mut() {
        properties.insert(
            "metric_name".into(),
            json!({
                "type": "string",
                "description": "The point's metric name with Sparkplug B: not empty, without \
                    control characters. Absent: the point's `topic`."
            }),
        );
    }
    schema
}

/// The schema of the `sparkplug` table (specification 32 §9).
fn sparkplug() -> Value {
    json!({
        "type": "object",
        "required": ["edge_node_id", "group_id"],
        "properties": {
            "enabled": {
                "type": "boolean",
                "description": "Whether the profile is on; with `false` the table stays in the \
                    file, but the driver is no edge node, and the table needs neither `group_id` \
                    nor `edge_node_id`. Absent: `true`."
            },
            "group_id": {
                "type": "string",
                "description": "The Sparkplug group of the edge node: not empty, without `/`, \
                    `+`, `#` and control characters. Not needed where `enabled = false` turns the \
                    profile off."
            },
            "edge_node_id": {
                "type": "string",
                "description": "The edge node's identifier in its group: not empty, without `/`, \
                    `+`, `#` and control characters. Not needed where `enabled = false` turns the \
                    profile off."
            },
            "birth_death_seq": {
                "type": "integer",
                "description": "The `bdSeq` of the first connection, 0 to 255; each later \
                    connection takes the next, and 0 after 255. Absent: 0."
            },
            "namespace": {
                "type": "string",
                "description": "The Sparkplug namespace; `spBv1.0` is the only one. Absent: \
                    `spBv1.0`."
            },
            "spec_version": {
                "type": "string",
                "description": "The Sparkplug version that the node speaks; `3.0.0` is the only \
                    one. Absent: `3.0.0`."
            }
        },
        "description": "The Sparkplug B edge node profile: the driver is an edge node whose \
            metrics are its output points. It needs at least one output point and no input \
            points. Absent: no Sparkplug B."
    })
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
