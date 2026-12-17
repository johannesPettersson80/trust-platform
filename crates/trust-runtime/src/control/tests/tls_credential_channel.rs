// Specification 11 §6.9.5 and "Communication schema, capabilities, and Test" (17 December 2026,
// G753): a client of the `tls://` endpoint on another computer that acts as Admin may send a
// connection's password, as a client on this computer may; the same client with another role, and
// an Admin over plain TCP from another computer, are refused it. Catches a channel decided before
// the role (every remote TLS client refused), a TLS client of any role trusted with secrets, and an
// Admin's plain TCP trusted.
#[test]
fn a_password_is_accepted_from_another_computer_only_from_an_admin_over_tls() {
    let mut state = control_test_state("PROGRAM Main\nEND_PROGRAM\n");
    let root = temp_dir("tls-credential-channel");
    set_project_root(&mut state, &root);
    state.auth_token = Arc::new(Mutex::new(Some(SmolStr::new("admin-token"))));
    state.control_requires_auth = true;
    let engineer = engineer_token("tls-credential-channel", &mut state);
    let apply = |id: u64, token: &str, client: &str| {
        handle_request_value(
            json!({
                "id": id,
                "type": "comm.apply",
                "auth": token,
                "params": {
                    "protocol": "mqtt",
                    "dry_run": true,
                    "params": {
                        "broker": "127.0.0.1:1883",
                        "username": "user",
                        "password": "tls-password-value",
                        "topic_in": "trust/io/in",
                        "topic_out": "trust/io/out",
                        "allow_insecure_remote": true
                    }
                }
            }),
            &state,
            Some(client),
        )
    };
    let blocked = |response: &ControlResponse| {
        let result = response.result.as_ref().expect("a structured result");
        let text = serde_json::to_string(result).expect("result json");
        assert!(
            !text.contains("tls-password-value"),
            "the password is never echoed: {text}"
        );
        result
            .get("lifecycle_effect")
            .and_then(serde_json::Value::as_str)
            == Some("blocked")
            && text.contains("Secret fields cannot be sent")
    };

    let admin_tls = apply(1, "admin-token", "tls:10.0.0.20:50200");
    assert!(
        admin_tls.ok,
        "an Admin over tls:// applies: {:?}",
        admin_tls.error
    );
    assert!(
        !blocked(&admin_tls),
        "an Admin over tls:// may send the password: {:?}",
        admin_tls.result
    );

    let engineer_tls = apply(2, &engineer, "tls:10.0.0.20:50200");
    assert!(
        engineer_tls.ok,
        "an Engineer applies: {:?}",
        engineer_tls.error
    );
    assert!(
        blocked(&engineer_tls),
        "an Engineer over tls:// sends no password: {:?}",
        engineer_tls.result
    );

    let admin_tcp = apply(3, "admin-token", "10.0.0.20:50200");
    assert!(
        admin_tcp.ok,
        "an Admin over plain TCP applies: {:?}",
        admin_tcp.error
    );
    assert!(
        blocked(&admin_tcp),
        "an Admin over plain TCP from another computer sends no password: {:?}",
        admin_tcp.result
    );
    let _ = std::fs::remove_dir_all(&root);
}

// The ADS symbol requests read the stamped channel as `CredentialChannelClassification`: an Admin's
// `trusted_tls_admin` reads and permits credentials. Catches the variant missing from the enum,
// which would refuse every ADS symbol request of an Admin over `tls://` as invalid parameters.
#[test]
fn the_ads_requests_read_the_tls_admin_channel() {
    let channel: crate::ads::diagnostics::CredentialChannelClassification =
        serde_json::from_value(json!("trusted_tls_admin")).expect("the channel reads");
    assert!(channel.permits_credentials());
}
