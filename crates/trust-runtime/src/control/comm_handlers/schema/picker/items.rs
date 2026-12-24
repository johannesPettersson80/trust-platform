//! The items of the lists of the forms, as the runtime's configuration parser reads them, so that
//! adding an item gives one that the parser accepts once it is filled in.

use serde::{Serialize, Serializer};

use crate::enip::POINT_TYPES;

/// The values of a choice, each with its name.
type Labels = &'static [(&'static str, &'static str)];

fn named<S: Serializer>(labels: &Labels, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_map(labels.iter().copied())
}

/// A property of the items of a list of objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(in super::super) struct ItemField {
    /// Its key in an item.
    pub(super) id: &'static str,
    /// Its label.
    label: &'static str,
    /// What it does, in one sentence.
    #[serde(skip_serializing_if = "str::is_empty")]
    help: &'static str,
    /// `string`, `number`, `boolean`, `enum` or `number_or_text`.
    #[serde(rename = "type")]
    field_type: &'static str,
    /// Whether an item needs it.
    required: bool,
    /// The choices of an `enum`.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    options: &'static [&'static str],
    /// The names of the choices that do not read as their values.
    #[serde(
        rename = "option_labels",
        skip_serializing_if = "<[_]>::is_empty",
        serialize_with = "named"
    )]
    labels: Labels,
    /// What it takes, for one that only the user can fill.
    #[serde(skip_serializing_if = "str::is_empty")]
    example: &'static str,
    /// The choice of the same item that it depends on.
    #[serde(skip_serializing_if = "Option::is_none")]
    visible_when: Option<ItemRule>,
    /// What a new item holds, as text.
    #[serde(skip)]
    pub(super) start: &'static str,
}

/// A property that an item has only while its property `field` has one of the values `equals`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
struct ItemRule {
    field: &'static str,
    equals: &'static [&'static str],
}

impl ItemField {
    const fn new(id: &'static str, label: &'static str, field_type: &'static str) -> Self {
        Self {
            id,
            label,
            help: "",
            field_type,
            required: true,
            options: &[],
            labels: &[],
            example: "",
            visible_when: None,
            start: "",
        }
    }

    /// One that an item can go without.
    const fn optional(mut self) -> Self {
        self.required = false;
        self
    }

    /// One with what it does.
    const fn about(mut self, help: &'static str) -> Self {
        self.help = help;
        self
    }

    /// A choice with the names of its values.
    const fn named(mut self, labels: Labels) -> Self {
        self.labels = labels;
        self
    }

    /// One with an example of what it takes.
    const fn like(mut self, example: &'static str) -> Self {
        self.example = example;
        self
    }

    /// One that an item has only while its property `field` is one of `equals`.
    const fn when(mut self, field: &'static str, equals: &'static [&'static str]) -> Self {
        self.visible_when = Some(ItemRule { field, equals });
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

/// The line of a pin, which has a number on a computer and a name on a chip.
const fn pin(id: &'static str, label: &'static str) -> ItemField {
    ItemField::new(id, label, "number_or_text")
}

const fn flag(id: &'static str, label: &'static str) -> ItemField {
    ItemField::new(id, label, "boolean")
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
    text("ams_net_id", "AMS Net ID")
        .like("192.168.0.20.1.1")
        .about("Six numbers that TwinCAT shows for the PLC, such as 192.168.0.20.1.1."),
    text("source_ip", "IP address")
        .optional()
        .like("192.168.0.20")
        .about("The address that this PLC must come from."),
    text("source_cidr", "Network")
        .optional()
        .like("192.168.0.0/24")
        .about("The network that this PLC must come from, such as 192.168.0.0/24."),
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
const VARIABLE: ItemField = text("var", "Variable")
    .like("Boiler_Temperature")
    .about("The global variable of your program.");

/// Which way a value goes.
const WAYS: Labels = &[
    ("read", "From the PLC"),
    ("write", "To the PLC"),
    ("read_write", "Both ways"),
];
const WAY: &str = "Whether the program gets the value or sets it.";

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
    text("address", "Address in the PLC")
        .like("DB1.DBD4")
        .about("Such as DB1.DBD4, DB1.DBX0.0, M10.0 or IW64."),
    choice("type", "Type", &S7_TYPES).about("How the PLC declares it."),
    choice("access", "Direction", &["read", "write"])
        .starting("read")
        .named(WAYS)
        .about(WAY),
];

/// `[[connections.points]]` of `enip.toml` (specification 50 §5 item 2).
const ENIP_POINTS: [ItemField; 4] = [
    VARIABLE,
    text("tag", "Tag in the controller")
        .like("Boiler.Temperature")
        .about("Such as Boiler.Temperature or Program:Main.Speed."),
    choice("type", "Type", &POINT_TYPES).about("How the controller declares it."),
    choice("access", "Direction", &["read", "write", "read_write"])
        .starting("read")
        .named(WAYS)
        .about(WAY),
];

/// The entries of `modules` of the `ethercat` driver, whose place is their order (`MODULE_KEYS` of
/// `io/ethercat/config.rs`).
const TERMINALS: [ItemField; 2] = [
    text("model", "Terminal")
        .like("EL1008")
        .about("As printed on it: EK1100, EL1... for inputs or EL2... for outputs."),
    number("channels", "Channels")
        .optional()
        .starting("8")
        .about("How many inputs or outputs it has. Empty for the coupler."),
];

/// What a Modbus device calls its values, and how it writes them (specification 25 §5.14, "The values of
/// a Modbus device").
const VALUE: ItemField = text("name", "Name")
    .like("Level")
    .about("What the program calls it.");
const REGISTER: ItemField = number("address", "Register").like("0").about(
    "From the register table of the device, counted from 0. Where the table begins with 40001, \
         type 0 for 40001.",
);
/// The types of `PointType::parse` for a value in registers; one in coils is a `BOOL`.
const VALUE_TYPES: [&str; 5] = ["i16", "u16", "i32", "u32", "f32"];
const VALUE_TYPE: ItemField = choice("data_type", "Type", &VALUE_TYPES)
    .starting("i16")
    .named(&[
        ("i16", "INT"),
        ("u16", "UINT"),
        ("i32", "DINT"),
        ("u32", "UDINT"),
        ("f32", "REAL"),
    ])
    .about("As the table says it: INT is a whole number of 16 bits with a sign, UINT one without.");
const MODBUS_INPUTS: [ItemField; 4] = [
    VALUE,
    choice(
        "function",
        "Kind",
        &[
            "read_holding_registers",
            "read_input_registers",
            "read_coils",
            "read_discrete_inputs",
        ],
    )
    .starting("read_holding_registers")
    .named(&[
        ("read_holding_registers", "Holding register"),
        ("read_input_registers", "Input register"),
        ("read_coils", "Coil"),
        ("read_discrete_inputs", "Discrete input"),
    ])
    .about(
        "Holding register is the usual one. A table that begins with 30001 lists input registers.",
    ),
    REGISTER,
    VALUE_TYPE.when(
        "function",
        &["read_holding_registers", "read_input_registers"],
    ),
];
const MODBUS_OUTPUTS: [ItemField; 4] = [
    VALUE,
    choice(
        "function",
        "Kind",
        &["write_multiple_registers", "write_multiple_coils"],
    )
    .starting("write_multiple_registers")
    .named(&[
        ("write_multiple_registers", "Holding register"),
        ("write_multiple_coils", "Coil"),
    ])
    .about("Holding register is the usual one. A coil is on or off."),
    REGISTER,
    VALUE_TYPE.when("function", &["write_multiple_registers"]),
];

/// The entries of the `gpio` driver: `INPUT_KEYS` and `OUTPUT_KEYS` of `io/gpio/config.rs`, without
/// `pin`, the older word for `line`.
const PIN: &str = "Its number: 17 is GPIO17 on a Raspberry Pi. On a chip its name, such as GPIO18.";
const GPIO_INPUTS: [ItemField; 4] = [
    text("address", "Input")
        .like("%IX0.0")
        .about("The input of your program that the pin sets, such as %IX0.0."),
    pin("line", "Pin").like("17").about(PIN),
    number("debounce_ms", "Ignores bouncing for (ms)")
        .optional()
        .like("20")
        .about("A switch bounces when it closes. 20 ms is enough for most of them."),
    flag("invert", "Inverted")
        .optional()
        .about("The input is on while the pin has no voltage."),
];
const GPIO_OUTPUTS: [ItemField; 4] = [
    text("address", "Output")
        .like("%QX0.0")
        .about("The output of your program that switches the pin, such as %QX0.0."),
    pin("line", "Pin").like("27").about(PIN),
    flag("initial", "On before the program runs")
        .optional()
        .about("From the start until the first cycle is over."),
    flag("invert", "Inverted")
        .optional()
        .about("The pin has voltage while the output is off."),
];

/// The entries of the `analog`, `pwm`, `counter` and `can` drivers (specification 11 §6.5).
const ANALOG_INPUTS: [ItemField; 2] = [
    text("address", "Input")
        .like("%IW0")
        .about("The input of your program that gets the millivolts, such as %IW0."),
    text("line", "Line")
        .like("iio:device0/in_voltage1")
        .about("On a computer such as iio:device0/in_voltage1, on a chip such as GPIO2."),
];
const ANALOG_OUTPUTS: [ItemField; 3] = [
    text("address", "Output")
        .like("%QW0")
        .about("The output of your program that sets the millivolts, such as %QW0."),
    text("line", "Line")
        .like("iio:device0/out_voltage0")
        .about("On a computer such as iio:device0/out_voltage0, on a chip such as GPIO25."),
    number("initial", "Before the program runs (mV)")
        .optional()
        .like("0")
        .about("The millivolts from the start until the first cycle is over."),
];
const PWM_OUTPUTS: [ItemField; 4] = [
    text("address", "Output")
        .like("%QW0")
        .about("The output that says how long it is on: 5000 is half, 10000 is always."),
    text("line", "Line")
        .like("pwmchip0/pwm1")
        .about("On a computer such as pwmchip0/pwm1, on a chip such as GPIO4."),
    number("frequency_hz", "Frequency (Hz)")
        .starting("1000")
        .about("How often it switches in a second."),
    number("initial", "Before the program runs (0 to 10000)")
        .optional()
        .like("0")
        .about("From the start until the first cycle is over: 0 is off, 10000 is always on."),
];
const COUNTER_INPUTS: [ItemField; 5] = [
    text("address", "Input")
        .like("%ID0")
        .about("The input of your program that gets the count, such as %ID0."),
    text("line", "Line")
        .like("counter0/count0")
        .about("On a computer such as counter0/count0, on a chip such as GPIO5."),
    choice("mode", "Counts", &["pulse", "quadrature"])
        .starting("pulse")
        .named(&[
            ("pulse", "Pulses"),
            ("quadrature", "The steps of an encoder"),
        ])
        .about("An encoder also counts back when it turns the other way."),
    choice("edge", "A pulse counts", &["rising", "falling", "both"])
        .optional()
        .named(&[
            ("rising", "When it begins"),
            ("falling", "When it ends"),
            ("both", "At both, so twice"),
        ])
        .when("mode", &["pulse"])
        .about("Empty is when it begins."),
    text("line_b", "Second line of the encoder")
        .optional()
        .like("GPIO7")
        .when("mode", &["quadrature"])
        .about("On a chip only: the pin of its second signal."),
];
const CAN_ID: ItemField = number("id", "Message ID")
    .like("0x181")
    .about("The number of the message on the bus, such as 0x181.");
const CAN_LENGTH: ItemField = number("length", "Bytes")
    .starting("8")
    .about("How many bytes of data it has, from 0 to 8.");
const CAN_EXTENDED: ItemField = flag("extended", "Long ID")
    .optional()
    .about("The ID has 29 bits, as J1939 uses it, and not 11.");
const CAN_RECEIVE: [ItemField; 5] = [
    CAN_ID,
    text("address", "First input")
        .like("%IB16")
        .about("The first of the bytes that get the data, such as %IB16."),
    CAN_LENGTH,
    number("timeout_ms", "Expected within (ms)")
        .optional()
        .like("100")
        .about("The bus counts as failed when it does not come for this long. Empty never."),
    CAN_EXTENDED,
];
const CAN_TRANSMIT: [ItemField; 5] = [
    CAN_ID,
    text("address", "First output")
        .like("%QB16")
        .about("The first of the bytes that are sent, such as %QB16."),
    CAN_LENGTH,
    number("period_ms", "Sent every (ms)")
        .starting("100")
        .about("How often the message goes out."),
    CAN_EXTENDED,
];

/// `runtime.mesh.subscribe` and `runtime.mesh.plugin_versions`: `IndexMap<String, String>` in
/// `MeshSection` (`config/parser.rs`), each entry its name and its text.
const MESH_TAKES: [ItemField; 2] = [
    text("from", "Their variable")
        .like("PlcB:P1.LampOut")
        .about("The name of their runtime, a colon, and the variable there."),
    text("to", "Variable here")
        .like("P1.RemoteLamp")
        .about("The variable of this program that gets its value."),
];
const MESH_PLUGINS: [ItemField; 2] = [
    text("plugin", "Plugin")
        .like("storage_manager")
        .about("Its name, as Zenoh calls it."),
    text("version", "Version")
        .like("1.7.2")
        .about("The version that you deploy."),
];

/// The items of the list `field` of `protocol`, as the runtime's configuration parser reads
/// them. Those of a table of names and texts are its entries: first the name, then the text. `runtime.realtime.cpu_affinity` is `Option<Vec<usize>>` in `RealtimeSection`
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
        ("ethercat", "modules") => &TERMINALS,
        ("modbus_tcp", "input_points") => &MODBUS_INPUTS,
        ("modbus_tcp", "output_points") => &MODBUS_OUTPUTS,
        ("s7", "points") => &S7_POINTS,
        ("enip", "points") => &ENIP_POINTS,
        ("gpio", "inputs") => &GPIO_INPUTS,
        ("gpio", "outputs") => &GPIO_OUTPUTS,
        ("analog", "inputs") => &ANALOG_INPUTS,
        ("analog", "outputs") => &ANALOG_OUTPUTS,
        ("pwm", "outputs") => &PWM_OUTPUTS,
        ("counter", "inputs") => &COUNTER_INPUTS,
        ("can", "receive") => &CAN_RECEIVE,
        ("can", "transmit") => &CAN_TRANSMIT,
        ("mesh", "subscribe") => &MESH_TAKES,
        ("mesh", "plugin_versions") => &MESH_PLUGINS,
        _ => &[],
    };
    ItemDescription {
        fields,
        ..ItemDescription::default()
    }
}
