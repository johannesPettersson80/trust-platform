use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(prefix: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let dir = trust_test_support::unique_temp_path(&format!("{prefix}-{stamp}"));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// Builds the project at `root` for this computer, as `trust-runtime build` does: the program image
/// `program.tpi` with its deployment record (specification 44 §8.8, NX-15). The build needs the
/// toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.
fn build(root: &Path) -> anyhow::Result<BundleBuildReport> {
    let toolchain = crate::native::Toolchain::find()?;
    let target = crate::native::Target::this_cpu()
        .ok_or_else(|| anyhow::anyhow!("this computer's CPU runs no program image"))?;
    build_program_image(root, &[], target, &toolchain, false, true)
}

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dir");
    }
    fs::write(path, content).expect("write file");
}

fn write_root_source(root: &Path) {
    write_file(
        &root.join("src/main.st"),
        r#"
PROGRAM Main
VAR
    y : INT;
END_VAR
y := DepDouble(2);
END_PROGRAM
"#,
    );
}

fn write_dependency_source(root: &Path, name: &str) {
    write_file(
        &root.join("src/lib.st"),
        &format!(
            r#"
FUNCTION {name} : INT
VAR_INPUT
    x : INT;
END_VAR
{name} := x * 2;
END_FUNCTION
"#
        ),
    );
}

fn write_cross_file_global_struct_project(root: &Path) {
    write_file(
        &root.join("src/01_types.st"),
        r#"
TYPE CARRIER :
STRUCT
    A : INT;
END_STRUCT
END_TYPE
"#,
    );
    write_file(
        &root.join("src/02_globals.st"),
        r#"
VAR_GLOBAL
    G : CARRIER;
END_VAR
"#,
    );
    write_file(
        &root.join("src/main.st"),
        r#"
PROGRAM Main
VAR
    x : INT;
END_VAR
x := G.A;
END_PROGRAM
"#,
    );
}

/// The build writes `build/install.<triple>.bin`, the container `trust-runtime ctl install` takes
/// (specification 34 §5.1, §11.2; specification 44 §4.1): a `TRSTA002` container of the first
/// install sequence that holds exactly the image and the record the build wrote, the image at the
/// first 64-byte boundary after the header. Catches a container a user would have to pack with a
/// developer tool, and one that pairs the image with another record.
#[test]
fn build_writes_the_container_ctl_install_takes() {
    let root = temp_dir("trust-runtime-build-install");
    write_file(
        &root.join("src/main.st"),
        "PROGRAM Main\nVAR\n    y : INT;\nEND_VAR\ny := y + 1;\nEND_PROGRAM\n",
    );
    let report = build(&root).expect("the project builds");
    let triple = report.json["target"]
        .as_str()
        .expect("the target")
        .to_string();
    assert_eq!(
        report.install,
        root.join("build").join(format!("install.{triple}.bin"))
    );
    assert_eq!(report.json["install"], report.install.display().to_string());
    let container = fs::read(&report.install).expect("the container is written");
    let image = fs::read(&report.image).expect("the image");
    let record = fs::read(&report.record).expect("the record");
    assert_eq!(&container[..8], b"TRSTA002");
    let decoded = trust_runtime_services::installation::decode_sequenced(&container)
        .expect("the container reads");
    assert_eq!(
        decoded.sequence,
        trust_runtime_services::installation::FIRST_SEQUENCE
    );
    assert_eq!(decoded.installed.program, image.as_slice());
    assert_eq!(decoded.installed.record, record.as_slice());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn build_includes_transitive_dependency_sources() {
    let root = temp_dir("trust-runtime-build-deps");
    let dep_a = root.join("deps/lib-a");
    let dep_b = root.join("deps/lib-b");
    write_root_source(&root);
    write_dependency_source(&dep_a, "DepDouble");
    write_dependency_source(&dep_b, "DepTriple");
    write_file(
        &root.join("trust-lsp.toml"),
        r#"
[dependencies]
LibA = { path = "deps/lib-a", version = "1.0.0" }
"#,
    );
    write_file(
        &dep_a.join("trust-lsp.toml"),
        r#"
[package]
version = "1.0.0"

[dependencies]
LibB = { path = "../lib-b", version = "2.0.0" }
"#,
    );
    write_file(
        &dep_b.join("trust-lsp.toml"),
        r#"
[package]
version = "2.0.0"
"#,
    );

    let report = build(&root).expect("build should pass");
    assert!(report.image.exists());
    assert!(report.sources.iter().any(|path| path.ends_with("main.st")));
    assert!(report.sources.iter().any(|path| path.ends_with("lib.st")));
    assert_eq!(
        report.resolved_dependencies,
        vec!["LibA".to_string(), "LibB".to_string()]
    );
    // `build --ci` reports the same: the project's main.st and each dependency's lib.st.
    assert_eq!(report.json["source_count"], serde_json::json!(3));
    assert_eq!(
        report.json["resolved_dependencies"],
        serde_json::json!(["LibA", "LibB"])
    );

    let inspection = inspect_project_layout(&root, &[]).expect("inspection should pass");
    assert_eq!(inspection.sources_roots.len(), 1);
    assert!(inspection.sources_roots[0].ends_with("src"));
    assert!(inspection
        .manifest_path
        .as_ref()
        .is_some_and(|path| path.ends_with("trust-lsp.toml")));
    assert_eq!(
        inspection.resolved_dependencies,
        vec!["LibA".to_string(), "LibB".to_string()]
    );
    assert_eq!(inspection.dependency_roots.len(), 2);
    assert!(inspection
        .sources
        .iter()
        .any(|path| path.ends_with("main.st")));
    assert!(inspection
        .sources
        .iter()
        .any(|path| path.ends_with("lib.st")));

    fs::remove_dir_all(root).ok();
}

#[test]
fn build_accepts_cross_file_root_global_struct_field_access() {
    let root = temp_dir("trust-runtime-build-cross-file-global-struct");
    write_cross_file_global_struct_project(&root);

    let report = build(&root).expect("build should pass");
    assert!(report.image.exists());
    assert!(report
        .sources
        .iter()
        .any(|path| path.ends_with("01_types.st")));
    assert!(report
        .sources
        .iter()
        .any(|path| path.ends_with("02_globals.st")));
    assert!(report.sources.iter().any(|path| path.ends_with("main.st")));

    fs::remove_dir_all(root).ok();
}

#[test]
fn build_emits_hash_bound_openot_definition_for_the_compiled_sources() {
    let root = temp_dir("trust-runtime-build-openot-definition");
    let library_sources = [
        (
            "openot_control_block.st",
            include_str!("../../../tests/fixtures/openot/iec61131/src/openot_control_block.st.txt"),
        ),
        (
            "openot_crc32c.st",
            include_str!("../../../tests/fixtures/openot/iec61131/src/openot_crc32c.st.txt"),
        ),
        (
            "openot_lifecycle.st",
            include_str!("../../../tests/fixtures/openot/iec61131/src/openot_lifecycle.st.txt"),
        ),
        (
            "openot_message.st",
            include_str!("../../../tests/fixtures/openot/iec61131/src/openot_message.st.txt"),
        ),
        (
            "openot_producer.st",
            include_str!("../../../tests/fixtures/openot/iec61131/src/openot_producer.st.txt"),
        ),
        (
            "openot_records_dropped.st",
            include_str!(
                "../../../tests/fixtures/openot/iec61131/src/openot_records_dropped.st.txt"
            ),
        ),
        (
            "openot_ring256_producer.st",
            include_str!(
                "../../../tests/fixtures/openot/iec61131/src/openot_ring256_producer.st.txt"
            ),
        ),
        (
            "openot_ring.st",
            include_str!("../../../tests/fixtures/openot/iec61131/src/openot_ring.st.txt"),
        ),
        (
            "openot_source_high_water.st",
            include_str!(
                "../../../tests/fixtures/openot/iec61131/src/openot_source_high_water.st.txt"
            ),
        ),
        (
            "openot_value_state.st",
            include_str!("../../../tests/fixtures/openot/iec61131/src/openot_value_state.st.txt"),
        ),
        (
            "openot_wire_encode.st",
            include_str!("../../../tests/fixtures/openot/iec61131/src/openot_wire_encode.st.txt"),
        ),
    ];
    for (name, source) in library_sources {
        write_file(&root.join("src").join(name), source);
    }
    write_file(
        &root.join("src/main.st"),
        r#"
PROGRAM Main
VAR
    Start : BOOL {attribute 'oot' := 'message', 'template' := 'bundle proof'};
END_VAR
Start := TRUE;
END_PROGRAM
"#,
    );

    build(&root).expect("build should pass");

    let definition_path = root.join("openot-definition.json");
    let bytes = fs::read(&definition_path).expect("build must emit OpenOT definition");
    let definition: open_ot_definition::DefinitionFile =
        serde_json::from_slice(&bytes).expect("emitted definition must parse");
    let hash = open_ot_definition::compute_content_hash(&definition)
        .expect("emitted definition hash must verify");
    assert_eq!(definition.header.content_hash, hash.content_hash);
    assert!(definition
        .message_templates
        .iter()
        .any(|template| template.format == "bundle proof"));

    fs::remove_dir_all(root).ok();
}

/// Specification 11 §6.8.1c: `--sources` may be given more than once, and the check takes the
/// sources of every folder it names, a file that two of them hold once, and no other. Worked by
/// hand (contributor issue #420's layout): `src/main.st` calls `DepDouble`, which only the stub
/// `vendor/stubs/lib.st` declares, and `st/form.st`, a third tree of `.st` files such as the
/// issue's editor forms, does not parse. `src` and `vendor/stubs` give those two files and check
/// clean; `vendor`, `vendor/stubs` and `src` give the same two, the stub once; the project folder
/// alone takes `st/form.st` too and fails. Catches a second folder left out (`DepDouble` unknown),
/// a file taken twice (`DepDouble` declared twice) and a tree taken that is not named.
#[test]
fn check_takes_every_named_source_folder_and_nothing_else() {
    let root = temp_dir("trust-runtime-check-source-folders");
    write_root_source(&root);
    write_file(
        &root.join("vendor/stubs/lib.st"),
        "FUNCTION DepDouble : INT\nVAR_INPUT\n    x : INT;\nEND_VAR\nDepDouble := x * 2;\nEND_FUNCTION\n",
    );
    write_file(
        &root.join("st/form.st"),
        "PROGRAM Form\n    this is no structured text (\nEND_PROGRAM\n",
    );

    let named = [PathBuf::from("src"), PathBuf::from("vendor/stubs")];
    let report = check_program(&root, &named).expect("src and the stubs check clean");
    let mut names: Vec<String> = report
        .sources
        .iter()
        .filter_map(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["lib.st", "main.st"]);

    let overlapping = [
        PathBuf::from("vendor"),
        PathBuf::from("vendor/stubs"),
        PathBuf::from("src"),
    ];
    let report = check_program(&root, &overlapping).expect("a file two folders hold is taken once");
    assert_eq!(report.sources.len(), 2);

    check_program(&root, &[PathBuf::from(".")]).expect_err("the project folder takes the forms");
    fs::remove_dir_all(root).ok();
}

#[test]
fn check_compiles_without_writing_the_program_image() {
    let root = temp_dir("trust-runtime-check-no-write");
    write_root_source(&root);
    write_dependency_source(&root.join("deps/lib-a"), "DepDouble");
    write_file(
        &root.join("trust-lsp.toml"),
        r#"
[dependencies]
LibA = "deps/lib-a"
"#,
    );

    let report = check_program(&root, &[]).expect("check should pass");
    assert!(report.sources.iter().any(|path| path.ends_with("main.st")));
    assert_eq!(report.resolved_dependencies, vec!["LibA".to_string()]);
    assert!(
        !root.join(crate::native::PROGRAM_IMAGE_FILE).exists(),
        "check must not write the program image"
    );

    fs::remove_dir_all(root).ok();
}

#[test]
fn build_fails_for_missing_dependency_path() {
    let root = temp_dir("trust-runtime-build-missing");
    write_root_source(&root);
    write_file(
        &root.join("trust-lsp.toml"),
        r#"
[dependencies]
Missing = "deps/missing"
"#,
    );

    let err = build(&root).expect_err("build should fail");
    let message = err.to_string();
    assert!(
        message.contains("L001: Dependency 'Missing' path does not exist"),
        "{message}"
    );

    fs::remove_dir_all(root).ok();
}

#[test]
fn build_fails_for_cyclic_dependencies() {
    let root = temp_dir("trust-runtime-build-cycle");
    let dep_a = root.join("deps/lib-a");
    let dep_b = root.join("deps/lib-b");
    write_root_source(&root);
    write_dependency_source(&dep_a, "DepDouble");
    write_dependency_source(&dep_b, "DepTriple");
    write_file(
        &root.join("trust-lsp.toml"),
        r#"
[dependencies]
LibA = { path = "deps/lib-a" }
"#,
    );
    write_file(
        &dep_a.join("trust-lsp.toml"),
        r#"
[dependencies]
LibB = { path = "../lib-b" }
"#,
    );
    write_file(
        &dep_b.join("trust-lsp.toml"),
        r#"
[dependencies]
LibA = { path = "../lib-a" }
"#,
    );

    let err = build(&root).expect_err("build should fail");
    let message = err.to_string();
    assert!(
        message.contains("L004: Dependency cycle detected: LibA -> LibB -> LibA"),
        "{message}"
    );

    fs::remove_dir_all(root).ok();
}

#[test]
fn build_fails_for_version_mismatch() {
    let root = temp_dir("trust-runtime-build-version");
    let dep_a = root.join("deps/lib-a");
    write_root_source(&root);
    write_dependency_source(&dep_a, "DepDouble");
    write_file(
        &root.join("trust-lsp.toml"),
        r#"
[dependencies]
LibA = { path = "deps/lib-a", version = "1.0.0" }
"#,
    );
    write_file(
        &dep_a.join("trust-lsp.toml"),
        r#"
[package]
version = "2.0.0"
"#,
    );

    let err = build(&root).expect_err("build should fail");
    let message = err.to_string();
    assert!(
        message.contains(
            "L002: Dependency 'LibA' requested version 1.0.0, but resolved package version is 2.0.0"
        ),
        "{message}"
    );

    fs::remove_dir_all(root).ok();
}

#[test]
fn dependency_resolution_order_is_deterministic() {
    let root = temp_dir("trust-runtime-build-deterministic");
    let dep_a = root.join("deps/lib-a");
    let dep_b = root.join("deps/lib-b");
    write_file(
        &root.join("src/main.st"),
        r#"
PROGRAM Main
VAR
    a : INT;
    b : INT;
END_VAR
a := ADouble(1);
b := BDouble(2);
END_PROGRAM
"#,
    );
    write_dependency_source(&dep_a, "ADouble");
    write_dependency_source(&dep_b, "BDouble");
    write_file(
        &root.join("trust-lsp.toml"),
        r#"
[dependencies]
LibB = { path = "deps/lib-b", version = "1.0.0" }
LibA = { path = "deps/lib-a", version = "1.0.0" }
"#,
    );
    write_file(
        &dep_a.join("trust-lsp.toml"),
        r#"
[package]
version = "1.0.0"
"#,
    );
    write_file(
        &dep_b.join("trust-lsp.toml"),
        r#"
[package]
version = "1.0.0"
"#,
    );

    let first = build(&root).expect("first build");
    let first_bytes =
        fs::read(generated_output_path!(&first.image, &root)).expect("read first program");
    let second = build(&root).expect("second build");
    let second_bytes =
        fs::read(generated_output_path!(&second.image, &root)).expect("read second program");

    assert_eq!(first.resolved_dependencies, second.resolved_dependencies);
    assert_eq!(first.sources, second.sources);
    assert_eq!(reproducible(&first_bytes), reproducible(&second_bytes));

    fs::remove_dir_all(root).ok();
}

#[test]
fn resolve_sources_root_prefers_src_directory() {
    let root = temp_dir("trust-runtime-resolve-src");
    write_file(&root.join("src/main.st"), "PROGRAM Main END_PROGRAM");

    let resolved = resolve_sources_root(&root, None).expect("resolve sources root");
    assert!(resolved.ends_with("src"));

    fs::remove_dir_all(root).ok();
}

#[test]
fn resolve_sources_root_rejects_legacy_sources_directory() {
    let root = temp_dir("trust-runtime-resolve-sources");
    write_file(&root.join("sources/main.st"), "PROGRAM Legacy END_PROGRAM");
    let err = resolve_sources_root(&root, None).expect_err("legacy sources should fail");
    let message = err.to_string();
    assert!(message.contains("missing src/ directory"));

    fs::remove_dir_all(root).ok();
}

// The project manifest is found under the language server's file names, so that the debugger finds
// the project whose `vendor_profile` it reads (docs/specs/07-standard-functions.md 2.10).
#[test]
fn find_project_manifest_finds_the_manifest_under_each_name() {
    let root = temp_dir("trust-runtime-project-manifest");
    assert_eq!(find_project_manifest(&root), None);
    for name in PROJECT_SETTINGS_FILES {
        write_file(&root.join(name), "[project]\n");
        assert_eq!(find_project_manifest(&root), Some(root.join(name)), "{name}");
        let _ = fs::remove_file(root.join(name));
    }
    let _ = fs::remove_dir_all(root);
}

#[test]
fn bundle_build_and_check_refuse_an_unknown_vendor_profile() {
    let root = temp_dir("trust-runtime-vendor-profile-build");
    write_file(&root.join("src/main.st"), "PROGRAM Main\nEND_PROGRAM\n");
    write_file(
        &root.join("trust-lsp.toml"),
        "[project]\nvendor_profile = \"codesys\"\n",
    );
    check_program(&root, &[]).expect("codesys project checks");
    write_file(
        &root.join("trust-lsp.toml"),
        "[project]\nvendor_profile = \"codesis\"\n",
    );
    let error = check_program(&root, &[])
        .expect_err("unknown vendor profile")
        .to_string();
    assert!(
        error.contains("unknown vendor_profile 'codesis'"),
        "{error}"
    );
    assert!(build(&root).is_err());
    assert!(!root.join(crate::native::PROGRAM_IMAGE_FILE).exists());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn native_build_labels_each_source_relative_to_the_project_root() {
    // Specification 12 §7.5.1.4 (kept by specification 44 §5.3) and specification 13: a file's
    // label is its path relative to the project root with `/` separators, and a client names the
    // file by a path that ends with it. On the C6 bench of 24 October 2026 the native image carried
    // the build computer's absolute path, so `breakpoints.set` with `src/main.st` was refused as an
    // unknown source path. Worked by hand: `<root>/src/main.st` -> `src/main.st` and
    // `<root>/src/motors/pump.st` -> `src/motors/pump.st`. Catches an absolute label and a label
    // with the platform's separator.
    let root = temp_dir("trust-native-labels");
    write_root_source(&root);
    write_file(
        &root.join("src/motors/pump.st"),
        "FUNCTION DepDouble : INT\nVAR_INPUT x : INT; END_VAR\nDepDouble := x * 2;\nEND_FUNCTION\n",
    );
    let sources = collect_project_sources_labelled(&root, &[]).expect("sources");
    let labels: Vec<&str> = sources
        .iter()
        .map(|source| source.path.as_deref().unwrap_or(""))
        .collect();
    assert_eq!(labels, ["src/main.st", "src/motors/pump.st"]);
    let _ = fs::remove_dir_all(&root);
}

/// Specification 11 §6.7.1: an image runs the one resource it was built from, so a project whose
/// `runtime.toml` names another resource than its program's `RESOURCE` is not built, and the names
/// compare without regard to case. Catches a build that writes an image the project then runs under
/// a resource its program does not declare.
#[test]
fn build_refuses_a_runtime_resource_that_is_not_the_program_resource() {
    let root = temp_dir("trust-runtime-build-resource");
    write_file(
        &root.join("src/main.st"),
        r#"
PROGRAM Main
END_PROGRAM
CONFIGURATION Plant
RESOURCE Line ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
"#,
    );
    write_file(
        &root.join("runtime.toml"),
        &crate::bundle_template::render_runtime_toml(&"Other".into(), 10),
    );
    let error = build(&root).expect_err("another resource is refused");
    assert!(
        error
            .to_string()
            .contains("resource 'Other' of runtime.toml is not the RESOURCE the program declares"),
        "{error}"
    );
    assert!(
        !root.join(crate::native::PROGRAM_IMAGE_FILE).exists(),
        "a refused build writes no program"
    );

    write_file(
        &root.join("runtime.toml"),
        &crate::bundle_template::render_runtime_toml(&"LINE".into(), 10),
    );
    build(&root).expect("the program's RESOURCE builds in any case");
    fs::remove_dir_all(root).ok();
}

/// The bytes of program image `image` that two builds of one project share (specification 44
/// NX-07): all but the build time in the header, the header's checksum over it and the signature.
fn reproducible(image: &[u8]) -> Vec<u8> {
    use trust_runtime_core::native::image::{Image, SectionId};
    let mut bytes = image.to_vec();
    bytes[8..12].fill(0);
    bytes[24..32].fill(0);
    if let Some(sign) = Image::parse(image)
        .expect("the program image parses")
        .section(SectionId::Sign)
    {
        let start = sign.offset as usize;
        bytes[start..start + sign.length as usize].fill(0);
    }
    bytes
}

/// A program with one `%Q` binding, `%QX0.0`, so its output image is one byte.
const IDENTIFY_PROGRAM: &str = r#"
PROGRAM Main
VAR
    lamp AT %QX0.0 : BOOL;
END_VAR
lamp := TRUE;
END_PROGRAM
"#;

/// A project folder with `source` as its program, a loopback `io.toml` and a `runtime.toml` that
/// sets `[runtime.identify] output` to `output` when there is one. It holds no `program.stbc`.
fn identify_project(prefix: &str, output: Option<&str>, source: &str) -> PathBuf {
    let root = temp_dir(prefix);
    let runtime = crate::bundle_template::render_runtime_toml(&smol_str::SmolStr::new("line"), 10);
    #[cfg(windows)]
    let runtime = runtime.replacen(
        "endpoint = \"unix:///tmp/trust-runtime.sock\"",
        "endpoint = \"tcp://127.0.0.1:0\"\nauth_token = \"trust-ci-token\"",
        1,
    );
    let runtime = match output {
        Some(output) => format!("{runtime}\n[runtime.identify]\noutput = \"{output}\"\n"),
        None => runtime,
    };
    write_file(&root.join("runtime.toml"), &runtime);
    write_file(
        &root.join("io.toml"),
        &crate::bundle_template::render_io_toml(
            &crate::bundle_template::build_io_config_auto("loopback").expect("loopback template"),
        ),
    );
    write_file(&root.join("src/main.st"), source);
    root
}

#[test]
fn a_program_that_uses_the_identify_output_is_refused_from_its_sources() {
    // Specification 11, "Identify", load: the check of `run` made on the program the sources compile
    // to, as `check` and `ide serve` make it. The program binds `%QX0.0`, so
    // `output = "%QX0.0"` is refused with the output and the binding named, and `%QX0.7`, a free bit
    // of the one-byte image, is accepted. Catches a source-based check that accepts what `run`
    // refuses, and one that refuses a good output.
    let used = identify_project("identify-used", Some("%QX0.0"), IDENTIFY_PROGRAM);
    assert_eq!(
        refuse_identify_output_use(&used, &[]),
        Err(crate::error::RuntimeError::InvalidConfig(
            "identify output %QX0.0 is used by the program: it binds %QX0.0".into()
        ))
    );

    let free = identify_project("identify-free", Some("%QX0.7"), IDENTIFY_PROGRAM);
    assert_eq!(refuse_identify_output_use(&free, &[]), Ok(()));
    let _ = fs::remove_dir_all(&used);
    let _ = fs::remove_dir_all(&free);
}

#[test]
fn nothing_to_check_is_not_refused_by_the_identify_check() {
    // Specification 11, "Identify", load: a project without `[runtime.identify] output` has nothing
    // to check, and sources that do not compile have no output image to check: `check` reports the
    // compile error itself and `ide serve` still serves the project so that it can be fixed.
    // Catches a check that refuses a project for a problem that is not its identify output.
    let without = identify_project("identify-none", None, IDENTIFY_PROGRAM);
    assert_eq!(refuse_identify_output_use(&without, &[]), Ok(()));

    let broken = identify_project("identify-broken", Some("%QX0.0"), "PROGRAM Main\nx := ;\n");
    assert_eq!(refuse_identify_output_use(&broken, &[]), Ok(()));

    let empty = temp_dir("identify-no-runtime-toml");
    assert_eq!(refuse_identify_output_use(&empty, &[]), Ok(()));
    let _ = fs::remove_dir_all(&without);
    let _ = fs::remove_dir_all(&broken);
    let _ = fs::remove_dir_all(&empty);
}

/// `build.json` lists the image's crates (specification 11 §6.8.1d): a path crate with a null
/// checksum, a registry crate with its archive's SHA-256 and a git crate with its commit, each in
/// lowercase hexadecimal; a project without a crate lists none. Catches a checksum printed for a
/// path crate, a git commit printed with its 12 zero bytes, and a source named otherwise.
#[test]
fn build_json_lists_each_crate_with_its_source_and_checksum() {
    use trust_runtime_core::deployment::{CrateSource, RustCrate};
    let mut commit = [0u8; 32];
    commit[..20].fill(0xCD);
    let rust_crate = |name: &str, version: &str, source, checksum| RustCrate {
        name: name.into(),
        version: version.into(),
        source,
        checksum,
    };
    let listed = crates_json(&[
        rust_crate("helper", "0.3.1", CrateSource::Path, [0; 32]),
        rust_crate("libm", "0.2.16", CrateSource::Registry, [0xAB; 32]),
        rust_crate("trust-ext", "1.0.0", CrateSource::Git, commit),
    ]);
    assert_eq!(
        listed,
        serde_json::json!([
            { "name": "helper", "version": "0.3.1", "source": "path", "checksum": null },
            { "name": "libm", "version": "0.2.16", "source": "registry", "checksum": "ab".repeat(32) },
            { "name": "trust-ext", "version": "1.0.0", "source": "git", "checksum": "cd".repeat(20) },
        ])
    );
    assert_eq!(crates_json(&[]), serde_json::json!([]));
}

/// Specification 14, "Intended usage split": the build resolves `[dependencies]` with the
/// language server's resolver, offline, and takes a `git` dependency from the checkout that the
/// language server fetched. The project calls `DepDouble`, which only the package's repository
/// defines, at its tag `v1`; the language server's online resolution fetches it, and the build
/// then compiles the program with the package's sources from that checkout, lists the package as
/// `Lib`, and leaves the lock file as it was. Catches the build that refused a `git` entry
/// because it read only `path` (G627), and a build that fetches or rewrites the lock.
#[test]
fn a_project_builds_with_a_git_dependency_that_the_language_server_fetched() {
    use super::dependencies::tests::{git_source, package_repository};
    let root = temp_dir("trust-runtime-build-git");
    write_root_source(&root);
    let _ = package_repository(&root.join("repos/lib"));
    write_file(
        &root.join("trust-lsp.toml"),
        &format!(
            "[dependencies]\nLib = {{ git = '{}', tag = \"v1\" }}\n",
            git_source(&root.join("repos/lib"))
        ),
    );
    let manifest = load_project_dependency_file(&root).expect("read the settings");
    let (declared, _) = dependencies::parse_project_dependencies(&root, &manifest.dependencies);
    let (_, issues) = dependencies::resolve_manifest_dependencies(
        &root,
        &declared,
        &dependencies::DependencySettings::new(None, false, false),
        &dependencies::DependencyPolicy::default(),
    );
    assert!(issues.is_empty(), "the language server fetches it: {issues:?}");
    let lock = fs::read(root.join("trust-lsp.lock")).expect("the language server's lock");

    let report = build(&root).expect("the project builds");

    assert_eq!(report.resolved_dependencies, vec!["Lib".to_owned()]);
    assert_eq!(report.dependency_roots.len(), 1);
    let checkout = &report.dependency_roots[0];
    assert!(
        checkout
            .parent()
            .is_some_and(|parent| parent.ends_with(Path::new(".trust-lsp").join("deps").join("git"))),
        "the checkout in the language server's cache: {}",
        checkout.display()
    );
    // The build lists each source by its canonical path.
    let checkout = checkout.canonicalize().expect("the checkout");
    assert!(
        report
            .sources
            .iter()
            .any(|source| source.starts_with(&checkout) && source.ends_with("lib.st")),
        "the package's source is compiled: {:?}",
        report.sources
    );
    assert_eq!(fs::read(root.join("trust-lsp.lock")).expect("the lock"), lock);

    fs::remove_dir_all(root).ok();
}

/// Specification 14: the build never clones or fetches, and a dependency that does not resolve
/// refuses it with its code and name; for `L007` the refusal says how to fetch it. The
/// project's `git` dependency was never fetched: the build is refused with `L007`, the
/// dependency's name and `trust-lsp check --project`, and creates no cache. Catches a build
/// that clones the repository itself, or that refuses without naming the dependency or the way
/// to fetch it.
#[test]
fn a_git_dependency_that_was_never_fetched_refuses_the_build_by_name() {
    use super::dependencies::tests::{git_source, package_repository};
    let root = temp_dir("trust-runtime-build-git-unfetched");
    write_root_source(&root);
    let _ = package_repository(&root.join("repos/lib"));
    write_file(
        &root.join("trust-lsp.toml"),
        &format!(
            "[dependencies]\nLib = {{ git = '{}', tag = \"v1\" }}\n",
            git_source(&root.join("repos/lib"))
        ),
    );

    let message = build(&root).expect_err("the build is refused").to_string();

    assert!(
        message.contains("L007: Dependency 'Lib' is not available in offline mode"),
        "{message}"
    );
    assert!(
        message.contains(&format!("trust-lsp check --project {}", root.display())),
        "{message}"
    );
    assert!(!root.join(".trust-lsp").exists(), "the build clones nothing");
    assert!(!root.join("trust-lsp.lock").exists(), "the build writes no lock");

    fs::remove_dir_all(root).ok();
}
