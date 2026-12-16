//! `trust-runtime ide serve` and setup mode on port 0: each prints and announces the port that it
//! serves (specification 11, runtime discovery: they "announce and browse in the same way as a
//! running runtime", whose own test is `runtime_ctl_journeys::discovery_web_port`).
//!
//! Linux only: each process, or the test's own browser, hears the announcement through the
//! multicast that the machine's network interface sends back, as on CI's Linux runners.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// How long a process may take to print its URL, and an announcement to be found.
const WAIT: Duration = Duration::from_secs(30);

/// A `trust-runtime` process that serves until the test ends. Dropping it kills the process and
/// removes its project.
struct Serving {
    child: Child,
    lines: Receiver<String>,
    project: PathBuf,
    stderr: PathBuf,
}

impl Serving {
    /// Starts `trust-runtime` with `args`, for `project`, reading its standard output line by line.
    fn start(args: &[&str], project: PathBuf) -> Self {
        let stderr = PathBuf::from(format!("{}.stderr.log", project.display()));
        let mut child =
            Command::new(std::env::var_os("CARGO_BIN_EXE_trust-runtime").expect(
                "Cargo must provide trust-runtime binary while executing integration tests",
            ))
            .args(args)
            .stdout(Stdio::piped())
            .stderr(std::fs::File::create(&stderr).expect("create the standard error log"))
            .spawn()
            .expect("start trust-runtime");
        let stdout = child.stdout.take().expect("the standard output");
        let (send, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            lines,
            project,
            stderr,
        }
    }

    /// The rest of the first line that the process prints starting with `prefix`.
    fn printed(&self, prefix: &str) -> String {
        let deadline = Instant::now() + WAIT;
        loop {
            match self
                .lines
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            {
                Ok(line) => {
                    if let Some(rest) = line.strip_prefix(prefix) {
                        return rest.to_string();
                    }
                }
                Err(error) => panic!(
                    "trust-runtime printed no line starting with {prefix:?} ({error}); its standard \
                     error:\n{}",
                    std::fs::read_to_string(&self.stderr).unwrap_or_default()
                ),
            }
        }
    }
}

impl Drop for Serving {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.project);
        let _ = std::fs::remove_file(&self.stderr);
    }
}

/// A new project folder holding the runtime ID `id`, so that the test knows what the process
/// announces as its `id`. Its own name is short, so that the port alone decides these tests: setup
/// names its mDNS service after the folder (`truST-<folder>`), which a long name shortens (checklist
/// G716, `discovery_web_port`).
fn project_with_runtime_id(name: &str, id: &str) -> PathBuf {
    let project = trust_test_support::unique_temp_path(name);
    std::fs::create_dir_all(project.join(".trust-runtime")).expect("create the project");
    std::fs::write(project.join(".trust-runtime/runtime_id"), id).expect("write the runtime ID");
    project
}

/// The port of a URL such as `http://127.0.0.1:43210`.
fn port_of(url: &str) -> u16 {
    url.rsplit(':')
        .next()
        .and_then(|port| port.parse().ok())
        .unwrap_or_else(|| panic!("no port in {url}"))
}

/// Specification 11, runtime discovery: `ide serve` announces the web port that it serves, as a
/// running runtime does, and prints that port's URL. With `--listen 127.0.0.1:0` it prints
/// `Standalone IDE running at http://127.0.0.1:<port>/ide` with the port that the system chose,
/// that URL serves the IDE, and `/api/discovery` lists the project's own announcement, by its
/// runtime ID and resource name, with that port. Wrong behaviour caught: port 0, printed and
/// announced, as when discovery started before the server (checklist G501).
#[test]
fn ide_serve_on_port_0_prints_and_announces_the_port_that_it_serves() {
    let id = format!("ide-serve-port-0-{}", std::process::id());
    let project = project_with_runtime_id("ide-serve-port-0", &id);
    // The template's runtime.toml announces and browses; here on every non-loopback interface, as
    // the examples do, rather than only on `eth0` and `wlan0`.
    let runtime_toml = trust_runtime::bundle_template::render_runtime_toml(
        &smol_str::SmolStr::new("IdeServed"),
        10,
    )
    .replace("interfaces = [\"eth0\", \"wlan0\"]", "interfaces = []");
    assert!(runtime_toml.contains("interfaces = []"), "{runtime_toml}");
    std::fs::write(project.join("runtime.toml"), runtime_toml).expect("write runtime.toml");
    let folder = project.to_str().expect("a UTF-8 project path").to_string();
    let serving = Serving::start(
        &[
            "ide",
            "serve",
            "--project",
            &folder,
            "--listen",
            "127.0.0.1:0",
        ],
        project,
    );

    let printed = serving.printed("Standalone IDE running at ");
    let base = printed
        .strip_suffix("/ide (mode=standalone-ide)")
        .unwrap_or_else(|| panic!("the line names the IDE's URL: {printed}"))
        .to_string();
    let port = port_of(&base);
    assert_ne!(
        port, 0,
        "the printed URL names the port that the system chose: {base}"
    );
    ureq::get(&format!("{base}/ide"))
        .call()
        .unwrap_or_else(|error| panic!("the printed URL serves the IDE: {error}"));

    let deadline = Instant::now() + WAIT;
    let entry = loop {
        let listed = ureq::get(&format!("{base}/api/discovery"))
            .call()
            .ok()
            .and_then(|mut response| response.body_mut().read_to_string().ok())
            .and_then(|body| serde_json::from_str::<serde_json::Value>(&body).ok());
        let own = listed.as_ref().and_then(|listed| {
            listed["items"]
                .as_array()?
                .iter()
                .find(|item| item["id"] == id.as_str())
                .cloned()
        });
        if let Some(own) = own {
            break own;
        }
        assert!(
            Instant::now() < deadline,
            "/api/discovery lists no announcement of {id} within {WAIT:?}: {listed:?}"
        );
        std::thread::sleep(Duration::from_millis(200));
    };
    assert_eq!(entry["web_port"], port, "{entry}");
    assert_eq!(entry["name"], "IdeServed", "{entry}");
}

/// Specification 11, runtime discovery: setup mode announces the setup web port that it serves,
/// as a running runtime does, and prints that port's URL. `setup --mode browser --access local
/// --port 0` prints `Setup URL: http://localhost:<port>/setup` with the port that the system chose,
/// that URL serves the setup page, and a browse finds the project's runtime ID announced with that
/// port, as the service's port and as `web_port`. Wrong behaviour caught: port 0, printed and
/// announced, as when setup announced before it bound its port (checklist G501).
#[test]
fn setup_on_port_0_prints_and_announces_the_port_that_it_serves() {
    let id = format!("setup-port-0-{}", std::process::id());
    let project = project_with_runtime_id("setup-port-0", &id);
    // The browse starts first, so that it hears setup's first announcement too.
    let browser = mdns_sd::ServiceDaemon::new().expect("start an mDNS browser");
    let found = browser
        .browse("_trust._plc._tcp.local.")
        .expect("browse for truST runtimes");
    let folder = project.to_str().expect("a UTF-8 project path").to_string();
    let serving = Serving::start(
        &[
            "setup",
            "--mode",
            "browser",
            "--access",
            "local",
            "--project",
            &folder,
            "--port",
            "0",
        ],
        project,
    );

    let url = serving.printed("Setup URL: ");
    let base = url
        .strip_suffix("/setup")
        .unwrap_or_else(|| panic!("the line names the setup page: {url}"));
    let port = port_of(base);
    assert_ne!(
        port, 0,
        "the printed URL names the port that the system chose: {url}"
    );
    assert_eq!(base, format!("http://localhost:{port}"), "{url}");
    // Setup binds the IPv4 loopback for local access.
    ureq::get(&format!("http://127.0.0.1:{port}/setup"))
        .call()
        .unwrap_or_else(|error| panic!("the printed URL serves the setup page: {error}"));

    let deadline = Instant::now() + WAIT;
    let announced = loop {
        match found.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(mdns_sd::ServiceEvent::ServiceResolved(service))
                if service.get_property_val_str("id") == Some(id.as_str()) =>
            {
                break service;
            }
            Ok(_) => {}
            Err(error) => panic!("no announcement of {id} within {WAIT:?}: {error}"),
        }
    };
    assert_eq!(announced.port, port, "{announced:?}");
    assert_eq!(
        announced.get_property_val_str("web_port"),
        Some(port.to_string().as_str()),
        "{announced:?}"
    );
    let _ = browser.shutdown();
}
