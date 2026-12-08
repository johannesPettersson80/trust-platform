//! A save of the I/O configuration applies each driver as a connection form does (specification
//! 11, I/O configuration routes; specification 32 §2 and §3).

use super::*;

fn driver(name: &str, params: &str, enabled: bool) -> IoDriverConfig {
    IoDriverConfig {
        name: name.into(),
        params: toml::from_str(params).expect("parameters"),
        enabled,
    }
}

/// The MQTT parameters that Hardware's module sends for a broker without credentials: every field
/// of its form, the empty client identifier, user name and password among them (checklist G527).
const HARDWARE_MQTT: &str = r#"
broker = "127.0.0.1:1883"
client_id = ""
topic_in = "line2/in"
topic_out = "line2/out"
username = ""
password = ""
tls = false
allow_insecure_remote = false
reconnect_ms = 500
keep_alive_s = 5
"#;

/// Hardware's MQTT module, saved: the empty client identifier, user name and password are left
/// out and every other value stays, so the driver is one that the runtime accepts. Wrong behaviour
/// caught: the three written (until checklist G527, and the driver's rules refuse the empty user
/// name), another value dropped, and the save refused.
#[test]
fn a_forms_empty_mqtt_credentials_are_left_out_and_the_driver_is_accepted() {
    let mut drivers = vec![driver("mqtt", HARDWARE_MQTT, true)];
    apply_drivers(&mut drivers).expect("the driver that the runtime accepts");
    let expected: toml::Value = toml::from_str(
        r#"
broker = "127.0.0.1:1883"
topic_in = "line2/in"
topic_out = "line2/out"
tls = false
allow_insecure_remote = false
reconnect_ms = 500
keep_alive_s = 5
"#,
    )
    .unwrap();
    assert_eq!(drivers[0].params, expected);
}

/// An MQTT driver of a broker that takes a user name alone: the empty password stays beside the
/// user name, in the parameters and in a text, so the pair is whole and the driver is accepted
/// (specification 32 §3). Wrong behaviour caught: the empty password left out as a form's empty
/// field, and the save refused for a user name without its password.
#[test]
fn an_empty_password_beside_a_user_name_is_kept() {
    let alone = "broker = \"127.0.0.1:1883\"\nusername = \"device-7\"\npassword = \"\"\n";
    let mut drivers = vec![driver("mqtt", alone, true)];
    apply_drivers(&mut drivers).expect("the driver that the runtime accepts");
    assert_eq!(
        drivers[0].params,
        toml::from_str::<toml::Value>(alone).unwrap()
    );

    let text = format!("[[io.drivers]]\nname = \"mqtt\"\n\n[io.drivers.params]\n{alone}");
    assert_eq!(
        apply_text(&text).expect("the driver that the runtime accepts"),
        text
    );
}

/// A driver that one of its rules refuses is refused with that refusal, `<driver>: <key>:
/// <reason>`: an MQTT keep-alive above 65,535 s (specification 32 §2) and a Modbus/TCP timeout of
/// 0 ms (specification 11 §6.5: at least 1). Wrong behaviour caught: the save written, and a
/// refusal that does not name the driver and the key.
#[test]
fn a_driver_that_a_rule_refuses_is_refused_with_that_refusal() {
    for (name, params, named) in [
        (
            "mqtt",
            "broker = \"127.0.0.1:1883\"\nkeep_alive_s = 65536\n",
            "mqtt: keep_alive_s:",
        ),
        (
            "modbus-tcp",
            "address = \"127.0.0.1:1502\"\ntimeout_ms = 0\n",
            "modbus-tcp: timeout_ms:",
        ),
    ] {
        let mut drivers = vec![driver(name, params, true)];
        let error = apply_drivers(&mut drivers)
            .expect_err("a refused driver")
            .to_string();
        assert!(error.contains(named), "{error}");
    }
}

/// The check reads the parameters as a chip does and opens no file that they name: an MQTT
/// driver whose CA file is not there is saved, while `validate`, which the runtime's start and
/// `trust-runtime validate` use, reads the file and refuses it. Wrong behaviour caught: a save
/// refused for a TLS path that the runtime resolves where it runs.
#[test]
fn the_check_opens_no_file_that_the_parameters_name() {
    let params = "broker = \"mqtts://127.0.0.1:8883\"\ntls_ca_path = \"certs/not-here-ca.pem\"\n";
    let mut drivers = vec![driver("mqtt", params, true)];
    apply_drivers(&mut drivers).expect("the parameters by the rules");
    let error = IoDriverRegistry::default_registry()
        .validate("mqtt", &drivers[0].params)
        .expect_err("validate reads the CA file")
        .to_string();
    assert!(error.contains("tls_ca_path"), "{error}");
}

/// A disabled driver is not checked, as the runtime does not start it: the save keeps it as it is.
#[test]
fn a_disabled_driver_is_not_checked() {
    let mut drivers = vec![driver(
        "mqtt",
        "broker = \"127.0.0.1:1883\"\nkeep_alive_s = 65536\n",
        false,
    )];
    apply_drivers(&mut drivers).expect("a disabled driver is kept as it is");
}

/// The text that standalone Settings writes, its drivers in one inline array: the empty optional
/// values are left out of each driver, and the comment and every other value stay. Wrong behaviour
/// caught: the empty values written, the comment or another key lost.
#[test]
fn a_text_save_leaves_out_each_drivers_empty_optional_values_and_keeps_the_rest() {
    let text = "# Line 2.\n[io]\ndrivers = [\n  { name = \"mqtt\", params = { broker = \"127.0.0.1:1883\", client_id = \"\", username = \"\", password = \"\", topic_in = \"line2/in\" } },\n  { name = \"modbus-tcp\", params = { address = \"127.0.0.1:1502\", unit_id = 1 } },\n]\n\n[[io.safe_state]]\naddress = \"%QX0.0\"\nvalue = \"FALSE\"\n";
    let applied = apply_text(text).expect("the drivers that the runtime accepts");
    assert!(applied.starts_with("# Line 2.\n"), "{applied}");
    let parsed: toml::Value = toml::from_str(&applied).unwrap();
    let mqtt: toml::Value =
        toml::from_str("broker = \"127.0.0.1:1883\"\ntopic_in = \"line2/in\"\n").unwrap();
    let modbus: toml::Value =
        toml::from_str("address = \"127.0.0.1:1502\"\nunit_id = 1\n").unwrap();
    assert_eq!(parsed["io"]["drivers"][0]["params"], mqtt);
    assert_eq!(parsed["io"]["drivers"][1]["params"], modbus);
    assert_eq!(
        parsed["io"]["safe_state"][0]["address"].as_str(),
        Some("%QX0.0")
    );
}

/// The text form of Hardware's G527 file, one driver per `[[io.drivers]]` table: the empty values
/// are left out, so the driver is accepted; and a text whose enabled driver a rule refuses is
/// refused with that refusal, while the same driver disabled is kept.
#[test]
fn a_text_save_applies_each_driver_as_a_form_does() {
    let hardware = format!("[[io.drivers]]\nname = \"mqtt\"\n\n[io.drivers.params]{HARDWARE_MQTT}");
    let applied = apply_text(&hardware).expect("the driver that the runtime accepts");
    let parsed: toml::Value = toml::from_str(&applied).unwrap();
    let params = parsed["io"]["drivers"][0]["params"].as_table().unwrap();
    for key in ["client_id", "username", "password"] {
        assert!(!params.contains_key(key), "{key} is left out: {applied}");
    }

    let refused = "[[io.drivers]]\nname = \"mqtt\"\n\n[io.drivers.params]\nbroker = \"127.0.0.1:1883\"\nkeep_alive_s = 65536\n";
    let error = apply_text(refused)
        .expect_err("a refused driver")
        .to_string();
    assert!(error.contains("mqtt: keep_alive_s:"), "{error}");
    let disabled = refused.replace("name = \"mqtt\"\n", "name = \"mqtt\"\nenabled = false\n");
    apply_text(&disabled).expect("a disabled driver is kept as it is");
}
