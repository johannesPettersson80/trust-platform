//! The settings of the connections that the `Add` window's forms do not have.

use super::{group, more, row, Choice, Group, Row, ON};

pub(super) const GROUPS: &[Group] = &[
    // Every driver of the runtime has these.
    group(
        DRIVER,
        "",
        &[
            row(
                "enabled",
                "On",
                "Off keeps the settings, and the runtime leaves the device alone.",
            ),
            more("name", "Kind of device", KIND).choices(KINDS),
            more("driver", "Kind of device", KIND).choices(KINDS),
        ],
    ),
    group("modbus_tcp", "", MODBUS),
    group("mqtt", "", MQTT),
    group(
        "ethercat",
        "",
        &[
            row(
                "modules.*.model",
                "Model",
                "What is printed on it, such as EL1008.",
            ),
            row(
                "modules.*.slot",
                "Place",
                "Its place on the bus, counted from 0. Empty is its place in this list.",
            ),
            row(
                "modules.*.channels",
                "Channels",
                "How many inputs or outputs it has.",
            ),
            more(
                "mock_latency_ms",
                "Practice delay",
                "How long the bus without hardware takes to answer.",
            )
            .when("adapter", PRACTICE),
            more(
                "mock_fail_read",
                "Practice read failure",
                "Every read of the bus without hardware fails, to see what happens.",
            )
            .when("adapter", PRACTICE),
            more(
                "mock_fail_write",
                "Practice write failure",
                "Every write to the bus without hardware fails, to see what happens.",
            )
            .when("adapter", PRACTICE),
        ],
    ),
    group(
        "gpio",
        "",
        &[
            more(
                "inputs.*.pin",
                "Pin, older name",
                "Counts only without the pin above.",
            ),
            more(
                "outputs.*.pin",
                "Pin, older name",
                "Counts only without the pin above.",
            ),
        ],
    ),
    group("ads", "", ADS),
    group("opcua_client", "", OPCUA),
    group(
        "s7",
        "",
        &[
            more(
                "local_tsap",
                "Own TSAP",
                "Only for a PLC that does not take the usual one.",
            ),
            more(
                "remote_tsap",
                "TSAP of the PLC",
                "Only for a PLC that does not take the one of its rack and slot.",
            ),
        ],
    ),
];

const KIND: &str = "Another kind has other settings. Adding a new device is easier.";
const KINDS: &[Choice] = &[
    ("modbus-tcp", "Modbus TCP", ""),
    ("ethercat", "EtherCAT", ""),
    ("can", "CAN", ""),
    ("mqtt", "MQTT broker", ""),
    ("gpio", "Pins", ""),
    ("analog", "Analog", ""),
    ("pwm", "PWM", ""),
    ("counter", "Counter", ""),
    ("simulated", "Simulated I/O", ""),
    ("loopback", "Loopback I/O", ""),
];

/// What `find` calls the settings that every driver has.
pub(super) const DRIVER: &str = "driver";

const PRACTICE: &[&str] = &["mock"];

/// The types by their names in the program.
const NUMBERS: &[Choice] = &[
    ("bool", "BOOL", "On or off."),
    ("i16", "INT", "A whole number of 16 bits with a sign."),
    ("u16", "UINT", "A whole number of 16 bits without a sign."),
    ("i32", "DINT", "A whole number of 32 bits with a sign."),
    ("u32", "UDINT", "A whole number of 32 bits without a sign."),
    ("f32", "REAL", "A number with decimals."),
];
/// What one value of a Modbus device is there.
const READS: &[Choice] = &[
    ("read_holding_registers", "Holding register", "Function 03."),
    ("read_input_registers", "Input register", "Function 04."),
    ("read_coils", "Coil", "Function 01. It is on or off."),
    (
        "read_discrete_inputs",
        "Discrete input",
        "Function 02. It is on or off.",
    ),
];
const WRITES: &[Choice] = &[
    (
        "write_multiple_registers",
        "Holding register",
        "Function 16.",
    ),
    (
        "write_multiple_coils",
        "Coil",
        "Function 15. It is on or off.",
    ),
    (
        "write_single_register",
        "Holding register, one at a time",
        "Function 06, for a device that does not know function 16.",
    ),
    (
        "write_single_coil",
        "Coil, one at a time",
        "Function 05, for a device that does not know function 15.",
    ),
];
/// The same for a device whose file names no values.
const READS_ALL: &[Choice] = &[
    (
        "read_holding_registers",
        "Holding registers",
        "Function 03.",
    ),
    ("read_input_registers", "Input registers", "Function 04."),
    ("read_coils", "Coils", "Function 01. They are on or off."),
    (
        "read_discrete_inputs",
        "Discrete inputs",
        "Function 02. They are on or off.",
    ),
];
const WRITES_ALL: &[Choice] = &[
    (
        "write_multiple_registers",
        "Holding registers",
        "Function 16.",
    ),
    (
        "write_multiple_coils",
        "Coils",
        "Function 15. They are on or off.",
    ),
    (
        "write_single_register",
        "Holding register, one at a time",
        "Function 06, for a device that does not know function 16.",
    ),
    (
        "write_single_coil",
        "Coil, one at a time",
        "Function 05, for a device that does not know function 15.",
    ),
];
const IN_REGISTERS: &[&str] = &["read_holding_registers", "read_input_registers"];
const TO_REGISTERS: &[&str] = &["write_multiple_registers", "write_single_register"];
const NAME: &str = "What the program calls it. Without one the program uses its place.";
const REGISTER: &str =
    "From the register table of the device, counted from 0. Where the table begins with 40001, type 0 for 40001.";
const TYPE: &str =
    "As the table says it: INT is a whole number of 16 bits with a sign, UINT one without.";
const FREE_IN: &str = "Its first byte: 4 is %IW4. Empty means that truST finds a free one.";
const FREE_OUT: &str = "Its first byte: 4 is %QW4. Empty means that truST finds a free one.";
const ORDER: &[Choice] = &[
    ("big", "High part first", "The usual one."),
    ("little", "Low part first", ""),
];
const FACTOR: &str = "The device's value is multiplied by it, such as 0.1 for tenths.";
const ADDED: &str = "Added to the value after the factor.";
const BYTE_IN: &str = "Its first byte among the inputs: 2 is %IW2, a number takes 2 or 4 bytes.";
const BYTE_OUT: &str = "Its first byte among the outputs: 2 is %QW2, a number takes 2 or 4 bytes.";
const BIT: &str = "From 0 to 7, for a value that is on or off.";
const BITS: &[&str] = &["bool"];
const NUMERIC: &[&str] = &["u16", "i16", "u32", "i32", "f32"];
const WIDE: &[&str] = &["u32", "i32", "f32"];

const MODBUS: &[Row] = &[
    row(
        "input_points",
        "The program reads",
        "The values that the program gets from the device.",
    ),
    row("input_points.*.name", "Name", NAME),
    row(
        "input_points.*.function",
        "Kind",
        "Holding register is the usual one. A table that begins with 30001 lists input registers.",
    )
    .choices(READS),
    row("input_points.*.address", "Register", REGISTER),
    row("input_points.*.data_type", "Type", TYPE)
        .choices(NUMBERS)
        .when("function", IN_REGISTERS),
    row("input_points.*.scale", "Factor", FACTOR).when("data_type", NUMERIC),
    row("input_points.*.offset", "Added", ADDED).when("data_type", NUMERIC),
    more(
        "input_points.*.word_order",
        "Order of the registers",
        "For a number in two registers.",
    )
    .choices(ORDER)
    .when("data_type", WIDE),
    more(
        "input_points.*.byte_order",
        "Order in a register",
        "For a device that swaps the two bytes.",
    )
    .choices(ORDER)
    .when("data_type", NUMERIC),
    more("input_points.*.image_offset", "Place in the inputs", FREE_IN),
    more("input_points.*.image_bit", "Bit", BIT).when("data_type", BITS),
    row(
        "output_points",
        "The program writes",
        "The values that the program sets in the device.",
    ),
    row("output_points.*.name", "Name", NAME),
    row(
        "output_points.*.function",
        "Kind",
        "Holding register is the usual one. A coil is on or off.",
    )
    .choices(WRITES),
    row("output_points.*.address", "Register", REGISTER),
    row("output_points.*.data_type", "Type", TYPE)
        .choices(NUMBERS)
        .when("function", TO_REGISTERS),
    row("output_points.*.scale", "Factor", FACTOR).when("data_type", NUMERIC),
    row("output_points.*.offset", "Added", ADDED).when("data_type", NUMERIC),
    more(
        "output_points.*.word_order",
        "Order of the registers",
        "For a number in two registers.",
    )
    .choices(ORDER)
    .when("data_type", WIDE),
    more(
        "output_points.*.byte_order",
        "Order in a register",
        "For a device that swaps the two bytes.",
    )
    .choices(ORDER)
    .when("data_type", NUMERIC),
    more("output_points.*.image_offset", "Place in the outputs", FREE_OUT),
    more("output_points.*.image_bit", "Bit", BIT).when("data_type", BITS),
    more(
        "input_function",
        "Reads",
        "Where the inputs of the program come from when no value is named, and the kind of a value that names none.",
    )
    .choices(READS_ALL),
    more(
        "output_function",
        "Writes",
        "Where the outputs of the program go when no value is named, and the kind of a value that names none.",
    )
    .choices(WRITES_ALL),
];

const PAYLOAD: &[Choice] = &[
    ("text", "Text", "Such as 21.5."),
    ("json", "JSON", "Such as 21.5 or true."),
    ("binary_le", "Bytes, low part first", ""),
    ("binary_be", "Bytes, high part first", ""),
];

const MQTT: &[Row] = &[
    row(
        "input_points",
        "Inputs one by one",
        "Each topic that the program reads, with its own type, in place of one topic for all.",
    ),
    row(
        "input_points.*.topic",
        "Topic",
        "Such as line1/temperature.",
    ),
    row(
        "input_points.*.data_type",
        "Type",
        "What the message holds.",
    )
    .choices(NUMBERS),
    row(
        "input_points.*.payload_format",
        "Message is",
        "How the value is written.",
    )
    .choices(PAYLOAD),
    row("input_points.*.image_offset", "Byte", BYTE_IN),
    row("input_points.*.image_bit", "Bit", BIT).when("data_type", BITS),
    row("input_points.*.scale", "Factor", FACTOR).when("data_type", NUMERIC),
    row("input_points.*.offset", "Added", ADDED).when("data_type", NUMERIC),
    row(
        "output_points",
        "Outputs one by one",
        "Each value that the program sends, with its own topic and type.",
    ),
    row("output_points.*.topic", "Topic", "Such as line1/speed."),
    row(
        "output_points.*.data_type",
        "Type",
        "What the message holds.",
    )
    .choices(NUMBERS),
    row(
        "output_points.*.payload_format",
        "Message is",
        "How the value is written.",
    )
    .choices(PAYLOAD),
    row("output_points.*.image_offset", "Byte", BYTE_OUT),
    row("output_points.*.image_bit", "Bit", BIT).when("data_type", BITS),
    row("output_points.*.scale", "Factor", FACTOR).when("data_type", NUMERIC),
    row("output_points.*.offset", "Added", ADDED).when("data_type", NUMERIC),
    more(
        "output_points.*.metric_name",
        "Name in Sparkplug",
        "Empty is the topic.",
    ),
    more(
        "mappings",
        "Variables",
        "Each one links a variable of the program to a topic by its name.",
    ),
    row(
        "mappings.*.tag",
        "Variable",
        "Its full name, such as MainInstance.Green.",
    ),
    row("mappings.*.topic", "Topic", "Such as line1/green."),
    row("mappings.*.direction", "Direction", WAY).choices(&[
        ("read", "From the broker", ""),
        ("write", "To the broker", ""),
    ]),
    more(
        "sparkplug",
        "Sparkplug B",
        "For a plant whose systems read MQTT in this form.",
    ),
    row(
        "sparkplug.enabled",
        "On",
        "Sends the outputs as values of a Sparkplug node.",
    ),
    row(
        "sparkplug.group_id",
        "Group",
        "The group of the node, such as Plant1.",
    )
    .when("enabled", ON),
    row(
        "sparkplug.edge_node_id",
        "Node",
        "What this runtime is called in the group.",
    )
    .when("enabled", ON),
    more(
        "sparkplug.birth_death_seq",
        "First number",
        "Counts the connections from here on, from 0 to 255.",
    )
    .when("enabled", ON),
    more("sparkplug.namespace", "Namespace", "There is one so far.")
        .choices(&[("spBv1.0", "Sparkplug B", "")])
        .when("enabled", ON),
    more("sparkplug.spec_version", "Version", "There is one so far.")
        .choices(&[("3.0.0", "3.0.0", "")])
        .when("enabled", ON),
];

const ADS: &[Row] = &[
    row("name", "Name", "What you call this PLC."),
    row(
        "host",
        "Address",
        "The IP address or the name of the TwinCAT PLC.",
    ),
    row(
        "target_net_id",
        "AMS Net ID",
        "Six numbers that TwinCAT shows for the PLC, such as 5.23.91.12.1.1.",
    ),
    row(
        "insecure_transport",
        "Without encryption",
        "ADS sends everything readable. truST connects only when you accept that.",
    ),
    row(
        "points",
        "Variables",
        "Each one links a variable of your program to one of the PLC.",
    ),
    row(
        "points.*.var",
        "Variable",
        "The global variable of your program.",
    ),
    row(
        "points.*.symbol",
        "Variable in the PLC",
        "Such as MAIN.Temperature or GVL.Setpoint.",
    ),
    row(
        "points.*.type",
        "Type",
        "Such as BOOL, INT, REAL or STRING(80).",
    ),
    row("points.*.access", "Direction", WAY).choices(WAYS),
    more("points.*.mode", "New values", "How they come from the PLC.").choices(&[
        ("poll", "truST asks for them", ""),
        ("notify", "The PLC sends them", ""),
    ]),
    more(
        "points.*.notification_mode",
        "The PLC sends",
        "When it sends the value.",
    )
    .choices(&[
        ("on_change", "When the value changes", ""),
        ("cyclic", "Again and again", ""),
    ])
    .when("mode", &["notify"]),
    more(
        "points.*.dimensions",
        "Array",
        "The first and the last index of each dimension. Empty is a single value.",
    ),
    row(
        "points.*.dimensions.*.lower",
        "First index",
        "Such as 1 in ARRAY 1 to 8.",
    ),
    row(
        "points.*.dimensions.*.upper",
        "Last index",
        "Such as 8 in ARRAY 1 to 8.",
    ),
    more(
        "points.*.string_len",
        "Length of the text",
        "The most characters of a STRING that has no length in its type.",
    ),
    more(
        "points.*.allow_retain_read",
        "Allow a RETAIN variable",
        "Its value is an old one after a power cut, until the first reading.",
    ),
    more(
        "points.*.index_group",
        "Index group",
        "For a value without a name in the PLC.",
    ),
    more(
        "points.*.index_offset",
        "Index offset",
        "For a value without a name in the PLC.",
    ),
    more(
        "points.*.size",
        "Size",
        "How long it is, for a value without a name in the PLC.",
    ),
    more(
        "ams_port",
        "ADS port",
        "851 is the first PLC program, 852 the second, 501 the motion control.",
    ),
    more(
        "local_net_id",
        "Own AMS Net ID",
        "How the PLC knows this runtime: the one in the route on the PLC.",
    ),
    more("transport", "Transport", "How ADS travels.").choices(&[
        ("plain", "ADS over TCP", ""),
        ("secure", "Secure ADS", "It does not connect yet."),
    ]),
    more(
        "auto_add_route",
        "Add the route by itself",
        "It does nothing yet. Choose variables can create the route.",
    ),
];

const WAYS: &[Choice] = &[
    ("read", "From the PLC", ""),
    ("write", "To the PLC", ""),
    ("read_write", "Both ways", ""),
];
const WAY: &str = "Whether the program gets the value or sets it.";

const OPCUA: &[Row] = &[
    row("name", "Name", "What you call this server."),
    row(
        "endpoint_url",
        "Address",
        "opc.tcp:// with the address and port of the server.",
    ),
    row("auth", "Login", "How truST logs in to the server.").choices(&[
        ("anonymous", "Without a login", ""),
        ("username", "With a user name", ""),
    ]),
    row("username", "User name", "A user of the server.").when("auth", LOGIN),
    row(
        "password",
        "Password",
        "The file keeps it as plain text, so keep it out of a public repository.",
    )
    .when("auth", LOGIN),
    row(
        "security_policy",
        "Encryption",
        "It must be one that the server offers.",
    )
    .choices(&[
        ("none", "None", "Everything is readable on the network."),
        ("basic256sha256", "Basic256Sha256", ""),
        ("aes128sha256rsaoaep", "Aes128-Sha256-RsaOaep", ""),
    ]),
    row(
        "security_mode",
        "Messages are",
        "Signed ones cannot be changed on their way, encrypted ones cannot be read.",
    )
    .choices(&[
        ("none", "Not protected", ""),
        ("sign", "Signed", ""),
        ("sign_and_encrypt", "Signed and encrypted", ""),
    ]),
    row(
        "points",
        "Variables",
        "Each one links a variable of your program to one of the server.",
    ),
    row(
        "points.*.var",
        "Variable",
        "The global variable of your program.",
    ),
    row(
        "points.*.node_id",
        "Variable in the server",
        "Its node ID, such as ns=2;s=Line1.Temperature.",
    ),
    row(
        "points.*.type",
        "Type",
        "The type of the variable in the server.",
    )
    .choices(&[
        ("bool", "BOOL", ""),
        ("sint", "SINT", ""),
        ("int", "INT", ""),
        ("dint", "DINT", ""),
        ("lint", "LINT", ""),
        ("usint", "USINT", ""),
        ("uint", "UINT", ""),
        ("udint", "UDINT", ""),
        ("ulint", "ULINT", ""),
        ("real", "REAL", ""),
        ("lreal", "LREAL", ""),
        ("string", "STRING", ""),
    ]),
    row("points.*.access", "Direction", WAY).choices(&[
        ("read", "From the server", ""),
        ("read_write", "Both ways", ""),
    ]),
    more(
        "points.*.writable",
        "Both ways, older form",
        "Use Direction instead.",
    ),
    more(
        "timeout_ms",
        "Too old after",
        "Values count as old when the server says nothing for this long.",
    ),
    more(
        "trust_server_certificate",
        "Trust any certificate",
        "For a test only: truST then does not check who the server is.",
    ),
];

const LOGIN: &[&str] = &["username"];
