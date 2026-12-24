//! A device's own settings, `device.toml` (specification 34 TARGET-02; specification 11, the device
//! settings contract): the settings that the operating system holds on a computer, kept on a chip that
//! has none. The device name, its network interfaces with DHCP or a fixed address, the Wi-Fi network
//! and its password, the control connection over the network with its token, Bluetooth, the time
//! server, the keys whose signed programs it trusts, and the few wiring values the firmware cannot
//! detect.
//!
//! The tools read `device.toml` on the computer and send it as a JSON object of the same shape
//! (`device.set`); the chip checks it against its own interfaces ([`DeviceInterfaces`]) and keeps it
//! in the two sectors of its chip file's `device_a` and `device_b`, the newer record winning, so that
//! a write that power ends leaves the settings before it ([`encode`], [`newest`]). `device.get` reports
//! them without the Wi-Fi password and the control token ([`DeviceSettings::reported`]). Nothing here
//! reads a flash or a link.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use trust_runtime_core::native::signature::TrustedKey;

use crate::flash_record;

/// The magic word of a settings record. It never changes: a later firmware adds settings as new
/// fields of the same JSON object, and keeps `control.token` a text, so that an earlier firmware
/// finds the newest record and refuses what it cannot read (specification 34 TARGET-02), where a
/// record of another magic would be passed over for an older one.
pub const MAGIC: [u8; 8] = *b"TRSTDS01";
/// The bytes before a record's text: the magic, the sequence, the length and the CRC-32 of the text.
pub const RECORD_HEADER_BYTES: usize = flash_record::HEADER_BYTES;
/// The most trusted keys a device keeps.
pub const MAX_TRUSTED_KEYS: usize = 8;
/// The TCP port of the control connection over a device's network, without `[control] port`: the
/// port of trust-runtime's control endpoint in the tools' defaults.
pub const DEFAULT_CONTROL_PORT: u16 = 9901;
/// The fewest characters of a control token: a token guards a control connection on a network.
pub const MIN_TOKEN_LEN: usize = 16;
/// The most characters of a control token.
pub const MAX_TOKEN_LEN: usize = 128;

/// A device's settings, as `device.toml` holds them. Every section and key may be left out.
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceSettings {
    /// `[device]`.
    #[serde(default)]
    pub device: DeviceSection,
    /// `[network]`.
    #[serde(default)]
    pub network: NetworkSection,
    /// `[control]`.
    #[serde(default)]
    pub control: ControlSection,
    /// `[bluetooth]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bluetooth: Option<BluetoothSection>,
    /// `[time]`.
    #[serde(default)]
    pub time: TimeSection,
    /// `[signing]`.
    #[serde(default)]
    pub signing: SigningSection,
    /// `[hardware]`.
    #[serde(default)]
    pub hardware: HardwareSection,
}

/// `[device]`: the device's name, which its network and Bluetooth announce.
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceSection {
    /// The name: 1 to 32 letters, digits and hyphens, neither first nor last a hyphen (a DNS label).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// `[network]`: the device's network interfaces.
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkSection {
    /// `[network.wifi]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wifi: Option<WifiSettings>,
    /// `[network.ethernet]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ethernet: Option<AddressSettings>,
}

impl NetworkSection {
    /// Whether the device has a network interface to join: Wi-Fi or Ethernet.
    #[must_use]
    pub fn names_one(&self) -> bool {
        self.wifi.is_some() || self.ethernet.is_some()
    }
}

/// `[control]`: the control connection over the device's network (specification 34 ARCH-12).
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlSection {
    /// The control token every request must carry once it is set, which grants `Admin`
    /// (specification 11 §6.9.6): 16 to 128 printable ASCII characters without spaces. Without one
    /// the device serves no control connection over its network.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// The TCP port of the control connection over the network, [`DEFAULT_CONTROL_PORT`] without
    /// one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
}

impl ControlSection {
    /// The TCP port of the control connection over the network.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port.unwrap_or(DEFAULT_CONTROL_PORT)
    }
}

/// `[network.wifi]`: the network the device joins as a station, and its address.
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WifiSettings {
    /// The network's name: 1 to 32 bytes.
    pub ssid: String,
    /// The WPA2 passphrase, 8 to 63 printable ASCII characters, or 64 hexadecimal digits; empty for an
    /// open network.
    #[serde(default)]
    pub password: String,
    /// `dhcp`, the default, or a fixed IPv4 address with its prefix length, `192.168.1.50/24`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// The gateway of a fixed address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway: Option<String>,
    /// Up to two name servers of a fixed address.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dns: Vec<String>,
    /// The country whose radio rules apply, as its ISO 3166-1 alpha-2 code (`SE`, `DE`, `US`);
    /// without one, the channels and power allowed everywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
}

impl WifiSettings {
    /// The interface's address settings.
    #[must_use]
    pub fn address_settings(&self) -> AddressSettings {
        AddressSettings {
            address: self.address.clone(),
            gateway: self.gateway.clone(),
            dns: self.dns.clone(),
        }
    }
}

/// The address of an interface: from DHCP, or fixed with its gateway and name servers.
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddressSettings {
    /// `dhcp`, the default, or a fixed IPv4 address with its prefix length, `192.168.1.50/24`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// The gateway of a fixed address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway: Option<String>,
    /// Up to two name servers of a fixed address.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dns: Vec<String>,
}

/// `[bluetooth]`.
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BluetoothSection {
    /// Whether the device advertises itself over Bluetooth.
    #[serde(default)]
    pub enabled: bool,
}

/// `[time]`.
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimeSection {
    /// The time server (SNTP), a host name or an IPv4 address (TARGET-06).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
}

/// `[signing]`.
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SigningSection {
    /// The keys whose signed programs the device admits, each 64 hexadecimal digits, an Ed25519
    /// public key, or 128, the same signer's Ed25519 and SLH-DSA public keys (specification 44
    /// §5.11).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trusted_keys: Vec<String>,
}

/// `[hardware]`: the wiring values the firmware cannot detect.
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HardwareSection {
    /// The crystal's frequency in Hz, where the firmware cannot measure it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crystal_hz: Option<u32>,
    /// The Ethernet PHY, where the firmware cannot identify it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ethernet_phy: Option<String>,
}

/// The interfaces a device has, which its settings are checked against (ARCH-13: a setting the
/// device has no hardware for is refused with the reason).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceInterfaces {
    /// The chip's model, which a refusal names.
    pub model: &'static str,
    /// Whether it has Wi-Fi.
    pub wifi: bool,
    /// Whether it has Ethernet.
    pub ethernet: bool,
    /// Whether it has Bluetooth.
    pub bluetooth: bool,
    /// The crystal frequencies it takes, in Hz.
    pub crystal_hz: (u32, u32),
}

impl DeviceSettings {
    /// Reads settings as `device.toml` holds them.
    ///
    /// # Errors
    ///
    /// The serde error's text: an unknown section or key, or a value of the wrong type.
    pub fn from_value(value: &Value) -> Result<Self, String> {
        Self::deserialize(value).map_err(|error| error.to_string())
    }

    /// Reads the settings of a `device.set` request. `device.get` reports a credential only as
    /// `password_set` or `token_set`; true in the place of a credential keeps the one in `stored`,
    /// so that settings which were read go back without a password that the reader never saw.
    ///
    /// # Errors
    ///
    /// The refusals of [`Self::from_value`], and a credential to keep that `stored` does not hold,
    /// or a Wi-Fi password of another network.
    pub fn from_request(value: &Value, stored: Option<&Self>) -> Result<Self, String> {
        let mut value = value.clone();
        let keep_password = take_mark(&mut value, "/network/wifi", "password_set")?;
        let keep_token = take_mark(&mut value, "/control", "token_set")?;
        let mut settings = Self::from_value(&value)?;
        if let Some(wifi) = settings.network.wifi.as_mut()
            && keep_password
            && wifi.password.is_empty()
        {
            let known = stored
                .and_then(|stored| stored.network.wifi.as_ref())
                .filter(|known| !known.password.is_empty())
                .ok_or("network.wifi.password_set: the device has stored no Wi-Fi password")?;
            if known.ssid != wifi.ssid {
                return Err(format!(
                    "network.wifi.password_set: the stored password is the one of the network '{}'",
                    known.ssid
                ));
            }
            wifi.password.clone_from(&known.password);
        }
        if keep_token && settings.control.token.is_none() {
            let known = stored.and_then(|stored| stored.control.token.clone());
            settings.control.token =
                Some(known.ok_or("control.token_set: the device has stored no control token")?);
        }
        Ok(settings)
    }

    /// Checks the settings against the device's `interfaces`.
    ///
    /// # Errors
    ///
    /// The first refusal, which names the key and the reason.
    pub fn check(&self, interfaces: &DeviceInterfaces) -> Result<(), String> {
        if let Some(name) = &self.device.name {
            check_name("device.name", name, 32)?;
        }
        if let Some(wifi) = &self.network.wifi {
            if !interfaces.wifi {
                return Err(format!(
                    "network.wifi: the {} has no Wi-Fi",
                    interfaces.model
                ));
            }
            if wifi.ssid.is_empty() || wifi.ssid.len() > 32 {
                return Err("network.wifi.ssid must be 1 to 32 bytes".into());
            }
            check_password(&wifi.password)?;
            check_address("network.wifi", &wifi.address_settings())?;
            if let Some(country) = &wifi.country
                && !(country.len() == 2 && country.bytes().all(|byte| byte.is_ascii_uppercase()))
            {
                return Err(
                    "network.wifi.country must be two capital letters, an ISO 3166-1 code such as SE"
                        .into(),
                );
            }
        }
        if let Some(ethernet) = &self.network.ethernet {
            if !interfaces.ethernet {
                return Err(format!(
                    "network.ethernet: the {} has no Ethernet",
                    interfaces.model
                ));
            }
            check_address("network.ethernet", ethernet)?;
        }
        if let Some(token) = &self.control.token
            && !((MIN_TOKEN_LEN..=MAX_TOKEN_LEN).contains(&token.len())
                && token.bytes().all(|byte| byte.is_ascii_graphic()))
        {
            return Err(format!(
                "control.token must be {MIN_TOKEN_LEN} to {MAX_TOKEN_LEN} printable ASCII characters \
                 without spaces"
            ));
        }
        if self.control.port == Some(0) {
            return Err("control.port must be 1 to 65535".into());
        }
        if self
            .bluetooth
            .as_ref()
            .is_some_and(|bluetooth| bluetooth.enabled)
            && !interfaces.bluetooth
        {
            return Err(format!(
                "bluetooth: the {} has no Bluetooth",
                interfaces.model
            ));
        }
        if let Some(server) = &self.time.server
            && ipv4(server).is_none()
        {
            check_host("time.server", server)?;
        }
        if self.signing.trusted_keys.len() > MAX_TRUSTED_KEYS {
            return Err(format!(
                "signing.trusted_keys: at most {MAX_TRUSTED_KEYS} keys"
            ));
        }
        self.trusted_keys()?;
        if let Some(crystal) = self.hardware.crystal_hz {
            let (low, high) = interfaces.crystal_hz;
            if crystal < low || crystal > high {
                return Err(format!(
                    "hardware.crystal_hz: the {} takes a crystal of {low} to {high} Hz",
                    interfaces.model
                ));
            }
        }
        if self.hardware.ethernet_phy.is_some() && !interfaces.ethernet {
            return Err(format!(
                "hardware.ethernet_phy: the {} has no Ethernet",
                interfaces.model
            ));
        }
        Ok(())
    }

    /// The settings as `device.get` reports them: every key but the Wi-Fi password and the control
    /// token, whose places say only whether one is set.
    #[must_use]
    pub fn reported(&self) -> Value {
        let mut value = serde_json::to_value(self).unwrap_or(Value::Null);
        if let Some(wifi) = value
            .pointer_mut("/network/wifi")
            .and_then(Value::as_object_mut)
        {
            let set = wifi
                .remove("password")
                .and_then(|password| password.as_str().map(|text| !text.is_empty()))
                .unwrap_or(false);
            wifi.insert("password_set".into(), json!(set));
        }
        if let Some(control) = value.pointer_mut("/control").and_then(Value::as_object_mut) {
            let set = control.remove("token").is_some();
            control.insert("token_set".into(), json!(set));
        }
        value
    }

    /// The trusted keys (specification 44 §5.11).
    ///
    /// # Errors
    ///
    /// The first entry that is not 64 or 128 hexadecimal digits, as the check names it. A chip
    /// stores only the keys it reads, so a chip meets one only in settings that a later firmware
    /// stored, a key form of that firmware.
    pub fn trusted_keys(&self) -> Result<Vec<TrustedKey>, String> {
        self.signing
            .trusted_keys
            .iter()
            .map(|key| {
                TrustedKey::parse(key).ok_or_else(|| {
                    format!("signing.trusted_keys: '{key}' is not 64 or 128 hexadecimal digits")
                })
            })
            .collect()
    }
}

/// Takes the mark `key` out of the section at `path`: whether the section keeps the credential that
/// the device has stored.
fn take_mark(value: &mut Value, path: &str, key: &str) -> Result<bool, String> {
    let mark = value
        .pointer_mut(path)
        .and_then(Value::as_object_mut)
        .and_then(|section| section.remove(key));
    match mark {
        None => Ok(false),
        Some(Value::Bool(set)) => Ok(set),
        Some(_) => Err(format!(
            "{}.{key} must be true or false",
            path.trim_start_matches('/').replace('/', ".")
        )),
    }
}

/// A DNS label of at most `max` letters, digits and hyphens, neither first nor last a hyphen.
fn check_name(key: &str, name: &str, max: usize) -> Result<(), String> {
    let valid = !name.is_empty()
        && name.len() <= max
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        && !name.starts_with('-')
        && !name.ends_with('-');
    if valid {
        Ok(())
    } else {
        Err(format!(
            "{key} must be 1 to {max} letters, digits and hyphens, not beginning or ending with a hyphen"
        ))
    }
}

/// A host name: dot-separated DNS labels, at most 253 characters.
fn check_host(key: &str, host: &str) -> Result<(), String> {
    let valid = !host.is_empty()
        && host.len() <= 253
        && host
            .split('.')
            .all(|label| check_name(key, label, 63).is_ok());
    if valid {
        Ok(())
    } else {
        Err(format!("{key} must be a host name or an IPv4 address"))
    }
}

/// An empty password, a WPA2 passphrase of 8 to 63 printable ASCII characters, or a 64-digit PSK.
fn check_password(password: &str) -> Result<(), String> {
    let passphrase = (8..=63).contains(&password.len())
        && password.bytes().all(|byte| (0x20..=0x7E).contains(&byte));
    let key = password.len() == 64 && password.bytes().all(|byte| byte.is_ascii_hexdigit());
    if password.is_empty() || passphrase || key {
        Ok(())
    } else {
        Err("network.wifi.password must be empty, 8 to 63 printable characters, or 64 hexadecimal digits".into())
    }
}

/// `dhcp` or a fixed address with its prefix length; a gateway and name servers only with a fixed
/// address, which DHCP gives otherwise.
fn check_address(key: &str, settings: &AddressSettings) -> Result<(), String> {
    let fixed = match settings.address.as_deref() {
        None | Some("dhcp") => false,
        Some(text) => {
            let valid = text.split_once('/').is_some_and(|(address, prefix)| {
                ipv4(address).is_some()
                    && prefix
                        .parse::<u8>()
                        .is_ok_and(|length| (1..=32).contains(&length))
            });
            if !valid {
                return Err(format!(
                    "{key}.address must be \"dhcp\" or an IPv4 address with its prefix length, \
                     such as 192.168.1.50/24"
                ));
            }
            true
        }
    };
    if !fixed && (settings.gateway.is_some() || !settings.dns.is_empty()) {
        return Err(format!(
            "{key}: a gateway and name servers are given with a fixed address; DHCP gives them otherwise"
        ));
    }
    if let Some(gateway) = &settings.gateway
        && ipv4(gateway).is_none()
    {
        return Err(format!("{key}.gateway must be an IPv4 address"));
    }
    if settings.dns.len() > 2 || settings.dns.iter().any(|server| ipv4(server).is_none()) {
        return Err(format!("{key}.dns must be at most two IPv4 addresses"));
    }
    Ok(())
}

/// The four bytes of a dotted IPv4 address, `None` for any other text.
#[must_use]
pub fn ipv4(text: &str) -> Option<[u8; 4]> {
    let mut bytes = [0u8; 4];
    let mut parts = text.split('.');
    for byte in &mut bytes {
        let part = parts.next()?;
        if part.is_empty() || part.len() > 3 || !part.bytes().all(|digit| digit.is_ascii_digit()) {
            return None;
        }
        *byte = part.parse().ok()?;
    }
    parts.next().is_none().then_some(bytes)
}

/// The record that holds `settings` as sequence `sequence`: the magic, the sequence, the text's length
/// and CRC-32, and the JSON text ([`crate::flash_record`]). `None` when it does not fit `capacity`
/// bytes, a sector.
#[must_use]
pub fn encode(settings: &DeviceSettings, sequence: u32, capacity: usize) -> Option<Vec<u8>> {
    let text = serde_json::to_vec(settings).ok()?;
    flash_record::encode(&MAGIC, sequence, &text, capacity)
}

/// A whole record whose settings this firmware cannot read, such as one that a later firmware
/// stored with a setting this one does not know (specification 34 TARGET-02).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable {
    /// Why, naming no value that the record holds.
    pub why: String,
    /// The record's control token, read from its JSON alone, so that a record the firmware cannot
    /// read never lowers the access its owner set; `None` when the record names none.
    pub token: Option<String>,
}

/// The sequence of the whole record at the start of `sector`, with its settings, or why this
/// firmware cannot read them; `None` for an erased sector and a record that a write did not finish
/// (its CRC-32 is wrong).
#[must_use]
pub fn decode(sector: &[u8]) -> Option<(u32, Result<DeviceSettings, Unreadable>)> {
    let (sequence, text) = flash_record::decode(&MAGIC, sector)?;
    let settings = serde_json::from_slice(text).map_err(|error| Unreadable {
        why: unreadable(&error),
        token: stored_token(text),
    });
    Some((sequence, settings))
}

/// Why a record's text does not read as settings, quoting no value it holds, since a value may be a
/// password or a token, which never leave the chip (TARGET-02). serde's own text names a setting
/// this firmware does not know, one it misses or one given twice, or says why the text is no JSON;
/// for a value of another form it would quote the value, so the reason says where the value is.
fn unreadable(error: &serde_json::Error) -> String {
    let text = error.to_string();
    let names_only = ["unknown field", "missing field", "duplicate field"];
    if error.classify() != serde_json::error::Category::Data
        || names_only.iter().any(|start| text.starts_with(start))
    {
        text
    } else {
        format!(
            "a value of a form this firmware does not read, at line {} column {}",
            error.line(),
            error.column()
        )
    }
}

/// The text at `control.token` of a record whose settings this firmware cannot read; none when the
/// record names none. Every firmware keeps `control.token` a text ([`MAGIC`]).
fn stored_token(text: &[u8]) -> Option<String> {
    let record: Value = serde_json::from_slice(text).ok()?;
    record.pointer("/control/token")?.as_str().map(String::from)
}

/// The newer of the two sectors' whole records, by its index (0 or 1) and with its sequence;
/// `None` when neither holds one. A newer record that this firmware cannot read is still the newer
/// (specification 34 TARGET-02): the older one may hold a control token or trusted keys that its
/// owner has since replaced.
#[must_use]
pub fn newest(sectors: [&[u8]; 2]) -> Option<(usize, u32, Result<DeviceSettings, Unreadable>)> {
    let read = |index: usize| {
        decode(sectors[index]).map(|(sequence, settings)| (index, sequence, settings))
    };
    match (read(0), read(1)) {
        (Some(first), Some(second)) => Some(if second.1 > first.1 { second } else { first }),
        (first, second) => first.or(second),
    }
}

/// The text of a refusal for settings that do not fit one sector.
#[must_use]
pub fn too_long(capacity: usize) -> String {
    format!(
        "the settings do not fit the device's {} bytes",
        capacity.saturating_sub(RECORD_HEADER_BYTES)
    )
}

/// The flash of a device's two settings sectors (`device_a` and `device_b` of its chip file): the
/// two sectors of a record ([`crate::flash_record`]).
pub use crate::flash_record::SectorFlash as SettingsFlash;

/// A device's settings store: its two sectors and the newest record they hold.
pub struct SettingsStore {
    flash: alloc::boxed::Box<dyn SettingsFlash>,
    newest: Option<(usize, u32, Result<DeviceSettings, Unreadable>)>,
    /// A sector that the flash could not read, which may hold the newest record.
    unread: Option<usize>,
}

impl SettingsStore {
    /// The store over `flash`, with the newest record read from both sectors. A sector that the
    /// flash cannot read may hold the newest record, so the store remembers it, and the settings
    /// cannot then be read (specification 34 TARGET-02).
    #[must_use]
    pub fn open(mut flash: alloc::boxed::Box<dyn SettingsFlash>) -> Self {
        let size = flash.sector_bytes();
        let mut sectors = [alloc::vec![0u8; size], alloc::vec![0u8; size]];
        let mut unread = None;
        for (index, sector) in sectors.iter_mut().enumerate() {
            if flash.read(index, sector).is_err() {
                sector.fill(0xFF);
                unread.get_or_insert(index);
            }
        }
        let newest = newest([&sectors[0], &sectors[1]]);
        Self {
            flash,
            newest,
            unread,
        }
    }

    /// The newest settings with their sequence; `None` when neither sector holds a record.
    ///
    /// # Errors
    ///
    /// Why the chip cannot read them (specification 34 TARGET-02): a sector that the flash cannot
    /// read, or a newest record that this firmware cannot read, named by its sequence.
    pub fn settings(&self) -> Result<Option<(u32, DeviceSettings)>, String> {
        if let Some(sector) = self.unread {
            return Err(format!(
                "the flash cannot read sector {sector} of the device settings"
            ));
        }
        match &self.newest {
            None => Ok(None),
            Some((_, sequence, Ok(settings))) => Ok(Some((*sequence, settings.clone()))),
            Some((_, sequence, Err(unreadable))) => Err(format!(
                "the stored settings of sequence {sequence} cannot be read: {}",
                unreadable.why
            )),
        }
    }

    /// The control token that a request must carry (specification 11 §6.9.6): that of the newest
    /// record the store reads, from its JSON alone when this firmware cannot read its settings, so
    /// that such a record never lowers the access its owner set (specification 34 TARGET-02);
    /// `None` when that record names none, or without a record.
    #[must_use]
    pub fn control_token(&self) -> Option<String> {
        match self.newest.as_ref()? {
            (_, _, Ok(settings)) => settings.control.token.clone(),
            (_, _, Err(unreadable)) => unreadable.token.clone(),
        }
    }

    /// The keys whose signatures the chip trusts, those of the newest settings (specification 44
    /// §5.11); none without settings.
    ///
    /// # Errors
    ///
    /// Why the chip cannot read them: a sector of the settings, the newest record, or an entry of
    /// its list.
    pub fn trusted_keys(&self) -> Result<Vec<TrustedKey>, String> {
        self.settings()?
            .map_or(Ok(Vec::new()), |(_, settings)| settings.trusted_keys())
    }

    /// Writes `settings` with the next sequence into the sector that the flash could not read, or
    /// else the one that does not hold the newest record, and reads it back; the record before it
    /// stays whole until this one is, so a write that power ends leaves the settings before it.
    /// Returns the sequence.
    ///
    /// # Errors
    ///
    /// Settings longer than a sector, and a flash failure or a read-back that differs.
    pub fn store(&mut self, settings: &DeviceSettings) -> Result<u32, String> {
        let size = self.flash.sector_bytes();
        let (other, sequence) = self.newest.as_ref().map_or((0, 1), |(index, sequence, _)| {
            (1 - index, sequence.wrapping_add(1))
        });
        let sector = self.unread.unwrap_or(other);
        let mut record = encode(settings, sequence, size).ok_or_else(|| too_long(size))?;
        record.resize(record.len().next_multiple_of(4).min(size), 0xFF);
        self.flash
            .erase(sector)
            .map_err(|_| String::from("the device settings' flash erase failed"))?;
        self.flash
            .program(sector, &record)
            .map_err(|_| String::from("the device settings' flash program failed"))?;
        let mut read = alloc::vec![0u8; record.len()];
        self.flash
            .read(sector, &mut read)
            .map_err(|_| String::from("the device settings' flash read failed"))?;
        if read != record {
            return Err("the programmed bytes do not read back as written".into());
        }
        self.newest = Some((sector, sequence, Ok(settings.clone())));
        self.unread = None;
        Ok(sequence)
    }
}

impl core::fmt::Display for DeviceSettings {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(&self.reported().to_string())
    }
}

#[cfg(test)]
mod tests;
