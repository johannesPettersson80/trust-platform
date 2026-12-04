use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;

use super::*;

#[test]
fn live_target_is_trimmed_and_receives_default_http_scheme() {
    assert_eq!(
        normalize_live_target("  runtime.example:8080  ").expect("target"),
        "http://runtime.example:8080"
    );
}

#[test]
fn explicit_http_and_https_schemes_are_preserved() {
    assert_eq!(
        normalize_live_target("http://runtime.example").expect("HTTP"),
        "http://runtime.example"
    );
    assert_eq!(
        normalize_live_target("https://runtime.example").expect("HTTPS"),
        "https://runtime.example"
    );
}

#[test]
fn one_terminal_slash_is_removed() {
    assert_eq!(
        normalize_live_target("https://runtime.example/").expect("target"),
        "https://runtime.example"
    );
}

#[test]
fn ipv4_ipv6_and_hostname_authorities_are_accepted() {
    for target in [
        "127.0.0.1:8080",
        "[::1]:8080",
        "runtime.example",
        "runtime.example:8443",
    ] {
        assert!(normalize_live_target(target).is_ok(), "{target}");
    }
}

#[test]
fn empty_target_is_rejected() {
    for target in ["", " ", "\t\n"] {
        assert!(normalize_live_target(target).is_err(), "{target:?}");
    }
}

#[test]
fn scheme_without_authority_is_rejected() {
    for target in ["http://", "https://", "http:", "https:"] {
        assert!(normalize_live_target(target).is_err(), "{target}");
    }
}

#[test]
fn unsupported_or_case_variant_schemes_are_rejected() {
    for target in [
        "ftp://runtime.example",
        "ws://runtime.example",
        "HTTP://runtime.example",
        "HTTPS://runtime.example",
    ] {
        assert!(normalize_live_target(target).is_err(), "{target}");
    }
}

#[test]
fn live_target_rejects_user_info() {
    assert!(normalize_live_target("http://user@runtime.example").is_err());
    assert!(normalize_live_target("http://user:pass@runtime.example").is_err());
}

#[test]
fn live_target_rejects_paths_queries_and_fragments() {
    for target in [
        "http://runtime.example/api",
        "http://runtime.example?x=1",
        "http://runtime.example#fragment",
    ] {
        assert!(normalize_live_target(target).is_err(), "{target}");
    }
}

#[test]
fn live_target_rejects_multiple_terminal_slashes() {
    assert!(normalize_live_target("http://runtime.example//").is_err());
}

#[test]
fn empty_live_manager_snapshot_has_stable_shape() {
    let snapshot = config_ui_live_targets_snapshot_with_guard(&ConfigUiLiveManagerState::default());
    assert_eq!(
        snapshot,
        json!({
            "ok": true,
            "profiles": [],
            "active_target": null,
            "connected": false,
            "last_error": null,
            "updated_at_ns": 0,
        })
    );
}

#[test]
fn live_manager_snapshot_orders_profiles_by_normalized_target_key() {
    let mut state = ConfigUiLiveManagerState::default();
    state.profiles.insert(
        "https://z.example".to_string(),
        ConfigUiLiveTargetProfile {
            target: "https://z.example".to_string(),
            label: "Z".to_string(),
        },
    );
    state.profiles.insert(
        "http://a.example".to_string(),
        ConfigUiLiveTargetProfile {
            target: "http://a.example".to_string(),
            label: "A".to_string(),
        },
    );

    let snapshot = config_ui_live_targets_snapshot_with_guard(&state);
    assert_eq!(snapshot["profiles"][0]["target"], "http://a.example");
    assert_eq!(snapshot["profiles"][1]["target"], "https://z.example");
}

#[test]
fn live_manager_snapshot_preserves_connection_projection() {
    let state = ConfigUiLiveManagerState {
        active_target: Some("https://runtime.example".to_string()),
        active_token: Some("secret-token".to_string()),
        connected: true,
        last_error: None,
        last_runtime_cloud: Some(json!({"ok": true})),
        updated_at_ns: 42,
        ..ConfigUiLiveManagerState::default()
    };

    let snapshot = config_ui_live_targets_snapshot_with_guard(&state);
    assert_eq!(snapshot["active_target"], "https://runtime.example");
    assert_eq!(snapshot["connected"], true);
    assert_eq!(snapshot["updated_at_ns"], 42);
}

#[test]
fn live_manager_snapshot_never_serializes_credential_or_cached_state() {
    let state = ConfigUiLiveManagerState {
        active_target: Some("https://runtime.example".to_string()),
        active_token: Some("secret-token".to_string()),
        connected: false,
        last_error: Some("offline".to_string()),
        last_runtime_cloud: Some(json!({"credential": "cached-secret"})),
        updated_at_ns: 42,
        ..ConfigUiLiveManagerState::default()
    };

    let encoded = config_ui_live_targets_snapshot_with_guard(&state).to_string();
    assert!(!encoded.contains("secret-token"));
    assert!(!encoded.contains("cached-secret"));
    assert!(!encoded.contains("active_token"));
    assert!(!encoded.contains("last_runtime_cloud"));
    assert!(encoded.contains("offline"));
}

/// A stand-in runtime at its `origin` that answers every request with a Runtime Cloud state and
/// reports the request line and the `X-Trust-Token` of each.
struct StandIn {
    origin: String,
    requests: mpsc::Receiver<(String, Option<String>)>,
}

/// Starts a [`StandIn`], whose thread keeps its listener.
fn stand_in() -> StandIn {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a stand-in runtime");
    let origin = format!("http://{}", listener.local_addr().expect("its address"));
    let (sender, requests) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            let Some(request) = read_head(&stream) else {
                continue;
            };
            // The request is reported before the answer, so the caller sees it once answered.
            if sender.send(request).is_err() {
                return;
            }
            let body = r#"{"ok":true,"runtimes":[]}"#;
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    StandIn { origin, requests }
}

/// The request line and `X-Trust-Token` of the request on `stream`, which has no body, or `None`
/// for a connection that sends no request.
fn read_head(stream: &TcpStream) -> Option<(String, Option<String>)> {
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).ok()? == 0 {
        return None;
    }
    let mut token = None;
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).ok()?;
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.eq_ignore_ascii_case("x-trust-token")
        {
            token = Some(value.trim().to_string());
        }
    }
    Some((request_line.trim_end().to_string(), token))
}

/// The kept token goes only to the target it was given for (specification 11, the standalone
/// IDE's live connection; checklist G428). With two stand-in runtimes, A and B:
///
/// 1. a connection to A with `token-a` sends it to A;
/// 2. a state read that names B, as another site's image request can, is refused, sends nothing
///    to B and leaves A connected;
/// 3. a state read that names A, the connected target, sends `token-a` to A;
/// 4. a connection to A again without a token sends `token-a`, the token kept for A;
/// 5. a connection to B without a token sends none to B.
///
/// Wrong behaviour caught: the state read as it was, which connected to B and sent it `token-a`; a
/// state read that refuses the connected target; a connection that forgets the token of its own
/// target; and a connection that sent the previous target's token to the next.
#[test]
fn the_kept_token_goes_only_to_the_target_it_was_given_for() {
    let tls = ureq::tls::TlsConfig::default();
    let (a, b) = (stand_in(), stand_in());
    let connected_to_a =
        config_ui_live_connect(&tls, Some(&a.origin), Some("token-a")).expect("connect to A");
    let sent_to_a_by_connect: Vec<_> = a.requests.try_iter().collect();
    let state_of_b = config_ui_live_state(&tls, Some(&b.origin)).map_err(|error| error.to_string());
    let sent_to_b_by_state: Vec<_> = b.requests.try_iter().collect();
    let state = config_ui_live_state(&tls, Some(&a.origin)).expect("the state of A");
    let sent_to_a_by_state: Vec<_> = a.requests.try_iter().collect();
    let reconnected_to_a =
        config_ui_live_connect(&tls, Some(&a.origin), None).expect("connect to A again");
    let sent_to_a_by_reconnect: Vec<_> = a.requests.try_iter().collect();
    let connected_to_b = config_ui_live_connect(&tls, Some(&b.origin), None).expect("connect to B");
    let sent_to_b_by_connect: Vec<_> = b.requests.try_iter().collect();
    for target in [&a.origin, &b.origin] {
        let _ = config_ui_live_target_remove(&ConfigLiveTargetRemoveRequest {
            target: target.clone(),
        });
    }

    let read = "GET /api/runtime-cloud/state HTTP/1.1".to_string();
    let with_token_a = vec![(read.clone(), Some("token-a".to_string()))];
    assert_eq!(connected_to_a["connected"], json!(true), "{connected_to_a}");
    assert_eq!(sent_to_a_by_connect, with_token_a, "the connection to A");
    let refusal = state_of_b.expect_err("a state read that names B is refused");
    assert!(
        refusal.contains(&format!("{} is not the connected target", b.origin)),
        "{refusal}"
    );
    assert_eq!(
        sent_to_b_by_state,
        Vec::new(),
        "the state read sent B a request"
    );
    assert_eq!(
        (&state["active_target"], &state["connected"]),
        (&json!(a.origin), &json!(true)),
        "A stays connected: {state}"
    );
    assert_eq!(sent_to_a_by_state, with_token_a, "the state read of A");
    assert_eq!(
        reconnected_to_a["connected"],
        json!(true),
        "{reconnected_to_a}"
    );
    assert_eq!(
        sent_to_a_by_reconnect, with_token_a,
        "the connection to A again"
    );
    assert_eq!(connected_to_b["connected"], json!(true), "{connected_to_b}");
    assert_eq!(
        sent_to_b_by_connect,
        vec![(read, None)],
        "the connection to B"
    );
}
