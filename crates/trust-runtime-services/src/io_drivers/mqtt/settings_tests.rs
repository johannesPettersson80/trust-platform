//! The description of the `mqtt` driver's settings (specification 14 §6.6.12; specification 25
//! §12.2) against the keys and the rules of specification 32, which the driver reads.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use serde_json::Value;

use super::super::params::{KEYS, MAPPING_KEYS};
use super::super::points::{INPUT_POINT_KEYS, OUTPUT_POINT_KEYS};
use super::super::sparkplug::SPARKPLUG_KEYS;
use super::{settings_schema, DATA_TYPE, DIRECTION, NAMESPACE, PAYLOAD_FORMAT, SPEC_VERSION};
use crate::io_drivers::mqtt::{MappingDirection, MqttParams, PayloadFormat, PointType};
use crate::io_drivers::settings_support::{assert_offered, forms, setting};
use crate::io_drivers::{OnError, ParamsError, ON_ERROR};

/// The keys of the table that `schema` describes and those that it requires, each sorted.
fn keys_and_required(schema: &Value) -> (Vec<&str>, Vec<&str>) {
    let mut keys: Vec<&str> = schema["properties"]
        .as_object()
        .map(|properties| properties.keys().map(String::as_str).collect())
        .unwrap_or_default();
    keys.sort_unstable();
    let mut required: Vec<&str> = schema["required"]
        .as_array()
        .map(|names| names.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    required.sort_unstable();
    (keys, required)
}

/// `keys`, sorted.
fn sorted<'k>(keys: &[&'k str]) -> Vec<&'k str> {
    let mut keys = keys.to_vec();
    keys.sort_unstable();
    keys
}

/// The refused key of the `params` table `text`, `None` when the driver takes it.
fn refused(text: &str) -> Option<String> {
    MqttParams::from_json(text).err().map(|error| error.key)
}

/// The schema describes the keys that specification 32 gives the table, a mapping, a point and
/// the `sparkplug` table, which are the keys that the driver reads: the broker, the login, the raw
/// topics, the timing, `on_error`, TLS, the mappings, the two lists of points and Sparkplug B
/// (§2); a mapping's `tag`, `topic` and `direction` (§5); a point's `topic`, `image_offset`,
/// `image_bit`, `data_type`, `payload_format`, `scale` and `offset`, and an output point's
/// `metric_name` (§7); the profile's `enabled`, `group_id`, `edge_node_id`, `birth_death_seq`,
/// `namespace` and `spec_version` (§9). Wrong behaviour caught: a key that the driver reads
/// without a hover, or a described key that the driver refuses as unknown.
#[test]
fn the_schema_describes_the_keys_that_the_driver_reads() {
    let schema = settings_schema();
    let properties = &schema["properties"];
    let table = [
        "allow_insecure_remote",
        "broker",
        "client_id",
        "input_points",
        "keep_alive_s",
        "mappings",
        "on_error",
        "output_points",
        "password",
        "reconnect_ms",
        "sparkplug",
        "stale_after_ms",
        "tls",
        "tls_alpn",
        "tls_ca_path",
        "tls_client_cert_path",
        "tls_client_key_path",
        "topic_in",
        "topic_out",
        "username",
    ];
    let mapping = ["direction", "tag", "topic"];
    let input_point = [
        "data_type",
        "image_bit",
        "image_offset",
        "offset",
        "payload_format",
        "scale",
        "topic",
    ];
    let output_point = [
        "data_type",
        "image_bit",
        "image_offset",
        "metric_name",
        "offset",
        "payload_format",
        "scale",
        "topic",
    ];
    let sparkplug = [
        "birth_death_seq",
        "edge_node_id",
        "enabled",
        "group_id",
        "namespace",
        "spec_version",
    ];
    let tables: [(&str, &Value, &[&str], &[&str]); 5] = [
        ("the table", &schema, &KEYS, &table),
        (
            "a mapping",
            &properties["mappings"]["items"],
            &MAPPING_KEYS,
            &mapping,
        ),
        (
            "an input point",
            &properties["input_points"]["items"],
            &INPUT_POINT_KEYS,
            &input_point,
        ),
        (
            "an output point",
            &properties["output_points"]["items"],
            &OUTPUT_POINT_KEYS,
            &output_point,
        ),
        (
            "the sparkplug table",
            &properties["sparkplug"],
            &SPARKPLUG_KEYS,
            &sparkplug,
        ),
    ];
    for (what, described, read, expected) in tables {
        assert_eq!(
            keys_and_required(described).0,
            expected,
            "{what} as described"
        );
        assert_eq!(sorted(read), expected, "{what} as the driver reads it");
    }
}

/// The `params` table `{broker, "<list>": [{<fields> but <left_out>}]}`.
fn with_entry(list: &str, fields: &[(&str, &str)], left_out: Option<&str>) -> String {
    let entry: Vec<String> = fields
        .iter()
        .filter(|(key, _)| Some(*key) != left_out)
        .map(|(key, value)| format!(r#""{key}": {value}"#))
        .collect();
    format!(
        r#"{{"broker": "mqtt://127.0.0.1:1883", "{list}": [{{{}}}]}}"#,
        entry.join(", ")
    )
}

/// The schema requires `broker` of the table, `tag`, `topic` and `direction` of a mapping, and
/// `topic`, `image_offset` and `data_type` of a point, the keys without which the driver refuses
/// them: a table with only those keys is taken, and one without one of them is refused for that
/// key (§2, §5, §7). The schema requires `group_id` and `edge_node_id` of the `sparkplug` table,
/// which a file that has the table must give (specification 25 §12.2): a profile without one of
/// them is refused for it (§9), and only `enabled = false`, which their descriptions name, takes
/// the table without both. Wrong behaviour caught: a hover that calls `broker` or `group_id`
/// optional, so that the user leaves it out and the driver is refused.
#[test]
fn the_schema_requires_the_keys_that_the_driver_needs() {
    let schema = settings_schema();
    let properties = &schema["properties"];
    assert_eq!(keys_and_required(&schema).1, ["broker"]);
    assert_eq!(
        keys_and_required(&properties["mappings"]["items"]).1,
        ["direction", "tag", "topic"]
    );
    for list in ["input_points", "output_points"] {
        assert_eq!(
            keys_and_required(&properties[list]["items"]).1,
            ["data_type", "image_offset", "topic"],
            "{list}"
        );
    }
    assert_eq!(
        keys_and_required(&properties["sparkplug"]).1,
        ["edge_node_id", "group_id"]
    );

    assert_eq!(refused(r#"{"broker": "mqtt://127.0.0.1:1883"}"#), None);
    assert_eq!(refused("{}"), Some("broker".into()));
    let mapping = [
        ("tag", r#""Main.Run""#),
        ("topic", r#""plant/run""#),
        ("direction", r#""read""#),
    ];
    let point = [
        ("topic", r#""plant/level""#),
        ("image_offset", "0"),
        ("data_type", r#""u16""#),
    ];
    for (list, fields) in [
        ("mappings", &mapping),
        ("input_points", &point),
        ("output_points", &point),
    ] {
        assert_eq!(refused(&with_entry(list, fields, None)), None, "{list}");
        for (key, _) in fields {
            assert_eq!(
                refused(&with_entry(list, fields, Some(*key))),
                Some(format!("{list}[0].{key}"))
            );
        }
    }

    let profile = |table: &str| {
        format!(
            r#"{{"broker": "mqtt://127.0.0.1:1883",
                "output_points": [
                    {{"topic": "plant/level", "image_offset": 0, "data_type": "u16"}}
                ],
                "sparkplug": {{{table}}}}}"#
        )
    };
    assert_eq!(
        refused(&profile(r#""group_id": "plant", "edge_node_id": "line1""#)),
        None
    );
    assert_eq!(
        refused(&profile(r#""edge_node_id": "line1""#)),
        Some("sparkplug.group_id".into())
    );
    assert_eq!(
        refused(&profile(r#""group_id": "plant""#)),
        Some("sparkplug.edge_node_id".into())
    );
    assert_eq!(refused(&profile(r#""enabled": false"#)), None);
}

/// Each setting that `schema` describes, by its path below the table, with its description: also
/// the settings of its tables and of the entries of its lists.
fn descriptions<'s>(schema: &'s Value, path: &str, found: &mut Vec<(String, &'s str)>) {
    for (key, property) in schema["properties"].as_object().into_iter().flatten() {
        let path = format!("{path}{key}");
        let text = property["description"].as_str().unwrap_or_default();
        found.push((path.clone(), text));
        descriptions(property, &format!("{path}."), found);
        descriptions(&property["items"], &format!("{path}[]."), found);
    }
}

/// Every setting has a description written for the user, the 20 of the table and the 24 of its
/// mappings, points and Sparkplug B table: none is empty, and none points into truST's own
/// documents. Wrong behaviour caught: a setting whose hover has no text, or one that names a
/// specification that the user does not have.
#[test]
fn every_setting_has_a_description_for_the_user() {
    let schema = settings_schema();
    let mut found = Vec::new();
    descriptions(&schema, "", &mut found);
    assert_eq!(found.len(), 20 + 3 + 7 + 8 + 6);
    for (path, text) in found {
        assert!(!text.trim().is_empty(), "{path} has no description");
        let lower = text.to_lowercase();
        for internal in ["specification", "checklist", "§"] {
            assert!(!lower.contains(internal), "{path} names {internal}: {text}");
        }
    }
}

/// The default that a setting's description states, the text after its "Absent: ".
fn absent<'s>(table: &'s Value, key: &str) -> &'s str {
    table["properties"][key]["description"]
        .as_str()
        .and_then(|text| text.rsplit_once("Absent: "))
        .map_or("", |(_, default)| default)
}

/// The parameters of the `params` table `text`, which the driver takes.
fn taken(text: &str) -> MqttParams {
    MqttParams::from_json(text).unwrap_or_else(|error| panic!("{text}: {error:?}"))
}

/// Each default that the description of a setting of the table states is the one that
/// specification 32 gives and the one that the driver applies, read from a table with only
/// `broker` (§2): no remote broker without TLS, the runtime's client identifier, no login,
/// `trust/io/in` and `trust/io/out`, 500 ms, 5 s, no age limit as with a given 0, `fault`, TLS
/// only with an `mqtts://` or `ssl://` broker and then without a client certificate and without
/// ALPN, and no mappings, points or profile. Wrong behaviour caught: a hover that promises a
/// default that the driver does not apply, such as a keep-alive of 5 s while the driver pings
/// every 60 s.
#[test]
fn each_default_of_the_table_is_the_drivers() {
    let schema = settings_schema();
    let params = taken(r#"{"broker": "mqtt://127.0.0.1:1883"}"#);
    assert_eq!(
        (
            params.allow_insecure_remote,
            absent(&schema, "allow_insecure_remote")
        ),
        (false, "`false`.")
    );
    assert_eq!(
        (params.client_id, absent(&schema, "client_id")),
        (
            None,
            "`trust-runtime-` and the runtime's process id on a computer, such as \
             `trust-runtime-4711`, and `trust-runtime-c6` on an ESP32-C6."
        )
    );
    assert_eq!(
        (
            params.credentials.is_none(),
            absent(&schema, "username"),
            absent(&schema, "password")
        ),
        (true, "no login.", "no login.")
    );
    assert_eq!(
        (params.topic_in.as_str(), absent(&schema, "topic_in")),
        ("trust/io/in", "`trust/io/in`.")
    );
    assert_eq!(
        (params.topic_out.as_str(), absent(&schema, "topic_out")),
        ("trust/io/out", "`trust/io/out`.")
    );
    assert_eq!(
        (params.reconnect_ms, absent(&schema, "reconnect_ms")),
        (500, "`500`.")
    );
    assert_eq!(
        (params.keep_alive_s, absent(&schema, "keep_alive_s")),
        (5, "`5`.")
    );
    let zero = taken(r#"{"broker": "mqtt://127.0.0.1:1883", "stale_after_ms": 0}"#);
    assert_eq!(
        (
            params.stale_after_ms,
            zero.stale_after_ms,
            absent(&schema, "stale_after_ms")
        ),
        (None, None, "`0`.")
    );
    assert_eq!(
        (params.on_error, absent(&schema, "on_error")),
        (OnError::Fault, "`fault`.")
    );
    assert_eq!(
        (params.tls.is_none(), absent(&schema, "tls")),
        (
            true,
            "TLS exactly when the broker's scheme is `mqtts://` or `ssl://`."
        )
    );
    for broker in ["mqtts://broker.example:8883", "ssl://broker.example:8883"] {
        let tls = taken(&format!(
            r#"{{"broker": "{broker}", "tls_ca_path": "ca.pem"}}"#
        ))
        .tls
        .unwrap_or_else(|| panic!("TLS with {broker}"));
        assert_eq!(
            (
                tls.client_auth.is_none(),
                absent(&schema, "tls_client_cert_path"),
                absent(&schema, "tls_client_key_path")
            ),
            (true, "no client certificate.", "no client certificate.")
        );
        assert_eq!((tls.alpn, absent(&schema, "tls_alpn")), (None, "none."));
    }
    assert_eq!(
        (params.mappings.is_none(), absent(&schema, "mappings")),
        (true, "none.")
    );
    assert_eq!(
        (
            params.input_points.len(),
            params.output_points.len(),
            absent(&schema, "input_points"),
            absent(&schema, "output_points")
        ),
        (0, 0, "none.", "none.")
    );
    assert_eq!(
        (params.sparkplug.is_none(), absent(&schema, "sparkplug")),
        (true, "no Sparkplug B.")
    );
}

/// Each default that the description of a point's or the profile's setting states is the one
/// that specification 32 gives and the one that the driver applies, read from points with only
/// the keys that they need (§7): a `text` payload, `scale` 1, `offset` 0, and an output point's
/// topic for its metric; and from a profile with only its two names (§9): on, `bdSeq` 0, and
/// `spBv1.0` and `3.0.0`, the only values that the driver takes. Wrong behaviour caught: a hover
/// that promises a default that the driver does not apply, such as a `text` payload while the
/// driver reads JSON.
#[test]
fn each_default_of_a_point_and_of_the_profile_is_the_drivers() {
    let schema = settings_schema();
    let points = taken(
        r#"{"broker": "mqtt://127.0.0.1:1883",
            "input_points": [{"topic": "plant/level", "image_offset": 0, "data_type": "u16"}],
            "output_points": [{"topic": "plant/valve", "image_offset": 0, "data_type": "u16"}]}"#,
    );
    let input = &schema["properties"]["input_points"]["items"];
    let output = &schema["properties"]["output_points"]["items"];
    let (level, valve) = (&points.input_points[0], &points.output_points[0]);
    for table in [input, output] {
        assert_eq!(absent(table, "payload_format"), "`text`.");
        assert_eq!(absent(table, "scale"), "`1`.");
        assert_eq!(absent(table, "offset"), "`0`.");
    }
    assert_eq!(
        (level.payload_format, valve.payload_format),
        (PayloadFormat::Text, PayloadFormat::Text)
    );
    assert_eq!((level.scale, valve.scale), (1.0, 1.0));
    assert_eq!((level.offset, valve.offset), (0.0, 0.0));
    assert_eq!(
        (valve.metric_name.as_str(), absent(output, "metric_name")),
        ("plant/valve", "the point's `topic`.")
    );

    let sparkplug = &schema["properties"]["sparkplug"];
    let profile = |table: &str| {
        format!(
            r#"{{"broker": "mqtt://127.0.0.1:1883",
                "output_points": [
                    {{"topic": "plant/valve", "image_offset": 0, "data_type": "u16"}}
                ],
                "sparkplug": {{"group_id": "plant", "edge_node_id": "line1"{table}}}}}"#
        )
    };
    let node = taken(&profile(""))
        .sparkplug
        .expect("the profile on without `enabled`");
    assert_eq!(absent(sparkplug, "enabled"), "`true`.");
    assert_eq!(
        (node.birth_death_seq, absent(sparkplug, "birth_death_seq")),
        (0, "`0`.")
    );
    assert_eq!(
        (node.ncmd_topic().as_str(), absent(sparkplug, "namespace")),
        ("spBv1.0/plant/NCMD/line1", "`spBv1.0`.")
    );
    assert_eq!(absent(sparkplug, "spec_version"), "`3.0.0`.");
    assert_eq!(refused(&profile(r#", "namespace": "spBv1.0""#)), None);
    assert_eq!(refused(&profile(r#", "spec_version": "3.0.0""#)), None);
    assert_eq!(
        refused(&profile(r#", "namespace": "spBv2.0""#)),
        Some("sparkplug.namespace".into())
    );
    assert_eq!(
        refused(&profile(r#", "spec_version": "4.0.0""#)),
        Some("sparkplug.spec_version".into())
    );
}

/// The description of `key` in `table`.
fn described<'s>(table: &'s Value, key: &str) -> &'s str {
    table["properties"][key]["description"]
        .as_str()
        .unwrap_or_default()
}

/// The driver's reading of a table with a `broker` and `fields`, keys of a JSON object.
fn params(fields: &str) -> Result<MqttParams, ParamsError> {
    MqttParams::from_json(&format!(
        r#"{{"broker": "mqtt://127.0.0.1:1883", {fields}}}"#
    ))
}

/// Each value that the hover of `on_error` and of a point's `data_type` and `payload_format` lists
/// is one that the driver takes, by the name that specification 32 gives it and by each other name
/// of it (§2, §7), in each of the [`forms`] that the descriptions name; an output point offers the
/// same as an input point. The driver refuses a word of none of them. Wrong behaviour caught: a
/// hover that lists a word that the driver refuses or reads as something else, such as `float` for
/// another type than `f32`, or one that leaves out a word that it takes.
#[test]
fn each_value_that_the_hover_of_a_policy_or_a_point_lists_is_one_that_the_driver_takes() {
    let schema = settings_schema();
    let point = |fields: String| {
        params(&format!(
            r#""input_points": [{{"topic": "plant/level", "image_offset": 0, {fields}}}]"#
        ))
        .map(|mut params| params.input_points.remove(0))
    };
    let types = [
        PointType::Bool,
        PointType::U16,
        PointType::I16,
        PointType::U32,
        PointType::I32,
        PointType::F32,
    ];
    let formats = [
        PayloadFormat::Text,
        PayloadFormat::Json,
        PayloadFormat::BinaryLe,
        PayloadFormat::BinaryBe,
    ];
    for form in forms() {
        assert_offered(
            &schema,
            &["on_error"],
            &ON_ERROR,
            |text| {
                params(&format!(r#""on_error": "{}""#, form(text))).map(|params| params.on_error)
            },
            &[OnError::Fault, OnError::Warn, OnError::Ignore],
        );
        // `image_bit` is required for a `bool` point and refused for any other.
        assert_offered(
            &schema,
            &["input_points", "[]", "data_type"],
            &DATA_TYPE,
            |text| {
                let written = form(text);
                point(format!(r#""data_type": "{written}", "image_bit": 0"#))
                    .or_else(|_| point(format!(r#""data_type": "{written}""#)))
                    .map(|point| point.data_type)
            },
            &types,
        );
        assert_offered(
            &schema,
            &["input_points", "[]", "payload_format"],
            &PAYLOAD_FORMAT,
            |text| {
                point(format!(
                    r#""data_type": "u16", "payload_format": "{}""#,
                    form(text)
                ))
                .map(|point| point.payload_format)
            },
            &formats,
        );
    }
    for key in ["data_type", "payload_format"] {
        assert_eq!(
            setting(&schema, &["output_points", "[]", key])["oneOf"],
            setting(&schema, &["input_points", "[]", key])["oneOf"],
            "{key}"
        );
    }
}

/// Each direction that the hover of a mapping lists, and the one namespace and version that the
/// hover of the Sparkplug profile lists, is one that the driver takes as written (§5, §9); it
/// refuses a word of none of them, and a direction in capitals. Wrong behaviour caught: a hover
/// that offers `Read` or a namespace that the driver refuses.
#[test]
fn each_direction_and_profile_value_that_the_hover_lists_is_one_that_the_driver_takes() {
    let schema = settings_schema();
    let mapping = |direction: &str| {
        params(&format!(
            r#""mappings": [{{"tag": "Main.Run", "topic": "plant/run", "direction": "{direction}"}}]"#
        ))
        .map(|params| params.mappings.expect("the mapping")[0].direction)
    };
    assert_offered(
        &schema,
        &["mappings", "[]", "direction"],
        &DIRECTION,
        mapping,
        &[MappingDirection::Read, MappingDirection::Write],
    );
    for written in ["Read", "WRITE"] {
        assert!(mapping(written).is_err(), "{written}");
    }
    let profile = |key: &str, value: &str| {
        params(&format!(
            r#""output_points": [{{"topic": "plant/valve", "image_offset": 0, "data_type": "u16"}}],
                "sparkplug": {{"group_id": "plant", "edge_node_id": "line1", "{key}": "{value}"}}"#
        ))
        .map(|_| ())
    };
    assert_offered(
        &schema,
        &["sparkplug", "namespace"],
        &NAMESPACE,
        |text| profile("namespace", text),
        &[()],
    );
    assert_offered(
        &schema,
        &["sparkplug", "spec_version"],
        &SPEC_VERSION,
        |text| profile("spec_version", text),
        &[()],
    );
}

/// Each bound that a description names is the driver's (§2, §3, §7, §9): `keep_alive_s` takes
/// 65535 and refuses 65536, and a given 0 of it and of `reconnect_ms` is read as 1; a broker's
/// port takes 65535 and refuses 0 and 65536; `image_bit` takes 7 and refuses 8;
/// `birth_death_seq` takes 255 and refuses 256. Wrong behaviour caught: a hover that promises a
/// value that the driver refuses, or a 0 that the driver reads otherwise than the hover says.
#[test]
fn each_bound_that_a_description_names_is_the_drivers() {
    let schema = settings_schema();
    let table = |more: &str| format!(r#"{{"broker": "mqtt://127.0.0.1:1883", {more}}}"#);
    assert!(described(&schema, "keep_alive_s").contains("0 to 65535; 0 is read as 1"));
    assert_eq!(
        taken(&table(r#""keep_alive_s": 65535"#)).keep_alive_s,
        65535
    );
    assert_eq!(
        refused(&table(r#""keep_alive_s": 65536"#)),
        Some("keep_alive_s".into())
    );
    assert_eq!(taken(&table(r#""keep_alive_s": 0"#)).keep_alive_s, 1);
    assert!(described(&schema, "reconnect_ms").contains("0 is read as 1"));
    assert_eq!(taken(&table(r#""reconnect_ms": 0"#)).reconnect_ms, 1);
    assert!(described(&schema, "broker").contains("the port is 1 to 65535"));
    assert_eq!(
        taken(r#"{"broker": "mqtt://127.0.0.1:65535"}"#).broker.port,
        65535
    );
    for port in ["0", "65536"] {
        let table = format!(r#"{{"broker": "mqtt://127.0.0.1:{port}"}}"#);
        assert_eq!(refused(&table), Some("broker".into()), "{port}");
    }
    let point = &schema["properties"]["input_points"]["items"];
    assert!(described(point, "image_bit").contains("0 to 7"));
    let with_bit = |bit: u8| {
        table(&format!(
            r#""input_points": [
                {{"topic": "plant/run", "image_offset": 0, "data_type": "bool", "image_bit": {bit}}}
            ]"#
        ))
    };
    assert_eq!(taken(&with_bit(7)).input_points[0].image_bit, Some(7));
    assert_eq!(
        refused(&with_bit(8)),
        Some("input_points[0].image_bit".into())
    );
    let sparkplug = &schema["properties"]["sparkplug"];
    assert!(described(sparkplug, "birth_death_seq").contains("0 to 255"));
    let with_seq = |seq: u16| {
        table(&format!(
            r#""output_points": [{{"topic": "plant/valve", "image_offset": 0, "data_type": "u16"}}],
                "sparkplug": {{"group_id": "plant", "edge_node_id": "line1",
                               "birth_death_seq": {seq}}}"#
        ))
    };
    assert_eq!(
        taken(&with_seq(255))
            .sparkplug
            .map(|node| node.birth_death_seq),
        Some(255)
    );
    assert_eq!(
        refused(&with_seq(256)),
        Some("sparkplug.birth_death_seq".into())
    );
}
