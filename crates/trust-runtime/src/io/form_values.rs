//! A connection form's values as a driver reads them. A form sends each of its fields, and an
//! optional field that the user left empty gives no value: the driver gets the parameters without
//! it (specification 11, `comm.apply` and the I/O configuration routes; specification 32 §2 and
//! §3).

/// The optional parameters that a form leaves out where their value is a blank string.
const EMPTY_OPTIONAL_KEYS: [&str; 15] = [
    "ams_net_id",
    "client_id",
    "username",
    "password",
    "tls_ca_path",
    "tls_client_cert_path",
    "tls_client_key_path",
    "auth_token",
    "host_group",
    "note",
    "vendor_name",
    "product_code",
    "revision",
    "tx",
    "rx",
];

/// Whether a form leaves out the parameter `key` whose value is `value`, among parameters whose
/// user name is `user_name`, where the driver that the form replaces holds `stored` for `key`: an
/// optional parameter whose value is a blank string, with two exceptions.
///
/// - A password beside a user name is the password: a broker that takes a user name alone gets an
///   empty password (specification 32 §3), and the user name without one is refused.
/// - A client identifier stays blank where the stored one is blank: `client_id = ""` asks the
///   broker for an identifier (specification 32 §3), and a form cannot show that value apart from
///   a field left empty, so a save keeps it.
pub(crate) fn is_empty_optional(
    key: &str,
    value: Option<&str>,
    user_name: Option<&str>,
    stored: Option<&str>,
) -> bool {
    let blank = |text: &str| text.trim().is_empty();
    EMPTY_OPTIONAL_KEYS.contains(&key)
        && value.is_some_and(blank)
        && !(key == "password" && user_name.is_some_and(|name| !blank(name)))
        && !(key == "client_id" && stored.is_some_and(blank))
}

/// Removes from the parameter table `value` each parameter that a form leaves out, where the
/// driver that the form replaces has the parameters `stored` ([`is_empty_optional`]).
pub(crate) fn strip_empty_optional_values(value: &mut toml::Value, stored: Option<&toml::Value>) {
    let Some(table) = value.as_table_mut() else {
        return;
    };
    let user_name = table.get("username").and_then(toml::Value::as_str);
    let stored_value = |key: &str| stored.and_then(|stored| stored.get(key)?.as_str());
    let empty: Vec<String> = table
        .iter()
        .filter(|(key, value)| is_empty_optional(key, value.as_str(), user_name, stored_value(key)))
        .map(|(key, _)| key.clone())
        .collect();
    for key in empty {
        table.remove(&key);
    }
    // A blank client identifier that stays is the stored `client_id = ""` (specification 32 §3),
    // not the blanks typed into the field, which would name the session with spaces.
    if let Some(client_id) = table.get_mut("client_id")
        && client_id
            .as_str()
            .is_some_and(|text| text.trim().is_empty())
    {
        *client_id = toml::Value::String(String::new());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A form's empty MQTT credentials and client identifier are left out, and every other value
    /// stays, an empty one of another key and a filled credential among them. A rule that dropped
    /// every empty string, or none, or a filled password, fails here.
    #[test]
    fn a_forms_empty_optional_values_are_left_out_and_the_rest_stays() {
        let mut params: toml::Value = toml::from_str(
            "broker = \"127.0.0.1:1883\"\nclient_id = \"\"\nusername = \" \"\npassword = \"\"\n\
             topic_in = \"\"\ntls_ca_path = \"certs/ca.pem\"\n",
        )
        .unwrap();
        strip_empty_optional_values(&mut params, None);
        let expected: toml::Value = toml::from_str(
            "broker = \"127.0.0.1:1883\"\ntopic_in = \"\"\ntls_ca_path = \"certs/ca.pem\"\n",
        )
        .unwrap();
        assert_eq!(params, expected);

        let mut filled: toml::Value =
            toml::from_str("username = \"plant\"\npassword = \"secret\"\n").unwrap();
        let before = filled.clone();
        strip_empty_optional_values(&mut filled, None);
        assert_eq!(filled, before);
    }

    /// Each key that specification 11 (I/O configuration routes) names is left out where a form
    /// leaves it blank, written here from the specification's own list, and a blank value of a key
    /// that it does not name stays. Wrong behaviour caught: a key missing from the list, whose
    /// blank field the save then writes (the review of checklist G527 found the other tests read
    /// three of the twelve keys), and a key added that a driver needs blank.
    #[test]
    fn every_key_that_the_specification_names_is_left_out_when_blank() {
        for key in [
            "client_id",
            "username",
            "password",
            "tls_ca_path",
            "tls_client_cert_path",
            "tls_client_key_path",
            "auth_token",
            "host_group",
            "note",
            "vendor_name",
            "product_code",
            "revision",
        ] {
            assert!(is_empty_optional(key, Some(""), None, None), "{key}");
            assert!(is_empty_optional(key, Some("  "), None, None), "{key}");
            assert!(!is_empty_optional(key, Some("x"), None, None), "{key}");
            assert!(!is_empty_optional(key, None, None, None), "{key}");
        }
        for key in [
            "broker", "topic_in", "address", "adapter", "tls_alpn", "name",
        ] {
            assert!(!is_empty_optional(key, Some(""), None, None), "{key}");
        }
    }

    /// A form's empty password is left out only where no user name is given: beside a user name
    /// it is the password, as a broker that takes a user name alone needs (specification 32 §3).
    /// A rule that left it out there gave the user name without its password, a pair that the
    /// driver's rules refuse; one that kept it without a user name gave a password alone.
    #[test]
    fn an_empty_password_stays_beside_a_user_name_and_only_there() {
        let mut alone: toml::Value =
            toml::from_str("username = \"device-7\"\npassword = \"\"\n").unwrap();
        let before = alone.clone();
        strip_empty_optional_values(&mut alone, None);
        assert_eq!(alone, before);

        for name in ["", " "] {
            let mut blank: toml::Value =
                toml::from_str(&format!("username = \"{name}\"\npassword = \"\"\n")).unwrap();
            strip_empty_optional_values(&mut blank, None);
            assert_eq!(
                blank,
                toml::Value::Table(Default::default()),
                "user name {name:?}"
            );
        }
        let mut no_name: toml::Value = toml::from_str("password = \" \"\n").unwrap();
        strip_empty_optional_values(&mut no_name, None);
        assert_eq!(no_name, toml::Value::Table(Default::default()));
    }

    /// A form's empty client identifier stays where the driver it replaces holds `client_id = ""`,
    /// which asks the broker for an identifier (specification 32 §3), and is left out where that
    /// driver has none or a filled one: the form cannot tell those apart, and a user who empties a
    /// filled identifier means none. A rule that always left it out turned the broker's identifier
    /// into the runtime's own; one that always kept it gave a driver without one the broker's.
    #[test]
    fn an_empty_client_id_stays_only_where_the_stored_one_is_empty() {
        let form: toml::Value =
            toml::from_str("broker = \"127.0.0.1:1883\"\nclient_id = \"\"\n").unwrap();
        let stored = |text: &str| -> toml::Value { toml::from_str(text).unwrap() };
        let mut kept = form.clone();
        strip_empty_optional_values(&mut kept, Some(&stored("client_id = \"\"\n")));
        assert_eq!(kept, form);
        // Blanks typed over the stored empty identifier keep that identifier, not a client
        // identifier of two spaces (checklist G533's review).
        let mut spaces: toml::Value =
            toml::from_str("broker = \"127.0.0.1:1883\"\nclient_id = \"  \"\n").unwrap();
        strip_empty_optional_values(&mut spaces, Some(&stored("client_id = \"\"\n")));
        assert_eq!(spaces, form);

        let without: toml::Value = toml::from_str("broker = \"127.0.0.1:1883\"\n").unwrap();
        for stored_text in ["", "client_id = \"plc-1\"\n"] {
            let mut left_out = form.clone();
            strip_empty_optional_values(&mut left_out, Some(&stored(stored_text)));
            assert_eq!(left_out, without, "stored {stored_text:?}");
        }
        let mut no_driver = form.clone();
        strip_empty_optional_values(&mut no_driver, None);
        assert_eq!(no_driver, without);

        // Only the client identifier: another empty value is left out whatever is stored.
        let mut user: toml::Value = toml::from_str("username = \"\"\n").unwrap();
        strip_empty_optional_values(&mut user, Some(&stored("username = \"\"\n")));
        assert_eq!(user, toml::Value::Table(Default::default()));
    }
}
