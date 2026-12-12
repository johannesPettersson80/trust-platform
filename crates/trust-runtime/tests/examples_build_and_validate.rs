//! Example projects and resource selection, checked through the real `trust-runtime` binary.
//!
//! Each runnable `examples/**/runtime.toml` project with ST sources is copied to a private temp
//! root. Its trust-lsp.toml dependencies are copied to the same positions relative to the
//! repository root, as `ExampleRuntime::library` does in `support/runtime_process.rs`, so the
//! relative dependency paths still resolve. The copy must build and validate. The repository is
//! never written.
//!
//! The OSCAT examples are ST test projects: their sources declare `TEST_PROGRAM`s that no
//! CONFIGURATION binds, and ordinary runtime construction rejects those (spec 22, "Test case
//! execution"). `oscat_oop_examples.rs` runs them through the test runner. Here every example,
//! OSCAT included, is checked for a configured resource its parsed sources declare.
//!
//! The tests need the toolchain of specification 44 §4.6 at TRUST_TOOLCHAIN.
#![cfg(feature = "full")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use trust_runtime::bundle_builder::inspect_project_layout;
use trust_runtime::bundle_template::{build_io_config_auto, render_io_toml, render_runtime_toml};
use trust_syntax::SyntaxKind;

/// Left out of every copy: earlier builds and tool caches. The copy is built from its sources.
const SKIPPED_ENTRIES: [&str; 6] = [
    "program.tpi",
    "deployment-record.bin",
    "build",
    "target",
    ".trust",
    "node_modules",
];
/// Examples whose trust-lsp.toml depends on a checkout outside this repository, so no copy can be
/// built here. `openot_telemetry.rs` builds this one's `Main.st` with the vendored OpenOT library
/// (`tests/fixtures/openot`).
const EXTERNAL_DEPENDENCY_EXAMPLES: [&str; 1] = ["openot_multi_program"];
/// Each build uses one core; four workers keep a CI runner responsive.
const MAX_BUILD_WORKERS: usize = 4;
/// The launch error for a configured resource the program does not declare (spec 11 §6.7.1) names
/// the resource, and `play` and `validate` print the same text.
const UNDECLARED_RESOURCE_ERROR: &str = "resource 'Missing'";
/// `play` fails in `load_runtime` before it starts anything. The bound only stops a regression that
/// starts the runtime instead of failing; the test then kills the process and fails.
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(60);
/// Declares one resource, `Line1`, so a configured name must select it.
const DECLARED_RESOURCE_SOURCE: &str = r#"CONFIGURATION Plant
RESOURCE Line1 ON PLC
    TASK MainTask (INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM Main WITH MainTask : Main;
END_RESOURCE
END_CONFIGURATION

PROGRAM Main
VAR
    Counter : INT := 0;
END_VAR
Counter := Counter + 1;
END_PROGRAM
"#;
/// Declares no resource, so the compiler gives the module the legacy placeholder `RESOURCE`.
const PLACEHOLDER_SOURCE: &str = r#"PROGRAM Main
VAR
    Counter : INT := 0;
END_VAR
Counter := Counter + 1;
END_PROGRAM
"#;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);

#[test]
fn every_runnable_example_builds_and_validates() {
    let repo = repository_root();
    let examples = repo.join("examples");
    let external = EXTERNAL_DEPENDENCY_EXAMPLES.map(|name| examples.join(name));
    for project in &external {
        assert!(
            project.join("runtime.toml").is_file(),
            "{} is listed as an external-dependency example but has no runtime.toml",
            project.display()
        );
    }
    let projects = example_projects_with_st_sources(&examples)
        .into_iter()
        .filter(|project| !is_oscat_example(&examples, project) && !external.contains(project))
        .collect::<Vec<_>>();
    assert!(
        !projects.is_empty(),
        "no runnable example project with ST sources under {}",
        examples.display()
    );

    let failures = failures_in_parallel(&repo, &projects, |project| {
        build_and_validate_copy(&repo, project)
    });
    assert!(
        failures.is_empty(),
        "{} of {} runnable example projects failed to build or validate:\n{}",
        failures.len(),
        projects.len(),
        failures.join("\n")
    );
}

/// Every example whose OPC UA server is enabled with an `expose` list, the OSCAT examples
/// included, publishes a variable for each of its patterns (specification 11, "OPC UA server
/// surface, security, and cold start"). Each is built in a copy, and its program's variables are
/// matched against the patterns through the library, as the runtime and `trust-runtime validate`
/// match them; `validate` itself refuses the OSCAT examples whose `io.toml` declares a Modbus RTU
/// device before it reaches the patterns (checklist G361). Catches a pattern that matches no
/// published variable, as every pattern of the OSCAT examples' lists did: they named properties of
/// the objects in `Main`, which are not variables, and the boiler room's named another instance
/// (G353).
#[test]
fn every_example_opcua_expose_pattern_matches_a_published_variable() {
    let repo = repository_root();
    let examples = repo.join("examples");
    let external = EXTERNAL_DEPENDENCY_EXAMPLES.map(|name| examples.join(name));
    let projects = example_projects_with_st_sources(&examples)
        .into_iter()
        .filter(|project| !external.contains(project) && has_opcua_expose_list(project))
        .collect::<Vec<_>>();
    assert!(
        projects
            .iter()
            .any(|project| is_oscat_example(&examples, project)),
        "the OSCAT examples' OPC UA lists are checked"
    );
    let failures = failures_in_parallel(&repo, &projects, |project| {
        let (_root, copy) = built_copy(&repo, project)?;
        let bundle = trust_runtime::config::RuntimeBundle::load(&copy)
            .map_err(|error| format!("load the built project: {error}"))?;
        let program = trust_runtime::CompiledRuntime::load(
            bundle.image.clone(),
            bundle.runtime.resource_name.clone(),
        )
        .map_err(|error| format!("load the program: {error}"))?;
        let state = program
            .snapshot()
            .map_err(|error| format!("read the program's state: {error}"))?;
        let unmatched = trust_runtime::opcua::unmatched_expose_patterns(
            &state.variables(),
            |symbol| state.value_of(symbol),
            &bundle.runtime.opcua.expose,
        )
        .map_err(|error| format!("match the patterns: {error}"))?;
        if unmatched.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "patterns that match no published variable: {unmatched:?}"
            ))
        }
    });
    assert!(
        failures.is_empty(),
        "{} of {} examples with an OPC UA expose list publish nothing for a pattern:\n{}",
        failures.len(),
        projects.len(),
        failures.join("\n")
    );
}

/// Whether the project's `runtime.toml` enables the OPC UA server with an `expose` list.
fn has_opcua_expose_list(project: &Path) -> bool {
    let Ok(text) = fs::read_to_string(project.join("runtime.toml")) else {
        return false;
    };
    let Ok(document) = toml::from_str::<toml::Value>(&text) else {
        return false;
    };
    let opcua = document
        .get("runtime")
        .and_then(|runtime| runtime.get("opcua"));
    let enabled = opcua
        .and_then(|opcua| opcua.get("enabled"))
        .and_then(toml::Value::as_bool)
        .unwrap_or(false);
    let listed = opcua
        .and_then(|opcua| opcua.get("expose"))
        .and_then(toml::Value::as_array)
        .is_some_and(|expose| !expose.is_empty());
    enabled && listed
}

/// The multi-host demos (`examples/runtime_cloud/multi_host_topology_demo`): each profile, with its
/// io file and `multi_driver`'s program, whose configuration the bootstrap scripts copy with the
/// profile's resource (`RESOURCE runtime_<id> ON`), builds. Catches a profile whose resource is
/// not an IEC identifier, as `runtime-a` to `runtime-e` were, and a bootstrap whose program
/// declares another resource, as `CommMultiDriverRes` did: a build refuses both (spec 11 §6.7.1,
/// checklist G245), so neither demo could start.
#[test]
fn the_topology_demos_projects_build_as_their_bootstrap_makes_them() {
    let repo = repository_root();
    let demo = repo.join("examples/runtime_cloud/multi_host_topology_demo");
    let template = repo.join("examples/communication/multi_driver");
    let configuration =
        fs::read_to_string(template.join("src/config.st")).expect("multi_driver's configuration");
    assert_eq!(
        configuration
            .lines()
            .filter(|line| line.starts_with("RESOURCE CommMultiDriverRes ON "))
            .count(),
        1,
        "the line the bootstrap scripts rename"
    );
    let mut profiles = fs::read_dir(&demo)
        .expect("the demo folder")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("runtime-") && name.ends_with(".toml"))
        })
        .collect::<Vec<_>>();
    profiles.sort();
    assert_eq!(
        profiles.len(),
        8,
        "the five runtimes and the realistic demo's three"
    );

    let failures = failures_in_parallel(&repo, &profiles, |profile| {
        let id = profile
            .file_stem()
            .and_then(|stem| stem.to_str())
            .and_then(|stem| stem.strip_prefix("runtime-"))
            .ok_or("a profile named runtime-<id>.toml")?;
        let resource = format!("runtime_{}", id.replace('-', "_"));
        let text = fs::read_to_string(profile).map_err(|error| error.to_string())?;
        if !text.contains(&format!("[resource]\nname = \"{resource}\"")) {
            return Err(format!("the profile does not name its resource {resource}"));
        }
        let root = TempRoot::new("topology-demo");
        let project = root.path().join(format!("runtime-{id}"));
        let source = project.join("src");
        fs::create_dir_all(&source).map_err(|error| error.to_string())?;
        let copies = [
            (profile.to_path_buf(), project.join("runtime.toml")),
            (demo.join(format!("io-{id}.toml")), project.join("io.toml")),
            (
                template.join("trust-lsp.toml"),
                project.join("trust-lsp.toml"),
            ),
            (template.join("src/main.st"), source.join("main.st")),
        ];
        for (from, to) in copies {
            fs::copy(&from, &to).map_err(|error| format!("copy {}: {error}", from.display()))?;
        }
        fs::write(
            source.join("config.st"),
            configuration.replace(
                "RESOURCE CommMultiDriverRes ON ",
                &format!("RESOURCE {resource} ON "),
            ),
        )
        .map_err(|error| error.to_string())?;
        let build = cli(&["build"], &project);
        if build.status.success() {
            Ok(())
        } else {
            Err(failure("build", &build))
        }
    });
    assert!(
        failures.is_empty(),
        "{} of {} demo projects failed to build:\n{}",
        failures.len(),
        profiles.len(),
        failures.join("\n")
    );
}

/// Launch selects the configured resource by name, compared case-insensitively, or the legacy
/// placeholder the compiler gives sources that declare no resource (spec 11 §6.7.1).
/// Specification 22, "Shipped project example corpus": the vendor library stubs example, an editor
/// project without runtime.toml, builds as its README's step 6 writes it, in a copy of its folder:
/// `trust-runtime build --project . --sources src --sources vendor/siemens`, from its four sources,
/// the project's two and the stubs' two. Catches a build that no longer takes a second source
/// folder, and a README step that names another command; the language server's side of the
/// walkthrough is trust-lsp's `handlers::tests::vendor_library_stubs`.
#[test]
fn the_vendor_library_stubs_example_builds_with_its_stubs_as_its_readme_writes_it() {
    let example = repository_root()
        .join("examples")
        .join("vendor_library_stubs");
    let readme = fs::read_to_string(example.join("README.md")).expect("the README");
    let command = "trust-runtime build --project . --sources src --sources vendor/siemens";
    assert!(
        readme.contains(command),
        "the README's step 6 runs `{command}`"
    );
    let copy = TempRoot::new("vendor-library-stubs");
    copy_tree(&example, copy.path()).expect("copy the example");

    let output = trust_runtime()
        .args(command.split_whitespace().skip(1))
        .current_dir(copy.path())
        .output()
        .expect("run trust-runtime build");
    assert!(output.status.success(), "{}", failure("build", &output));
    assert!(
        copy.path().join("program.tpi").is_file(),
        "the build wrote no program.tpi"
    );
    let shown = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        stderr_text(&output)
    );
    assert!(shown.contains("Sources: 4 file(s)"), "{shown}");
    let mut sources: Vec<&str> = shown
        .lines()
        .filter_map(|line| line.strip_prefix(" - "))
        .filter_map(|path| Path::new(path).file_name()?.to_str())
        .collect();
    sources.sort_unstable();
    assert_eq!(
        sources,
        ["Configuration.st", "Main.st", "norm_scale.st", "tcon.st"],
        "{shown}"
    );
}

#[test]
fn every_example_configures_a_resource_its_sources_declare() {
    let repo = repository_root();
    let projects = example_projects_with_st_sources(&repo.join("examples"));
    let mut failures = Vec::new();
    for project in &projects {
        let configured = configured_resource_name(project);
        let declared = parsed_sources(project).resources;
        if !declared.is_empty()
            && !declared
                .iter()
                .any(|resource| resource.eq_ignore_ascii_case(&configured))
        {
            failures.push(format!(
                "{}: runtime.toml names resource '{configured}', the sources declare {declared:?}",
                relative_to(&repo, project)
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} example projects configure an undeclared resource:\n{}",
        failures.len(),
        projects.len(),
        failures.join("\n")
    );
}

/// Keeps the runnable set honest (specification 22): a runnable example outside `examples/OSCAT`
/// keeps its `TEST_PROGRAM`s only beside a configuration, whose production build leaves them
/// unbound; an OSCAT example is a test-only project, so one without tests would go untested.
#[test]
fn test_programs_live_beside_a_configuration_or_in_the_oscat_test_projects() {
    let repo = repository_root();
    let examples = repo.join("examples");
    let mismatched = example_projects_with_st_sources(&examples)
        .into_iter()
        .filter(|project| {
            let parsed = parsed_sources(project);
            if is_oscat_example(&examples, project) {
                !parsed.test_programs
            } else {
                parsed.test_programs && parsed.resources.is_empty()
            }
        })
        .map(|project| relative_to(&repo, &project))
        .collect::<Vec<_>>();
    assert!(
        mismatched.is_empty(),
        "these examples declare TEST_PROGRAMs without a configuration outside examples/OSCAT, \
         or none inside it: {mismatched:?}"
    );
}

/// The shipped examples and the libraries' examples omit the control endpoint, so every platform
/// uses its default, and commit no token of any section. An example keeps an explicit Unix socket
/// only where its own instructions name that socket: a Markdown file or a start script beside its
/// runtime configuration; a trust-lsp.toml is configuration and does not count (spec 11, section
/// 6.8.0a). Catches a committed token or a placeholder in its place, in any section: ten examples
/// shipped `[runtime.mesh] auth_token = "trust-example-token"`, which every truST user can read,
/// and the plant library's examples a control token (G588). Also catches an endpoint the platform
/// default should give, and a socket pinned in an example's configuration files alone, as
/// examples' trust-lsp.toml files pinned a socket that no runtime of theirs bound.
#[test]
fn every_example_commits_no_token_and_omits_the_control_endpoint_or_names_its_socket() {
    let repo = repository_root();
    let mut configs = Vec::new();
    collect_runtime_configs(&repo.join("examples"), &mut configs);
    let libraries = fs::read_dir(repo.join("libraries")).expect("the libraries folder");
    for library in libraries.flatten() {
        collect_runtime_configs(&library.path().join("examples"), &mut configs);
    }
    assert!(
        configs
            .iter()
            .any(|config| config.starts_with(repo.join("examples")))
            && configs
                .iter()
                .any(|config| config.starts_with(repo.join("libraries"))),
        "no runtime configuration found among the examples or among the libraries' examples"
    );

    let mut failures = Vec::new();
    for config in &configs {
        let name = relative_to(&repo, config);
        let text = fs::read_to_string(config)
            .unwrap_or_else(|error| panic!("read {}: {error}", config.display()));
        let value: toml::Value = match toml::from_str(&text) {
            Ok(value) => value,
            Err(error) => {
                failures.push(format!("{name}: does not parse: {error}"));
                continue;
            }
        };
        let mut tokens = Vec::new();
        committed_tokens(&value, "", &mut tokens);
        failures.extend(
            tokens
                .iter()
                .map(|token| format!("{name}: commits {token}")),
        );
        let Some(control) = value
            .get("runtime")
            .and_then(|runtime| runtime.get("control"))
            .and_then(toml::Value::as_table)
        else {
            continue;
        };
        let Some(endpoint) = control.get("endpoint") else {
            continue;
        };
        let Some(socket) = endpoint
            .as_str()
            .and_then(|endpoint| endpoint.strip_prefix("unix://"))
        else {
            failures.push(format!(
                "{name}: names the control endpoint {endpoint}, which is not an explicit Unix socket"
            ));
            continue;
        };
        let folder = config
            .parent()
            .expect("an example configuration has a folder");
        if !instructions_name_socket(folder, socket) {
            failures.push(format!(
                "{name}: names the socket {socket}, which no Markdown file or start script beside it names"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} example runtime configurations break the token or control endpoint rule:\n{}",
        failures.len(),
        configs.len(),
        failures.join("\n")
    );
}

/// Pushes onto `found` the dotted path of every `auth_token` key in `value`, below `path`, in any
/// table or array of tables.
fn committed_tokens(value: &toml::Value, path: &str, found: &mut Vec<String>) {
    match value {
        toml::Value::Table(table) => {
            for (key, item) in table {
                let below = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                if key == "auth_token" {
                    found.push(below.clone());
                }
                committed_tokens(item, &below, found);
            }
        }
        toml::Value::Array(items) => {
            for item in items {
                committed_tokens(item, path, found);
            }
        }
        _ => {}
    }
}

/// Collects every `runtime*.toml` below `folder`, leaving out [`SKIPPED_ENTRIES`].
fn collect_runtime_configs(folder: &Path, configs: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if SKIPPED_ENTRIES.contains(&name.as_str()) {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            collect_runtime_configs(&path, configs);
        } else if name.starts_with("runtime") && name.ends_with(".toml") {
            configs.push(path);
        }
    }
}

/// Whether the example's own instructions in `folder` name `socket`: a Markdown file or a shell
/// script.
fn instructions_name_socket(folder: &Path, socket: &str) -> bool {
    let Ok(entries) = fs::read_dir(folder) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        let instructions = name.ends_with(".md") || name.ends_with(".sh");
        instructions && fs::read_to_string(entry.path()).is_ok_and(|text| text.contains(socket))
    })
}

#[test]
fn validate_rejects_a_configured_resource_the_program_does_not_declare() {
    let root = TempRoot::new("undeclared-resource");
    let project = root.path().join("project");
    write_project(&project, DECLARED_RESOURCE_SOURCE, "Missing");
    // The build refuses the resource the program does not declare (specification 11 §6.8.1d).
    let build = cli(&["build"], &project);
    assert!(
        !build.status.success(),
        "build must refuse a resource the program does not declare"
    );
    let build_error = stderr_text(&build);
    assert!(
        build_error.contains(UNDECLARED_RESOURCE_ERROR),
        "build must name the configured resource; stderr:\n{build_error}"
    );

    // An image built for the declared resource is refused once runtime.toml names another, from the
    // name the image carries (specification 44 §5.2).
    write_project(&project, DECLARED_RESOURCE_SOURCE, "Line1");
    let build = cli(&["build"], &project);
    assert!(build.status.success(), "{}", failure("build", &build));
    write_project(&project, DECLARED_RESOURCE_SOURCE, "Missing");

    let validate = cli(&["validate"], &project);
    assert!(
        !validate.status.success(),
        "validate must reject a resource the program does not declare"
    );
    let validate_error = stderr_text(&validate);
    assert!(
        validate_error.contains(UNDECLARED_RESOURCE_ERROR),
        "validate must report the launch error; stderr:\n{validate_error}"
    );

    let (launch_status, launch_error) = launch_failure(root.path(), &project);
    assert!(
        !launch_status.success(),
        "play must not start an undeclared resource"
    );
    assert!(
        launch_error.contains(UNDECLARED_RESOURCE_ERROR),
        "play must report the same error as validate; stderr:\n{launch_error}"
    );
}

#[test]
fn validate_accepts_the_configured_resource_by_case_and_by_legacy_placeholder() {
    let root = TempRoot::new("resource-selection");
    let by_case = root.path().join("by-case");
    write_project(&by_case, DECLARED_RESOURCE_SOURCE, "line1");
    let placeholder = root.path().join("placeholder");
    write_project(&placeholder, PLACEHOLDER_SOURCE, "Anything");

    for project in [&by_case, &placeholder] {
        let build = cli(&["build"], project);
        assert!(build.status.success(), "{}", failure("build", &build));
    }
    let validate = cli(&["validate", "--ci"], &by_case);
    assert!(
        validate.status.success(),
        "{}",
        failure("validate", &validate)
    );
    let payload: serde_json::Value =
        serde_json::from_slice(&validate.stdout).expect("validate --ci prints JSON");
    assert_eq!(payload["status"], "ok");
    assert_eq!(payload["resource"], "line1");

    let validate = cli(&["validate", "--ci"], &placeholder);
    assert!(
        validate.status.success(),
        "{}",
        failure("validate", &validate)
    );
}

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .canonicalize()
        .expect("resolve the repository root")
}

fn relative_to(repo: &Path, path: &Path) -> String {
    path.strip_prefix(repo)
        .unwrap_or(path)
        .display()
        .to_string()
}

fn trust_runtime() -> Command {
    Command::new(
        std::env::var_os("CARGO_BIN_EXE_trust-runtime")
            .expect("Cargo must provide trust-runtime binary while executing integration tests"),
    )
}

/// Runs `trust-runtime <args> --project <project>`.
fn cli(args: &[&str], project: &Path) -> Output {
    trust_runtime()
        .args(args)
        .arg("--project")
        .arg(project)
        .output()
        .unwrap_or_else(|error| panic!("run trust-runtime {}: {error}", args.join(" ")))
}

fn failure(step: &str, output: &Output) -> String {
    format!(
        "{step} exited with {}:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim_end()
    )
}

fn stderr_text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Starts `play` on the project and waits for it to exit, logging stderr under `logs`.
fn launch_failure(logs: &Path, project: &Path) -> (ExitStatus, String) {
    let stderr_path = logs.join("play.stderr");
    let mut child = trust_runtime()
        .args(["play", "--project"])
        .arg(project)
        .stdin(Stdio::null())
        .stdout(fs::File::create(logs.join("play.stdout")).expect("create play stdout log"))
        .stderr(fs::File::create(&stderr_path).expect("create play stderr log"))
        .spawn()
        .expect("spawn trust-runtime play");
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().expect("poll trust-runtime play") {
            break status;
        }
        if started.elapsed() >= LAUNCH_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            panic!("play still running after {LAUNCH_TIMEOUT:?}; it should fail before starting");
        }
        thread::sleep(Duration::from_millis(20));
    };
    let stderr = fs::read_to_string(&stderr_path).expect("read play stderr log");
    (status, stderr)
}

/// Every folder under `examples` that has a runtime.toml and ST sources under its `src/`. A
/// runtime.toml in a folder without such sources (for example a nested `src/runtime.toml`) is not
/// a project of its own.
fn example_projects_with_st_sources(examples: &Path) -> Vec<PathBuf> {
    let mut projects = Vec::new();
    collect_projects(examples, &mut projects);
    projects.sort();
    projects
}

fn collect_projects(dir: &Path, projects: &mut Vec<PathBuf>) {
    if dir.join("runtime.toml").is_file() && contains_st_source(&dir.join("src")) {
        projects.push(dir.to_path_buf());
    }
    let entries =
        fs::read_dir(dir).unwrap_or_else(|error| panic!("read {}: {error}", dir.display()));
    for entry in entries {
        let path = entry.expect("read example entry").path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        if path.is_dir() && !name.starts_with('.') && name != "target" && name != "node_modules" {
            collect_projects(&path, projects);
        }
    }
}

/// Whether the tree under `dir` holds a Structured Text source.
fn contains_st_source(dir: &Path) -> bool {
    !st_sources(dir).is_empty()
}

/// The `.st` and `.pou` files under `dir`, the extensions the bundle builder collects
/// (`collect_source_paths`, `host/bundle_builder/build.rs`).
fn st_sources(dir: &Path) -> Vec<PathBuf> {
    let mut sources = Vec::new();
    collect_st_sources(dir, &mut sources);
    sources
}

fn collect_st_sources(dir: &Path, sources: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_st_sources(&path, sources);
        } else if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                extension.eq_ignore_ascii_case("st") || extension.eq_ignore_ascii_case("pou")
            })
        {
            sources.push(path);
        }
    }
}

fn is_oscat_example(examples: &Path, project: &Path) -> bool {
    project.starts_with(examples.join("OSCAT"))
}

/// What a project's own sources declare, read with the truST parser.
struct ParsedSources {
    /// The names of the declared RESOURCEs.
    resources: Vec<String>,
    /// Whether any source declares a `TEST_PROGRAM`.
    test_programs: bool,
}

fn parsed_sources(project: &Path) -> ParsedSources {
    let mut parsed = ParsedSources {
        resources: Vec::new(),
        test_programs: false,
    };
    for path in st_sources(&project.join("src")) {
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        let root = trust_syntax::parser::parse(&text).syntax();
        parsed.test_programs |= root
            .descendants_with_tokens()
            .any(|element| element.kind() == SyntaxKind::KwTestProgram);
        parsed.resources.extend(
            root.descendants()
                .filter(|node| node.kind() == SyntaxKind::Resource)
                .filter_map(|resource| {
                    resource
                        .children()
                        .find(|child| child.kind() == SyntaxKind::Name)
                })
                .filter_map(|name| {
                    name.descendants_with_tokens()
                        .filter_map(|element| element.into_token())
                        .find(|token| token.kind() == SyntaxKind::Ident)
                        .map(|token| token.text().to_string())
                }),
        );
    }
    parsed
}

/// The `[resource] name` of a project's runtime.toml.
fn configured_resource_name(project: &Path) -> String {
    let path = project.join("runtime.toml");
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    let runtime: toml::Value =
        toml::from_str(&text).unwrap_or_else(|error| panic!("parse {}: {error}", path.display()));
    runtime
        .get("resource")
        .and_then(|resource| resource.get("name"))
        .and_then(toml::Value::as_str)
        .unwrap_or_else(|| panic!("{} has no [resource] name", path.display()))
        .to_string()
}

/// Runs `check` on every project on up to [`MAX_BUILD_WORKERS`] threads and returns the
/// failures in project order.
fn failures_in_parallel(
    repo: &Path,
    projects: &[PathBuf],
    check: impl Fn(&Path) -> Result<(), String> + Sync,
) -> Vec<String> {
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    let workers = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MAX_BUILD_WORKERS);
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(project) = projects.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Err(error) = check(project) {
                        failures
                            .lock()
                            .expect("failure list lock")
                            .push(format!("{}\n    {error}", relative_to(repo, project)));
                    }
                }
            });
        }
    });
    let mut failures = failures.into_inner().expect("failure list lock");
    failures.sort();
    failures
}

/// A built copy of one example, with its dependencies copied to the same positions relative to the
/// repository root, in the returned root, which removes it when dropped.
fn built_copy(repo: &Path, project: &Path) -> Result<(TempRoot, PathBuf), String> {
    let root = TempRoot::new("example");
    let copy = root.path().join(strip_repo(repo, project)?);
    copy_tree(project, &copy)?;
    let layout = inspect_project_layout(project, &[])
        .map_err(|error| format!("resolve trust-lsp.toml dependencies: {error:#}"))?;
    for dependency in &layout.dependency_roots {
        copy_tree(dependency, &root.path().join(strip_repo(repo, dependency)?))?;
    }
    let build = cli(&["build"], &copy);
    if !build.status.success() {
        return Err(failure("build", &build));
    }
    Ok((root, copy))
}

/// Copies one example and its dependencies, then builds and validates the copy. A failed build
/// is reported alone, because validate would only repeat it.
fn build_and_validate_copy(repo: &Path, project: &Path) -> Result<(), String> {
    let (_root, copy) = built_copy(repo, project)?;
    #[cfg(windows)]
    use_tcp_control_endpoint(&copy.join("runtime.toml"))?;
    let validate = cli(&["validate"], &copy);
    if !validate.status.success() {
        return Err(failure("validate", &validate));
    }
    Ok(())
}

/// Most examples name no control endpoint, so every platform validates them with its default.
/// The few that keep an explicit Unix socket, because their own instructions name it (spec 11,
/// section 6.8.0a), cannot be validated on Windows, which has no Unix sockets. On Windows such a
/// copy gets a loopback TCP endpoint with a token; everything else is validated unchanged. It is
/// compiled everywhere, so every platform type-checks it, and called only on Windows.
#[cfg_attr(not(windows), allow(dead_code))]
fn use_tcp_control_endpoint(runtime_toml: &Path) -> Result<(), String> {
    let text = fs::read_to_string(runtime_toml)
        .map_err(|error| format!("read {}: {error}", runtime_toml.display()))?;
    let mut document = text
        .parse::<toml_edit::DocumentMut>()
        .map_err(|error| format!("parse {}: {error}", runtime_toml.display()))?;
    let control = &mut document["runtime"]["control"];
    let unix_endpoint = control
        .get("endpoint")
        .and_then(|endpoint| endpoint.as_str())
        .is_some_and(|endpoint| endpoint.starts_with("unix://"));
    if !unix_endpoint {
        return Ok(());
    }
    control["endpoint"] = toml_edit::value("tcp://127.0.0.1:0");
    if control.get("auth_token").is_none() {
        control["auth_token"] = toml_edit::value("trust-examples-token");
    }
    fs::write(runtime_toml, document.to_string())
        .map_err(|error| format!("write {}: {error}", runtime_toml.display()))
}

fn strip_repo<'a>(repo: &Path, path: &'a Path) -> Result<&'a Path, String> {
    path.strip_prefix(repo)
        .map_err(|_| format!("{} is outside the repository", path.display()))
}

/// Copies a directory tree, leaving out [`SKIPPED_ENTRIES`]. Symbolic links are followed.
fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|error| format!("create {}: {error}", to.display()))?;
    let entries =
        fs::read_dir(from).map_err(|error| format!("read {}: {error}", from.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("read {}: {error}", from.display()))?;
        let name = entry.file_name();
        if name
            .to_str()
            .is_some_and(|name| SKIPPED_ENTRIES.contains(&name))
        {
            continue;
        }
        let source = entry.path();
        let target = to.join(&name);
        let metadata = fs::metadata(&source)
            .map_err(|error| format!("inspect {}: {error}", source.display()))?;
        if metadata.is_dir() {
            copy_tree(&source, &target)?;
        } else {
            fs::copy(&source, &target)
                .map_err(|error| format!("copy {}: {error}", source.display()))?;
        }
    }
    Ok(())
}

/// Writes a project with `source`, a runtime.toml that names `resource`, and a loopback io.toml.
/// The runtime.toml names no control endpoint, so every platform uses its own default.
fn write_project(project: &Path, source: &str, resource: &str) {
    write_file(&project.join("src").join("main.st"), source);
    let runtime = render_runtime_toml(&resource.into(), 10);
    write_file(&project.join("runtime.toml"), &runtime);
    let io = build_io_config_auto("loopback").expect("build loopback io template");
    write_file(&project.join("io.toml"), &render_io_toml(&io));
}

fn write_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .unwrap_or_else(|error| panic!("create {}: {error}", parent.display()));
    }
    fs::write(path, contents).unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
}

/// A private directory under the system temp directory, removed when dropped.
struct TempRoot(PathBuf);

impl TempRoot {
    fn new(prefix: &str) -> Self {
        for _ in 0..64 {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system time before unix epoch")
                .as_nanos();
            let sequence = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = trust_test_support::unique_temp_path(&format!(
                "trust-runtime-{prefix}-{}-{nanos}-{sequence}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create temp directory {}: {error}", path.display()),
            }
        }
        panic!("failed to allocate a unique temp directory for {prefix}")
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
