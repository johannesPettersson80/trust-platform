//! The tests need the toolchain of specification 44 §4.6 at TRUST_TOOLCHAIN.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

include!("../../../tests/support/repository_source_oracle.rs");

static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Held alone by each test that asserts how long a command takes, and shared by every other test of
/// this program, so that under `cargo test` no test of this program runs beside a measurement
/// (specification 22, "CI reliability and release-gate artifact contract"). CI's cargo-nextest runs
/// each test in its own process, and its `ci` profile runs these three alone
/// (`.config/nextest.toml`). Without either, the two-second feedback budget would also measure the
/// tests beside it.
static MEASURING: RwLock<()> = RwLock::new(());

fn measuring_alone() -> RwLockWriteGuard<'static, ()> {
    MEASURING.write().unwrap_or_else(PoisonError::into_inner)
}

/// Whether this run fails a probe on its bound: Linux x86-64, the system of specification 22's
/// reference environment ("CI performance reference-environment contract"). A run on Windows, macOS
/// or an ARM computer measures another machine, whose result the specification calls informative
/// only, as specification 11's web IDE gates do (`web_ide_performance_gate`): it records each
/// measurement beside its bound in the test log and still checks the command's result.
const ASSERTS_BOUNDS: bool = cfg!(all(target_os = "linux", target_arch = "x86_64"));

/// Records `measured` beside its `bound` in the test log and, where this run asserts the bounds,
/// fails when `within`, the specification's comparison of the two, does not hold.
fn check_bound(what: &str, within: bool, measured: &str, bound: &str) {
    eprintln!(
        "CI timing probe: {what} {measured}, bound {bound}{}",
        if ASSERTS_BOUNDS {
            ""
        } else {
            " (recorded, not asserted: not the reference environment's system)"
        }
    );
    assert!(
        within || !ASSERTS_BOUNDS,
        "{what} {measured} is past its bound {bound}"
    );
}

/// Specification 22: a measurement past its bound fails a probe on Linux x86-64 and is recorded
/// without failing on every other system. Catches a probe that no longer fails on the reference
/// environment's system, and one that fails on a Windows or macOS runner again (checklist G654: one
/// Windows runner took 2.302 s for the filtered single-test path, which took 0.29 to 0.42 s in four
/// other Windows runs).
#[test]
#[cfg_attr(
    all(target_os = "linux", target_arch = "x86_64"),
    should_panic(expected = "the filtered single-test path 2.302s is past its bound 2 s")
)]
fn a_measurement_past_its_bound_fails_only_on_the_reference_environments_system() {
    check_bound("the filtered single-test path", false, "2.302s", "2 s");
}

fn beside_measurements() -> RwLockReadGuard<'static, ()> {
    MEASURING.read().unwrap_or_else(PoisonError::into_inner)
}

fn unique_temp_dir(prefix: &str) -> PathBuf {
    for _ in 0..64 {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time before unix epoch")
            .as_nanos();
        let seq = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = trust_test_support::unique_temp_path(&format!(
            "trust-runtime-{prefix}-{}-{nanos}-{seq}",
            std::process::id()
        ));
        match std::fs::create_dir(&dir) {
            Ok(()) => return dir,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => panic!("create temp fixture dir {}: {err}", dir.display()),
        }
    }
    panic!("failed to allocate unique temp dir for fixture '{prefix}'")
}

fn copy_file_with_retry(src_path: &Path, dst_path: &Path) {
    for attempt in 0..5 {
        match std::fs::copy(src_path, dst_path) {
            Ok(_) => return,
            Err(err) if cfg!(windows) && err.raw_os_error() == Some(32) && attempt < 4 => {
                // Windows runners can briefly lock files while tests run in parallel.
                std::thread::sleep(Duration::from_millis(20 * (attempt + 1)));
            }
            Err(err) => panic!(
                "copy fixture file {} -> {}: {err}",
                src_path.display(),
                dst_path.display()
            ),
        }
    }
    unreachable!("copy_file_with_retry exhausted retries")
}

fn fixture_root(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("ci")
        .join(name)
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn copy_dir_recursive(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).expect("create destination fixture directory");
    for entry in std::fs::read_dir(src).expect("read fixture directory") {
        let entry = entry.expect("read fixture entry");
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path);
        } else {
            copy_file_with_retry(&src_path, &dst_path);
        }
    }
}

fn copy_fixture(name: &str) -> PathBuf {
    let target = unique_temp_dir(&format!("ci-{name}"));
    copy_dir_recursive(&fixture_root(name), &target);
    target
}

fn write_generated_tests(project: &Path, case_count: usize) {
    let mut text = String::new();
    for idx in 0..case_count {
        text.push_str(&format!(
            "TEST_PROGRAM AutoCase_{idx}\nASSERT_TRUE(TRUE);\nEND_TEST_PROGRAM\n\n"
        ));
    }
    std::fs::write(project.join("src").join("tests.st"), text)
        .expect("write generated tests fixture");
}

fn run_trust_runtime(project: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(
        std::env::var_os("CARGO_BIN_EXE_trust-runtime")
            .expect("Cargo must provide trust-runtime binary while executing integration tests"),
    );
    command.args(args);
    command.args(["--project", project.to_str().expect("project path utf-8")]);
    command.output().expect("run trust-runtime")
}

fn trust_dev_bin() -> PathBuf {
    if let Some(path) = std::env::var_os("CARGO_BIN_EXE_trust-dev") {
        return path.into();
    }
    if let Ok(path) = std::env::var("TRUST_DEV_BIN") {
        return path.into();
    }
    let exe = std::env::current_exe().expect("current test exe path");
    let debug_dir = exe
        .parent()
        .and_then(|deps| deps.parent())
        .expect("target debug dir");
    debug_dir.join(format!("trust-dev{}", std::env::consts::EXE_SUFFIX))
}

fn run_release_gate_report(
    output_dir: &Path,
    gate_artifacts_dir: &Path,
    required_gates: &[&str],
    job_statuses: &[(&str, &str)],
) -> Output {
    let script = repo_root()
        .join("scripts")
        .join("generate_release_gate_report.py");
    let checklist = repo_root().join("docs").join("release-gate-checklist.md");
    let mut command = Command::new("python3");
    command
        .arg(script)
        .arg("--output-dir")
        .arg(output_dir)
        .arg("--gate-artifacts-dir")
        .arg(gate_artifacts_dir);
    for gate in required_gates {
        command.arg("--required-gate").arg(gate);
    }
    for (job, status) in job_statuses {
        command.arg("--job-status").arg(format!("{job}={status}"));
    }
    command.arg("--checklist").arg(checklist);
    command.output().expect("run release gate report script")
}

fn assert_success(output: &Output, context: &str) {
    assert!(
        output.status.success(),
        "{context} should succeed.\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn ci_json_summary_mode_contract_is_stable() {
    let _shared = beside_measurements();
    let project = copy_fixture("green");

    let build = run_trust_runtime(&project, &["build", "--ci"]);
    assert_success(&build, "build --ci");
    let build_json: serde_json::Value =
        serde_json::from_slice(&build.stdout).expect("parse build --ci JSON");
    assert_eq!(build_json["version"], 1);
    assert_eq!(build_json["command"], "build");
    assert_eq!(build_json["status"], "ok");
    assert_eq!(build_json["project"], project.display().to_string());
    assert!(
        build_json["source_count"]
            .as_u64()
            .is_some_and(|count| count >= 2),
        "expected at least two source files in build output"
    );
    // A project without a Rust crate lists no crate (specification 11 §6.8.1d).
    assert_eq!(build_json["crates"], serde_json::json!([]));

    let validate = run_trust_runtime(&project, &["validate", "--ci"]);
    assert_success(&validate, "validate --ci");
    let validate_json: serde_json::Value =
        serde_json::from_slice(&validate.stdout).expect("parse validate --ci JSON");
    assert_eq!(validate_json["version"], 1);
    assert_eq!(validate_json["command"], "validate");
    assert_eq!(validate_json["status"], "ok");
    assert_eq!(validate_json["project"], project.display().to_string());
    assert_eq!(validate_json["resource"], "Res");

    let test = run_trust_runtime(&project, &["test", "--ci", "--output", "json"]);
    assert_success(&test, "test --ci --output json");
    let test_json: serde_json::Value =
        serde_json::from_slice(&test.stdout).expect("parse test --ci --output json");
    assert_eq!(test_json["version"], 1);
    assert_eq!(test_json["project"], project.display().to_string());
    assert_eq!(test_json["summary"]["failed"], 0);
    assert_eq!(test_json["summary"]["errors"], 0);
    assert!(
        test_json["summary"]["duration_ms"].is_number(),
        "expected summary duration_ms in JSON output"
    );
    assert!(
        test_json["summary"]["total"]
            .as_u64()
            .is_some_and(|total| total >= 1),
        "expected at least one discovered test"
    );
    assert!(test_json["tests"]
        .as_array()
        .is_some_and(|tests| tests.iter().any(|case| case["name"] == "CI_Passes")));
    assert!(test_json["tests"]
        .as_array()
        .is_some_and(|tests| tests.iter().all(|case| case["duration_ms"].is_number())));

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn ci_template_workflow_passes_on_green_fixture() {
    let _shared = beside_measurements();
    let project = copy_fixture("green");

    let build = run_trust_runtime(&project, &["build", "--ci"]);
    assert_success(&build, "build --ci");

    let validate = run_trust_runtime(&project, &["validate", "--ci"]);
    assert_success(&validate, "validate --ci");

    let tests = run_trust_runtime(&project, &["test", "--ci", "--output", "junit"]);
    assert_success(&tests, "test --ci --output junit");
    let junit = String::from_utf8_lossy(&tests.stdout);
    assert!(
        junit.contains("<testsuite"),
        "expected junit testsuite output"
    );
    assert!(
        junit.contains("failures=\"0\""),
        "expected no junit failures"
    );

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn ci_clean_setup_first_passing_test_is_under_ten_minutes() {
    let _alone = measuring_alone();
    let project = copy_fixture("green");
    let started = Instant::now();

    let build = run_trust_runtime(&project, &["build", "--ci"]);
    assert_success(&build, "build --ci");

    let validate = run_trust_runtime(&project, &["validate", "--ci"]);
    assert_success(&validate, "validate --ci");

    let tests = run_trust_runtime(&project, &["test", "--ci", "--output", "json"]);
    assert_success(&tests, "test --ci --output json");

    let elapsed = started.elapsed();
    check_bound(
        "the first passing test path",
        elapsed < Duration::from_secs(600),
        &format!("{:.2}s", elapsed.as_secs_f64()),
        "600 s",
    );

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn ci_single_test_feedback_is_under_two_seconds_for_small_project() {
    let _alone = measuring_alone();
    let project = copy_fixture("green");
    let started = Instant::now();

    let tests = run_trust_runtime(
        &project,
        &["test", "--ci", "--output", "json", "--filter", "CI_Passes"],
    );
    assert_success(&tests, "test --ci --output json --filter CI_Passes");
    let elapsed = started.elapsed();
    check_bound(
        "the filtered single-test path",
        elapsed < Duration::from_secs(2),
        &format!("{:.3}s", elapsed.as_secs_f64()),
        "2 s",
    );

    let payload: serde_json::Value =
        serde_json::from_slice(&tests.stdout).expect("parse filtered test JSON");
    assert_eq!(
        payload["summary"]["total"], 1,
        "expected filter to execute exactly one test case"
    );
    assert_eq!(payload["summary"]["failed"], 0);
    assert_eq!(payload["summary"]["errors"], 0);

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn ci_run_all_tests_scales_roughly_linearly_for_small_projects() {
    let _alone = measuring_alone();
    let small = copy_fixture("green");
    write_generated_tests(&small, 10);
    let started_small = Instant::now();
    let small_run = run_trust_runtime(&small, &["test", "--ci", "--output", "json"]);
    assert_success(&small_run, "test --ci --output json (10 cases)");
    let small_elapsed = started_small.elapsed();
    let small_json: serde_json::Value =
        serde_json::from_slice(&small_run.stdout).expect("parse small test JSON");
    assert_eq!(small_json["summary"]["total"], 10);

    let large = copy_fixture("green");
    write_generated_tests(&large, 40);
    let started_large = Instant::now();
    let large_run = run_trust_runtime(&large, &["test", "--ci", "--output", "json"]);
    assert_success(&large_run, "test --ci --output json (40 cases)");
    let large_elapsed = started_large.elapsed();
    let large_json: serde_json::Value =
        serde_json::from_slice(&large_run.stdout).expect("parse large test JSON");
    assert_eq!(large_json["summary"]["total"], 40);

    // 4x tests should stay within a loose envelope and not show runaway per-test cost.
    let small_per_test = small_elapsed.as_secs_f64() / 10.0;
    let large_per_test = large_elapsed.as_secs_f64() / 40.0;
    check_bound(
        "the 40-test run",
        large_elapsed <= small_elapsed.saturating_mul(12),
        &format!("{:.3}s", large_elapsed.as_secs_f64()),
        &format!(
            "12 times the 10-test run's {:.3}s",
            small_elapsed.as_secs_f64()
        ),
    );
    check_bound(
        "the 40-test run's time per test",
        large_per_test <= (small_per_test * 3.0),
        &format!("{large_per_test:.5}s"),
        &format!("3 times the 10-test run's {small_per_test:.5}s"),
    );
    check_bound(
        "the 40-test run's time per test",
        large_per_test <= 0.100,
        &format!("{large_per_test:.5}s"),
        "0.100 s",
    );
    check_bound(
        "the 40-test run",
        large_elapsed <= Duration::from_secs(10),
        &format!("{:.3}s", large_elapsed.as_secs_f64()),
        "10 s",
    );

    let _ = std::fs::remove_dir_all(small);
    let _ = std::fs::remove_dir_all(large);
}

#[test]
fn ci_template_workflow_fails_on_broken_fixture_with_expected_code_and_report() {
    let _shared = beside_measurements();
    let project = copy_fixture("broken");

    let build = run_trust_runtime(&project, &["build", "--ci"]);
    assert_success(&build, "build --ci");

    let validate = run_trust_runtime(&project, &["validate", "--ci"]);
    assert_success(&validate, "validate --ci");

    let tests = run_trust_runtime(&project, &["test", "--ci", "--output", "junit"]);
    assert!(
        !tests.status.success(),
        "broken fixture test command should fail"
    );
    assert_eq!(
        tests.status.code(),
        Some(12),
        "expected deterministic CI test-failure exit code"
    );
    let junit = String::from_utf8_lossy(&tests.stdout);
    assert!(
        junit.contains("<testsuite"),
        "expected junit testsuite output"
    );
    assert!(
        junit.contains("<failure"),
        "expected junit failure entry for broken fixture"
    );
    let stderr = String::from_utf8_lossy(&tests.stderr);
    assert!(
        stderr.contains("ST test(s) failed"),
        "expected deterministic CI error message in stderr"
    );

    let _ = std::fs::remove_dir_all(project);
}

/// The text of the project CI image's Dockerfile (specification 22, "Project CI image").
fn ci_image() -> String {
    let image = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("docker")
        .join("ci")
        .join("trust-runtime-ci.Dockerfile");
    repository_source_tree_read_to_string!(
        (&image, repo_root()),
        roots = ["docker/ci"],
        extension = "Dockerfile",
    )
    .expect("read the CI image's Dockerfile")
}

#[test]
fn ci_image_installs_a_checked_release_and_its_toolchain() {
    // Specification 22, "Project CI image": the image for a project's pipeline starts from a base
    // pinned by digest, installs the release that TRUST_VERSION names for the image's platform from
    // its archive, checked against the release's SHA256SUMS before it is unpacked, puts its tools on
    // the PATH, installs that release's toolchain, and builds nothing of truST from source. Catches
    // the image that built truST with `cargo run` in a truST checkout and ran the deprecated alias
    // `trust-runtime test`, a floating base image, and an archive unpacked unchecked.
    let text = ci_image();
    let at = |needle: &str| {
        text.find(needle)
            .unwrap_or_else(|| panic!("the Dockerfile holds `{needle}`:\n{text}"))
    };
    assert!(
        text.lines()
            .any(|line| line.starts_with("FROM debian:bookworm-slim@sha256:")),
        "the base image is pinned by digest"
    );
    for gone in ["cargo ", "trust-runtime test", "FROM rust:"] {
        assert!(
            !text.contains(gone),
            "nothing of truST is built from source: `{gone}`"
        );
    }
    let version = at("ARG TRUST_VERSION=");
    let platform = at("amd64) platform=linux-x64 ;;");
    let download = at("releases/download/v${TRUST_VERSION}");
    let archive = at("curl -fsSLO \"${base}/${archive}\"");
    let sums = at("curl -fsSLO \"${base}/SHA256SUMS\"");
    let check = at("sha256sum --check --strict -");
    let unpack = at("tar -xzf \"${archive}\" -C /opt/trust");
    let on_path = at("ENV PATH=/opt/trust:${PATH}");
    let toolchain = at("RUN trust-runtime toolchain install");
    assert!(
        version < platform
            && platform < download
            && download < archive
            && archive < check
            && sums < check
            && check < unpack
            && unpack < on_path
            && on_path < toolchain,
        "the archive is checked against SHA256SUMS before it is unpacked, put on the PATH, and the \
         toolchain installed after it"
    );
}

#[cfg(unix)]
#[test]
fn ci_image_installs_the_archive_of_the_platform_it_is_built_for() {
    // Specification 22, "Project CI image": the image installs `trust-runtime-linux-x64.tar.gz`
    // for `amd64`, `trust-runtime-linux-arm64.tar.gz` for `arm64` and
    // `trust-runtime-linux-armhf.tar.gz` for `arm/v7`, the platforms that BuildKit names in
    // TARGETARCH and TARGETVARIANT, and no archive for another. The Dockerfile's choice runs here in
    // `sh` as BuildKit sets those arguments. Catches an arm/v7 image that fails as a platform truST
    // releases no tools for, or that takes another platform's archive, and an arm/v5 (Debian's
    // armel) or 386 image given an archive whose programs cannot run there.
    let _shared = beside_measurements();
    let text = ci_image();
    let start = text
        .find("    case \"${TARGETARCH:-amd64}\" in")
        .expect("the Dockerfile chooses the archive by TARGETARCH");
    let end = start
        + text[start..]
            .find("    esac;")
            .expect("the choice ends with `esac;`")
        + "    esac;".len();
    let choice = text[start..end].replace("\\\n", "\n");
    let images = [
        ("amd64", "", Some("linux-x64")),
        ("arm64", "", Some("linux-arm64")),
        ("arm", "v7", Some("linux-armhf")),
        ("arm", "v5", None),
        ("386", "", None),
    ];
    for (arch, variant, platform) in images {
        let output = Command::new("sh")
            .arg("-c")
            .arg(format!("set -eu\n{choice}\nprintf %s \"$platform\""))
            .env("TARGETARCH", arch)
            .env("TARGETVARIANT", variant)
            .output()
            .expect("sh runs the choice");
        let stderr = String::from_utf8_lossy(&output.stderr);
        match platform {
            Some(platform) => {
                assert!(output.status.success(), "{arch}/{variant}: {stderr}");
                assert_eq!(String::from_utf8_lossy(&output.stdout), platform);
            }
            None => {
                assert!(!output.status.success(), "{arch}/{variant} has no archive");
                assert!(
                    stderr.contains("truST releases no tools for"),
                    "{arch}/{variant}: {stderr}"
                );
            }
        }
    }
}

#[test]
fn ci_template_file_contains_expected_command_sequence() {
    // Specification 22, "Project CI template": the workflow that a project's repository copies
    // starts on its sources (`src/**`, the folder `build` takes by default) and its root
    // configuration files, installs the release that TRUST_VERSION names from its archive, checked
    // against the release's SHA256SUMS before it is unpacked, installs that release's toolchain,
    // runs build, validate and the JUnit test in CI mode in that order, uploads the report also
    // after a failed step, and builds nothing of truST from source. Catches the template that
    // built the CLIs with `cargo build`, which only a truST checkout can, started only on
    // `sources/**`, unpacked an unchecked archive, or dropped a failing test's report.
    let _shared = beside_measurements();
    let template = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(".github")
        .join("workflows")
        .join("templates")
        .join("trust-runtime-project-ci.yml");
    let text = repository_source_tree_read_to_string!(
        (&template, repo_root()),
        roots = [".github/workflows"],
        extension = "yml",
    )
    .expect("read CI template");
    let at = |needle: &str| {
        text.find(needle)
            .unwrap_or_else(|| panic!("the template holds `{needle}`:\n{text}"))
    };

    let paths = "paths: ['src/**', '*.toml', '.github/workflows/trust-runtime-project-ci.yml']";
    assert_eq!(
        text.matches(paths).count(),
        2,
        "push and pull_request start on the sources and the root configuration files"
    );
    assert!(
        !text.contains("sources/**"),
        "no folder that projects do not use"
    );
    assert!(
        !text.contains("cargo "),
        "nothing of truST is built from source"
    );

    let download = at("releases/download/v${TRUST_VERSION}");
    let archive = at("curl -fsSLO \"$base/trust-runtime-linux-x64.tar.gz\"");
    let sums = at("curl -fsSLO \"$base/SHA256SUMS\"");
    let check = at("sha256sum --check --strict -");
    let unpack = at("tar -xzf trust-runtime-linux-x64.tar.gz");
    let on_path = at("echo \"$RUNNER_TEMP/trust\" >> \"$GITHUB_PATH\"");
    assert!(
        download < archive && archive < check && sums < check && check < unpack && unpack < on_path,
        "the archive is checked against SHA256SUMS before it is unpacked and put on the PATH"
    );

    let toolchain = at("run: trust-runtime toolchain install");
    let build = at("run: trust-runtime build --project . --ci");
    let validate = at("run: trust-runtime validate --project . --ci");
    let test = at("run: trust-dev test --project . --ci --output junit > st-tests.junit.xml");
    assert!(
        on_path < toolchain && toolchain < build && build < validate && validate < test,
        "toolchain, build, validate and test run in that order, after the install"
    );

    let upload = at("- name: Upload JUnit report");
    assert!(
        test < upload
            && text[upload..].starts_with("- name: Upload JUnit report\n        if: always()"),
        "the report is uploaded also after a failed step"
    );
}

#[test]
fn ci_flake_probe_script_emits_machine_readable_sample() {
    let _shared = beside_measurements();
    let project = copy_fixture("green");
    let report_dir = unique_temp_dir("ci-flake-probe");
    std::fs::create_dir_all(&report_dir).expect("create flake probe report dir");
    let report_path = report_dir.join("sample.json");

    let script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("scripts")
        .join("probe_st_test_flake.py");
    let output = Command::new("python3")
        .arg(&script)
        .arg("--test-bin")
        .arg(trust_dev_bin())
        .arg("--project")
        .arg(&project)
        .arg("--runs")
        .arg("3")
        .arg("--filter")
        .arg("CI_Passes")
        .arg("--output-json")
        .arg(&report_path)
        .arg("--max-failures")
        .arg("3")
        .output()
        .expect("run flake probe script");
    assert!(
        output.status.success(),
        "flake probe should succeed.\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let json_text = std::fs::read_to_string(&report_path).expect("read flake report");
    let payload: serde_json::Value = serde_json::from_str(&json_text).expect("parse flake report");
    assert_eq!(payload["version"], 1);
    assert_eq!(payload["project"], project.display().to_string());
    assert_eq!(payload["runs"], 3);
    let passes = payload["passes"].as_u64().expect("passes count");
    let failures = payload["failures"].as_u64().expect("failures count");
    assert_eq!(passes + failures, 3, "passes + failures must equal runs");
    assert!(
        payload["flake_rate_percent"].is_number(),
        "flake rate should be numeric"
    );
    let samples = payload["samples"].as_array().expect("sample array");
    assert_eq!(samples.len(), 3, "expected one sample per run");
    for (index, sample) in samples.iter().enumerate() {
        assert_eq!(
            sample["run"].as_u64(),
            Some((index + 1) as u64),
            "sample run index should be stable"
        );
        let status = sample["status"].as_str().expect("sample status");
        assert!(
            status == "pass" || status == "fail",
            "sample status should be pass/fail"
        );
    }

    let _ = std::fs::remove_dir_all(project);
    let _ = std::fs::remove_dir_all(report_dir);
}

#[test]
fn ci_release_gate_report_fails_when_required_gate_artifact_is_missing() {
    let _shared = beside_measurements();
    let report_dir = unique_temp_dir("ci-gate-report-missing");
    let artifacts_dir = unique_temp_dir("ci-gate-artifacts-missing");
    std::fs::create_dir_all(artifacts_dir.join("gate-fmt")).expect("create gate-fmt marker dir");
    std::fs::create_dir_all(artifacts_dir.join("gate-clippy"))
        .expect("create gate-clippy marker dir");

    let output = run_release_gate_report(
        &report_dir,
        &artifacts_dir,
        &["gate-fmt", "gate-clippy", "gate-vscode-extension"],
        &[
            ("fmt", "success"),
            ("clippy", "success"),
            ("vscode-extension", "success"),
        ],
    );
    assert!(
        !output.status.success(),
        "missing gate artifact should fail report generation.\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(1));

    let report_path = report_dir.join("release-gate-report.json");
    let report = std::fs::read_to_string(&report_path).expect("read generated gate report");
    let payload: serde_json::Value = serde_json::from_str(&report).expect("parse gate report JSON");
    assert_eq!(payload["verdict"], "FAIL");
    assert!(payload["missing_required_gate_artifacts"]
        .as_array()
        .is_some_and(|items| items.iter().any(|item| item == "gate-vscode-extension")));

    let _ = std::fs::remove_dir_all(report_dir);
    let _ = std::fs::remove_dir_all(artifacts_dir);
}

#[test]
fn ci_release_gate_report_passes_when_required_gate_artifacts_are_present() {
    let _shared = beside_measurements();
    let report_dir = unique_temp_dir("ci-gate-report-pass");
    let artifacts_dir = unique_temp_dir("ci-gate-artifacts-pass");
    std::fs::create_dir_all(artifacts_dir.join("gate-fmt")).expect("create gate-fmt marker dir");
    std::fs::create_dir_all(artifacts_dir.join("gate-clippy"))
        .expect("create gate-clippy marker dir");
    std::fs::create_dir_all(artifacts_dir.join("gate-vscode-extension"))
        .expect("create gate-vscode marker dir");

    let output = run_release_gate_report(
        &report_dir,
        &artifacts_dir,
        &["gate-fmt", "gate-clippy", "gate-vscode-extension"],
        &[
            ("fmt", "success"),
            ("clippy", "success"),
            ("vscode-extension", "success"),
        ],
    );
    assert!(
        output.status.success(),
        "all required gate artifacts should pass report generation.\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let report_path = report_dir.join("release-gate-report.json");
    let report = std::fs::read_to_string(&report_path).expect("read generated gate report");
    let payload: serde_json::Value = serde_json::from_str(&report).expect("parse gate report JSON");
    assert_eq!(payload["verdict"], "PASS");
    assert_eq!(
        payload["missing_required_gate_artifacts"].as_array(),
        Some(&Vec::new())
    );

    let _ = std::fs::remove_dir_all(report_dir);
    let _ = std::fs::remove_dir_all(artifacts_dir);
}

#[test]
fn ci_nightly_workflow_exposes_dispatch_artifacts_and_gate_enforcement() {
    let _shared = beside_measurements();
    let workflow = repo_root()
        .join(".github")
        .join("workflows")
        .join("nightly-reliability.yml");
    let text = repository_source_tree_read_to_string!(
        (workflow, repo_root()),
        roots = [".github/workflows"],
        extension = "yml",
    )
    .expect("read nightly reliability workflow");
    assert!(
        text.contains("workflow_dispatch:"),
        "nightly workflow must expose manual workflow_dispatch entrypoint"
    );
    assert!(
        text.contains("scripts/runtime_load_test.sh"),
        "nightly workflow must run runtime load test script"
    );
    assert!(
        text.contains("scripts/runtime_soak_test.sh"),
        "nightly workflow must run runtime soak test script"
    );
    assert!(
        text.contains("scripts/probe_st_test_flake.py"),
        "nightly workflow must run ST flake probe sampling"
    );
    assert!(
        text.contains("--runs 20"),
        "nightly flake probe should sample multiple runs per night"
    );
    assert!(
        text.contains("--max-failures 0"),
        "nightly flake probe should fail workflow on any sampled flake"
    );
    assert!(
        text.contains("artifacts/nightly/st-test-flake-sample.json"),
        "nightly workflow must persist machine-readable flake sample output"
    );
    assert!(
        text.contains("--enforce-gates"),
        "nightly summary step must enforce reliability gates"
    );
    assert!(
        text.contains("name: Upload reliability artifacts"),
        "nightly workflow must upload artifacts for post-run triage"
    );
    assert!(
        text.contains("name: nightly-reliability-${{ github.run_id }}"),
        "nightly artifact upload should be run-scoped"
    );
    assert!(
        text.contains("path: artifacts/nightly/"),
        "nightly artifact upload path should include reliability outputs"
    );
}

#[test]
fn ci_reliability_summary_gate_returns_non_zero_on_budget_breach() {
    let _shared = beside_measurements();
    let report_dir = unique_temp_dir("ci-reliability-summary");
    std::fs::create_dir_all(&report_dir).expect("create reliability summary dir");
    let load_log = report_dir.join("load.log");
    let soak_log = report_dir.join("soak.log");
    std::fs::write(
        &load_log,
        "# timestamp task stats\n2026-02-07T00:00:00Z task=Main min_ms=1.0 avg_ms=2.0 max_ms=55.0 last_ms=3.0 overruns=0\n",
    )
    .expect("write load log");
    std::fs::write(
        &soak_log,
        "# timestamp status cpu_pct mem_rss_kb process_alive\n2026-02-07T00:00:00Z state=running cpu=20 mem_rss_kb=1024 process_alive=true\n",
    )
    .expect("write soak log");

    let script = repo_root()
        .join("scripts")
        .join("summarize_runtime_reliability.py");
    let summary_json = report_dir.join("summary.json");
    let summary_md = report_dir.join("summary.md");
    let output = Command::new("python3")
        .arg(script)
        .arg("--load-log")
        .arg(&load_log)
        .arg("--soak-log")
        .arg(&soak_log)
        .arg("--output-json")
        .arg(&summary_json)
        .arg("--output-md")
        .arg(&summary_md)
        .arg("--enforce-gates")
        .arg("--max-load-max-ms")
        .arg("20")
        .arg("--max-load-jitter-ms")
        .arg("20")
        .arg("--max-soak-rss-kb")
        .arg("2048")
        .arg("--max-soak-cpu-pct")
        .arg("95")
        .output()
        .expect("run reliability summary script");
    assert!(
        !output.status.success(),
        "reliability summary should fail when load max exceeds budget.\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(1));

    let report = std::fs::read_to_string(summary_json).expect("read reliability summary JSON");
    let payload: serde_json::Value =
        serde_json::from_str(&report).expect("parse reliability summary JSON");
    assert_eq!(payload["gate"]["passed"], false);
    assert!(payload["gate"]["failures"]
        .as_array()
        .is_some_and(|items| items.iter().any(|item| {
            item.as_str()
                .is_some_and(|line| line.contains("load: worst_max_ms"))
        })));

    let _ = std::fs::remove_dir_all(report_dir);
}

#[test]
fn ci_vscode_extension_job_contract_wires_failure_to_release_gate() {
    let _shared = beside_measurements();
    let workflow = repo_root().join(".github").join("workflows").join("ci.yml");
    let text = repository_source_tree_read_to_string!(
        (workflow, repo_root()),
        roots = [".github/workflows"],
        extension = "yml",
    )
    .expect("read CI workflow");

    let vscode_start = text
        .find("  vscode-extension:")
        .expect("vscode-extension job exists");
    let report_start = text
        .find("  release-gate-report:")
        .expect("release-gate-report job exists");
    assert!(
        report_start > vscode_start,
        "release gate report should follow vscode-extension job"
    );
    let vscode_block = &text[vscode_start..report_start];
    assert!(
        vscode_block.contains("xvfb-run -a npm test"),
        "vscode-extension job must execute integration tests under xvfb in CI"
    );
    // Only the test log, evidence of the tests, may fail without failing the job (specification 22; G146): a test
    // step or a gate marker upload that continued on error would let a failed extension run pass the release gate.
    let steps: Vec<&str> = vscode_block.split("\n      - ").skip(1).collect();
    assert!(
        steps
            .iter()
            .any(|step| step.contains("xvfb-run -a npm test")),
        "vscode-extension job must run its tests in a step of its own"
    );
    for step in steps {
        assert!(
            !step.contains("continue-on-error: true")
                || (step.contains("uses: actions/upload-artifact@")
                    && step.contains("name: vscode-extension-test-log")),
            "vscode-extension tests must fail the job when tests fail; only the test log's upload may \
             continue on error: {step}"
        );
    }
    assert!(
        vscode_block.contains("if: ${{ success() }}"),
        "vscode gate marker upload should only happen on successful test run"
    );

    let release_block = &text[report_start..];
    assert!(
        release_block.contains("needs: ["),
        "release gate report must declare explicit upstream job dependencies"
    );
    assert!(
        release_block.contains("vscode-extension"),
        "release gate report must depend on vscode-extension job status"
    );
    assert!(
        release_block.contains("version-release-guard"),
        "release gate report must depend on version-release-guard job status"
    );
    assert!(
        release_block.contains("--required-gate gate-vscode-extension"),
        "release gate report must require vscode extension gate artifact"
    );
    assert!(
        release_block.contains("--required-gate gate-version-release-guard"),
        "release gate report must require version-release-guard gate artifact"
    );
    assert!(
        release_block.contains("--required-gate gate-mp001-parity"),
        "release gate report must require MP-001 parity gate artifact"
    );
}

#[path = "ci_cicd_contract/tutorial_21.rs"]
mod tutorial_21;
