//! Specification 39, §16.2 and §16.4: deploying an HMI bundle to a running runtime: the checks,
//! one-step activation, refusal that keeps the previous bundle, rollback, old browsers, the
//! deploy permission and the audit log.

use std::net::TcpStream;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::{json, Value};
use trust_runtime::config::WebAuthMode;
use trust_runtime::control::{ControlAuditEvent, SourceFile};
use trust_runtime::hmi::access::config::{hmi_access_from_runtime_toml, HmiAccessConfig, HmiUser};
use trust_runtime::hmi::access::password::{hash_password, PasswordHash};
use trust_runtime::hmi::bundle::HmiBundle;
use trust_runtime::security::AccessRole;
use tungstenite::Message;

#[allow(dead_code)]
#[path = "web_hmi_display/support.rs"]
mod support;
use support::*;

const PROGRAM: &str =
    "PROGRAM Main\nVAR\n    Level : REAL;\n    Setpoint : REAL;\nEND_VAR\nEND_PROGRAM\n";

fn page(title: &str, path: &str) -> String {
    format!("format = 1\ntitle = \"{title}\"\n\n[[object]]\nid = \"level\"\ntype = \"value\"\nat = [0, 0]\nsize = [160, 48]\n\n[object.bind]\nvalue = \"{path}\"\n")
}

fn bundle(title: &str, path: &str) -> HmiBundle {
    HmiBundle {
        files: [
            ("hmi/screen.toml".to_string(), SCREEN.as_bytes().to_vec()),
            (
                "hmi/pages/overview.toml".to_string(),
                page(title, path).into_bytes(),
            ),
        ]
        .into_iter()
        .collect(),
    }
}

struct Plant {
    running: Running,
    root: std::path::PathBuf,
    _audit: mpsc::Receiver<ControlAuditEvent>,
}

fn plant_root(plant: &Plant) -> std::path::PathBuf {
    plant.root.clone()
}

/// A program that uses a block of a library its project keeps outside `src/`, so its source does
/// not compile alone.
const USES_A_LIBRARY: &str = r#"
PROGRAM Main
VAR
    Level : REAL;
    Smoothing : LIBRARY_FILTER;
END_VAR
    Smoothing();
END_PROGRAM
"#;

/// The plant's I/O configuration, which a deployment may bring again.
const IO_TOML: &str = "[io]\ndriver = \"simulated\"\nparams = {}\n";

/// The runtime configuration a program deployment's preflight reads.
const RUNTIME_TOML: &str = "[bundle]\nversion = 1\n\n[resource]\nname = \"Cpu\"\ncycle_interval_ms = 100\n\n[runtime.control]\nendpoint = \"tcp://127.0.0.1:0\"\nmode = \"production\"\ndebug_enabled = false\nauth_token = \"t\"\n\n[runtime.log]\nlevel = \"info\"\n\n[runtime.retain]\nmode = \"none\"\nsave_interval_ms = 1000\n\n[runtime.watchdog]\nenabled = false\ntimeout_ms = 5000\naction = \"halt\"\n\n[runtime.fault]\npolicy = \"halt\"\n\n[runtime.web]\nenabled = true\nlisten = \"127.0.0.1:0\"\nauth = \"local\"\ntls = false\n\n[runtime.tls]\nmode = \"disabled\"\n";

fn plant(name: &str, auth: WebAuthMode, token: Option<&str>) -> Plant {
    let root = project(
        name,
        &[("runtime.toml", RUNTIME_TOML), ("io.toml", IO_TOML)],
    );
    bundle("First", "Main.Level")
        .write(&root)
        .expect("the first bundle");
    let user = |name: &str, role| HmiUser {
        name: name.into(),
        role,
        password: PasswordHash::parse(&hash_password("secret", 10_000, b"0123456789abcdef"))
            .expect("hash"),
    };
    let access = HmiAccessConfig {
        users: vec![
            user("anna", AccessRole::Operator),
            user("erik", AccessRole::Engineer),
        ],
        write: hmi_access_from_runtime_toml(
            "[[runtime.web.hmi.write]]\npath = \"Main.Setpoint\"\nrole = \"operator\"\n",
        )
        .expect("policy")
        .write,
        ..HmiAccessConfig::default()
    };
    let (audit_tx, audit) = mpsc::channel();
    Plant {
        running: start_with(&root, auth, token, access, PROGRAM, Some(audit_tx)),
        root,
        _audit: audit,
    }
}

fn post(base: &str, path: &str, body: Value, headers: &[(&str, &str)]) -> (u16, Value, String) {
    // The HMI write routes take JSON only (specification 39, §21.5 item 3).
    let mut request = ureq::post(&format!("{base}{path}"))
        .config()
        .http_status_as_error(false)
        .build()
        .header("Content-Type", "application/json");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let mut response = request
        .send(body.to_string())
        .unwrap_or_else(|error| panic!("POST {path}: {error}"));
    let status = response.status().as_u16();
    let cookie = response
        .headers()
        .get("Set-Cookie")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .to_string();
    let text = response.body_mut().read_to_string().unwrap_or_default();
    (
        status,
        serde_json::from_str(&text).unwrap_or(Value::Null),
        cookie,
    )
}

fn page_data(base: &str, headers: &[(&str, &str)]) -> Value {
    let mut request = ureq::get(&format!("{base}/api/hmi/page?name=overview"))
        .config()
        .http_status_as_error(false)
        .build();
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let mut response = request.call().expect("page data");
    serde_json::from_str(&response.body_mut().read_to_string().unwrap_or_default()).expect("JSON")
}

/// Specification 39, §5.9 item 1: after a deployment the runtime keeps the values the new bundle's
/// trends show.
#[test]
fn after_a_deployment_the_new_bundles_trended_values_are_kept() {
    let plant = plant("deploy-trend", WebAuthMode::Local, None);
    let samples = |plant: &Plant| {
        http_request(
            "GET",
            &plant.running.base,
            "/api/hmi/history?path=Main.Level&span=60",
            None,
            None,
        )
        .1["samples"]["Main.Level"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    };
    assert!(samples(&plant).is_empty(), "the first bundle has no trend");
    let trend = "format = 1\ntitle = \"Trend\"\n\n[[object]]\nid = \"trend\"\ntype = \"trend\"\nat = [0, 0]\nsize = [600, 300]\n\n[object.bind]\nlevel = \"Main.Level\"\n";
    let trended = HmiBundle {
        files: [
            ("hmi/screen.toml".to_string(), SCREEN.as_bytes().to_vec()),
            (
                "hmi/pages/overview.toml".to_string(),
                trend.as_bytes().to_vec(),
            ),
        ]
        .into_iter()
        .collect(),
    };
    let (status, answer, _) = post(
        &plant.running.base,
        "/api/hmi/deploy",
        trended.to_json(),
        &[],
    );
    assert_eq!(status, 200, "{answer}");
    let deadline = Instant::now() + Duration::from_secs(10);
    while samples(&plant).is_empty() {
        assert!(Instant::now() < deadline, "kept since the deployment");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_valid_bundle_activates_in_one_step() {
    let plant = plant("deploy-valid", WebAuthMode::Local, None);
    let second = bundle("Second", "Main.Level");
    let (status, answer, _) = post(
        &plant.running.base,
        "/api/hmi/deploy",
        second.to_json(),
        &[],
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["active"], json!(second.short_version()), "{answer}");
    assert_eq!(
        answer["previous"],
        json!(bundle("First", "Main.Level").short_version()),
        "{answer}"
    );
    let data = page_data(&plant.running.base, &[]);
    assert_eq!(data["page"]["model"]["title"], json!("Second"));
    assert_eq!(data["bundle"], json!(second.short_version()));
}

/// Specification 39, §16.2 item 2: a bundle is checked against the program the runtime runs, by
/// its image's tables, never against the project's source files, which after the installation of
/// an image built elsewhere need not be its sources. Here the sources declare `Main.Extra` and no
/// `Main.Level`; the program that runs declares `Main.Level` and no `Main.Extra`. Catches a check
/// that reads the sources: it accepts `Main.Extra` and refuses `Main.Level`.
#[test]
fn a_bundle_is_checked_against_the_running_program_never_the_project_sources() {
    let plant = plant("deploy-running-program", WebAuthMode::Local, None);
    plant.running.control.sources.replace(vec![SourceFile {
        id: 1,
        path: std::path::PathBuf::from("source-0.st"),
        text: "PROGRAM Main\nVAR\n    Extra : REAL;\nEND_VAR\nEND_PROGRAM\n".to_string(),
    }]);
    let (status, answer, _) = post(
        &plant.running.base,
        "/api/hmi/deploy",
        bundle("Extra", "Main.Extra").to_json(),
        &[],
    );
    assert_eq!(status, 422, "{answer}");
    assert_eq!(
        answer["problems"][0]["message"],
        json!("\"Main.Extra\" is not a variable of the program"),
        "{answer}"
    );
    let level = bundle("Level", "Main.Level");
    let (status, answer, _) = post(&plant.running.base, "/api/hmi/deploy", level.to_json(), &[]);
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["active"], json!(level.short_version()), "{answer}");
}

/// Specification 39, §16.2 item 2: while the runtime holds no program, a bundle is refused with 503,
/// since there is no running program to check it against, and the active bundle stays. Catches a
/// bundle activated unchecked, one checked against nothing and refused for each binding (422),
/// and a refusal that changes the active bundle.
#[test]
fn a_bundle_is_refused_while_the_runtime_holds_no_program() {
    let root = project(
        "deploy-no-program",
        &[
            ("runtime.toml", RUNTIME_TOML),
            ("io.toml", "[io]\ndriver = \"simulated\"\nparams = {}\n"),
        ],
    );
    let first = bundle("First", "Main.Level");
    first.write(&root).expect("the first bundle");
    let running = start_holding_no_program(&root, PROGRAM);
    let (status, answer, _) = post(
        &running.base,
        "/api/hmi/deploy",
        bundle("Second", "Main.Level").to_json(),
        &[],
    );
    assert_eq!(status, 503, "{answer}");
    assert_eq!(
        answer,
        json!({ "ok": false, "error": "the running program cannot be read" })
    );
    let data = page_data(&running.base, &[]);
    assert_eq!(data["page"]["model"]["title"], json!("First"), "{data}");
    assert_eq!(data["bundle"], json!(first.short_version()), "{data}");
}

#[test]
fn an_invalid_bundle_is_refused_and_the_previous_one_keeps_running() {
    let plant = plant("deploy-invalid", WebAuthMode::Local, None);
    let (status, answer, _) = post(
        &plant.running.base,
        "/api/hmi/deploy",
        bundle("Broken", "Main.Gone").to_json(),
        &[],
    );
    assert_eq!(status, 422, "{answer}");
    let problem = &answer["problems"][0];
    assert_eq!(
        (&problem["file"], &problem["line"]),
        (&json!("hmi/pages/overview.toml"), &json!(11)),
        "{answer}"
    );
    assert!(
        problem["message"]
            .as_str()
            .is_some_and(|message| message.contains("Main.Gone")),
        "{answer}"
    );
    assert_eq!(
        page_data(&plant.running.base, &[])["page"]["model"]["title"],
        json!("First")
    );
    let mut tampered = bundle("Second", "Main.Level").to_json();
    tampered["files"]["hmi/pages/overview.toml"] = json!(page("Tampered", "Main.Level"));
    let (status, refused, _) = post(&plant.running.base, "/api/hmi/deploy", tampered, &[]);
    assert_eq!(status, 400, "{refused}");
    assert!(
        refused["error"]
            .as_str()
            .is_some_and(|error| error.contains("version")),
        "{refused}"
    );
}

#[test]
fn a_rollback_restores_the_previous_bundle() {
    let plant = plant("deploy-rollback", WebAuthMode::Local, None);
    post(
        &plant.running.base,
        "/api/hmi/deploy",
        bundle("Second", "Main.Level").to_json(),
        &[],
    );
    let (status, answer, _) = post(&plant.running.base, "/api/hmi/rollback", json!({}), &[]);
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        answer["active"],
        json!(bundle("First", "Main.Level").short_version())
    );
    assert_eq!(
        page_data(&plant.running.base, &[])["page"]["model"]["title"],
        json!("First")
    );
}

/// The page's value stream, opened on the overview page.
fn open_overview_stream(plant: &Plant) -> tungstenite::WebSocket<TcpStream> {
    let address = plant.running.base.trim_start_matches("http://").to_string();
    let stream = TcpStream::connect(&address).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_millis(300)))
        .expect("timeout");
    let (socket, _) = tungstenite::client(format!("ws://{address}/ws/hmi?page=overview"), stream)
        .expect("the stream opens");
    socket
}

/// The versions the stream names in its `bundle` messages, read until it names `wanted` or 10 s
/// pass (a loaded runner can be slow).
fn bundles_told(socket: &mut tungstenite::WebSocket<TcpStream>, wanted: &Value) -> Vec<Value> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut told = Vec::new();
    while Instant::now() < deadline && told.last() != Some(wanted) {
        if let Ok(Message::Text(text)) = socket.read() {
            let message: Value = serde_json::from_str(text.as_str()).expect("JSON");
            told.extend(message.get("bundle").cloned());
        }
    }
    told
}

/// Specification 39, §16.2 item 5: a browser whose stream is open when a bundle is deployed is told
/// the new version. Catches a deployment that streams never hear of.
#[test]
fn a_browser_showing_the_old_bundle_is_told_to_reload() {
    let plant = plant("deploy-reload", WebAuthMode::Local, None);
    let mut socket = open_overview_stream(&plant);
    let second = bundle("Second", "Main.Level");
    post(
        &plant.running.base,
        "/api/hmi/deploy",
        second.to_json(),
        &[],
    );
    let wanted = json!(second.short_version());
    let told = bundles_told(&mut socket, &wanted);
    assert_eq!(told.last(), Some(&wanted), "{told:?}");
}

/// Specification 39, §16.2 item 5: a page drawn from the first bundle opens its stream only after
/// the second was deployed. The stream names the active bundle when it opens, so the page learns
/// that its own version is no longer the active one. Catches the race of 8 November 2026: the
/// stream counted activations from its own start, so a deployment between loading the page and
/// opening its stream was never told, and the page kept the old bundle (G110).
#[test]
fn a_stream_opened_after_a_deployment_names_the_new_bundle() {
    let plant = plant("deploy-late-stream", WebAuthMode::Local, None);
    let drawn = page_data(&plant.running.base, &[])["bundle"].clone();
    assert_eq!(drawn, json!(bundle("First", "Main.Level").short_version()));
    let second = bundle("Second", "Main.Level");
    let (status, answer, _) = post(
        &plant.running.base,
        "/api/hmi/deploy",
        second.to_json(),
        &[],
    );
    assert_eq!(status, 200, "{answer}");
    let mut socket = open_overview_stream(&plant);
    let wanted = json!(second.short_version());
    let told = bundles_told(&mut socket, &wanted);
    assert_eq!(told, [wanted], "named once, at the start");
    assert_ne!(
        told[0], drawn,
        "the page's own version is no longer the active one"
    );
}

#[test]
fn deploying_needs_the_deploy_permission_and_is_audited() {
    let root = project("deploy-permission", &[]);
    bundle("First", "Main.Level")
        .write(&root)
        .expect("the first bundle");
    // A paired browser with the Viewer role: web access, but no deploy permission by itself.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_secs();
    std::fs::write(
        root.join("pairings.json"),
        json!({ "tokens": [{ "id": "pair-1", "token": "viewer-token", "created_at": now, "enabled": true, "role": "viewer", "expires_at": now + 86_400 }] }).to_string(),
    )
    .expect("pairings");
    let user = |name: &str, role| HmiUser {
        name: name.into(),
        role,
        password: PasswordHash::parse(&hash_password("secret", 10_000, b"0123456789abcdef"))
            .expect("hash"),
    };
    let access = HmiAccessConfig {
        users: vec![
            user("anna", AccessRole::Operator),
            user("erik", AccessRole::Engineer),
        ],
        ..HmiAccessConfig::default()
    };
    let (audit_tx, audit) = mpsc::channel();
    let running = start_with(
        &root,
        WebAuthMode::Token,
        Some("admin-token"),
        access,
        PROGRAM,
        Some(audit_tx),
    );
    let base = running.base.as_str();
    let viewer = ("X-Trust-Token", "viewer-token");
    let login = |user: &str| {
        post(
            base,
            "/api/hmi/login",
            json!({ "user": user, "password": "secret" }),
            &[viewer],
        )
        .2
    };
    let (operator, engineer) = (login("anna"), login("erik"));
    let second = bundle("Second", "Main.Level");
    assert_eq!(
        post(base, "/api/hmi/deploy", second.to_json(), &[]).0,
        401,
        "no web access"
    );
    assert_eq!(
        post(base, "/api/hmi/deploy", second.to_json(), &[viewer]).0,
        403,
        "web access alone"
    );
    assert_eq!(
        post(
            base,
            "/api/hmi/deploy",
            second.to_json(),
            &[viewer, ("Cookie", operator.as_str())]
        )
        .0,
        403,
        "an Operator"
    );
    let (status, answer, _) = post(
        base,
        "/api/hmi/deploy",
        second.to_json(),
        &[viewer, ("Cookie", engineer.as_str())],
    );
    assert_eq!(status, 200, "an Engineer: {answer}");
    let (status, answer, _) = post(
        base,
        "/api/hmi/rollback",
        json!({}),
        &[("X-Trust-Token", "admin-token")],
    );
    assert_eq!(status, 200, "the administrator: {answer}");
    // Collect until every record the test reads has arrived, as a loaded runner can be slow.
    let has = |records: &[(String, Value)], kind: &str, outcome: &str| {
        records
            .iter()
            .any(|(seen, record)| seen == kind && record["outcome"] == json!(outcome))
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut records = Vec::new();
    while !(has(&records, "hmi.deploy", "activated")
        && has(&records, "hmi.rollback", "activated")
        && has(&records, "hmi.deploy", "refused"))
        && Instant::now() < deadline
    {
        if let Ok(event) = audit.recv_timeout(Duration::from_millis(100))
            && (event.request_type == "hmi.deploy" || event.request_type == "hmi.rollback")
        {
            records.push((
                event.request_type.to_string(),
                event.details.unwrap_or(Value::Null),
            ));
        }
    }
    let find = |kind: &str, outcome: &str| {
        records
            .iter()
            .find(|(seen, record)| seen == kind && record["outcome"] == json!(outcome))
            .cloned()
    };
    let activated = find("hmi.deploy", "activated").expect("the deploy is audited");
    assert_eq!(activated.1["who"], json!("erik"));
    assert_eq!(activated.1["version"], json!(second.short_version()));
    assert_eq!(
        activated.1["previous"],
        json!(bundle("First", "Main.Level").short_version())
    );
    assert_eq!(
        find("hmi.rollback", "activated")
            .expect("the rollback is audited")
            .1["who"],
        json!("administrator")
    );
    assert!(
        find("hmi.deploy", "refused").is_some(),
        "refused attempts are audited: {records:?}"
    );
}

const RENAMED: &str =
    "PROGRAM Main\nVAR\n    Height : REAL;\n    Setpoint : REAL;\nEND_VAR\nEND_PROGRAM\n";

/// Stops the program as the control `shutdown` does and waits until the resource is Stopped, which
/// a program deployment needs (specification 34 §11.2, decision Q11).
fn stop_program(plant: &Plant) {
    plant.running.handle.stop_program();
    let deadline = Instant::now() + Duration::from_secs(5);
    while plant.running.handle.state() != trust_runtime::scheduler::ResourceState::Stopped {
        assert!(Instant::now() < deadline, "the resource stops");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The image `source` builds to, base64, as a deployment brings it (specification 44 §8.8): the
/// image the debug control holds of a harness that runs the program.
fn image_of(source: &str) -> String {
    let mut harness =
        trust_runtime::harness::TestHarness::from_source(source).expect("the program builds");
    let debug = trust_runtime::debug::DebugControl::new();
    harness.runtime_mut().set_debug_control(debug.clone());
    harness.cycle();
    let image = debug.program_image().expect("the image of the program");
    STANDARD.encode(image.image().bytes())
}

/// A deployment of the program `RENAMED`, its image with its source, as a client deploys one.
fn project_deploy(base: &str, extra: Value) -> (u16, Value) {
    let mut body = json!({
        "program_tpi_b64": image_of(RENAMED),
        "sources": [{ "path": "src/main.st", "content": RENAMED }],
    });
    if let (Some(body), Some(extra)) = (body.as_object_mut(), extra.as_object()) {
        body.extend(extra.clone());
    }
    let (status, answer, _) = post(base, "/api/deploy", body, &[]);
    (status, answer)
}

#[test]
fn a_program_deployment_that_would_break_bindings_lists_them_and_changes_nothing() {
    let plant = plant("program-breaks", WebAuthMode::Local, None);
    let (status, answer) = project_deploy(&plant.running.base, json!({}));
    assert_eq!(status, 409, "{answer}");
    let broken = &answer["broken"][0];
    assert_eq!(
        (&broken["file"], &broken["line"]),
        (&json!("hmi/pages/overview.toml"), &json!(11)),
        "{answer}"
    );
    assert!(
        broken["message"]
            .as_str()
            .is_some_and(|message| message.contains("Main.Level")),
        "{answer}"
    );
    assert!(
        answer["error"]
            .as_str()
            .is_some_and(|error| error.contains("break")),
        "{answer}"
    );
    let root = plant_root(&plant);
    assert!(!root.join("src/main.st").exists(), "nothing was written");
}

#[test]
fn the_program_deploys_together_with_an_updated_bundle() {
    let plant = plant("program-with-hmi", WebAuthMode::Local, None);
    stop_program(&plant);
    let updated = bundle("Updated", "Main.Height");
    let (status, answer) = project_deploy(&plant.running.base, json!({ "hmi": updated.to_json() }));
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        answer["hmi"]["active"],
        json!(updated.short_version()),
        "{answer}"
    );
    let root = plant_root(&plant);
    assert!(root.join("src/main.st").exists(), "the program was written");
    assert_eq!(
        page_data(&plant.running.base, &[])["page"]["model"]["title"],
        json!("Updated")
    );
}

#[test]
fn accepting_broken_bindings_deploys_the_program_alone() {
    let plant = plant("program-accept", WebAuthMode::Local, None);
    stop_program(&plant);
    let (status, answer) = project_deploy(
        &plant.running.base,
        json!({ "accept_broken_bindings": true }),
    );
    assert_eq!(status, 200, "{answer}");
    assert!(
        answer["broken"]
            .as_array()
            .is_some_and(|broken| broken.len() == 1),
        "the bindings that stay broken are named: {answer}"
    );
    assert!(plant_root(&plant).join("src/main.st").exists());
}

/// Specification 39 §16.4 item 6: a deployment that brings only an image, as `trust-runtime ctl
/// install` builds one, is checked against the active bundle's bindings before anything is written.
/// `RENAMED` has `Main.Height` where the active bundle binds `Main.Level`. Catches a check that
/// looks only at the sources a deployment brings, which let the image break the binding unseen.
#[test]
fn a_deployment_that_brings_only_an_image_is_checked_against_the_active_bundle() {
    let plant = plant("program-image-only", WebAuthMode::Local, None);
    stop_program(&plant);
    let (status, answer, _) = post(
        &plant.running.base,
        "/api/deploy",
        json!({ "program_tpi_b64": image_of(RENAMED) }),
        &[],
    );
    assert_eq!(status, 409, "{answer}");
    assert!(
        answer["broken"][0]["message"]
            .as_str()
            .is_some_and(|message| message.contains("Main.Level")),
        "{answer}"
    );
    assert!(
        !plant_root(&plant).join("program.tpi").exists(),
        "nothing was written"
    );
}

/// Specification 39 §16.2 item 2 and §16.4 item 6: a deployment is checked against the image it
/// brings, which is the program that will run, never against the source files that come with it.
/// The image declares `Main.Level`, which the active bundle binds; the sources declare only
/// `Main.Height`. Catches a check that compiles the sources: it lists `Main.Level` as broken.
#[test]
fn a_deployment_is_checked_against_its_image_never_the_sources_it_brings() {
    let plant = plant("program-image-not-sources", WebAuthMode::Local, None);
    stop_program(&plant);
    let (status, answer, _) = post(
        &plant.running.base,
        "/api/deploy",
        json!({
            "program_tpi_b64": image_of(PROGRAM),
            "sources": [{ "path": "src/main.st", "content": RENAMED }],
        }),
        &[],
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["ok"], json!(true), "{answer}");
    assert_eq!(answer["broken"], json!([]), "{answer}");
    assert!(
        plant_root(&plant).join("program.tpi").exists(),
        "the image was written"
    );
}

/// Specification 39 §16.4 item 6: the source files a deployment brings are not compiled, so sources
/// that use a block of a library outside `src/`, which do not compile alone, do not refuse it. The
/// image keeps `Main.Level`, which the active bundle binds. Catches a check that compiles the
/// sources it is sent: it refuses the deployment because they do not compile.
#[test]
fn a_deployment_whose_sources_use_a_library_is_not_refused_for_them() {
    let plant = plant("program-sources-use-library", WebAuthMode::Local, None);
    stop_program(&plant);
    let (status, answer, _) = post(
        &plant.running.base,
        "/api/deploy",
        json!({
            "program_tpi_b64": image_of(PROGRAM),
            "sources": [{ "path": "src/main.st", "content": USES_A_LIBRARY }],
        }),
        &[],
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["broken"], json!([]), "{answer}");
    assert!(
        plant_root(&plant).join("src/main.st").exists(),
        "the sources were written"
    );
}

/// Specification 39 §16.4 item 6: a deployment without an image installs no program, so an
/// updated bundle it carries, here with the runtime's I/O configuration, is checked against the
/// running program, as `POST /api/hmi/deploy` checks one. `Main.Gone` is no variable of it.
/// Catches an updated bundle that is activated unchecked because no new program came with it.
#[test]
fn an_updated_bundle_without_a_new_program_is_checked_against_the_running_program() {
    let plant = plant("program-bundle-only", WebAuthMode::Local, None);
    stop_program(&plant);
    let (status, answer, _) = post(
        &plant.running.base,
        "/api/deploy",
        json!({
            "hmi": bundle("Gone", "Main.Gone").to_json(),
            "io_toml": IO_TOML,
        }),
        &[],
    );
    assert_eq!(status, 422, "{answer}");
    assert_eq!(
        answer["error"],
        json!("the HMI bundle does not fit the running program"),
        "{answer}"
    );
    assert!(
        answer["problems"][0]["message"]
            .as_str()
            .is_some_and(|message| message.contains("Main.Gone")),
        "{answer}"
    );
    assert_eq!(
        page_data(&plant.running.base, &[])["page"]["model"]["title"],
        json!("First")
    );
}

/// Specification 39 §16.4 item 6 and specification 34 §11.2 (decision Q11): a program deployment
/// that passes the HMI's binding check is still taken only while the resource is Stopped; while
/// it runs, the answer is `resource_not_running` and nothing is written. Catches a deployment that
/// installs into a running resource, and a binding check that is skipped after the state check.
#[test]
fn a_program_deployment_that_passes_the_bindings_waits_for_a_stopped_resource() {
    let plant = plant("program-running", WebAuthMode::Local, None);
    let (status, answer) = project_deploy(
        &plant.running.base,
        json!({ "accept_broken_bindings": true }),
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["ok"], json!(false), "{answer}");
    assert_eq!(
        answer["error_code"],
        json!("resource_not_running"),
        "{answer}"
    );
    assert!(
        !plant_root(&plant).join("src/main.st").exists(),
        "nothing is written"
    );
}
