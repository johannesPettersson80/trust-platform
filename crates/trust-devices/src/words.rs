//! The words of a setting (specification 25 §5.9). A configuration key is written for a file; what
//! the user reads is made from it here, with its unit beside the value: `keep_alive_s` is `Keep
//! alive` in `s`. The key itself stays searchable.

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

/// Names that say more than the key's own words.
const NAMED: [(&str, &str); 40] = [
    ("enabled", "Turned on"),
    ("cycle_interval_ms", "Cycle time"),
    ("cycle_ms", "Cycle time"),
    ("auth_token", "Access token"),
    ("token", "Access token"),
    ("username", "User name"),
    ("ssid", "Wi-Fi network"),
    ("host", "Address"),
    ("listen", "Listens on"),
    ("connect", "Connects to"),
    ("dns", "DNS servers"),
    ("on_error", "When it fails"),
    ("hang_action", "When a cycle hangs"),
    ("max_statements_per_scan", "Statements per cycle, at most"),
    ("start_paused", "Starts paused"),
    ("debug_enabled", "Allows debugging"),
    ("require_signed", "Accepts only signed programs"),
    ("require_preempt_rt_kernel", "Requires a real-time kernel"),
    ("require_remote", "Required from other computers"),
    ("lock_memory", "Locks its memory"),
    ("strict", "Refuses to start on a warning"),
    ("safe_state", "Safe outputs"),
    ("input_points", "Inputs"),
    ("output_points", "Outputs"),
    ("start_page", "First page"),
    ("ignored", "Hidden devices"),
    ("cpu_affinity", "Processor cores"),
    ("var", "Variable"),
    ("ty", "Type"),
    ("expose", "Published variables"),
    ("writable", "Writable variables"),
    ("allow_anonymous", "Allows clients without a login"),
    ("allow_insecure_remote", "Allows an unencrypted broker"),
    ("insecure_transport", "Allows unencrypted ADS"),
    ("allow_unpinned_clients", "Allows any client address"),
    (
        "trust_server_certificate",
        "Trusts the server's certificate",
    ),
    ("auto_add_route", "Adds the route by itself"),
    ("single", "Starts on variable"),
    ("advertise", "Shows itself on the network"),
    ("params", "Settings"),
];

/// The label of the setting `key`, and the unit of its value.
pub fn label(key: &str) -> (String, Option<&'static str>) {
    let (stem, unit) = UNITS
        .iter()
        .find_map(|(ending, unit)| Some((key.strip_suffix(ending)?, Some(*unit))))
        .filter(|(stem, _)| !stem.is_empty())
        .unwrap_or((key, None));
    if let Some((_, name)) = NAMED.iter().find(|(known, _)| *known == key) {
        return ((*name).to_owned(), unit);
    }
    (sentence(stem), unit)
}

/// `words_like_this` as `Words like this`, with acronyms as they are written.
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
    let mut text = words.join(" ");
    if let Some(first) = text.get(..1).map(str::to_uppercase) {
        text.replace_range(..1, &first);
    }
    text
}

/// What one entry of the list `key` is called: `Add input`, `Input 2`.
pub fn noun(key: &str) -> String {
    match key {
        "input_points" | "inputs" => "input".into(),
        "output_points" | "outputs" => "output".into(),
        "safe_state" => "safe output".into(),
        "points" => "variable".into(),
        "user" => "user".into(),
        "write" => "writable variable".into(),
        "expose" | "writable" | "include" | "publish" => "variable".into(),
        "connect" => "address".into(),
        "listen" => "address".into(),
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
        "dependencies" => "library".into(),
        "libraries" => "library".into(),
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
pub fn naming<'a>(message: &'a str, key: &str) -> Option<&'a str> {
    message
        .split(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '.' | '[' | ']'))
        .map(|word| word.trim_end_matches('.'))
        .filter(|word| !word.is_empty())
        .find(|word| {
            let path = word.replace('[', ".").replace(']', "");
            key.strip_suffix(&path)
                .is_some_and(|prefix| prefix.is_empty() || prefix.ends_with('.'))
        })
}

/// `message` with the label of the setting `key` in place of its path in the file.
pub fn with_name(message: &str, key: &str, label: &str) -> String {
    let label = if label.is_empty() { "The value" } else { label };
    match naming(message, key) {
        Some(word) => message
            .replacen(&format!("\"{word}\""), word, 1)
            .replacen(word, label, 1),
        None => message.to_owned(),
    }
}

/// How the readers write a limit, and how it is said.
const LIMITS: [(&str, &str); 4] = [
    ("must be >= ", "must be at least "),
    ("must be <= ", "must be at most "),
    ("must be > ", "must be more than "),
    ("must be < ", "must be less than "),
];

/// A reader's reason in words for someone who does not know the reader.
pub fn reason(message: &str) -> String {
    let message = message.trim();
    // The runtime's errors stand in quotes after their kind.
    let message = message
        .strip_prefix("invalid config '")
        .and_then(|rest| rest.strip_suffix('\''))
        .unwrap_or(message);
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
    if let Some(first) = text
        .chars()
        .next()
        .filter(|first| first.is_ascii_lowercase())
    {
        // A sentence that starts with a setting's key keeps the key as it is.
        let word: String = text.chars().take_while(|c| !c.is_whitespace()).collect();
        if !word.contains(['_', '.', '[', '=']) {
            text.replace_range(..1, &first.to_ascii_uppercase().to_string());
        }
    }
    if text.ends_with(['.', '!', '?']) {
        text
    } else {
        text + "."
    }
}

/// A description of the reader as plain text: its first paragraph without Markdown.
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
        match after
            .strip_prefix('(')
            .and_then(|link| link.split_once(')'))
        {
            Some((_, behind)) => {
                text.push_str(inside);
                rest = behind;
            }
            None => {
                text.push('[');
                text.push_str(inside);
                text.push(']');
                rest = after;
            }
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
            ("cycle_interval_ms", "Cycle time", Some("ms")),
            ("max_frame_bytes", "Max frame", Some("bytes")),
            ("unit_id", "Unit ID", None),
            ("tls_ca_path", "TLS CA path", None),
            ("ams_net_id", "AMS net ID", None),
            ("velocity_rad_per_s", "Velocity", Some("rad/s")),
            ("enabled", "Turned on", None),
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
                "missing field `bundle`",
                "The setting \"bundle\" is missing.",
            ),
            (
                "unknown field `adress`, expected one of `address`, `port`",
                "There is no setting \"adress\" here.",
            ),
            ("invalid config 'the port is in use'", "The port is in use."),
            (
                "input_points[0].address must be <= 65535",
                "input_points[0].address must be at most 65535.",
            ),
        ] {
            assert_eq!(reason(said), read);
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
