use super::*;

fn stored() -> toml::Value {
    toml::from_str("broker='127.0.0.1:1883'\nusername='plant'\npassword='private-value'").unwrap()
}

fn projected(stored: &toml::Value) -> toml::Value {
    let mut value = stored.clone();
    redact(&mut value);
    value
}

#[test]
fn mqtt_retention_binds_destination_identity_and_policy() {
    let stored = stored();
    for (key, value) in [
        ("broker", toml::Value::String("localhost:1883".into())),
        ("broker", toml::Value::String("127.0.0.1:1884".into())),
        ("username", toml::Value::String("other-user".into())),
        ("client_id", toml::Value::String("other-client".into())),
        ("allow_insecure_remote", toml::Value::Boolean(true)),
    ] {
        for driver in ["mqtt", "mqtt-tcp"] {
            let mut requested = projected(&stored);
            requested
                .as_table_mut()
                .unwrap()
                .insert(key.into(), value.clone());
            let error = check(driver, &requested, Some(&stored))
                .unwrap_err()
                .to_string();
            assert!(!error.contains("private-value"));
            requested
                .as_table_mut()
                .unwrap()
                .insert("password".into(), toml::Value::String("replacement".into()));
            check(driver, &requested, Some(&stored)).unwrap();
        }
    }
}

#[test]
fn mqtt_retention_allows_operational_edits_and_effective_defaults() {
    let stored = stored();
    let mut requested = projected(&stored);
    requested.as_table_mut().unwrap().insert(
        "broker".into(),
        toml::Value::String("mqtt://127.0.0.1:1883".into()),
    );
    requested
        .as_table_mut()
        .unwrap()
        .insert("tls".into(), toml::Value::Boolean(false));
    requested
        .as_table_mut()
        .unwrap()
        .insert("allow_insecure_remote".into(), toml::Value::Boolean(false));
    requested
        .as_table_mut()
        .unwrap()
        .insert("topic_in".into(), toml::Value::String("new-input".into()));
    requested
        .as_table_mut()
        .unwrap()
        .insert("topic_out".into(), toml::Value::String("new-output".into()));
    requested
        .as_table_mut()
        .unwrap()
        .insert("reconnect_ms".into(), toml::Value::Integer(750));
    requested
        .as_table_mut()
        .unwrap()
        .insert("keep_alive_s".into(), toml::Value::Integer(30));
    requested
        .as_table_mut()
        .unwrap()
        .insert("on_error".into(), toml::Value::String("warn".into()));
    check("mqtt", &requested, Some(&stored)).unwrap();
}

#[test]
fn mqtt_retention_binds_tls_material_paths_and_alpn() {
    let dir = TempDirectory::new();
    let ca = dir.0.join("ca.pem");
    let other = dir.0.join("other.pem");
    std::fs::write(&ca, b"fixture CA material").unwrap();
    std::fs::write(&other, b"fixture CA material").unwrap();
    let mut stored = stored();
    stored
        .as_table_mut()
        .unwrap()
        .insert("tls".into(), toml::Value::Boolean(true));
    stored.as_table_mut().unwrap().insert(
        "tls_ca_path".into(),
        toml::Value::String(ca.to_string_lossy().into_owned()),
    );
    let requested = projected(&stored);
    check("mqtt", &requested, Some(&stored)).unwrap();
    let mut changed_path = requested.clone();
    changed_path.as_table_mut().unwrap().insert(
        "tls_ca_path".into(),
        toml::Value::String(other.to_string_lossy().into_owned()),
    );
    assert!(check("mqtt", &changed_path, Some(&stored)).is_err());
    let mut alpn = requested.clone();
    alpn.as_table_mut().unwrap().insert(
        "tls_alpn".into(),
        toml::Value::Array(vec![toml::Value::String("mqtt".into())]),
    );
    assert!(check("mqtt", &alpn, Some(&stored)).is_err());
    let mut downgraded = requested.clone();
    downgraded.as_table_mut().unwrap().remove("tls_ca_path");
    downgraded
        .as_table_mut()
        .unwrap()
        .insert("tls".into(), toml::Value::Boolean(false));
    assert!(check("mqtt", &downgraded, Some(&stored)).is_err());
    let mut mtls = requested;
    mtls.as_table_mut().unwrap().insert(
        "tls_client_cert_path".into(),
        toml::Value::String(ca.to_string_lossy().into_owned()),
    );
    mtls.as_table_mut().unwrap().insert(
        "tls_client_key_path".into(),
        toml::Value::String(other.to_string_lossy().into_owned()),
    );
    assert!(check("mqtt", &mtls, Some(&stored)).is_err());
}

#[test]
fn unknown_driver_requires_the_complete_original_projection() {
    let stored: toml::Value = toml::from_str("broker='original'\npassword='private-value'\n[credentials]\nendpoint='original'\ntoken='other-private-value'").unwrap();
    let projection = projected(&stored);
    check("custom", &projection, Some(&stored)).unwrap();
    let mut modified = projection.clone();
    modified
        .as_table_mut()
        .unwrap()
        .insert("broker".into(), toml::Value::String("other".into()));
    assert!(check("custom", &modified, Some(&stored)).is_err());
    let mut modified = projection;
    modified.as_table_mut().unwrap().insert(
        "credentials".into(),
        toml::from_str("endpoint='other'\ntoken='replacement'").unwrap(),
    );
    assert!(check("custom", &modified, Some(&stored)).is_err());
    modified
        .as_table_mut()
        .unwrap()
        .insert("password".into(), toml::Value::String("replacement".into()));
    check("custom", &modified, Some(&stored)).unwrap();
}

/// A marker that stands for an empty stored secret keeps no credential, so the save needs no
/// unchanged authentication context (specification 11, I/O configuration routes): Hardware's
/// MQTT driver without credentials, whose stored empty password every read gives as the marker,
/// is saved with a changed topic, and with a changed broker. The driver's rules refuse its stored
/// empty user name, and until checklist G527 the save was refused as a changed authentication
/// context. For any driver, a marker for a stored secret that is not empty still needs the stored
/// context.
#[test]
fn a_marker_for_an_empty_stored_secret_keeps_no_credential() {
    let stored: toml::Value = toml::from_str(
        "broker='127.0.0.1:1883'\nclient_id=''\nusername=''\npassword=''\ntopic_in='line2/in'",
    )
    .unwrap();
    let mut requested = projected(&stored);
    assert_eq!(
        requested.get("password").and_then(toml::Value::as_str),
        Some(SECRET_MARKER)
    );
    requested
        .as_table_mut()
        .unwrap()
        .insert("topic_in".into(), toml::Value::String("line2/in-c".into()));
    check("mqtt", &requested, Some(&stored)).unwrap();
    requested.as_table_mut().unwrap().insert(
        "broker".into(),
        toml::Value::String("127.0.0.1:1884".into()),
    );
    check("mqtt", &requested, Some(&stored)).unwrap();

    // Any driver: a marker for a token that is stored keeps it, so a changed broker is refused,
    // and one for an empty stored token keeps nothing.
    for (token, kept) in [("private-value", true), ("", false)] {
        let stored: toml::Value =
            toml::from_str(&format!("broker='original'\ntoken='{token}'")).unwrap();
        let mut moved = projected(&stored);
        moved
            .as_table_mut()
            .unwrap()
            .insert("broker".into(), toml::Value::String("other".into()));
        assert_eq!(
            check("custom", &moved, Some(&stored)).is_err(),
            kept,
            "token '{token}'"
        );
    }
}

struct TempDirectory(std::path::PathBuf);

impl TempDirectory {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        loop {
            let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = trust_test_support::unique_temp_path(&format!(
                "trust-io-context-{}-{next}",
                std::process::id()
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create fixture: {error}"),
            }
        }
    }
}

impl Drop for TempDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A form's empty client identifier is no change of the authentication context (specification 11,
/// I/O configuration routes): Hardware sends the field empty, as its defaults give it, for an MQTT
/// driver whose stored file has none, and the save keeps the stored password. A stored empty
/// identifier, which an older save wrote, stays the same context, while a filled identifier that
/// the stored driver lacks is a changed one. Until the review of checklist G527 the empty field was
/// compared as an identifier, so every such save was refused.
#[test]
fn a_forms_empty_client_id_is_no_change_of_context() {
    let stored: toml::Value = toml::from_str(
        "broker='127.0.0.1:1883'\nusername='plant'\npassword='secret'\ntopic_in='line2/in'",
    )
    .unwrap();
    let mut requested = projected(&stored);
    let table = requested.as_table_mut().unwrap();
    table.insert("client_id".into(), toml::Value::String(String::new()));
    table.insert("topic_in".into(), toml::Value::String("line2/in-c".into()));
    check("mqtt", &requested, Some(&stored)).unwrap();

    let mut older = stored.clone();
    older
        .as_table_mut()
        .unwrap()
        .insert("client_id".into(), toml::Value::String(String::new()));
    check("mqtt", &requested, Some(&older)).unwrap();

    requested
        .as_table_mut()
        .unwrap()
        .insert("client_id".into(), toml::Value::String("plc-2".into()));
    assert!(check("mqtt", &requested, Some(&stored)).is_err());
}

/// [`restore`] puts back the stored value of each secret-valued parameter that comes as the
/// marker, at any depth and by its key in any case, in a table within a list by the table's place;
/// a stored secret that is itself the marker, or empty, comes back as it is, and a marker of a
/// parameter that is not secret-valued stays. It names the parameters that held a marker, and
/// refuses a marker that has nothing stored at its place by the parameter that holds it
/// (specification 11, I/O configuration routes and communication apply mutation). Wrong behaviour
/// caught: a restore of the top level only, by a key's exact case, or from another place of a list;
/// one that replaces a value that is not secret; and one that keeps a marker with nothing stored.
#[test]
fn restore_puts_back_each_stored_secret_at_its_place() {
    let stored: toml::Value = toml::from_str(
        "Password = 'top'\nnote = 'plain'\ntoken = ''\n\
         [[connections]]\nendpoint = 'a'\nauth = { password = 'first' }\n\
         [[connections]]\nendpoint = 'b'\nauth = { password = '<redacted>' }\n",
    )
    .unwrap();
    let mut requested: toml::Value = toml::from_str(
        "Password = '<redacted>'\nnote = '<redacted>'\ntoken = '<redacted>'\n\
         [[connections]]\nendpoint = 'a'\nauth = { password = '<redacted>' }\n\
         [[connections]]\nendpoint = 'b'\nauth = { password = '<redacted>' }\n",
    )
    .unwrap();
    let mut kept = restore(&mut requested, Some(&stored)).unwrap();
    kept.sort();
    assert_eq!(kept, ["Password", "connections", "token"]);
    let expected: toml::Value = toml::from_str(
        "Password = 'top'\nnote = '<redacted>'\ntoken = ''\n\
         [[connections]]\nendpoint = 'a'\nauth = { password = 'first' }\n\
         [[connections]]\nendpoint = 'b'\nauth = { password = '<redacted>' }\n",
    )
    .unwrap();
    assert_eq!(requested, expected);

    let mut typed: toml::Value = toml::from_str("Password = 'n3w'\nnote = 'plain'").unwrap();
    assert_eq!(restore(&mut typed, Some(&stored)), Ok(Vec::new()));
    assert_eq!(typed["Password"].as_str(), Some("n3w"));

    let mut third: toml::Value = toml::from_str(
        "[[connections]]\nendpoint = 'a'\nauth = { password = 'typed' }\n\
         [[connections]]\nendpoint = 'b'\nauth = { password = 'typed' }\n\
         [[connections]]\nendpoint = 'c'\nauth = { password = '<redacted>' }\n",
    )
    .unwrap();
    assert_eq!(
        restore(&mut third, Some(&stored)),
        Err("connections".to_owned())
    );
    let mut added: toml::Value = toml::from_str("password = '<redacted>'").unwrap();
    assert_eq!(restore(&mut added, None), Err("password".to_owned()));
}
