//! A deployment reads the installed `runtime.toml` and `io.toml` as the web interface reads a
//! project file (specification 11, 6.9.7): a regular file within the file limit of 262,144 bytes,
//! at a path that is no symbolic link, without waiting in a named pipe. Each refusal names the file
//! and the reason. Unix, where the links and the pipes are made.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use super::*;

/// A configuration that the deployment brings: valid, and without a signature policy.
const RUNTIME_TOML: &str = r#"
[bundle]
version = 1

[resource]
name = "main"
cycle_interval_ms = 100

[runtime.control]
endpoint = "unix:///tmp/trust-runtime.sock"
mode = "production"
debug_enabled = false

[runtime.log]
level = "info"

[runtime.retain]
mode = "none"
save_interval_ms = 1000

[runtime.watchdog]
enabled = false
timeout_ms = 5000
action = "halt"

[runtime.fault]
policy = "halt"
"#;

/// A valid `io.toml`.
const IO_TOML: &str = "[io]\ndriver = \"simulated\"\nparams = {}\n";

/// A project folder for one test, removed when the test ends, with a folder beside it for a
/// link's target.
struct Project {
    root: PathBuf,
    outside: PathBuf,
}

impl Project {
    fn new(name: &str) -> Self {
        let base = trust_test_support::unique_temp_path(&format!("trust-deploy-installed-{name}"));
        let project = Self {
            root: base.join("project"),
            outside: base.join("outside"),
        };
        fs::create_dir_all(&project.root).expect("create the project");
        fs::create_dir_all(&project.outside).expect("create the folder beside it");
        project
    }

    /// Links the project's `file` to a file of the same name beside the project holding `text`.
    fn link(&self, file: &str, text: &str) {
        let target = self.outside.join(file);
        fs::write(&target, text).expect("write the link's target");
        std::os::unix::fs::symlink(&target, self.root.join(file)).expect("link the file");
    }

    /// Makes the project's `file` a named pipe.
    fn pipe(&self, file: &str) {
        let made = std::process::Command::new("mkfifo")
            .arg(self.root.join(file))
            .status()
            .expect("run mkfifo");
        assert!(made.success(), "mkfifo makes the pipe");
    }

    /// Writes the project's `file` as `text` followed by a comment that makes it `bytes` long.
    fn padded(&self, file: &str, text: &str, bytes: usize) {
        let mut padded = format!("{text}#");
        padded.push_str(&"x".repeat(bytes - padded.len()));
        assert_eq!(padded.len(), bytes);
        fs::write(self.root.join(file), padded).expect("write the file");
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        if let Some(base) = self.root.parent() {
            let _ = fs::remove_dir_all(base);
        }
    }
}

/// A deployment that brings `runtime.toml` and, when given, `io.toml`, and nothing else.
fn request(io_toml: Option<&str>) -> DeployRequest {
    DeployRequest {
        runtime_toml: Some(RUNTIME_TOML.to_string()),
        io_toml: io_toml.map(str::to_string),
        program_tpi_b64: None,
        program_stbc_b64: None,
        sources: None,
        signature: None,
        restart: None,
        hmi: None,
        accept_broken_bindings: None,
        hold: None,
    }
}

/// The answer of the check of `request` in `root` (`POST /api/deploy/check`), within ten seconds;
/// a check that waits longer fails the test.
fn check_within_ten_seconds(root: &Path, request: DeployRequest) -> Result<(), String> {
    let (answered, answer) = mpsc::channel();
    let root = root.to_path_buf();
    std::thread::spawn(move || {
        let _ = answered.send(check_deploy(&root, &request).map_err(|error| error.to_string()));
    });
    answer
        .recv_timeout(Duration::from_secs(10))
        .expect("the check answers at once")
}

/// Specification 11, 6.9.7, and the deployment's check: the installed `runtime.toml`, whose
/// signature policy is in force, is read as a project file. A link to a `runtime.toml` beside the
/// project that requires signed deployments is refused as `runtime.toml is a symbolic link`, a
/// named pipe as `runtime.toml is not a regular file`, at once, and a valid file of 262,145 bytes
/// as `runtime.toml exceeds the file limit (262145 > 262144 bytes)`; a valid file of 262,144 bytes
/// is read, and the check passes. Wrong behaviour caught: the link followed, so that the linked
/// policy refuses the unsigned deployment; the pipe taken as no installed file; the larger file
/// read whole.
#[test]
fn the_installed_runtime_toml_is_read_as_a_project_file() {
    let linked = Project::new("runtime-link");
    linked.link(
        "runtime.toml",
        &RUNTIME_TOML.replace(
            "[runtime.log]",
            "[runtime.deploy]\nrequire_signed = true\n\n[runtime.log]",
        ),
    );
    assert_eq!(
        check_within_ten_seconds(&linked.root, request(None)),
        Err("invalid config 'runtime.toml is a symbolic link'".to_string())
    );

    let piped = Project::new("runtime-pipe");
    piped.pipe("runtime.toml");
    assert_eq!(
        check_within_ten_seconds(&piped.root, request(None)),
        Err("invalid config 'runtime.toml is not a regular file'".to_string())
    );

    let larger = Project::new("runtime-larger");
    larger.padded("runtime.toml", RUNTIME_TOML, 262_145);
    assert_eq!(
        check_within_ten_seconds(&larger.root, request(None)),
        Err(
            "invalid config 'runtime.toml exceeds the file limit (262145 > 262144 bytes)'"
                .to_string()
        )
    );

    let at_limit = Project::new("runtime-at-limit");
    at_limit.padded("runtime.toml", RUNTIME_TOML, 262_144);
    assert_eq!(
        check_within_ten_seconds(&at_limit.root, request(None)),
        Ok(())
    );
}

/// Specification 11, 6.9.7, and the deployment's check: the installed `io.toml`, which a
/// deployment that brings none keeps, is read as a project file. A link to a valid `io.toml` beside
/// the project is refused as `io.toml is a symbolic link`, a named pipe as `io.toml is not a regular
/// file`, at once, and a valid file of 262,145 bytes as `io.toml exceeds the file limit (262145 >
/// 262144 bytes)`; a deployment that brings its own `io.toml` does not read the installed one, and
/// its check passes. Wrong behaviour caught: the link followed and the larger file read whole, each
/// valid, so that the check passed, and the pipe taken as no installed file.
#[test]
fn the_installed_io_toml_is_read_as_a_project_file() {
    let linked = Project::new("io-link");
    linked.link("io.toml", IO_TOML);
    assert_eq!(
        check_within_ten_seconds(&linked.root, request(None)),
        Err("invalid config 'io.toml is a symbolic link'".to_string())
    );

    let piped = Project::new("io-pipe");
    piped.pipe("io.toml");
    assert_eq!(
        check_within_ten_seconds(&piped.root, request(None)),
        Err("invalid config 'io.toml is not a regular file'".to_string())
    );
    assert_eq!(
        check_within_ten_seconds(&piped.root, request(Some(IO_TOML))),
        Ok(()),
        "a deployment that brings its io.toml does not read the installed one"
    );

    let larger = Project::new("io-larger");
    larger.padded("io.toml", IO_TOML, 262_145);
    assert_eq!(
        check_within_ten_seconds(&larger.root, request(None)),
        Err("invalid config 'io.toml exceeds the file limit (262145 > 262144 bytes)'".to_string())
    );
}
