use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::ToString;
use alloc::vec;
use core::cell::RefCell;

use serde_json::json;
use trust_runtime_core::retain::checkpoint::FlashError;

use super::*;

/// The ESP32-C6's interfaces (chips/esp32c6.toml): Wi-Fi and Bluetooth, no Ethernet, a 40 MHz crystal.
const C6: DeviceInterfaces = DeviceInterfaces {
    model: "ESP32-C6",
    wifi: true,
    ethernet: false,
    bluetooth: true,
    crystal_hz: (40_000_000, 40_000_000),
};

const KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

fn plant() -> Value {
    json!({
        "device": {"name": "line-3"},
        "network": {"wifi": {"ssid": "Plant", "password": "secret-pass"}},
        "time": {"server": "pool.ntp.org"},
        "signing": {"trusted_keys": [KEY]},
    })
}

fn refusal(value: &Value) -> String {
    DeviceSettings::from_value(value)
        .and_then(|settings| settings.check(&C6))
        .expect_err("refused")
}

/// A C6's settings with a name, a Wi-Fi network over DHCP, a time server and a trusted key are taken.
/// Catches a check that refuses a valid file, which would leave a chip unable to join its network.
#[test]
fn a_chips_settings_are_taken() {
    let settings = DeviceSettings::from_value(&plant()).expect("the settings read");
    assert_eq!(settings.check(&C6), Ok(()));
    assert_eq!(settings.device.name.as_deref(), Some("line-3"));
    let key = [
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE,
        0xFF, 0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD,
        0xEE, 0xFF,
    ];
    let alone = TrustedKey::Signer {
        ed25519: key,
        slh_dsa: None,
    };
    assert_eq!(settings.trusted_keys(), Ok(vec![alone]));
    // The key's 64 digits twice: a signer's Ed25519 and SLH-DSA keys, here of the same bytes.
    let pair = DeviceSettings::from_value(&json!({"signing": {"trusted_keys": [KEY.repeat(2)]}}))
        .expect("the settings read");
    assert_eq!(pair.check(&C6), Ok(()));
    let both = TrustedKey::Signer {
        ed25519: key,
        slh_dsa: Some(key),
    };
    assert_eq!(pair.trusted_keys(), Ok(vec![both]));
    let fixed = json!({"network": {"wifi": {"ssid": "Plant", "address": "192.168.1.50/24",
        "gateway": "192.168.1.1", "dns": ["192.168.1.1", "9.9.9.9"]}}});
    let fixed = DeviceSettings::from_value(&fixed).expect("the settings read");
    assert_eq!(fixed.check(&C6), Ok(()));
}

/// Each rule refuses with its key and reason (TARGET-02; ARCH-13 for hardware the chip lacks).
/// Catches a setting the chip cannot carry out stored, which it would only fail on at the next boot.
#[test]
fn a_setting_the_device_cannot_take_is_refused_with_its_reason() {
    let with = |pointer: &str, value: Value| {
        let mut settings = plant();
        *settings.pointer_mut(pointer).expect("the key") = value;
        refusal(&settings)
    };
    assert_eq!(
        with("/device/name", json!("-line")),
        "device.name must be 1 to 32 letters, digits and hyphens, not beginning or ending with a hyphen"
    );
    assert_eq!(
        with("/network/wifi/ssid", json!("")),
        "network.wifi.ssid must be 1 to 32 bytes"
    );
    assert_eq!(
        with("/network/wifi/password", json!("short12")),
        "network.wifi.password must be empty, 8 to 63 printable characters, or 64 hexadecimal digits"
    );
    assert_eq!(
        refusal(&json!({"network": {"wifi": {"ssid": "Plant", "country": "se"}}})),
        "network.wifi.country must be two capital letters, an ISO 3166-1 code such as SE"
    );
    assert_eq!(
        with("/time/server", json!("ntp..example")),
        "time.server must be a host name or an IPv4 address"
    );
    assert_eq!(
        with("/signing/trusted_keys", json!([&KEY[1..]])),
        "signing.trusted_keys: '".to_string() + &KEY[1..] + "' is not 64 or 128 hexadecimal digits"
    );
    let long = KEY.repeat(2) + "0";
    assert_eq!(
        with("/signing/trusted_keys", json!([&long])),
        "signing.trusted_keys: '".to_string() + &long + "' is not 64 or 128 hexadecimal digits"
    );
    assert_eq!(
        refusal(&json!({"network": {"wifi": {"ssid": "Plant", "address": "192.168.1.300/24"}}})),
        "network.wifi.address must be \"dhcp\" or an IPv4 address with its prefix length, such as \
         192.168.1.50/24"
    );
    assert_eq!(
        refusal(&json!({"network": {"wifi": {"ssid": "Plant", "gateway": "192.168.1.1"}}})),
        "network.wifi: a gateway and name servers are given with a fixed address; DHCP gives them \
         otherwise"
    );
    assert_eq!(
        refusal(&json!({"network": {"ethernet": {}}})),
        "network.ethernet: the ESP32-C6 has no Ethernet"
    );
    assert_eq!(
        refusal(&json!({"hardware": {"crystal_hz": 26_000_000}})),
        "hardware.crystal_hz: the ESP32-C6 takes a crystal of 40000000 to 40000000 Hz"
    );
    assert!(refusal(&json!({"device": {"colour": "blue"}})).contains("unknown field `colour`"));
    let token = "control.token must be 16 to 128 printable ASCII characters without spaces";
    assert_eq!(
        refusal(&json!({"control": {"token": "fifteen-chars-x"}})),
        token
    );
    assert_eq!(
        refusal(&json!({"control": {"token": "sixteen chars ab"}})),
        token
    );
    assert_eq!(
        refusal(&json!({"control": {"token": "x".repeat(129)}})),
        token
    );
    assert_eq!(
        refusal(&json!({"control": {"port": 0}})),
        "control.port must be 1 to 65535"
    );
}

/// A control token of 16 and of 128 printable characters is taken, and the port defaults to 9901.
/// Catches a token check off by one at either end, and a network control connection on no port.
#[test]
fn a_control_token_and_port_are_taken() {
    let settings = DeviceSettings::from_value(&json!({
        "network": {"wifi": {"ssid": "Plant"}},
        "control": {"token": "sixteen-chars-ab"},
    }))
    .expect("the settings read");
    assert_eq!(settings.check(&C6), Ok(()));
    assert_eq!(settings.control.port(), 9901);
    assert!(settings.network.names_one());
    let long = DeviceSettings::from_value(&json!({
        "control": {"token": "y".repeat(128), "port": 5050},
    }))
    .expect("the settings read");
    assert_eq!(long.check(&C6), Ok(()));
    assert_eq!(long.control.port(), 5050);
    assert!(!long.network.names_one());
}

/// `device.get` reports every key but the Wi-Fi password, and whether one is set. Catches a password
/// sent back over the link, where any viewer of the reply would read it.
#[test]
fn the_report_leaves_the_password_out() {
    let settings = DeviceSettings::from_value(&plant()).expect("the settings read");
    let reported = settings.reported();
    assert_eq!(
        reported["network"]["wifi"],
        json!({"ssid": "Plant", "password_set": true})
    );
    assert!(!reported.to_string().contains("secret-pass"));
    let open = DeviceSettings::from_value(&json!({"network": {"wifi": {"ssid": "Guest"}}}))
        .expect("the settings read");
    assert_eq!(
        open.reported()["network"]["wifi"]["password_set"],
        json!(false)
    );
}

/// Specification 11, the device settings contract: what `device.get` reported goes back as it is, and the
/// device keeps the credentials that it never sent. Catches a changed name that costs the chip its
/// Wi-Fi password, and one that leaves it without the token that guards its network.
#[test]
fn reported_settings_go_back_with_the_stored_credentials() {
    let mut stored = plant();
    stored["control"] = json!({"token": "a-token-of-twenty-chars"});
    let stored = DeviceSettings::from_value(&stored).expect("the settings read");
    let mut changed = stored.reported();
    changed["device"]["name"] = json!("line-4");
    let settings =
        DeviceSettings::from_request(&changed, Some(&stored)).expect("the credentials are kept");
    let mut expected = stored.clone();
    expected.device.name = Some("line-4".to_string());
    assert_eq!(settings, expected);

    // A new credential takes the place of the stored one, and a mark that is false keeps nothing.
    changed["network"]["wifi"] = json!({"ssid": "Office", "password": "another-pass"});
    changed["control"] = json!({"token_set": false});
    let settings =
        DeviceSettings::from_request(&changed, Some(&stored)).expect("the settings read");
    let wifi = settings.network.wifi.expect("a network");
    assert_eq!(
        (wifi.ssid.as_str(), wifi.password.as_str()),
        ("Office", "another-pass")
    );
    assert_eq!(settings.control.token, None);
}

/// A credential that the device does not have is never taken for one that it has. Catches a chip that
/// is sent to another network with the password of the first, or that serves its network without the
/// token that the user believes to be set.
#[test]
fn only_a_stored_credential_is_kept() {
    let stored = DeviceSettings::from_value(&plant()).expect("the settings read");
    let refused = |value: Value, stored: Option<&DeviceSettings>| {
        DeviceSettings::from_request(&value, stored).expect_err("refused")
    };
    let wifi = |ssid: &str| json!({"network": {"wifi": {"ssid": ssid, "password_set": true}}});
    assert_eq!(
        refused(wifi("Plant"), None),
        "network.wifi.password_set: the device has stored no Wi-Fi password"
    );
    assert_eq!(
        refused(wifi("Office"), Some(&stored)),
        "network.wifi.password_set: the stored password is the one of the network 'Plant'"
    );
    assert_eq!(
        refused(json!({"control": {"token_set": true}}), Some(&stored)),
        "control.token_set: the device has stored no control token"
    );
    assert_eq!(
        refused(json!({"control": {"token_set": "yes"}}), Some(&stored)),
        "control.token_set must be true or false"
    );
    // The marks belong to the request alone: a file of settings has no such key.
    assert!(DeviceSettings::from_value(&json!({"control": {"token_set": true}})).is_err());
}

/// `device.get` reports the control port and whether a token is set, never the token. Catches the
/// token that guards the chip's network sent back to any client that reads the settings.
#[test]
fn the_report_leaves_the_control_token_out() {
    let settings = DeviceSettings::from_value(&json!({
        "control": {"token": "a-token-of-twenty-chars", "port": 9902},
    }))
    .expect("the settings read");
    let reported = settings.reported();
    assert_eq!(
        reported["control"],
        json!({"port": 9902, "token_set": true})
    );
    assert!(!reported.to_string().contains("a-token-of-twenty-chars"));
    assert_eq!(
        DeviceSettings::default().reported()["control"],
        json!({"token_set": false})
    );
}

/// A record holds the magic, the sequence, the length and the CRC-32 of its text; the newer of two
/// sectors wins, an erased or half-written sector holds none, and settings longer than a sector are
/// not encoded. Catches a write that power ended taken as the settings, and the older record winning.
#[test]
fn the_newer_record_of_two_sectors_holds_the_settings() {
    let settings = DeviceSettings::from_value(&plant()).expect("the settings read");
    let mut first = encode(&settings, 3, 4_096).expect("the record fits");
    assert_eq!(&first[..8], b"TRSTDS01");
    assert_eq!(first[8..12], 3u32.to_le_bytes());
    let text = serde_json::to_vec(&settings).expect("the text");
    assert_eq!(
        first[12..16],
        u32::try_from(text.len()).expect("short").to_le_bytes()
    );
    assert_eq!(decode(&first), Some((3, Ok(settings.clone()))));
    let second = encode(&DeviceSettings::default(), 4, 4_096).expect("the record fits");
    let erased = vec![0xFF; 4_096];
    assert_eq!(
        newest([&first, &second]).map(|(index, sequence, _)| (index, sequence)),
        Some((1, 4))
    );
    assert_eq!(
        newest([&erased, &first]).map(|(index, sequence, _)| (index, sequence)),
        Some((1, 3))
    );
    assert_eq!(newest([&erased, &erased]), None);
    let last = first.len() - 1;
    first[last] ^= 0x01;
    assert_eq!(decode(&first), None, "a damaged text is no record");
    assert_eq!(encode(&settings, 5, 40), None);
}

/// TARGET-02: the newer of two whole records holds the settings even when this firmware cannot read
/// it, as a record that a later firmware stored with a setting this one does not know; the reading
/// says why. A trusted key this firmware cannot read, such as a later firmware's key form, is named
/// as `device.set` names it, and the keys are not read in part. Catches the older record winning,
/// whose control token or trusted keys its owner may have replaced since, and a key skipped from
/// the list, which leaves a chip trusting fewer signers than its owner set, or none, when it then
/// checks no signature (specification 44 §5.11).
#[test]
fn settings_this_firmware_cannot_read_are_not_passed_over() {
    let older = DeviceSettings::from_value(&plant()).expect("the settings read");
    let older = encode(&older, 1, 4_096).expect("the record fits");
    let newer = br#"{"signing":{"trusted_keys":[]},"later":{"setting":true}}"#;
    let newer = flash_record::encode(b"TRSTDS01", 2, newer, 4_096).expect("the record fits");
    let (index, sequence, settings) = newest([&older, &newer]).expect("a record");
    assert_eq!((index, sequence), (1, 2));
    let unreadable = settings.expect_err("a setting this firmware does not know");
    assert!(
        unreadable.why.starts_with("unknown field `later`"),
        "{}",
        unreadable.why
    );
    assert_eq!(unreadable.token, None);

    // 130 digits: a key of 64 digits, the same again, and two more.
    let later = format!("{KEY}{KEY}ab");
    let keys = DeviceSettings::from_value(&json!({"signing": {"trusted_keys": [KEY, later]}}))
        .expect("the settings read");
    let named = format!("signing.trusted_keys: '{later}' is not 64 or 128 hexadecimal digits");
    assert_eq!(keys.trusted_keys(), Err(named.clone()));
    assert_eq!(keys.check(&C6), Err(named));
}

/// Two settings sectors in memory, of 4,096 bytes each, which the test reads too; the flash cannot
/// read sector `unreadable` until it erases it.
struct Flash {
    sectors: Rc<RefCell<[Vec<u8>; 2]>>,
    unreadable: Option<usize>,
}

impl SettingsFlash for Flash {
    fn sector_bytes(&self) -> usize {
        4_096
    }

    fn read(&mut self, sector: usize, bytes: &mut [u8]) -> Result<(), FlashError> {
        if self.unreadable == Some(sector) {
            return Err(FlashError::Read);
        }
        bytes.copy_from_slice(&self.sectors.borrow()[sector][..bytes.len()]);
        Ok(())
    }

    fn erase(&mut self, sector: usize) -> Result<(), FlashError> {
        self.sectors.borrow_mut()[sector].fill(0xFF);
        if self.unreadable == Some(sector) {
            self.unreadable = None;
        }
        Ok(())
    }

    fn program(&mut self, sector: usize, bytes: &[u8]) -> Result<(), FlashError> {
        self.sectors.borrow_mut()[sector][..bytes.len()].copy_from_slice(bytes);
        Ok(())
    }
}

/// A sector that holds `text` as the record of sequence `sequence`, the magic `TRSTDS01` first
/// (TARGET-02), and is erased after it.
fn sector(text: &[u8], sequence: u32) -> Vec<u8> {
    let mut sector =
        flash_record::encode(b"TRSTDS01", sequence, text, 4_096).expect("the record fits");
    sector.resize(4_096, 0xFF);
    sector
}

/// The store over `sectors`, whose sector `unreadable` the flash cannot read, and the sectors.
fn opened(
    sectors: [Vec<u8>; 2],
    unreadable: Option<usize>,
) -> (SettingsStore, Rc<RefCell<[Vec<u8>; 2]>>) {
    let shared = Rc::new(RefCell::new(sectors));
    let flash = Flash {
        sectors: Rc::clone(&shared),
        unreadable,
    };
    (SettingsStore::open(Box::new(flash)), shared)
}

/// The store that the next boot opens over the sectors that `shared` holds.
fn reopened(shared: &Rc<RefCell<[Vec<u8>; 2]>>) -> SettingsStore {
    opened(shared.borrow().clone(), None).0
}

/// TARGET-02: a record this firmware cannot read keeps its control token, which the store reads
/// from the record's JSON alone, and not the older record's, so that the record never lowers the
/// access its owner set; a record that names no token gives none. Why the firmware cannot read a
/// record quotes no value it holds, since a value may be a password or a token: for a port given as
/// a text, which serde's own message quotes, the reason says where the value is, at the text's
/// closing quote, the 69th character. Catches a rollback to an earlier firmware that dropped the
/// token, after which any client over USB acted as Admin; the older record's token taken; and a
/// stored secret sent with the reason to `device.get` and to every refused install.
#[test]
fn a_record_this_firmware_cannot_read_keeps_its_token_and_quotes_no_value() {
    let older = sector(br#"{"control":{"token":"an-older-token-16"}}"#, 1);
    let newer = sector(
        br#"{"control":{"token":"a-newer-token-of-16","port":"a-secret-in-a-text"},"later":{}}"#,
        2,
    );
    let (store, _) = opened([older.clone(), newer], None);
    assert_eq!(
        store.control_token().as_deref(),
        Some("a-newer-token-of-16")
    );
    let why = "the stored settings of sequence 2 cannot be read: a value of a form this firmware \
               does not read, at line 1 column 69";
    assert_eq!(store.settings(), Err(String::from(why)));
    assert_eq!(store.trusted_keys(), Err(String::from(why)));

    let without = sector(br#"{"signing":{"trusted_keys":[]},"later":{}}"#, 3);
    let (store, _) = opened([older, without], None);
    assert_eq!(store.control_token(), None);
}

/// TARGET-02: a sector that the flash cannot read may hold the newest record, so the settings and
/// the trusted keys cannot be read, naming the sector, while the control token is that of the
/// record the store reads. Storing settings writes that sector with the next sequence, after which
/// they read, and they are the newest at the next boot, also beside an erased sector. Catches a
/// sector that cannot be read taken as erased, on which the other record, or none, held the
/// settings and a chip without keys checked no signature (specification 44 §5.11); and settings
/// stored into the erased sector, which the record of sequence 9 outranked at the next boot.
#[test]
fn a_sector_the_flash_cannot_read_leaves_the_settings_unreadable_until_stored() {
    let readable = sector(br#"{"control":{"token":"a-token-of-sixteen"}}"#, 4);
    let unread = sector(br#"{"control":{"token":"a-token-of-sixteen"}}"#, 9);
    let settings = DeviceSettings::from_value(&plant()).expect("the settings read");

    let (mut store, shared) = opened([readable, unread.clone()], Some(1));
    let why = String::from("the flash cannot read sector 1 of the device settings");
    assert_eq!(store.settings(), Err(why.clone()));
    assert_eq!(store.trusted_keys(), Err(why));
    assert_eq!(store.control_token().as_deref(), Some("a-token-of-sixteen"));
    assert_eq!(store.store(&settings), Ok(5));
    assert_eq!(store.settings(), Ok(Some((5, settings.clone()))));
    assert_eq!(
        reopened(&shared).settings(),
        Ok(Some((5, settings.clone())))
    );

    let (mut store, shared) = opened([vec![0xFF; 4_096], unread], Some(1));
    assert_eq!(store.control_token(), None);
    assert_eq!(store.store(&settings), Ok(1));
    assert_eq!(reopened(&shared).settings(), Ok(Some((1, settings))));
}

/// TARGET-02: `device.set` over a newest record that this firmware cannot read writes the other
/// sector with the next sequence, so the settings it stores are the newest at the next boot, and
/// the record it cannot read stays whole until they are. Catches the store starting again at
/// sequence 1, after which the chip read the record of sequence 2 again at the next boot, and
/// settings written over that record, which a write that power ended would lose for the older
/// record.
#[test]
fn settings_stored_over_a_record_this_firmware_cannot_read_are_the_newest() {
    let older = sector(br#"{"control":{"token":"an-older-token-16"}}"#, 1);
    let newer = sector(
        br#"{"control":{"token":"a-newer-token-of-16"},"later":{}}"#,
        2,
    );
    let (mut store, shared) = opened([older, newer.clone()], None);
    let settings = DeviceSettings::from_value(&plant()).expect("the settings read");
    assert_eq!(store.store(&settings), Ok(3));
    assert!(
        shared.borrow()[1] == newer,
        "the record it cannot read stays whole"
    );
    assert_eq!(reopened(&shared).settings(), Ok(Some((3, settings))));
}

/// TARGET-02: a record as this release writes it, every setting set, in the order of its fields,
/// reads in every later release, since a release that cannot read the newest record admits no
/// program until its owner stores the settings again. The last assertion holds while a release
/// writes the same text; one that writes another keeps this text and its reading. Catches a setting
/// renamed, removed or given another form.
#[test]
fn a_record_of_this_release_reads_in_every_later_one() {
    let text = concat!(
        r#"{"device":{"name":"press-4"},"#,
        r#""network":{"wifi":{"ssid":"Plant","password":"a-wifi-password","#,
        r#""address":"192.168.1.40/24","gateway":"192.168.1.1","dns":["192.168.1.1"],"#,
        r#""country":"SE"},"ethernet":{"address":"dhcp"}},"#,
        r#""control":{"token":"a-token-of-sixteen","port":9902},"#,
        r#""bluetooth":{"enabled":true},"time":{"server":"pool.ntp.org"},"#,
        r#""signing":{"trusted_keys":["#,
        r#""00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff"]},"#,
        r#""hardware":{"crystal_hz":40000000,"ethernet_phy":"lan8720"}}"#,
    );
    let expected = DeviceSettings {
        device: DeviceSection {
            name: Some("press-4".to_string()),
        },
        network: NetworkSection {
            wifi: Some(WifiSettings {
                ssid: "Plant".to_string(),
                password: "a-wifi-password".to_string(),
                address: Some("192.168.1.40/24".to_string()),
                gateway: Some("192.168.1.1".to_string()),
                dns: vec!["192.168.1.1".to_string()],
                country: Some("SE".to_string()),
            }),
            ethernet: Some(AddressSettings {
                address: Some("dhcp".to_string()),
                gateway: None,
                dns: Vec::new(),
            }),
        },
        control: ControlSection {
            token: Some("a-token-of-sixteen".to_string()),
            port: Some(9902),
        },
        bluetooth: Some(BluetoothSection { enabled: true }),
        time: TimeSection {
            server: Some("pool.ntp.org".to_string()),
        },
        signing: SigningSection {
            trusted_keys: vec![KEY.to_string()],
        },
        hardware: HardwareSection {
            crystal_hz: Some(40_000_000),
            ethernet_phy: Some("lan8720".to_string()),
        },
    };
    assert_eq!(
        decode(&sector(text.as_bytes(), 7)),
        Some((7, Ok(expected.clone())))
    );
    assert_eq!(serde_json::to_string(&expected).expect("the text"), text);
}
