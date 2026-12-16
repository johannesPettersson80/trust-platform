use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration as StdDuration, Instant};

use indexmap::IndexMap;
use smol_str::SmolStr;

use super::mapping::{
    build_mesh_payload, decode_mesh_payload, mesh_qos_profile_for_key, parse_subscribe_mapping,
    snapshot_globals,
};
use super::models::{MeshPeerRegistry, MeshReadiness, MeshService};
use super::version::{validate_zenoh_version_policy, ZENOHD_BASELINE_VERSION};
use crate::config::{MeshConfig, MeshRole};
use crate::scheduler::{ResourceCommand, ResourceControl, StdClock};
use crate::value::Value;

#[test]
fn mesh_payload_propagates_source_identity_and_sequence_metadata() {
    let payload = build_mesh_payload("runtime-a", 41, &Value::DInt(123)).expect("payload");
    let (value, source, sequence) =
        decode_mesh_payload(payload.as_slice(), &Value::DInt(0)).expect("decode");
    assert_eq!(value, Value::DInt(123));
    assert_eq!(source, Some(SmolStr::new("runtime-a")));
    assert_eq!(sequence, Some(41));
}

#[test]
fn mesh_payload_rejects_real_overflow_to_non_finite() {
    let payload = br#"{"source":"runtime-a","sequence":1,"published_at_ns":0,"value":3.5e38}"#;

    assert!(
        decode_mesh_payload(payload, &Value::Real(1.0)).is_none(),
        "finite JSON input must not overflow the local REAL target to infinity"
    );
}

#[test]
fn mesh_payload_rejects_integer_narrowing_overflow() {
    let cases = [
        ("128", Value::SInt(0)),
        ("-129", Value::SInt(0)),
        ("32768", Value::Int(0)),
        ("-32769", Value::Int(0)),
        ("2147483648", Value::DInt(0)),
        ("-2147483649", Value::DInt(0)),
        ("256", Value::USInt(0)),
        ("65536", Value::UInt(0)),
        ("4294967296", Value::UDInt(0)),
    ];

    for (raw, template) in cases {
        let payload =
            format!(r#"{{"source":"runtime-a","sequence":1,"published_at_ns":0,"value":{raw}}}"#);
        assert!(
            decode_mesh_payload(payload.as_bytes(), &template).is_none(),
            "mesh input {raw} must not wrap when decoded against {template:?}"
        );
    }
}

#[test]
fn mesh_payload_accepts_numeric_target_boundaries() {
    let cases = [
        ("127", Value::SInt(0), Value::SInt(127)),
        ("-128", Value::SInt(0), Value::SInt(-128)),
        ("32767", Value::Int(0), Value::Int(32767)),
        ("-32768", Value::Int(0), Value::Int(-32768)),
        ("255", Value::USInt(0), Value::USInt(255)),
        ("65535", Value::UInt(0), Value::UInt(65535)),
        ("4294967295", Value::UDInt(0), Value::UDInt(u32::MAX)),
    ];

    for (raw, template, expected) in cases {
        let payload =
            format!(r#"{{"source":"runtime-a","sequence":1,"published_at_ns":0,"value":{raw}}}"#);
        let decoded = decode_mesh_payload(payload.as_bytes(), &template)
            .unwrap_or_else(|| panic!("mesh input {raw} must fit {template:?}"));
        assert_eq!(decoded.0, expected);
    }
}

#[test]
fn mesh_payload_encode_decode_fuzz_smoke_budget() {
    fn next(state: &mut u64) -> u64 {
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *state
    }

    let iterations = std::env::var("TRUST_COMMS_FUZZ_ITERS")
        .ok()
        .and_then(|raw| raw.parse::<usize>().ok())
        .unwrap_or(512);
    let mut state = 0xA11C_E5E7_0000_0001_u64;

    for sequence in 0..iterations {
        let value = Value::DInt(next(&mut state) as i32);
        let payload = build_mesh_payload("runtime-a", sequence as u64, &value).expect("payload");
        let decoded = decode_mesh_payload(payload.as_slice(), &Value::DInt(0)).expect("decode");
        assert_eq!(decoded.0, value);
        assert_eq!(decoded.1.as_deref(), Some("runtime-a"));
        assert_eq!(decoded.2, Some(sequence as u64));
    }

    for _ in 0..iterations {
        let size = ((next(&mut state) % 96) + 1) as usize;
        let mut payload = vec![0_u8; size];
        for byte in &mut payload {
            *byte = next(&mut state) as u8;
        }
        // Decoder must stay bounded and never panic on malformed payloads.
        let _ = decode_mesh_payload(payload.as_slice(), &Value::DInt(0));
    }
}

#[test]
fn mesh_subscribe_mapping_requires_peer_and_remote_key() {
    assert_eq!(
        parse_subscribe_mapping("runtime-a:Main.temp"),
        Some((SmolStr::new("runtime-a"), SmolStr::new("Main.temp")))
    );
    assert!(parse_subscribe_mapping("runtime-a").is_none());
    assert!(parse_subscribe_mapping(":Main.temp").is_none());
    assert!(parse_subscribe_mapping("runtime-a:").is_none());
}

#[test]
fn liveliness_registry_tracks_join_and_leave_transitions() {
    let mut registry = MeshPeerRegistry {
        peers: Default::default(),
        history: Default::default(),
        history_limit: 8,
    };
    registry.record("runtime-a", true, 10);
    registry.record("runtime-b", true, 20);
    registry.record("runtime-a", false, 30);

    assert!(registry.peers.contains("runtime-b"));
    assert!(!registry.peers.contains("runtime-a"));
    assert_eq!(registry.history.len(), 3);
    assert_eq!(
        registry.history.back().map(|event| event.joined),
        Some(false)
    );
}

#[test]
fn qos_profile_mapping_aligns_with_active_cfg_and_diag_zones() {
    assert_eq!(
        mesh_qos_profile_for_key("truST/site-a/active/diag/peer_health"),
        super::models::MeshQosProfile::Active
    );
    assert_eq!(
        mesh_qos_profile_for_key("truST/site-a/runtime-a/cfg/desired"),
        super::models::MeshQosProfile::Config
    );
    assert_eq!(
        mesh_qos_profile_for_key("truST/site-a/runtime-a/diag/cycle_stats"),
        super::models::MeshQosProfile::Diagnostics
    );
    assert_eq!(
        mesh_qos_profile_for_key("truST/site-a/runtime-a/mesh/data/value"),
        super::models::MeshQosProfile::Fast
    );
}

#[test]
fn mesh_cloud_ready_wait_times_out_for_degraded_state() {
    let service = MeshService {
        role: MeshRole::Peer,
        listen: SmolStr::new("0.0.0.0:5200"),
        readiness: MeshReadiness {
            session_established: true,
            liveliness_ready: false,
            identity_queryable_ready: true,
            catalog_queryable_ready: true,
        },
        degraded_reason: Some(SmolStr::new("missing liveliness token")),
        site: SmolStr::new("default-site"),
        peer_registry: Arc::new(Mutex::new(MeshPeerRegistry {
            peers: Default::default(),
            history: Default::default(),
            history_limit: 8,
        })),
        stop_flag: Arc::new(AtomicBool::new(true)),
        publisher_thread: None,
        session: None,
        liveliness_token: None,
    };
    let error = service
        .wait_cloud_ready(StdDuration::from_millis(20))
        .expect_err("degraded mesh should timeout");
    assert!(error.as_str().contains("mesh cloud readiness timed out"));
}

#[test]
fn mesh_snapshot_timeout_is_not_a_successful_empty_snapshot() {
    let (resource, _cmd_rx) = ResourceControl::stub(StdClock::new());
    let err = snapshot_globals(&resource, &[SmolStr::new("Main.value")])
        .expect_err("mesh snapshot timeout must be an error");

    assert!(
        err.to_string().contains("timed out"),
        "mesh snapshot timeout must not be indistinguishable from a successful empty snapshot: {err}"
    );
}

#[test]
fn mixed_version_policy_rejects_minor_mismatch() {
    let mut config = mesh_config();
    config.zenohd_version = SmolStr::new("1.8.1");
    let error = validate_zenoh_version_policy(&config).expect_err("minor mismatch should fail");
    assert!(error.to_string().contains("not compatible"));
}

#[test]
fn queryables_are_available_when_mesh_session_starts() {
    let (resource, cmd_rx) = ResourceControl::stub(StdClock::new());
    std::thread::spawn(move || {
        while let Ok(command) = cmd_rx.recv() {
            if let ResourceCommand::MeshSnapshot { respond_to, .. } = command {
                let _ = respond_to.send(IndexMap::new());
            }
        }
    });
    let service = super::start_mesh(
        &mesh_config(),
        SmolStr::new("runtime-a"),
        SmolStr::new(STABLE_ID),
        resource,
    )
    .expect("start mesh")
    .expect("mesh service");
    assert!(service.readiness().session_established);
    assert!(service.readiness().identity_queryable_ready);
    assert!(service.readiness().catalog_queryable_ready);
}

#[test]
fn mesh_tls_requires_certificate_materials_instead_of_starting_plaintext() {
    let (resource, _commands) = ResourceControl::stub(StdClock::new());
    let mut config = mesh_config();
    config.tls = true;
    // Specification 39 §7 item 9: requesting mesh TLS requires the runtime's certificate material
    // and an actual TLS transport, never a plaintext fallback.
    let result = super::start_mesh(
        &config,
        "tls-required".into(),
        SmolStr::new(STABLE_ID),
        resource,
    );
    assert!(
        result.is_err(),
        "TLS requested without certificate material must not start a plaintext session"
    );
}

/// Specification 11, "Data sharing": the runtime publishes the values that `publish` names once a
/// second, whatever the program's cycle. Each round reads them in one snapshot and sends them, and
/// the next round starts a second after that, so two snapshots are at least a second apart, and a
/// third comes well within 15 seconds. Catches a publisher that sends at each cycle or more often
/// (tutorial 15 said "at each cycle"), and one that stops after its first round.
#[test]
fn the_mesh_publishes_its_values_once_a_second() {
    let (resource, cmd_rx) = ResourceControl::stub(StdClock::new());
    let config = MeshConfig {
        publish: vec![SmolStr::new("Speed")],
        ..mesh_config()
    };
    let service = super::start_mesh(
        &config,
        SmolStr::new("line-a"),
        SmolStr::new(STABLE_ID),
        resource,
    )
    .expect("start mesh")
    .expect("mesh service");
    let mut rounds = Vec::new();
    let deadline = Instant::now() + StdDuration::from_secs(15);
    while rounds.len() < 3 && Instant::now() < deadline {
        if let Ok(ResourceCommand::MeshSnapshot { names, respond_to }) =
            cmd_rx.recv_timeout(StdDuration::from_millis(100))
        {
            rounds.push(Instant::now());
            let _ = respond_to.send(
                names
                    .into_iter()
                    .map(|name| (name, Value::DInt(7)))
                    .collect(),
            );
        }
    }
    drop(service);
    assert_eq!(rounds.len(), 3, "three rounds within 15 seconds");
    for pair in rounds.windows(2) {
        let gap = pair[1] - pair[0];
        assert!(gap >= StdDuration::from_secs(1), "two rounds {gap:?} apart");
    }
}

/// The stable runtime ID of the started mesh in these tests: sixteen random bytes in lowercase hex,
/// as `runtime_id` generates them.
const STABLE_ID: &str = "0f1e2d3c4b5a69788796a5b4c3d2e1f0";

#[test]
fn identity_answer_of_a_started_mesh_gives_its_stable_runtime_id() {
    // Spec 11, "Sources" (the mesh peers paragraph): a started runtime answers its identity with the
    // stable runtime ID beside the mesh name that keys its identity queryable. Wrong behaviour: the
    // producer drops the stable ID, so a search cannot merge the answer with the mDNS find.
    let (resource, cmd_rx) = ResourceControl::stub(StdClock::new());
    std::thread::spawn(move || {
        while let Ok(command) = cmd_rx.recv() {
            if let ResourceCommand::MeshSnapshot { respond_to, .. } = command {
                let _ = respond_to.send(IndexMap::new());
            }
        }
    });
    let service = super::start_mesh(
        &mesh_config(),
        SmolStr::new("line-a"),
        SmolStr::new(STABLE_ID),
        resource,
    )
    .expect("start mesh")
    .expect("mesh service");
    let session = service
        .topology_evidence()
        .session()
        .cloned()
        .expect("the mesh has a session");
    let answers =
        super::query_identities(
            &session,
            "default-site",
            &["line-a".to_string()],
            StdDuration::from_secs(5),
        );
    let (_, answer) = answers
        .into_iter()
        .next()
        .expect("the runtime answers its own identity query");
    let answer = answer.expect("the answer is an identity");
    assert_eq!(answer.identity.runtime_id, "line-a");
    assert_eq!(answer.name.as_deref(), Some("line-a"));
    assert_eq!(answer.stable_runtime_id.as_deref(), Some(STABLE_ID));
    assert_eq!(answer.version.as_deref(), Some(env!("CARGO_PKG_VERSION")));
    assert_eq!(
        answer.platform.as_deref(),
        Some(format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH).as_str())
    );
}

fn mesh_config() -> MeshConfig {
    MeshConfig {
        enabled: true,
        role: MeshRole::Peer,
        listen: SmolStr::new("127.0.0.1:0"),
        connect: Vec::new(),
        tls: false,
        auth_token: None,
        publish: Vec::new(),
        subscribe: IndexMap::new(),
        zenohd_version: SmolStr::new(ZENOHD_BASELINE_VERSION),
        plugin_versions: IndexMap::new(),
        site: None,
    }
}

#[test]
fn mesh_catalogue_exposes_the_published_variables_typed_metadata() {
    use zenoh::Wait;
    let mut harness = crate::harness::TestHarness::from_source(
        "PROGRAM Main VAR Level : LREAL := 1.5; END_VAR END_PROGRAM",
    )
    .unwrap();
    harness.cycle();
    // The typed publish catalogue as the scan thread answers the `MeshCatalogue` command: from the
    // program as its last scan left it.
    let nodes = harness
        .runtime()
        .with_program_view(|program| {
            crate::hmi::variable_tree::published_variables(program, &["Main.Level".to_string()])
        })
        .unwrap();
    let (resource, cmd_rx) = ResourceControl::stub(StdClock::new());
    std::thread::spawn(move || {
        while let Ok(command) = cmd_rx.recv() {
            match command {
                ResourceCommand::MeshCatalogue { names, respond_to } => {
                    assert_eq!(names, ["Main.Level"]);
                    let _ = respond_to.send(Ok(nodes.clone()));
                }
                ResourceCommand::MeshSnapshot { respond_to, .. } => {
                    let _ =
                        respond_to.send(IndexMap::from([("Main.Level".into(), Value::LReal(1.5))]));
                }
                _ => {}
            }
        }
    });
    let mut config = mesh_config();
    config.publish = vec!["Main.Level".into()];
    let runtime_name = format!("hmi-catalog-{}", std::process::id());
    let service = super::start_mesh(
        &config,
        runtime_name.clone().into(),
        SmolStr::new(STABLE_ID),
        resource,
    )
    .unwrap()
    .unwrap();
    let replies = service
        .session
        .as_ref()
        .unwrap()
        .get(crate::runtime_cloud::keyspace::meta_catalog_key(
            "default-site",
            &runtime_name,
        ))
        .timeout(StdDuration::from_secs(2))
        .wait()
        .unwrap();
    let reply = replies
        .recv_timeout(StdDuration::from_secs(3))
        .unwrap()
        .expect("existing catalogue replies");
    let payload = reply.result().unwrap().payload().to_bytes();
    let catalogue: serde_json::Value = serde_json::from_slice(&payload).unwrap();
    assert_eq!(catalogue[0]["schema_id"], "Main.Level");
    assert_eq!(
        catalogue[0]["variable"]["type"], "LREAL",
        "the mesh catalogue must carry binding metadata"
    );
    assert_eq!(catalogue[0]["variable"]["path"], "Main.Level");
    assert_eq!(catalogue[0]["variable"]["writable"], true);
}

#[test]
fn mesh_publish_snapshot_reads_only_requested_nested_equipment_members() {
    let mut harness = crate::harness::TestHarness::from_source(
        r#"
FUNCTION_BLOCK Pump
VAR_OUTPUT
    Running : BOOL;
    Speed : REAL;
END_VAR
    Running := TRUE;
    Speed := 1460.0;
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    P101 : Pump;
    Levels : ARRAY[1..2] OF INT := [12, 24];
END_VAR
    P101();
END_PROGRAM
"#,
    )
    .expect("the publish fixture compiles");
    harness.cycle();
    let snapshot = harness.runtime().snapshot_globals(&[
        "Main.P101.Running".into(),
        "main.p101.speed".into(),
        "Main.Levels[2]".into(),
        "Main.Missing".into(),
        "Main.Levels[9]".into(),
    ]);
    assert_eq!(snapshot.get("Main.P101.Running"), Some(&Value::Bool(true)));
    assert_eq!(snapshot.get("main.p101.speed"), Some(&Value::Real(1460.0)));
    assert_eq!(snapshot.get("Main.Levels[2]"), Some(&Value::Int(24)));
    assert_eq!(
        snapshot.len(),
        3,
        "no missing paths or unrequested instance members are published"
    );
}

#[test]
fn mesh_endpoints_take_the_url_form_and_zenoh_locators() {
    // Specification 11, "Runtime-to-runtime mesh": a `listen` or `connect` entry is `host:port`, the
    // URL form `tcp://host:port` or `tls://host:port` that a control endpoint also takes, or a Zenoh
    // locator `tcp/host:port`; with TLS a `tcp` endpoint becomes `tls`. Catches a URL-form entry
    // handed to Zenoh as it is, which Zenoh refuses, so that the mesh did not start.
    use super::startup_publish::normalize_endpoint;
    for (endpoint, tls, locator) in [
        ("127.0.0.1:5212", false, "tcp/127.0.0.1:5212"),
        ("tcp://127.0.0.1:5212", false, "tcp/127.0.0.1:5212"),
        ("tcp/127.0.0.1:5212", false, "tcp/127.0.0.1:5212"),
        ("plc-b:5212", true, "tls/plc-b:5212"),
        ("tcp://plc-b:5212", true, "tls/plc-b:5212"),
        ("tls://plc-b:5212", true, "tls/plc-b:5212"),
    ] {
        assert_eq!(
            normalize_endpoint(endpoint, tls).as_deref(),
            Ok(locator),
            "{endpoint} with tls {tls}"
        );
    }
}

#[test]
fn a_mesh_connects_through_a_url_form_endpoint() {
    // A peer whose `connect` names another runtime's mesh as `tcp://host:port` opens its session
    // (specification 11, "Runtime-to-runtime mesh"). Catches the URL form handed to Zenoh as it is:
    // the session did not open ("zenoh session unavailable"), and the runtime ran on without a mesh.
    use super::security_tests::{config, mesh_on_a_free_port, STABLE_ID};
    let (resource, _commands) = ResourceControl::stub(StdClock::new());
    let (_owner, address) = mesh_on_a_free_port(|address| {
        super::start_mesh(
            &config(address.to_string(), Vec::new(), None),
            format!("connect-owner-{}", std::process::id()).into(),
            STABLE_ID.into(),
            resource.clone(),
        )
        .expect("the owner's mesh")
        .expect("a mesh")
    });
    let (resource, _commands) = ResourceControl::stub(StdClock::new());
    let peer = super::start_mesh(
        &config("127.0.0.1:0".into(), vec![format!("tcp://{address}")], None),
        format!("connect-peer-{}", std::process::id()).into(),
        STABLE_ID.into(),
        resource,
    )
    .expect("the peer's mesh")
    .expect("a mesh");
    assert!(
        peer.session.is_some(),
        "the peer's session: {:?}",
        peer.degraded_reason()
    );
}
