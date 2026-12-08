//! A connection form's values as a driver reads them. A form sends each of its fields, and an
//! optional field that the user left empty gives no value: the driver gets the parameters without
//! it (specification 11, `comm.apply` and the I/O configuration routes; specification 32 §2 and
//! §3).

/// The optional parameters that a form leaves out where their value is a blank string.
const EMPTY_OPTIONAL_KEYS: [&str; 12] = [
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
];

/// Whether a form leaves out the parameter `key` whose value is `value`, among parameters whose
/// user name is `user_name`: an optional parameter whose value is a blank string, but not a
/// password beside a user name, which is then the password. A broker that takes a user name alone
/// gets an empty password (specification 32 §3), and the user name without one is refused.
pub(crate) fn is_empty_optional(key: &str, value: Option<&str>, user_name: Option<&str>) -> bool {
    let blank = |text: &str| text.trim().is_empty();
    EMPTY_OPTIONAL_KEYS.contains(&key)
        && value.is_some_and(blank)
        && !(key == "password" && user_name.is_some_and(|name| !blank(name)))
}

/// Removes from the parameter table `value` each parameter that a form leaves out
/// ([`is_empty_optional`]).
pub(crate) fn strip_empty_optional_values(value: &mut toml::Value) {
    let Some(table) = value.as_table_mut() else {
        return;
    };
    let user_name = table.get("username").and_then(toml::Value::as_str);
    let empty: Vec<String> = table
        .iter()
        .filter(|(key, value)| is_empty_optional(key, value.as_str(), user_name))
        .map(|(key, _)| key.clone())
        .collect();
    for key in empty {
        table.remove(&key);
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
        strip_empty_optional_values(&mut params);
        let expected: toml::Value = toml::from_str(
            "broker = \"127.0.0.1:1883\"\ntopic_in = \"\"\ntls_ca_path = \"certs/ca.pem\"\n",
        )
        .unwrap();
        assert_eq!(params, expected);

        let mut filled: toml::Value =
            toml::from_str("username = \"plant\"\npassword = \"secret\"\n").unwrap();
        let before = filled.clone();
        strip_empty_optional_values(&mut filled);
        assert_eq!(filled, before);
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
        strip_empty_optional_values(&mut alone);
        assert_eq!(alone, before);

        for name in ["", " "] {
            let mut blank: toml::Value =
                toml::from_str(&format!("username = \"{name}\"\npassword = \"\"\n")).unwrap();
            strip_empty_optional_values(&mut blank);
            assert_eq!(
                blank,
                toml::Value::Table(Default::default()),
                "user name {name:?}"
            );
        }
        let mut no_name: toml::Value = toml::from_str("password = \" \"\n").unwrap();
        strip_empty_optional_values(&mut no_name);
        assert_eq!(no_name, toml::Value::Table(Default::default()));
    }
}
