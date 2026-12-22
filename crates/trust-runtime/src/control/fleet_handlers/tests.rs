use serde_json::json;
use smol_str::SmolStr;

use super::{ads_server_params, host_name_from_sources, normalized_host_name};
use crate::ads::server::{AdsServerClientConfig, AdsServerRuntimeConfig, AdsServerSourcePin};

#[test]
fn host_name_uses_os_hostname_before_literal_fallback() {
    assert_eq!(
        host_name_from_sources(None, None, Some("raspberrypi")),
        "raspberrypi"
    );
    assert_eq!(
        host_name_from_sources(Some(""), Some("  "), Some("raspberrypi")),
        "raspberrypi"
    );
    assert_eq!(host_name_from_sources(None, None, None), "local-host");
}

#[test]
fn host_name_normalization_trims_whitespace_and_trailing_dot() {
    assert_eq!(
        normalized_host_name(" raspberrypi.local. "),
        Some("raspberrypi.local".to_string())
    );
    assert_eq!(normalized_host_name("  "), None);
}

#[test]
fn ads_server_params_humanize_allowed_clients_without_raw_pin_objects() {
    let config = AdsServerRuntimeConfig {
        clients: vec![
            AdsServerClientConfig {
                ams_net_id: trust_ads_core::AmsNetId::new("127.0.0.1.1.100"),
                source: AdsServerSourcePin::Ip(SmolStr::new("127.0.0.1")),
            },
            AdsServerClientConfig {
                ams_net_id: trust_ads_core::AmsNetId::new("5.23.91.12.1.1"),
                source: AdsServerSourcePin::Cidr(SmolStr::new("127.0.0.0/8")),
            },
        ],
        ..AdsServerRuntimeConfig::default()
    };

    let params = ads_server_params(&config);
    assert_eq!(
        params.get("clients_summary"),
        Some(&json!([
            "127.0.0.1.1.100 (from 127.0.0.1)",
            "5.23.91.12.1.1 (from 127.0.0.0/8)",
        ]))
    );
    assert!(
        params.get("clients").is_none(),
        "topology params must not send editable raw ADS client objects"
    );

    let payload = params.to_string();
    assert!(!payload.contains("source_ip"), "{payload}");
    assert!(!payload.contains("source_cidr"), "{payload}");
}

#[test]
fn live_industrial_links() {
    // Specification 11 §6.8.1a and specifications 50–51 §9. The runtime can report all three
    // protocols, even when the program has no Comm.Link blocks. Unavailable evidence cannot
    // become green or acquire the last address of another block.
    use crate::runtime::{ClientLink, LinkReading, LinkState};

    let reading = |name: &str, address: Option<&str>, state: LinkState, detail: &str| {
        ClientLink::of_block(
            address.map(str::to_owned),
            LinkReading {
                name: SmolStr::new(name),
                state,
                error: None,
                response_ms: 0,
                detail: Some(detail.to_owned()),
            },
            None,
        )
    };
    let links = [
        reading(
            "s7:press",
            Some("press.local:102"),
            LinkState::Connecting,
            "press.local:102",
        ),
        reading(
            "enip:line",
            Some("line:44818"),
            LinkState::Degraded,
            "line:44818 slot 1, 1 point in error",
        ),
        reading(
            "enip_msg:Main.Speed",
            Some("line:44818"),
            LinkState::Connected,
            "line:44818 slot 1, tag Speed",
        ),
        reading("enip_msg:Main.Waiting", None, LinkState::Unknown, ""),
        reading(
            "s7:down",
            Some("plc:102"),
            LinkState::Failed,
            "plc:102, attempt 1",
        ),
        reading(
            "enip_msg:Main.Idle",
            Some("line:44818"),
            LinkState::Disabled,
            "line:44818 slot 1",
        ),
        reading(
            "enip_msg:Main.Refused",
            Some("hidden@plc:44818"),
            LinkState::Failed,
            "hidden@plc:44818",
        ),
    ];
    let endpoints = super::industrial::live("Main", &links);
    assert_eq!(endpoints.len(), 7);
    for (index, (protocol, name, health)) in [
        ("s7", "press", "connecting"),
        ("enip", "line", "degraded"),
        ("enip_msg", "Main.Speed", "connected"),
        ("enip_msg", "Main.Waiting", "unknown"),
        ("s7", "down", "error"),
        ("enip_msg", "Main.Idle", "disabled"),
        ("enip_msg", "Main.Refused", "error"),
    ]
    .into_iter()
    .enumerate()
    {
        let endpoint = &endpoints[index];
        assert_eq!(endpoint.id, format!("endpoint:Main:{protocol}:{name}"));
        assert_eq!(endpoint.name, name);
        assert_eq!(endpoint.protocol, protocol);
        assert_eq!(endpoint.health, health);
        assert_eq!(endpoint.role.as_deref(), Some("client"));
        assert_eq!(endpoint.source.as_deref(), Some("self"));
        assert!(!endpoint.owned && !endpoint.supports_test);
    }
    assert_eq!(endpoints[0].address.as_deref(), Some("press.local:102"));
    assert_eq!(endpoints[2].address.as_deref(), Some("line:44818"));
    assert_eq!(endpoints[2].detail, "line:44818 slot 1, tag Speed");
    assert!(endpoints[3].address.is_none());
    assert!(!json!(endpoints).to_string().contains("hidden@plc"));
    assert!(super::industrial::live("Main", &[]).is_empty());
}

/// Specification 11 §6.8.1a and specifications 50 and 51 §7. Catches a running S7 or EtherNet/IP
/// connection whose settings, variables or latest error do not reach the canvas, a login in a host that does, and a variable in trouble that is
/// shown with a value.
#[test]
fn a_live_client_gives_its_settings_and_its_variables() {
    use crate::connectors::PointReport;
    use crate::runtime::{ClientLink, LinkReading, LinkState};

    let point = |name: &str, value: Option<&str>, problem: Option<&str>| PointReport {
        name: name.to_owned(),
        value: value.map(str::to_owned),
        problem: problem.map(str::to_owned),
    };
    let link = |address: &str, host: &str| ClientLink {
        address: Some(address.to_owned()),
        reading: LinkReading {
            name: SmolStr::new("s7:press"),
            state: LinkState::Degraded,
            error: Some(format!("connection refused by {address}")),
            response_ms: 0,
            detail: None,
        },
        cause: Some(("Refused", "whether the address is the CPU's")),
        settings: Some(json!({"name": "press", "host": host, "slot": 1})),
        points: vec![
            point("speed", Some("12.5"), None),
            point("level", None, Some("The address does not exist.")),
        ],
    };
    let endpoints = super::industrial::live("Main", &[link("10.0.0.7:102", "10.0.0.7")]);
    assert_eq!(
        endpoints[0].params,
        Some(json!({"link": "s7:press", "name": "press", "host": "10.0.0.7", "slot": 1}))
    );
    assert_eq!(
        endpoints[0].live,
        Some(json!({"value": {"connections": [{"points": [
            {"var": "speed", "value": "12.5", "problem": null},
            {"var": "level", "value": null, "problem": "The address does not exist."},
        ]}]}, "last_error": "connection refused by 10.0.0.7:102", "cause": "Refused",
            "check": "whether the address is the CPU's"}))
    );
    let hidden = super::industrial::live("Main", &[link("me:secret@plc:102", "me:secret@plc")]);
    assert!(!json!(hidden).to_string().contains("secret"), "{hidden:?}");
}
