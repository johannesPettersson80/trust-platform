//! Specification 22, "Browser setup admission": the browser setup wizard with local access admits
//! only requests that name this computer as `localhost` or a loopback address, and its apply route
//! takes the runtime's POST admission rules. Before checklist G419d it admitted every request, so
//! any page that the user's browser opened while the wizard ran could apply setup to a folder of
//! its choosing with a plain form post, and a page renamed to this computer's address could read
//! the project's path.

use std::io::Read;
use std::net::TcpListener;
use std::process::{Child, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::*;

/// The browser setup wizard with local access for a project, on a port of its own. Dropping it
/// stops the wizard.
struct Wizard {
    child: Child,
    port: u16,
}

// port-retry-ok: `Wizard::start` tries another port when the wizard found this one taken.
fn free_loopback_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a free port")
        .port()
}

impl Wizard {
    /// Starts the wizard on a free loopback port. It takes only a concrete port, which another
    /// socket can take before the wizard binds it, so a start whose bind found its port taken tries
    /// again with another (specification 22).
    fn start(project: &std::path::Path) -> Self {
        for _ in 0..5 {
            if let Some(wizard) = Self::start_unless_its_port_was_taken(project) {
                return wizard;
            }
        }
        panic!("five free ports were taken before the setup wizard bound them");
    }

    /// The wizard once it answers its defaults, with the project's path, or `None` when its bind
    /// found its port taken.
    fn start_unless_its_port_was_taken(project: &std::path::Path) -> Option<Self> {
        let port = free_loopback_port();
        let child =
            Command::new(std::env::var_os("CARGO_BIN_EXE_trust-runtime").expect(
                "Cargo must provide trust-runtime binary while executing integration tests",
            ))
            .args(["setup", "--mode", "browser", "--access", "local", "--port"])
            .arg(port.to_string())
            .arg("--project")
            .arg(project)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start the setup wizard");
        let mut wizard = Self { child, port };
        let host = format!("127.0.0.1:{port}");
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(status) = wizard.child.try_wait().expect("the wizard's state") {
                let mut stderr = String::new();
                if let Some(mut pipe) = wizard.child.stderr.take() {
                    let _ = pipe.read_to_string(&mut stderr);
                }
                if stderr.lines().any(trust_test_support::reports_a_taken_port) {
                    return None;
                }
                panic!("the setup wizard exited with {status}: {stderr}");
            }
            if let Some((200, body)) = wizard.send("/api/setup/defaults", &[("Host", &host)], None)
            {
                let defaults: Value = serde_json::from_str(&body).expect("JSON defaults");
                assert_eq!(
                    defaults["project_path"],
                    json!(project.display().to_string()),
                    "the setup wizard of this test answers on port {port}"
                );
                return Some(wizard);
            }
            assert!(Instant::now() < deadline, "the setup wizard did not start");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Sends a request with exactly `headers` (ureq adds no `Origin`, and keeps a `Host` that the
    /// caller sets), and a body for a `POST`. Returns the status and body of the answer, or `None`
    /// when the wizard no longer answers, as after it applied setup.
    fn send(
        &self,
        path: &str,
        headers: &[(&str, &str)],
        body: Option<&str>,
    ) -> Option<(u16, String)> {
        let url = format!("http://127.0.0.1:{}{path}", self.port);
        let response = match body {
            Some(body) => {
                let mut request = ureq::post(&url)
                    .config()
                    .http_status_as_error(false)
                    .timeout_global(Some(Duration::from_secs(120)))
                    .build();
                for (name, value) in headers {
                    request = request.header(*name, *value);
                }
                request.send(body)
            }
            None => {
                let mut request = ureq::get(&url)
                    .config()
                    .http_status_as_error(false)
                    .timeout_global(Some(Duration::from_secs(30)))
                    .build();
                for (name, value) in headers {
                    request = request.header(*name, *value);
                }
                request.call()
            }
        };
        let mut response = response.ok()?;
        let status = response.status().as_u16();
        let text = response.body_mut().read_to_string().unwrap_or_default();
        Some((status, text))
    }

    /// The wizard's exit status, once it exits within `timeout`.
    fn exit_within(&mut self, timeout: Duration) -> Option<ExitStatus> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if let Some(status) = self.child.try_wait().expect("the wizard's state") {
                return Some(status);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        None
    }
}

impl Drop for Wizard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A page of another site is refused, and nothing is written, in the order of the attacks:
///
/// - a page renamed to this computer's address (DNS rebinding) reads the defaults, which hold the
///   project's path: 403, for its `Host`;
/// - it applies with its own `Origin`, which matches its `Host`: 403, for its `Host`;
/// - another site's form or `no-cors` request sends a body that is not JSON: 415;
/// - another site's page sends JSON, after a preflight: 403, for its `Origin`.
///
/// Each request names a folder outside the project to set up. Catches the wizard as it was, which
/// answered the defaults and applied setup for every request.
#[test]
fn browser_setup_refuses_another_sites_page_and_writes_nothing() {
    let project = unique_temp_dir("setup-browser-foreign");
    let elsewhere = unique_temp_dir("setup-browser-elsewhere");
    let wizard = Wizard::start(&project);
    let own_host = format!("127.0.0.1:{}", wizard.port);
    let rebound_host = format!("attacker.example:{}", wizard.port);
    let rebound_origin = format!("http://attacker.example:{}", wizard.port);
    let apply = json!({ "project_path": elsewhere.display().to_string() }).to_string();
    let statuses = [
        wizard.send("/api/setup/defaults", &[("Host", &rebound_host)], None),
        wizard.send(
            "/api/setup/apply",
            &[
                ("Host", &rebound_host),
                ("Origin", &rebound_origin),
                ("Content-Type", "application/json"),
            ],
            Some(&apply),
        ),
        wizard.send(
            "/api/setup/apply",
            &[
                ("Host", &own_host),
                ("Origin", "http://attacker.example"),
                ("Content-Type", "text/plain"),
            ],
            Some(&apply),
        ),
        wizard.send(
            "/api/setup/apply",
            &[
                ("Host", &own_host),
                ("Origin", "http://attacker.example"),
                ("Content-Type", "application/json"),
            ],
            Some(&apply),
        ),
    ]
    .map(|answer| answer.map(|(status, _)| status));
    let written = [
        elsewhere.join("runtime.toml").exists(),
        project.join("runtime.toml").exists(),
    ];
    drop(wizard);
    let _ = std::fs::remove_dir_all(&project);
    let _ = std::fs::remove_dir_all(&elsewhere);
    assert_eq!(statuses, [Some(403), Some(403), Some(415), Some(403)]);
    assert_eq!(written, [false, false], "nothing is written");
}

/// The setup page on this computer works as before: opened as `localhost`, the address the wizard
/// prints, or as `127.0.0.1`, it reads the defaults with the project's path, and it applies setup
/// with a JSON body and its own `Origin`, as its script sends them; the wizard then writes the
/// project and stops. Catches admission rules that refuse the wizard's own page.
#[test]
fn browser_setup_admits_its_own_page_on_this_computer() {
    let project = unique_temp_dir("setup-browser-own");
    let mut wizard = Wizard::start(&project);
    let localhost = format!("localhost:{}", wizard.port);
    for host in [localhost.clone(), format!("127.0.0.1:{}", wizard.port)] {
        let (status, body) = wizard
            .send("/api/setup/defaults", &[("Host", &host)], None)
            .unwrap_or_else(|| panic!("{host}: no answer"));
        assert_eq!(status, 200, "{host}: {body}");
        let defaults: Value = serde_json::from_str(&body).expect("JSON defaults");
        assert_eq!(
            defaults["project_path"],
            json!(project.display().to_string()),
            "{host}"
        );
    }
    let apply = json!({
        "project_path": project.display().to_string(),
        "resource_name": "Res",
        "cycle_ms": 100,
        "driver": "loopback",
        "use_system_io": true,
        "write_system_io": false,
        "overwrite_system_io": false,
    })
    .to_string();
    let origin = format!("http://{localhost}");
    let (status, body) = wizard
        .send(
            "/api/setup/apply",
            &[
                ("Host", &localhost),
                ("Origin", &origin),
                ("Content-Type", "application/json"),
            ],
            Some(&apply),
        )
        .expect("an answer to the apply");
    let exit = wizard.exit_within(Duration::from_secs(30));
    let written = project.join("runtime.toml").is_file();
    drop(wizard);
    let _ = std::fs::remove_dir_all(&project);
    assert_eq!(status, 200, "{body}");
    assert!(body.starts_with("✓ Setup complete"), "{body}");
    assert!(written, "the project's runtime.toml is written");
    assert!(
        exit.is_some_and(|status| status.success()),
        "the wizard stops once setup is applied: {exit:?}"
    );
}
