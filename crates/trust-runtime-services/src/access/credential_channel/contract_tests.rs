//! Credential-channel contracts, moved from trust-runtime
//! (`control/tests/control_request_boundary_contract.rs`) with the classification.

use serde_json::json;

use super::*;

const ROLES: [AccessRole; 4] = [
    AccessRole::Viewer,
    AccessRole::Operator,
    AccessRole::Engineer,
    AccessRole::Admin,
];

fn control_request(kind: &str, params: Option<serde_json::Value>) -> ControlRequest {
    ControlRequest {
        id: 7,
        r#type: kind.into(),
        params,
        auth: None,
        request_id: None,
    }
}

#[test]
fn credential_channel_classification_covers_complete_trust_partition() {
    for client in [
        None,
        Some("unix"),
        Some("loopback"),
        Some("127.0.0.1:1"),
        Some("127.255.255.255:65535"),
        Some("[::1]:1"),
        Some("tls:127.0.0.1:1"),
        Some("tls:[::1]:1"),
    ] {
        for role in ROLES {
            assert_eq!(
                credential_channel_for_client(client, role),
                "trusted_same_host",
                "client={client:?} role={role:?}"
            );
        }
    }
    for client in [
        Some(""),
        Some("local"),
        Some("localhost:1"),
        Some("192.0.2.1:1"),
        Some("[2001:db8::1]:1"),
        Some("127.0.0.1"),
        Some("tcp://127.0.0.1:1"),
        Some("UNIX"),
        Some(" unix"),
        Some("tls:"),
        Some("tls:localhost:1"),
        Some("TLS:192.0.2.1:1"),
        Some("tls://192.0.2.1:1"),
    ] {
        // Admin among the roles: a plain TCP client is untrusted whatever its role.
        for role in ROLES {
            assert_eq!(
                credential_channel_for_client(client, role),
                "untrusted_remote_plain_tcp",
                "client={client:?} role={role:?}"
            );
        }
    }
}

/// Specification 11 §6.9.5 (G753): a client of the `tls://` endpoint on another computer is
/// `trusted_tls_admin` only when its request acts as Admin. Catches a TLS client of another role
/// being trusted with secrets, and an Admin on the `tls://` endpoint being refused them.
#[test]
fn a_tls_client_on_another_computer_is_trusted_only_as_admin() {
    for client in ["tls:192.0.2.1:50000", "tls:[2001:db8::1]:50000"] {
        assert_eq!(
            credential_channel_for_client(Some(client), AccessRole::Admin),
            "trusted_tls_admin",
            "client={client}"
        );
        for role in [
            AccessRole::Viewer,
            AccessRole::Operator,
            AccessRole::Engineer,
        ] {
            assert_eq!(
                credential_channel_for_client(Some(client), role),
                "untrusted_remote_plain_tcp",
                "client={client} role={role:?}"
            );
        }
    }
}

/// The `tls://` endpoint names its client `tls:<socket address>`, the identity that the
/// classification reads. Catches a label that the classification would not recognise.
#[test]
fn the_tls_endpoint_names_its_client_by_its_socket_address() {
    let v4: SocketAddr = "192.0.2.1:50000".parse().expect("address");
    let v6: SocketAddr = "[2001:db8::1]:50000".parse().expect("address");
    assert_eq!(tls_client(v4), "tls:192.0.2.1:50000");
    assert_eq!(tls_client(v6), "tls:[2001:db8::1]:50000");
}

/// Specification 11 (Communication schema, capabilities, and Test): secrets need
/// `trusted_same_host` or `trusted_tls_admin`. Catches a handler that still accepts only the
/// first, or that accepts an untrusted or missing channel.
#[test]
fn secrets_are_permitted_over_the_two_trusted_channels_only() {
    assert!(channel_permits_secrets(Some("trusted_same_host")));
    assert!(channel_permits_secrets(Some("trusted_tls_admin")));
    for channel in [
        None,
        Some("untrusted_remote_plain_tcp"),
        Some("trusted_https_admin"),
        Some(""),
        Some("TRUSTED_TLS_ADMIN"),
    ] {
        assert!(!channel_permits_secrets(channel), "channel={channel:?}");
    }
}

#[test]
fn credential_channel_is_injected_for_exact_communication_operations() {
    for kind in [
        "comm.apply",
        "comm.test",
        "comm.browse_symbols",
        "ads.import_symbols.apply",
    ] {
        let mut request = control_request(kind, None);
        stamp_credential_channel_param(&mut request, Some("unix"), AccessRole::Viewer);
        assert_eq!(
            request
                .params
                .as_ref()
                .and_then(|params| params.get("credential_channel")),
            Some(&json!("trusted_same_host")),
            "kind={kind}"
        );
    }
}

#[test]
fn credential_channel_replaces_caller_supplied_value() {
    let mut request = control_request(
        "comm.apply",
        Some(json!({
            "protocol": "modbus_tcp",
            "credential_channel": "caller-controlled"
        })),
    );
    stamp_credential_channel_param(&mut request, Some("192.0.2.1:9000"), AccessRole::Admin);

    let params = request.params.expect("params");
    assert_eq!(params["protocol"], json!("modbus_tcp"));
    assert_eq!(
        params["credential_channel"],
        json!("untrusted_remote_plain_tcp")
    );
}

#[test]
fn credential_channel_does_not_rewrite_nonobject_params() {
    for params in [json!(null), json!([]), json!("params"), json!(7)] {
        let mut request = control_request("comm.test", Some(params.clone()));
        stamp_credential_channel_param(&mut request, Some("unix"), AccessRole::Viewer);
        assert_eq!(request.params, Some(params));
    }
}

#[test]
fn credential_channel_is_not_injected_into_other_operations() {
    for kind in [
        "status",
        "ads.import_symbols",
        "comm.schema",
        "comm.discover",
        "io.write",
    ] {
        let original = Some(json!({"credential_channel": "caller"}));
        let mut request = control_request(kind, original.clone());
        stamp_credential_channel_param(&mut request, Some("unix"), AccessRole::Viewer);
        assert_eq!(request.params, original, "kind={kind}");
    }
}
