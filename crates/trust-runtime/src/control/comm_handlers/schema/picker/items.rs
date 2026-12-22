//! The items of the lists of the forms, as the runtime's configuration parser reads them, so that
//! adding an item gives one that the parser accepts once it is filled in.

use serde::Serialize;

use crate::enip::POINT_TYPES;

/// A property of the items of a list of objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(in super::super) struct ItemField {
    /// Its key in an item.
    pub(super) id: &'static str,
    /// Its label.
    label: &'static str,
    /// `string`, `number`, `boolean` or `enum`.
    #[serde(rename = "type")]
    field_type: &'static str,
    /// Whether an item needs it.
    required: bool,
    /// The choices of an `enum`.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    options: &'static [&'static str],
    /// What it takes, for one that only the user can fill.
    #[serde(skip_serializing_if = "str::is_empty")]
    example: &'static str,
    /// What a new item holds, as text.
    #[serde(skip)]
    pub(super) start: &'static str,
}

impl ItemField {
    const fn new(id: &'static str, label: &'static str, field_type: &'static str) -> Self {
        Self {
            id,
            label,
            field_type,
            required: true,
            options: &[],
            example: "",
            start: "",
        }
    }

    /// One that an item can go without.
    const fn optional(mut self) -> Self {
        self.required = false;
        self
    }

    /// One with an example of what it takes.
    const fn like(mut self, example: &'static str) -> Self {
        self.example = example;
        self
    }

    /// One that a new item holds already.
    const fn starting(mut self, start: &'static str) -> Self {
        self.start = start;
        self
    }
}

const fn text(id: &'static str, label: &'static str) -> ItemField {
    ItemField::new(id, label, "string")
}

const fn number(id: &'static str, label: &'static str) -> ItemField {
    ItemField::new(id, label, "number")
}

const fn choice(
    id: &'static str,
    label: &'static str,
    options: &'static [&'static str],
) -> ItemField {
    let mut field = ItemField::new(id, label, "enum");
    field.options = options;
    field
}

/// Properties of which an item sets exactly one; a new item holds the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(in super::super) struct OneOf {
    /// The properties.
    fields: &'static [&'static str],
    /// The protocol's boolean field that, while on, lets an item set none of them.
    #[serde(skip_serializing_if = "Option::is_none")]
    unless: Option<&'static str>,
}

/// How the items of a list are described: the type of a list of numbers, or the properties of a
/// list of objects with their groups.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct ItemDescription {
    pub(super) item_type: Option<&'static str>,
    pub(super) fields: &'static [ItemField],
    pub(super) one_of: &'static [OneOf],
}

impl ItemDescription {
    /// Whether a new item holds the property `id`: every property but the later ones of a group.
    pub(super) fn starts_with(&self, id: &str) -> bool {
        !self
            .one_of
            .iter()
            .any(|group| group.fields.iter().skip(1).any(|field| *field == id))
    }
}

/// `[[runtime.ads_server.clients]]`: `AdsServerClientSection` (`config/parser.rs`) requires
/// `ams_net_id`; `parse_ads_server_client_source`
/// (`config/parser/validation/runtime/ads_server.rs`) requires one of `source_ip` and
/// `source_cidr`, refuses both, and accepts neither only with `allow_unpinned_clients`.
const ADS_CLIENTS: [ItemField; 3] = [
    text("ams_net_id", "AMS Net ID").like("192.168.0.20.1.1"),
    text("source_ip", "IP address")
        .optional()
        .like("192.168.0.20"),
    text("source_cidr", "Network")
        .optional()
        .like("192.168.0.0/24"),
];
const ADS_CLIENT_ONE_OF: [OneOf; 1] = [OneOf {
    fields: &["source_ip", "source_cidr"],
    unless: Some("allow_unpinned_clients"),
}];

/// `runtime.cloud.wan.allow_write`: `RuntimeCloudWanAllowRuleSection` (`config/parser.rs`)
/// requires `action` and `target`, and `parse_runtime_cloud_section`
/// (`config/parser/validation/runtime/transport.rs`) refuses an empty one.
const WAN_RULES: [ItemField; 2] = [text("action", "Action"), text("target", "Target")];

/// The transports that `RuntimeCloudPreferredTransport::parse` (`config/contracts.rs`) accepts.
pub(in super::super) const LINK_TRANSPORTS: [&str; 8] = [
    "realtime",
    "zenoh",
    "mesh",
    "mqtt",
    "modbus-tcp",
    "opcua",
    "discovery",
    "web",
];

/// `runtime.cloud.links.transports`: `RuntimeCloudLinkPreferenceRuleSection`
/// (`config/parser.rs`) requires all three, `parse_runtime_cloud_section` refuses an empty
/// source or target, and the transport is one of `LINK_TRANSPORTS`.
const LINKS: [ItemField; 3] = [
    text("source", "Source"),
    text("target", "Target"),
    choice("transport", "Transport", &LINK_TRANSPORTS),
];

/// The name that a point gives a value in the program.
const VARIABLE: ItemField = text("var", "Variable").like("Boiler_Temperature");

/// The types of `trust_s7::point::PointType`; a text has the length that the PLC declares, which is
/// 254 where it declares none.
pub(super) const S7_TYPES: [&str; 18] = [
    "BOOL",
    "INT",
    "DINT",
    "REAL",
    "BYTE",
    "WORD",
    "DWORD",
    "SINT",
    "USINT",
    "UINT",
    "UDINT",
    "LINT",
    "ULINT",
    "LREAL",
    "LWORD",
    "CHAR",
    "TIME",
    "STRING[254]",
];

/// `[[connections.points]]` of `s7.toml` (specification 51 §4 item 2).
const S7_POINTS: [ItemField; 4] = [
    VARIABLE,
    text("address", "Address in the PLC").like("DB1.DBD4"),
    choice("type", "Type", &S7_TYPES),
    choice("access", "Access", &["read", "write"]).starting("read"),
];

/// `[[connections.points]]` of `enip.toml` (specification 50 §5 item 2).
const ENIP_POINTS: [ItemField; 4] = [
    VARIABLE,
    text("tag", "Tag in the controller").like("Boiler.Temperature"),
    choice("type", "Type", &POINT_TYPES),
    choice("access", "Access", &["read", "write", "read_write"]).starting("read"),
];

/// The entries of the `analog`, `pwm`, `counter` and `can` drivers (specification 11 §6.5).
const ANALOG_INPUTS: [ItemField; 2] = [
    text("address", "Input").like("%IW0"),
    text("line", "Line").like("iio:device0/in_voltage1"),
];
const ANALOG_OUTPUTS: [ItemField; 3] = [
    text("address", "Output").like("%QW0"),
    text("line", "Line").like("iio:device0/out_voltage0"),
    number("initial", "Before the program runs (mV)")
        .optional()
        .like("0"),
];
const PWM_OUTPUTS: [ItemField; 4] = [
    text("address", "Output").like("%QW0"),
    text("line", "Line").like("pwmchip0/pwm1"),
    number("frequency_hz", "Frequency (Hz)").starting("1000"),
    number("initial", "Before the program runs (0 to 10000)")
        .optional()
        .like("0"),
];
const COUNTER_INPUTS: [ItemField; 5] = [
    text("address", "Input").like("%ID0"),
    text("line", "Line").like("counter0/count0"),
    choice("mode", "Counts", &["pulse", "quadrature"]).starting("pulse"),
    choice("edge", "Pulse edge", &["rising", "falling", "both"]).optional(),
    text("line_b", "Second line of an encoder on a chip")
        .optional()
        .like("GPIO7"),
];
const CAN_ID: ItemField = number("id", "Message ID").like("0x181");
const CAN_LENGTH: ItemField = number("length", "Bytes").starting("8");
const CAN_EXTENDED: ItemField = ItemField::new("extended", "29-bit ID", "boolean").optional();
const CAN_RECEIVE: [ItemField; 5] = [
    CAN_ID,
    text("address", "First input").like("%IB16"),
    CAN_LENGTH,
    number("timeout_ms", "Expected within (ms)")
        .optional()
        .like("100"),
    CAN_EXTENDED,
];
const CAN_TRANSMIT: [ItemField; 5] = [
    CAN_ID,
    text("address", "First output").like("%QB16"),
    CAN_LENGTH,
    number("period_ms", "Sent every (ms)").starting("100"),
    CAN_EXTENDED,
];

/// The items of the list `field` of `protocol`, as the runtime's configuration parser reads
/// them. `runtime.realtime.cpu_affinity` is `Option<Vec<usize>>` in `RealtimeSection`
/// (`config/parser.rs`).
pub(super) fn item_description(protocol: &str, field: &str) -> ItemDescription {
    let fields: &'static [ItemField] = match (protocol, field) {
        ("realtime_t0", "cpu_affinity") => {
            return ItemDescription {
                item_type: Some("unsigned"),
                ..ItemDescription::default()
            }
        }
        ("ads_server", "clients") => {
            return ItemDescription {
                item_type: None,
                fields: &ADS_CLIENTS,
                one_of: &ADS_CLIENT_ONE_OF,
            }
        }
        ("runtime_cloud", "wan_allow_write") => &WAN_RULES,
        ("runtime_cloud", "link_transports") => &LINKS,
        ("s7", "points") => &S7_POINTS,
        ("enip", "points") => &ENIP_POINTS,
        ("analog", "inputs") => &ANALOG_INPUTS,
        ("analog", "outputs") => &ANALOG_OUTPUTS,
        ("pwm", "outputs") => &PWM_OUTPUTS,
        ("counter", "inputs") => &COUNTER_INPUTS,
        ("can", "receive") => &CAN_RECEIVE,
        ("can", "transmit") => &CAN_TRANSMIT,
        _ => &[],
    };
    ItemDescription {
        fields,
        ..ItemDescription::default()
    }
}
