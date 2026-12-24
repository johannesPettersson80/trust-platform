//! The words of a setting (specification 25 §5.9). A configuration key is written for a file; what
//! the user reads is made from it here, with its unit beside the value: `keep_alive_s` is `Keep
//! alive` in `s`. The key itself stays searchable.

pub mod settings;

/// What a key's ending says about the unit of its value, the longest ending first.
const UNITS: [(&str, &str); 25] = [
    ("_rad_per_s", "rad/s"),
    ("_per_radian", "/rad"),
    ("_per_s", "/s"),
    ("_milliseconds", "ms"),
    ("_seconds", "s"),
    ("_minutes", "min"),
    ("_hours", "h"),
    ("_days", "days"),
    ("_bytes", "bytes"),
    ("_percent", "%"),
    ("_pixels", "px"),
    ("_kbps", "kbit/s"),
    ("_mbps", "Mbit/s"),
    ("_baud", "Bd"),
    ("_rad", "rad"),
    ("_khz", "kHz"),
    ("_mhz", "MHz"),
    ("_hz", "Hz"),
    ("_kb", "kB"),
    ("_mb", "MB"),
    ("_ms", "ms"),
    ("_us", "µs"),
    ("_ns", "ns"),
    ("_px", "px"),
    ("_s", "s"),
];

/// Words that are not written as they are spelled in a key.
const SPELLED: [(&str, &str); 60] = [
    ("ads", "ADS"),
    ("alpn", "ALPN"),
    ("ams", "AMS"),
    ("api", "API"),
    ("ca", "CA"),
    ("can", "CAN"),
    ("cidr", "CIDR"),
    ("cpu", "CPU"),
    ("csv", "CSV"),
    ("db", "DB"),
    ("dns", "DNS"),
    ("enip", "EtherNet/IP"),
    ("ethercat", "EtherCAT"),
    ("fb", "FB"),
    ("gpio", "GPIO"),
    ("hmi", "HMI"),
    ("html", "HTML"),
    ("http", "HTTP"),
    ("https", "HTTPS"),
    ("id", "ID"),
    ("ids", "IDs"),
    ("iec", "IEC"),
    ("influxdb3", "InfluxDB 3"),
    ("io", "I/O"),
    ("ip", "IP"),
    ("ipv4", "IPv4"),
    ("ipv6", "IPv6"),
    ("json", "JSON"),
    ("lan", "LAN"),
    ("mac", "MAC"),
    ("mqtt", "MQTT"),
    ("mtls", "mTLS"),
    ("mysql", "MySQL"),
    ("opcua", "OPC UA"),
    ("openot", "OpenOT"),
    ("pdo", "PDO"),
    ("plc", "PLC"),
    ("postgresql", "PostgreSQL"),
    ("pwm", "PWM"),
    ("qos", "QoS"),
    ("rt", "RT"),
    ("rtu", "RTU"),
    ("s7", "S7"),
    ("sdo", "SDO"),
    ("sql", "SQL"),
    ("sqlite", "SQLite"),
    ("sqlserver", "SQL Server"),
    ("ssh", "SSH"),
    ("st", "ST"),
    ("tcp", "TCP"),
    ("timescaledb", "TimescaleDB"),
    ("tls", "TLS"),
    ("toml", "TOML"),
    ("udp", "UDP"),
    ("uri", "URI"),
    ("url", "URL"),
    ("usb", "USB"),
    ("wan", "WAN"),
    ("wifi", "Wi-Fi"),
    ("zenohd", "Zenoh"),
];

/// The name that the key itself gives a setting that has no words of its own, and the unit of its
/// value.
#[must_use]
pub fn label(key: &str) -> (String, Option<&'static str>) {
    let (stem, unit) = UNITS
        .iter()
        .find_map(|(ending, unit)| Some((key.strip_suffix(ending)?, Some(*unit))))
        .filter(|(stem, _)| !stem.is_empty())
        .unwrap_or((key, None));
    (sentence(stem), unit)
}

/// `words_like_this` as `Words like this`, with acronyms as they are written.
#[must_use]
pub fn sentence(key: &str) -> String {
    let words: Vec<String> = key
        .split(['_', '-', ' '])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let lower = word.to_ascii_lowercase();
            SPELLED
                .iter()
                .find(|(known, _)| *known == lower)
                .map_or_else(|| word.to_owned(), |(_, spelled)| (*spelled).to_owned())
        })
        .collect();
    sentence_case(&words.join(" "))
}

/// What one entry of the list `key` is called: `Add input`, `Input 2`.
pub fn noun(key: &str) -> String {
    match key {
        "input_points" | "inputs" => "input".into(),
        "output_points" | "outputs" => "output".into(),
        "safe_state" => "safe output".into(),
        "user" => "user".into(),
        "write" => "writable variable".into(),
        "points" | "expose" | "writable" | "include" | "publish" => "variable".into(),
        "connect" | "listen" => "address".into(),
        "modules" => "terminal".into(),
        "subscribe" => "subscription".into(),
        "cpu_affinity" => "core".into(),
        "dns" => "server".into(),
        "interfaces" => "network interface".into(),
        "ignored" => "device".into(),
        "allow_clients" | "clients" => "client".into(),
        "defines" => "definition".into(),
        "flags" => "flag".into(),
        "parameters" => "parameter".into(),
        "equipment" => "equipment".into(),
        "dependencies" | "libraries" => "library".into(),
        "severity_overrides" => "rule".into(),
        _ => {
            let words = sentence(key);
            let singular = match words.strip_suffix("ies") {
                Some(stem) => format!("{stem}y"),
                None => words.strip_suffix('s').unwrap_or(&words).to_owned(),
            };
            let acronym = singular.chars().nth(1).is_some_and(char::is_uppercase);
            if acronym {
                singular
            } else {
                singular
                    .char_indices()
                    .map(|(at, c)| if at == 0 { c.to_ascii_lowercase() } else { c })
                    .collect()
            }
        }
    }
}

/// A value of fixed choices as the user reads it.
pub fn choice(value: &str) -> String {
    match value {
        "basic256sha256" => "Basic256Sha256".into(),
        "aes128sha256rsaoaep" => "Aes128-Sha256-RsaOaep".into(),
        "true" => "Yes".into(),
        "false" => "No".into(),
        "modbus-tcp" => "Modbus TCP".into(),
        "fifo" => "First in, first out (FIFO)".into(),
        "rr" => "Round robin".into(),
        "read_write" => "Read and write".into(),
        "quadrature" => "Encoder".into(),
        _ if value.chars().any(char::is_uppercase) || value.contains(['/', ':', '.']) => {
            value.to_owned()
        }
        _ => sentence(value),
    }
}

/// The word of `message` that names the setting `key`. A reader may write only the end of its path,
/// and an entry as `points[0].address`. A name in the middle of another path is not a match.
#[must_use]
pub fn naming<'a>(message: &'a str, key: &str) -> Option<&'a str> {
    place(message, key).map(|(_, word)| word)
}

/// Where `message` names the setting `key`, with the word that does.
fn place<'a>(message: &'a str, key: &str) -> Option<(usize, &'a str)> {
    let mut start = 0;
    message
        .split_inclusive(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '.' | '[' | ']'))
        .map(|part| {
            let at = start;
            start += part.len();
            let end = |c: char| !c.is_alphanumeric() && !matches!(c, '_' | ']');
            (at, part.trim_end_matches(end))
        })
        .filter(|(_, word)| !word.is_empty())
        .find(|(at, word)| {
            // A sentence can start with it.
            let path = word.replace('[', ".").replace(']', "").to_lowercase();
            key.strip_suffix(&path)
                .is_some_and(|prefix| prefix.is_empty() || prefix.ends_with('.'))
                && is_meant(message, *at, word)
        })
}

/// What follows a setting in a rule about it: `address must be …`, `the name is 1 to 40 letters`.
const VERBS: [&str; 8] = [
    "must", "is", "are", "may", "cannot", "has", "needs", "requires",
];

/// Whether the word at `at` stands for a setting. The key of one can be an ordinary word too, and
/// `Enter another name.` speaks of none.
fn is_meant(message: &str, at: usize, word: &str) -> bool {
    let (before, after) = (&message[..at], &message[at + word.len()..]);
    let begins = before.trim_end();
    let in_quotes = ['"', '\'', '`']
        .iter()
        .any(|quote| before.ends_with(*quote) && after.starts_with(*quote));
    let next = after.split_whitespace().next().unwrap_or_default();
    word.contains(['_', '.', '['])
        || begins.is_empty()
        || begins.ends_with(':')
        || in_quotes
        || (after.starts_with(' ') && VERBS.contains(&next))
}

/// `message` with the label of the setting `key` in place of its path in the file. A label that reads as a
/// part of the sentence stands in quotes, and none keeps its unit there.
#[must_use]
pub fn with_name(message: &str, key: &str, label: &str) -> String {
    let label = match label.split(" (").next().unwrap_or_default() {
        "" => "The value".to_owned(),
        short if short.split(' ').count() < 3 => short.to_owned(),
        long => format!("\"{long}\""),
    };
    let Some((at, word)) = place(message, key) else {
        return message.to_owned();
    };
    let (before, after) = (&message[..at], &message[at + word.len()..]);
    let (before, after) = match (before.strip_suffix('"'), after.strip_prefix('"')) {
        (Some(before), Some(after)) => (before, after),
        _ => (before, after),
    };
    format!("{before}{label}{after}")
}

/// A reader's reason `message` as it is said beside the setting `key` itself, which the user knows as
/// `label`: `address: this PLC has it already` needs no name there.
#[must_use]
pub fn reason_at(message: &str, key: &str, label: &str) -> String {
    let said = with_name(&reason(message), key, label);
    let start = format!("{}: ", with_name(key, key, label));
    match said.strip_prefix(&start) {
        Some(rest) => reason(rest),
        None => said,
    }
}

/// How the readers write a limit, and how it is said.
const LIMITS: [(&str, &str); 5] = [
    ("must be an integer", "must be a whole number"),
    ("must be >= ", "must be at least "),
    ("must be <= ", "must be at most "),
    ("must be > ", "must be more than "),
    ("must be < ", "must be less than "),
];

/// The kinds of values as the reader of TOML names them, and what the user has to write.
const KINDS: [(&str, &str); 17] = [
    ("u8", "a whole number"),
    ("u16", "a whole number"),
    ("u32", "a whole number"),
    ("u64", "a whole number"),
    ("usize", "a whole number"),
    ("i8", "a whole number"),
    ("i16", "a whole number"),
    ("i32", "a whole number"),
    ("i64", "a whole number"),
    ("isize", "a whole number"),
    ("f32", "a number"),
    ("f64", "a number"),
    ("a boolean", "true or false"),
    ("a string", "a text"),
    ("a sequence", "a list"),
    ("sequence", "a list"),
    ("map", "a table"),
];

/// What the reader of TOML says of a value of the wrong kind, as a rule about the setting:
/// ``invalid type: string "fast", expected u64`` is `must be a whole number, not "fast"`.
fn of_kind(message: &str) -> Option<String> {
    let said = |name: &str| {
        KINDS
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, said)| *said)
    };
    if let Some(rest) = message.strip_prefix("unknown variant ") {
        let (found, choices) = rest.split_once(", expected ")?;
        return Some(format!("must be {choices}, not {found}"));
    }
    let rest = ["invalid type: ", "invalid value: "]
        .iter()
        .find_map(|start| message.strip_prefix(start))?;
    let (found, expected) = rest.rsplit_once(", expected ")?;
    // The value stands behind its kind: `string "fast"`, ``integer `5` ``.
    let value = match found.split_once(['"', '`']) {
        Some((_, value)) => &found[found.len() - value.len() - 1..],
        None => said(found)?,
    };
    let number = value.trim_matches('`');
    if number.starts_with('-') && expected.starts_with('u') {
        return Some(format!("must be 0 or more, not {number}"));
    }
    Some(format!("must be {}, not {number}", said(expected)?))
}

/// A reader's `invalid runtime.control.mode 'x'` as a rule about the setting: `runtime.control.mode cannot be "x"`.
fn refused_value(message: &str) -> Option<String> {
    let (named, rest) = message.strip_prefix("invalid ")?.split_once(" '")?;
    let (value, rest) = rest.split_once('\'')?;
    // Another word before the value, such as an address, is what the sentence is about.
    let key = named
        .rsplit(' ')
        .next()
        .filter(|key| key.contains(['_', '.']))?;
    match rest.strip_prefix(": expected ") {
        Some(choices) => Some(format!("{key} must be {choices}, not \"{value}\"")),
        None if rest.is_empty() => Some(format!("{key} cannot be \"{value}\"")),
        None => None,
    }
}

/// Two points of a file for one variable: `OPC UA point 'Level' is bound more than once; …`, and of a Siemens
/// PLC `… point 'Level': the global is bound by another point: …`.
fn used_twice(message: &str) -> Option<String> {
    let (before, _) = [
        "' is bound more than once",
        "' is bound twice",
        "': the global is bound by another point",
    ]
    .iter()
    .find_map(|said| message.split_once(said))?;
    let (_, variable) = before.rsplit_once('\'')?;
    Some(format!(
        "The variable {variable} is used for two values. Choose another variable for one of them."
    ))
}

/// `message` as a rule about the setting that it names. A driver writes `modbus-tcp: address: must
/// be …`: which driver it is, the user sees on the card.
fn rule(message: &str) -> String {
    if let Some(said) = refused_value(message) {
        return said;
    }
    let key = |word: &str| {
        !word.is_empty()
            && word
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '[' | ']'))
    };
    let (mut named, mut rest) = (None, message);
    while let Some((word, after)) = rest.split_once(": ").filter(|(word, _)| key(word)) {
        (named, rest) = (Some(word), after);
    }
    let said = of_kind(rest).unwrap_or_else(|| rest.to_owned());
    match named {
        None => said,
        Some(named) if said.starts_with("must ") => format!("{named} {said}"),
        // Without a rule about it, the word can be more than a setting: it stays.
        Some(_) => message.to_owned(),
    }
}

/// An entry of a list as the user knows it, from its path: `input_points[0]` is `input 1`. The terminals of a
/// bus go by their places, which count from 0, as on their cards.
fn entry(path: &str) -> Option<String> {
    let (list, at) = path.strip_suffix(']')?.rsplit_once('[')?;
    let list = list.rsplit('.').next()?;
    let at = at.parse::<usize>().ok()?;
    Some(match list {
        "modules" => format!("the terminal at place {at}"),
        _ => format!("{} {}", noun(list), at + 1),
    })
}

/// The reason `message` of [`reason`] that starts with the path of a setting of an entry, in words:
/// `input_points[0].address must be …` is `Input 1: Register must be …`, with the label that `called` knows
/// for the path. A sentence behind the path that says itself what it is about stands alone. `None` when
/// `message` does not start so.
#[must_use]
pub fn of_entry(message: &str, called: impl Fn(&str) -> Option<String>) -> Option<String> {
    let path = message.split([' ', ':']).next()?;
    let (list, key) = path.rsplit_once("].")?;
    let entry = sentence_case(&entry(&format!("{list}]"))?);
    let rest = &message[path.len()..];
    if let Some(alone) = rest.strip_prefix(": ") {
        return Some(reason(alone));
    }
    let label = called(path).unwrap_or_else(|| label(key).0);
    Some(format!("{entry}: {label}{rest}"))
}

/// `text` with a capital at its start.
fn sentence_case(text: &str) -> String {
    let mut text = text.to_owned();
    if let Some(first) = text.get(..1).map(str::to_uppercase) {
        text.replace_range(..1, &first);
    }
    text
}

/// Which setting truST does not know, and in which entry of a list it is, from
/// `input_points[0].register: unknown key; a point takes …` or `unknown key 'register', expected one of …`.
fn unknown_key(message: &str) -> Option<String> {
    if let Some((_, rest)) = message.split_once("unknown key '") {
        let key = rest.split('\'').next()?;
        return Some(format!("There is no setting \"{key}\" here."));
    }
    let (path, _) = message.split_once(": unknown key; ")?;
    let path = path.rsplit(": ").next()?;
    let (list, key) = path.rsplit_once('.').unwrap_or(("", path));
    let place = entry(list).map_or_else(|| "here".to_owned(), |entry| format!("in {entry}"));
    Some(format!("There is no setting \"{key}\" {place}."))
}

/// A reader's reason in words for someone who does not know the reader.
#[must_use]
pub fn reason(message: &str) -> String {
    let message = message.trim();
    // The runtime's errors stand in quotes after their kind.
    let message = message
        .strip_prefix("invalid config '")
        .and_then(|rest| rest.strip_suffix('\''))
        .unwrap_or(message);
    // The path of a driver's setting starts where its settings do.
    let message = &rule(&message.replace("io.params.", ""));
    if let Some(said) = unknown_key(message).or_else(|| used_twice(message)) {
        return said;
    }
    let named = |start: &str| {
        let rest = message.strip_prefix(start)?;
        rest.split('`').next().map(str::to_owned)
    };
    if let Some(key) = named("missing field `") {
        return format!("The setting \"{key}\" is missing.");
    }
    if let Some(key) = named("unknown field `") {
        return format!("There is no setting \"{key}\" here.");
    }
    let mut text = message.replace('`', "\"");
    for (written, said) in LIMITS {
        text = text.replace(written, said);
    }
    if let Some(first) = text.chars().next().filter(char::is_ascii_lowercase) {
        // A sentence that starts with a setting's key keeps the key as it is.
        let word: String = text.chars().take_while(|c| !c.is_whitespace()).collect();
        if !word.contains(['_', '.', '[', '=']) && word != "truST" {
            text.replace_range(..1, &first.to_ascii_uppercase().to_string());
        }
    }
    if text.ends_with(['.', '!', '?', '…']) {
        text
    } else {
        text + "."
    }
}

/// A description of the reader as plain text: its first paragraph without Markdown.
#[must_use]
pub fn plain(description: &str) -> String {
    let paragraph = description.split("\n\n").next().unwrap_or_default();
    let mut text = String::with_capacity(paragraph.len());
    let mut rest = paragraph;
    // A link reads as its words.
    while let Some(start) = rest.find('[') {
        let Some((inside, after)) = rest[start + 1..].split_once(']') else {
            break;
        };
        text.push_str(&rest[..start]);
        let link = after
            .strip_prefix('(')
            .and_then(|link| link.split_once(')'));
        if let Some((_, behind)) = link {
            text.push_str(inside);
            rest = behind;
        } else {
            text.push('[');
            text.push_str(inside);
            text.push(']');
            rest = after;
        }
    }
    text.push_str(rest);
    text.replace('`', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_reads_as_words_with_its_unit_apart() {
        // Specification 25 §5.9. `keep_alive_s` shown as "Keep alive s", or an ID shown as "Unit
        // id", is a file's key and not a word.
        let cases = [
            ("keep_alive_s", "Keep alive", Some("s")),
            ("timeout_ms", "Timeout", Some("ms")),
            ("cycle_interval_ms", "Cycle interval", Some("ms")),
            ("max_frame_bytes", "Max frame", Some("bytes")),
            ("unit_id", "Unit ID", None),
            ("tls_ca_path", "TLS CA path", None),
            ("ams_net_id", "AMS net ID", None),
            ("velocity_rad_per_s", "Velocity", Some("rad/s")),
            ("rack", "Rack", None),
        ];
        for (key, words, unit) in cases {
            assert_eq!(label(key), (words.to_owned(), unit), "{key}");
        }
    }

    #[test]
    fn a_reason_reads_as_a_sentence() {
        // "missing field `bundle`" and "invalid config '…'" are a program's words.
        for (said, read) in [
            (
                "invalid config 'OPC UA point 'Level' is bound more than once; one binding per declared \
                 variable is required'",
                "The variable Level is used for two values. Choose another variable for one of them.",
            ),
            (
                "enip.toml: var 'speed' is bound twice in the file",
                "The variable speed is used for two values. Choose another variable for one of them.",
            ),
            (
                "s7.toml: connection 'b': point 'speed': the global is bound by another point: a global is                  bound once in the whole file",
                "The variable speed is used for two values. Choose another variable for one of them.",
            ),
            (
                "missing field `bundle`",
                "The setting \"bundle\" is missing.",
            ),
            (
                "unknown field `adress`, expected one of `address`, `port`",
                "There is no setting \"adress\" here.",
            ),
            (
                "modbus-tcp: io.params.input_points[0].register: unknown key; a point takes address and name",
                "There is no setting \"register\" in input 1.",
            ),
            (
                "io.params.modules[1].channel: unknown key; an ethercat module takes channels, model and slot",
                "There is no setting \"channel\" in the terminal at place 1.",
            ),
            (
                "ethercat: io.params.adress: unknown key; an ethercat driver takes adapter and modules",
                "There is no setting \"adress\" here.",
            ),
            (
                "connection 'Oven': unknown key 'adress', expected one of name, address, points",
                "There is no setting \"adress\" here.",
            ),
            ("invalid config 'the port is in use'", "The port is in use."),
            (
                "invalid config 'invalid runtime.control.mode 'fast''",
                "runtime.control.mode cannot be \"fast\".",
            ),
            (
                "invalid runtime.openot.persistence.sqlserver.tls 'verify': expected \"require\" or \"strict\"",
                "runtime.openot.persistence.sqlserver.tls must be \"require\" or \"strict\", not \"verify\".",
            ),
            (
                "invalid OPC UA client security_policy 'basic'",
                "security_policy cannot be \"basic\".",
            ),
            (
                "invalid target IP '10.0.0'",
                "Invalid target IP '10.0.0'.",
            ),
            (
                "input_points[0].address must be <= 65535",
                "input_points[0].address must be at most 65535.",
            ),
            (
                "modbus-tcp: address: must be an IPv4 address, not \"plc\"",
                "Address must be an IPv4 address, not \"plc\".",
            ),
            (
                "resource.cycle_interval_ms: invalid type: string \"fast\", expected u64",
                "resource.cycle_interval_ms must be a whole number, not \"fast\".",
            ),
            (
                "invalid value: integer `-5`, expected u16",
                "Must be 0 or more, not -5.",
            ),
            (
                "invalid type: integer `1`, expected a boolean",
                "Must be true or false, not 1.",
            ),
            (
                "invalid type: map, expected a string",
                "Must be a text, not a table.",
            ),
            (
                "policy: unknown variant `stop`, expected one of `halt`, `safe_halt`",
                "Policy must be one of \"halt\", \"safe_halt\", not \"stop\".",
            ),
            // What is no rule about a setting keeps every word.
            ("mqtt: the broker: closed", "Mqtt: the broker: closed."),
        ] {
            assert_eq!(reason(said), read);
        }
    }

    #[test]
    fn a_reason_about_an_entry_names_it_in_words() {
        // Specification 25 §5.10: a mistake is told in plain words. A path such as "input_points[0].address"
        // is the file's, and "terminal 2" is not what its card says, which counts the places from 0.
        let called =
            |path: &str| (path == "input_points[0].address").then(|| "Register".to_owned());
        for (said, read) in [
            (
                "modbus-tcp: io.params.input_points[0].address: must be <= 65535",
                Some("Input 1: Register must be at most 65535."),
            ),
            (
                "io.params.outputs[1].line 'GPIO5' is not a PWM channel such as pwmchip0/pwm1",
                Some("Output 2: Line 'GPIO5' is not a PWM channel such as pwmchip0/pwm1."),
            ),
            (
                "io.params.modules[1].model: EL3064 at place 1: truST knows the coupler EK1100",
                Some("EL3064 at place 1: truST knows the coupler EK1100."),
            ),
            (
                "io.params.modules[2].model must not be empty",
                Some("The terminal at place 2: Model must not be empty."),
            ),
            ("io.params.address: must be an IPv4 address", None),
        ] {
            assert_eq!(of_entry(&reason(said), called).as_deref(), read, "{said}");
        }
    }

    #[test]
    fn a_reason_calls_the_setting_by_its_label() {
        // Specification 25 §5.9. "resource.cycle_interval_ms must be at least 1" beside a field that
        // is called "Cycle time" speaks of something that the user has not seen.
        for (said, key, label, read) in [
            (
                "resource.cycle_interval_ms must be at least 1.",
                "resource.cycle_interval_ms",
                "Cycle time",
                "Cycle time must be at least 1.",
            ),
            (
                "input_points[1].address must be at most 65535.",
                "io.drivers.0.params.input_points.1.address",
                "Register",
                "Register must be at most 65535.",
            ),
            (
                "Give \"password\" too.",
                "runtime.opcua.password",
                "Password",
                "Give Password too.",
            ),
            // The word stands a second time in the rule.
            (
                "Address must be an IPv4 address.",
                "io.params.address",
                "Host",
                "Host must be an IPv4 address.",
            ),
            (
                "The name is 1 to 40 letters.",
                "connections.0.name",
                "Name",
                "The Name is 1 to 40 letters.",
            ),
            // An ordinary word is no setting.
            (
                "while is a word of the language. Enter another name.",
                "io.drivers.0.params.input_points.0.name",
                "Name",
                "while is a word of the language. Enter another name.",
            ),
            (
                "Host '10.0.1' is no IPv4 address: write four numbers.",
                "connections.0.points.0.address",
                "Address in the PLC",
                "Host '10.0.1' is no IPv4 address: write four numbers.",
            ),
            // Another setting whose path only contains the name is not the one that is meant.
            (
                "runtime.opcua.password_file is missing.",
                "runtime.opcua.password",
                "Password",
                "runtime.opcua.password_file is missing.",
            ),
        ] {
            assert_eq!(with_name(said, key, label), read);
        }
    }

    #[test]
    fn an_entry_is_called_by_one_word() {
        for (key, word) in [
            ("input_points", "input"),
            ("couplings", "coupling"),
            ("plants", "plant"),
            ("plant_events", "plant event"),
            ("libraries", "library"),
        ] {
            assert_eq!(noun(key), word, "{key}");
        }
    }

    #[test]
    fn a_description_loses_its_markdown_and_keeps_its_words() {
        assert_eq!(
            plain("The mode, see [the page](a/b.md#c).\nUse `run` or [this].\n\nMore."),
            "The mode, see the page. Use run or [this]."
        );
    }
}
