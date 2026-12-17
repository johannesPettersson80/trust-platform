//! `trust-runtime build` (specification 11 §6.8.1d; specification 44 NX-15): the project's
//! program image `program.tpi`, the CI report of its sources and dependencies, and a failed build
//! that leaves an earlier program in place.
//!
//! The tests need the toolchain of specification 44 §4.6 at TRUST_TOOLCHAIN.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value as JsonValue;

static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(1);

fn unique_temp_dir(prefix: &str) -> PathBuf {
    for _ in 0..64 {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time before unix epoch")
            .as_nanos();
        let sequence = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = trust_test_support::unique_temp_path(&format!(
            "trust-runtime-{prefix}-{}-{nanos}-{sequence}",
            std::process::id()
        ));
        match std::fs::create_dir(&path) {
            Ok(()) => return path,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => panic!("create temp directory {}: {error}", path.display()),
        }
    }
    panic!("failed to allocate unique temp directory for {prefix}")
}

fn write_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create fixture parent directory");
    }
    std::fs::write(path, contents).expect("write fixture file");
}

fn run_build(project: &Path, args: &[&str]) -> Output {
    Command::new(
        std::env::var_os("CARGO_BIN_EXE_trust-runtime")
            .expect("Cargo must provide trust-runtime binary while executing integration tests"),
    )
    .arg("build")
    .arg("--project")
    .arg(project)
    .args(args)
    .output()
    .expect("run trust-runtime build")
}

fn json_stdout(output: &Output) -> JsonValue {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "build stdout should be JSON ({error}); stdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

fn reported_path_ends_with(path: &str, suffix: &str) -> bool {
    path.replace('\\', "/").ends_with(suffix)
}

#[test]
fn build_ci_reports_sources_override_and_local_dependencies() {
    let project = unique_temp_dir("build-ci-dependencies");
    write_file(
        &project.join("custom_sources/main.st"),
        r#"
PROGRAM Main
VAR
    Value : INT;
END_VAR
Value := LibValue();
END_PROGRAM
"#,
    );
    let dependency = project.join("deps/lib-a");
    write_file(
        &dependency.join("src/lib.st"),
        r#"
FUNCTION LibValue : INT
LibValue := 7;
END_FUNCTION
"#,
    );
    write_file(
        &project.join("trust-lsp.toml"),
        "[dependencies]\nLibA = \"deps/lib-a\"\n",
    );

    let output = run_build(&project, &["--ci", "--sources", "custom_sources"]);
    assert!(
        output.status.success(),
        "expected successful build; stderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let payload = json_stdout(&output);
    assert_eq!(payload["version"], 1);
    assert_eq!(payload["command"], "build");
    assert_eq!(payload["status"], "ok");
    assert_eq!(payload["project"], project.display().to_string());
    assert_eq!(
        payload["image"],
        project.join("program.tpi").display().to_string()
    );
    assert_eq!(
        payload["source_count"].as_u64(),
        payload["sources"]
            .as_array()
            .map(|sources| sources.len() as u64)
    );
    assert_eq!(payload["source_count"], 2);
    let sources = payload["sources"].as_array().expect("source array");
    assert!(sources.iter().any(|path| {
        path.as_str()
            .is_some_and(|path| reported_path_ends_with(path, "custom_sources/main.st"))
    }));
    assert!(sources.iter().any(|path| {
        path.as_str()
            .is_some_and(|path| reported_path_ends_with(path, "deps/lib-a/src/lib.st"))
    }));
    assert_eq!(
        payload["resolved_dependencies"],
        serde_json::json!(["LibA"])
    );
    assert_eq!(
        payload["dependency_roots"],
        serde_json::json!([dependency.canonicalize().expect("canonical dependency")])
    );
    assert!(project.join("program.tpi").is_file());

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn build_compile_failure_preserves_existing_program_and_exits_11() {
    let project = unique_temp_dir("build-compile-failure");
    write_file(
        &project.join("src/main.st"),
        r#"
PROGRAM Main
VAR
    Counter : INT;
END_VAR
Counter :=
END_PROGRAM
"#,
    );
    let program_path = project.join("program.tpi");
    std::fs::write(&program_path, b"previous-image").expect("write existing program image");

    let output = run_build(&project, &["--ci"]);
    assert_eq!(output.status.code(), Some(11));
    // Specification 11 §6.8.1d (the CODESYS toolkit's B16): the sources' diagnostics, each where
    // it is, as `trust-runtime check` reports them. `Counter :=` on line 6 lacks its expression,
    // which the parser reports at `END_PROGRAM` on line 7, columns 1 to before 12.
    let payload = json_stdout(&output);
    assert_eq!(payload["command"], "build");
    assert_eq!(payload["ok"], false);
    assert_eq!(payload["status"], "failed");
    let issues = payload["issues"].as_array().expect("issues");
    assert!(
        issues.iter().any(|issue| {
            issue["code"] == "E002"
                && issue["message"] == "expected expression"
                && issue["line"] == 7
                && issue["column"] == 1
                && issue["end_line"] == 7
                && issue["end_column"] == 12
                && reported_path_ends_with(
                    issue["file"].as_str().unwrap_or_default(),
                    "src/main.st",
                )
        }),
        "{issues:?}"
    );
    assert_eq!(payload["errors"], issues.len());
    assert_eq!(
        std::fs::read(&program_path).expect("read preserved program image"),
        b"previous-image"
    );

    let _ = std::fs::remove_dir_all(project);
}

/// Specification 11 §6.8.1d (the CODESYS toolkit's B16): `build --json` prints the sources'
/// diagnostics as `--ci` does and exits as the failure does without the JSON, 1. Worked by hand:
/// `Missing` follows `Counter := (` on line 6, so it spans columns 13 to before 20. Catches the
/// error text on stderr that the toolkit had to parse, and `--json` taking `--ci`'s exit class.
#[test]
fn build_json_reports_each_diagnostic_where_it_is() {
    let project = unique_temp_dir("build-json-diagnostics");
    write_file(
        &project.join("src/main.st"),
        r#"
PROGRAM Main
VAR
    Counter : INT;
END_VAR
Counter := (Missing);
END_PROGRAM
"#,
    );

    let output = run_build(&project, &["--json"]);
    assert_eq!(output.status.code(), Some(1));
    let payload = json_stdout(&output);
    assert_eq!(payload["command"], "build");
    assert_eq!(payload["status"], "failed");
    let undefined: Vec<&JsonValue> = payload["issues"]
        .as_array()
        .expect("issues")
        .iter()
        .filter(|issue| issue["code"] == "E101")
        .collect();
    assert_eq!(undefined.len(), 1, "{payload}");
    assert_eq!(undefined[0]["message"], "undefined identifier 'Missing'");
    assert_eq!(undefined[0]["line"], 6);
    assert_eq!(undefined[0]["column"], 13);
    assert_eq!(undefined[0]["end_line"], 6);
    assert_eq!(undefined[0]["end_column"], 20);
    assert!(!project.join("program.tpi").exists());

    let _ = std::fs::remove_dir_all(project);
}

/// Specification 11 §6.8.1d: `build --json` prints one issue per construct that the build does not
/// compile yet, at its place, as `trust-runtime check` reports them (§6.8.1c), and writes no image.
/// Worked by hand: `MUX` of two arrays in the function block `Picker`'s body on line 8, column 6,
/// in `Main`'s body on line 18, column 6, and inside its `IF` on line 20, column 10. Catches a build
/// that reports only the first construct it meets.
#[test]
fn build_json_reports_every_uncompiled_construct_where_it_is() {
    let project = unique_temp_dir("build-json-uncompiled");
    write_file(
        &project.join("src/main.st"),
        r#"FUNCTION_BLOCK Picker
VAR_INPUT
    k : INT;
END_VAR
VAR_OUTPUT
    s : ARRAY[0..1] OF INT;
END_VAR
s := MUX(k, s, s);
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    k : INT := 0;
    s : ARRAY[0..1] OF INT;
    t : ARRAY[0..1] OF INT;
    p : Picker;
END_VAR
s := MUX(k, s, t);
IF k = 0 THEN
    t := MUX(k, t, s);
END_IF;
p(k := k);
END_PROGRAM
"#,
    );

    let output = run_build(&project, &["--json"]);
    assert_eq!(output.status.code(), Some(1));
    let payload = json_stdout(&output);
    assert_eq!(payload["command"], "build");
    assert_eq!(payload["status"], "failed");
    let places: Vec<(i64, i64)> = payload["issues"]
        .as_array()
        .expect("issues")
        .iter()
        .map(|issue| {
            assert_eq!(issue["code"], "compile", "{issue}");
            (
                issue["line"].as_i64().unwrap_or_default(),
                issue["column"].as_i64().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(places, vec![(8, 6), (18, 6), (20, 10)], "{payload}");
    assert!(!project.join("program.tpi").exists());

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn build_human_mode_discovers_current_project_and_summarizes_sources() {
    let project = unique_temp_dir("build-human");
    // The build writes the deployment record, which carries the project's configuration
    // (specification 44 §10.1), so the project has a complete `runtime.toml` and a valid
    // `io.toml`.
    write_file(&project.join("runtime.toml"), RUNTIME_TOML);
    write_file(
        &project.join("io.toml"),
        "[io]\ndrivers = [{ name = \"loopback\", enabled = true }]\n",
    );
    for index in 0..6 {
        write_file(
            &project.join(format!("src/program_{index}.st")),
            &format!("PROGRAM Program{index}\nEND_PROGRAM\n"),
        );
    }

    let output = Command::new(
        std::env::var_os("CARGO_BIN_EXE_trust-runtime")
            .expect("Cargo must provide trust-runtime binary while executing integration tests"),
    )
    .arg("build")
    .current_dir(&project)
    .output()
    .expect("run trust-runtime build from project directory");
    assert!(
        output.status.success(),
        "expected successful human build; stderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Wrote"));
    assert!(stdout.contains("Sources: 6 file(s)"));
    assert!(stdout.contains(" - ... +1"));
    assert!(project.join("program.tpi").is_file());

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn a_build_waits_for_the_projects_build_lock_and_replaces_its_files_whole() {
    // Specification 11 §6.8.1d: two builds of one project, from any client, run one after the
    // other, and a build replaces the image and its record through temporary files. The project is
    // built once without the lock held, which measures a build; then, while this test holds the
    // project's build lock, a second build has neither ended nor written its image three times that
    // long after its start, and once the lock ends it builds and leaves no temporary file. Catches a
    // build that writes the work folder and the image while another build of the project holds them,
    // and a temporary file left beside the image.
    let project = unique_temp_dir("build-lock");
    write_file(&project.join("runtime.toml"), RUNTIME_TOML);
    write_file(
        &project.join("io.toml"),
        "[io]\ndrivers = [{ name = \"loopback\", enabled = true }]\n",
    );
    write_file(
        &project.join("src/main.st"),
        "PROGRAM Main\nVAR\n    Counter : INT;\nEND_VAR\nCounter := Counter + 1;\nEND_PROGRAM\n",
    );
    let started = std::time::Instant::now();
    let first = run_build(&project, &[]);
    assert!(
        first.status.success(),
        "the first build; stderr:\n{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let one_build = started.elapsed();
    let image = project.join("program.tpi");
    std::fs::remove_file(&image).expect("remove the first build's image");

    let lock = std::fs::OpenOptions::new()
        .write(true)
        .open(project.join("build/.lock"))
        .expect("the first build left its lock file");
    lock.lock().expect("hold the project's build lock");
    let mut second = Command::new(
        std::env::var_os("CARGO_BIN_EXE_trust-runtime")
            .expect("Cargo must provide trust-runtime binary while executing integration tests"),
    )
    .arg("build")
    .arg("--project")
    .arg(&project)
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::piped())
    .spawn()
    .expect("start the second build");
    std::thread::sleep((one_build * 3).max(std::time::Duration::from_secs(2)));
    assert!(
        second.try_wait().expect("poll the second build").is_none(),
        "the second build waits while the lock is held"
    );
    assert!(
        !image.exists(),
        "no image is written while the lock is held"
    );

    lock.unlock().expect("end the lock");
    let output = second.wait_with_output().expect("the second build ends");
    assert!(
        output.status.success(),
        "the second build; stderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(image.is_file());
    assert!(!project.join("program.tpi.tmp").exists());
    assert!(!project.join("deployment-record.bin.tmp").exists());

    drop(lock);
    let _ = std::fs::remove_dir_all(project);
}

const ALARM: &str = include_str!("../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../libraries/comm/src/comm.st");

/// A program whose two TCP clients have literal addresses (specification 49 §8 item 5): the client
/// of line 10 connects to `10.0.0.7:4001`, the client of line 11 to `10.0.0.5:4001`. Each call
/// starts after four spaces, so its first token is in column 5.
const SOCKET_PROGRAM: &str = "PROGRAM Main
VAR
    scale : Comm.TcpClient;
    spare : Comm.TcpClient;
    rx1 : ARRAY[0..15] OF BYTE;
    tx1 : ARRAY[0..15] OF BYTE;
    rx2 : ARRAY[0..15] OF BYTE;
    tx2 : ARRAY[0..15] OF BYTE;
END_VAR
    scale(Enable := TRUE, Host := '10.0.0.7', Port := 4001, RxBuffer := rx1, TxBuffer := tx1);
    spare(Enable := TRUE, Host := '10.0.0.5', Port := 4001, RxBuffer := rx2, TxBuffer := tx2);
END_PROGRAM
";

/// The project of `SOCKET_PROGRAM` with the Comm library's sources and `runtime.toml`, when given.
fn socket_project(prefix: &str, runtime_toml: Option<&str>) -> PathBuf {
    let project = unique_temp_dir(prefix);
    if let Some(runtime_toml) = runtime_toml {
        // The build writes the deployment record, which carries the project's configuration
        // (specification 44 §10.1), so the project has a complete `runtime.toml` and a valid
        // `io.toml`.
        write_file(&project.join("runtime.toml"), runtime_toml);
        write_file(
            &project.join("io.toml"),
            "[io]\ndrivers = [{ name = \"loopback\", enabled = true }]\n",
        );
    }
    write_file(&project.join("src/alarm.st"), ALARM);
    write_file(&project.join("src/comm.st"), COMM);
    write_file(&project.join("src/main.st"), SOCKET_PROGRAM);
    project
}

/// Specification 49 §8 item 5: `build` warns when `runtime.toml` does not allow the literal address
/// of a socket block, and goes on. `connect = ["10.0.0.5:4001"]` allows the client of line 11 and
/// not the client of line 10 (`10.0.0.7:4001`), so exactly one warning is given, at the call of line
/// 10, with the sentence `ctl diagnose` gives (§8 item 4). The call's 89 characters start in column
/// 5, so it ends before column 94. The human output writes the warning on a line of its own as an
/// error of the sources is written (specification 11 §6.8.1d). Catches a build that stays silent,
/// one that warns about the allowed client too, a warning without its file, start and end, in the
/// human output and among the issues of `--json`, and a build that fails.
#[test]
fn build_warns_about_a_socket_blocks_literal_address_that_runtime_toml_does_not_allow() {
    let project = socket_project(
        "build-socket-warning",
        Some(&format!(
            "{RUNTIME_TOML}\n[runtime.sockets]\nconnect = [\"10.0.0.5:4001\"]\n"
        )),
    );
    let message =
        "[runtime.sockets] connect does not allow 10.0.0.7:4001; add \"10.0.0.7:4001\" to it.";

    let output = run_build(&project, &["--json"]);
    assert!(
        output.status.success(),
        "expected a successful build; stderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let payload = json_stdout(&output);
    assert_eq!(payload["status"], "ok");
    assert_eq!(payload["warnings"], 1, "{payload}");
    let issues = payload["issues"].as_array().expect("issues");
    assert_eq!(issues.len(), 1, "{payload}");
    let issue = &issues[0];
    assert_eq!(issue["severity"], "warning", "{issue}");
    assert_eq!(issue["code"], "sockets", "{issue}");
    assert_eq!(issue["line"], 10, "{issue}");
    assert_eq!(issue["column"], 5, "{issue}");
    assert_eq!(issue["end_line"], 10, "{issue}");
    assert_eq!(issue["end_column"], 94, "{issue}");
    assert_eq!(issue["message"], message, "{issue}");
    assert!(
        reported_path_ends_with(issue["file"].as_str().unwrap_or_default(), "src/main.st"),
        "{issue}"
    );
    assert!(project.join("program.tpi").is_file());

    // The human output: the warning on stderr, with its file, line and column, as an error is.
    let human = run_build(&project, &[]);
    assert!(
        human.status.success(),
        "expected a successful build; stderr:\n{}",
        String::from_utf8_lossy(&human.stderr)
    );
    let stderr = String::from_utf8_lossy(&human.stderr).replace('\\', "/");
    let warned: Vec<&str> = stderr
        .lines()
        .filter(|line| line.contains("[runtime.sockets]"))
        .collect();
    assert_eq!(warned.len(), 1, "{stderr}");
    assert!(
        warned[0].ends_with(&format!("src/main.st:10:5: warning[sockets]: {message}")),
        "{}",
        warned[0]
    );

    let _ = std::fs::remove_dir_all(project);
}

/// Specification 49 §8 item 5: a project without `runtime.toml` gets none of these warnings, since
/// no file names its lists. The sources are those of the test above, whose lists would refuse both
/// calls were they empty. Catches a project without the file checked against empty lists.
#[test]
fn build_gives_no_socket_warning_to_a_project_without_runtime_toml() {
    let project = socket_project("build-socket-no-runtime-toml", None);

    let output = run_build(&project, &["--json"]);
    assert!(
        output.status.success(),
        "expected a successful build; stderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let payload = json_stdout(&output);
    assert_eq!(payload["status"], "ok");
    assert_eq!(payload["warnings"], 0, "{payload}");
    assert_eq!(payload["issues"], serde_json::json!([]), "{payload}");

    let _ = std::fs::remove_dir_all(project);
}

/// The `runtime.toml` of a project whose resource runs a cycle every 10 ms, with the sections every
/// project must have at their defaults.
const RUNTIME_TOML: &str = "[bundle]
version = 1

[resource]
name = \"Probe\"
cycle_interval_ms = 10

[runtime.control]
endpoint = \"unix:///tmp/trust-build-human.sock\"
mode = \"production\"
debug_enabled = false

[runtime.log]
level = \"info\"

[runtime.retain]
mode = \"none\"
save_interval_ms = 1000

[runtime.watchdog]
enabled = false
timeout_ms = 1000
action = \"halt\"

[runtime.fault]
policy = \"halt\"
";
