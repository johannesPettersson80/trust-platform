//! A chip's trusted keys, which it reads from its device settings at boot (specification 44 §5.11;
//! specification 34 TARGET-02): the keys it reads, and settings or a key that it cannot read, on
//! which it admits no program and keeps the control token its owner set.

use alloc::format;
use alloc::string::ToString;

use trust_runtime_core::native::program::Refusal;
use trust_runtime_core::native::signature::SignatureError;

use super::*;

/// The 64 digits of a signer's Ed25519 key, whose bytes are 0x00, 0x11, … 0xFF, then the same
/// again.
const KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

/// A sector that holds `text` as the record of sequence `sequence`, the magic `TRSTDS01` first
/// (TARGET-02), and is erased after it.
fn sector(text: &str, sequence: u32) -> Vec<u8> {
    let mut sector = crate::flash_record::encode(b"TRSTDS01", sequence, text.as_bytes(), 4_096)
        .expect("the record fits");
    sector.resize(4_096, 0xFF);
    sector
}

/// A chip that booted with `sectors` as its two settings sectors.
fn booted(sectors: [Vec<u8>; 2]) -> ChipPlatform<TestChip, CountingWatchdog> {
    platform_with(reset_of(ResetCauseName::PowerOn, "", 1))
        .with_device_settings(Box::new(MemorySectors(sectors)))
}

/// A `status` request over USB, a local link, carrying `auth`.
fn status_over_usb(
    platform: &ChipPlatform<TestChip, CountingWatchdog>,
    auth: Option<&str>,
) -> Result<AccessRole, AuthFailure> {
    let request = ControlRequest {
        id: 1,
        r#type: String::from("status"),
        params: None,
        auth: auth.map(String::from),
        request_id: None,
    };
    platform.request_role(&request, None)
}

/// A chip whose device settings name a trusted key reads it at boot, admits against it and says
/// `signature: trusted`; a chip without device settings names no key and says `none`
/// (specification 44 §5.11). The second entry, the key's 64 digits twice, is a pair whose SLH-DSA
/// key has the same bytes. Catches keys that stay in the settings and never reach admission, so
/// that a chip set to trust a key would still run unsigned programs.
#[test]
fn a_chip_trusts_the_keys_its_device_settings_name_and_says_so() {
    let text = format!(r#"{{"signing":{{"trusted_keys":["{KEY}","{KEY}{KEY}"]}}}}"#);
    let platform = booted([sector(&text, 1), alloc::vec![0xFF; 4_096]]);
    let ed25519: [u8; 32] =
        core::array::from_fn(|index| 0x11 * u8::try_from(index % 16).expect("a digit"));
    let alone = TrustedKey::Signer {
        ed25519,
        slh_dsa: None,
    };
    let pair = TrustedKey::Signer {
        ed25519,
        slh_dsa: Some(ed25519),
    };
    assert_eq!(
        StatusPort::device_descriptor(&platform).trusted_keys,
        [alone, pair]
    );
    assert_eq!(StatusPort::signature(&platform), "trusted");

    let bare = platform_with(reset_of(ResetCauseName::PowerOn, "", 1));
    assert_eq!(StatusPort::device_descriptor(&bare).trusted_keys, []);
    assert_eq!(StatusPort::signature(&bare), "none");
}

/// A chip whose stored list holds a key it cannot read, here of 130 digits, as a later firmware's
/// key form might be, holds one entry that names the key, on which every admission refuses
/// (specification 44 §5.11), and says `signature: trusted`, as a computer whose `device.toml`
/// cannot be read does; the record itself reads, so the chip keeps its other settings. Catches the
/// key skipped, which left the chip trusting fewer signers than its owner set, or none, when it
/// checked no signature at all.
#[test]
fn a_chip_that_cannot_read_a_trusted_key_admits_no_program_and_names_it() {
    let later = format!("{KEY}{KEY}ab");
    let text = format!(
        r#"{{"control":{{"token":"a-token-of-sixteen"}},"signing":{{"trusted_keys":["{KEY}","{later}"]}}}}"#
    );
    let platform = booted([sector(&text, 1), alloc::vec![0xFF; 4_096]]);
    let trusted = StatusPort::device_descriptor(&platform).trusted_keys;
    let [TrustedKey::Unreadable(why)] = trusted else {
        panic!("{trusted:?}");
    };
    let named = format!("signing.trusted_keys: '{later}' is not 64 or 128 hexadecimal digits");
    assert_eq!(*why, named);
    assert_eq!(
        Refusal::Signature(SignatureError::Unreadable(why)).to_string(),
        format!("the device admits no program, since it cannot read its trusted keys: {named}")
    );
    assert_eq!(StatusPort::signature(&platform), "trusted");
    assert_eq!(platform.token.as_deref(), Some("a-token-of-sixteen"));
}

/// A chip whose newer settings record it cannot read, as one that a later firmware stored with a
/// setting this one does not know, does not take the older record's settings, whose control token
/// and trusted keys its owner has since replaced, and of the newer keeps only the control token,
/// which it reads from the record's JSON alone (specification 34 TARGET-02; specification 11
/// §6.9.6): a request over USB must carry that token, and the older one is refused. It admits no
/// program, naming why with the record's sequence, says `signature: trusted`, starts no network,
/// and `device.get` answers with the same reason; settings stored over USB take the next sequence
/// and read. Catches the older record winning, which revived a replaced token and here an empty
/// list, on which the chip checked no signature; the token dropped, on which any client over USB
/// acted as Admin; and settings stored below the record's sequence, which the next boot passed
/// over.
#[test]
fn a_chip_that_cannot_read_its_newest_settings_keeps_its_token_and_admits_no_program() {
    let older = sector(r#"{"control":{"token":"an-older-token-16"}}"#, 1);
    let newer = format!(
        r#"{{"control":{{"token":"a-newer-token-16"}},"network":{{"wifi":{{"ssid":"Plant"}}}},"signing":{{"trusted_keys":["{KEY}"]}},"later":{{"setting":true}}}}"#
    );
    let platform = booted([older, sector(&newer, 2)]);
    let trusted = StatusPort::device_descriptor(&platform).trusted_keys;
    let [TrustedKey::Unreadable(why)] = trusted else {
        panic!("{trusted:?}");
    };
    assert!(
        why.starts_with("the stored settings of sequence 2 cannot be read: unknown field `later`"),
        "{why}"
    );
    assert_eq!(StatusPort::signature(&platform), "trusted");
    assert_eq!(platform.token.as_deref(), Some("a-newer-token-16"));
    assert!(!platform.token_required);
    assert_eq!(
        status_over_usb(&platform, None),
        Err(AuthFailure::MissingToken)
    );
    assert_eq!(
        status_over_usb(&platform, Some("an-older-token-16")),
        Err(AuthFailure::InvalidToken)
    );
    assert_eq!(
        status_over_usb(&platform, Some("a-newer-token-16")),
        Ok(AccessRole::Admin)
    );
    assert_eq!(platform.stored_settings(), None);
    assert_eq!(
        DevicePort::device_settings(&platform),
        Err(String::from(*why))
    );

    let settings = DeviceSettings::from_value(&serde_json::json!({
        "control": {"token": "a-newer-token-16"},
        "signing": {"trusted_keys": [KEY]},
    }))
    .expect("the settings read");
    assert_eq!(
        DevicePort::store_device_settings(&platform, &settings),
        Ok(3)
    );
    assert_eq!(
        DevicePort::device_settings(&platform),
        Ok(Some((3, settings)))
    );
}
