//! The program store's tests. Expected values are worked out from specification 34 §11.2 and §5.1.1:
//! the first deployment of a store has install sequence 1, and each later one takes one more than the
//! newest of `current` and `previous`. The programs are program images (specification 44 §8.8), so
//! the tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use std::fs;
use std::path::{Path, PathBuf};

use trust_runtime_core::deployment::{sha256, DeploymentRecord};
use trust_runtime_services::ports::{ProgramIdentities, ProgramIdentity};

#[path = "tests/client_files.rs"]
mod client_files;

use super::*;
use crate::deployment::DEPLOYMENT_RECORD_FILE;
use crate::harness::TestHarness;
use crate::retain::FileRetainStore;
use crate::value::{Duration, Value};

/// The runtime settings of every test store, the same as the deployment tests use.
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

const EMPTY_PROGRAM: &str = "PROGRAM Main\nEND_PROGRAM\n";
const COUNTING_PROGRAM: &str =
    "PROGRAM Main\nVAR\n    Counter : DINT;\nEND_VAR\nCounter := Counter + 1;\nEND_PROGRAM\n";

fn scratch(name: &str) -> PathBuf {
    let path = trust_test_support::unique_temp_path(&format!(
        "trust-program-store-{name}-{}",
        default_bundle_label()
    ));
    fs::create_dir_all(&path).expect("create the test folder");
    path
}

/// The program image of `source` for this computer.
pub(in crate::deployment) fn compile(source: &str) -> Vec<u8> {
    let toolchain = crate::native::Toolchain::find().expect("the toolchain");
    let target = crate::native::Target::this_cpu().expect("this computer's CPU");
    let work = scratch("image-build");
    let built = crate::native::build(
        &[crate::harness::SourceFile::new(source)],
        &crate::native::Options {
            target,
            hooks: true,
        },
        &toolchain,
        &work,
    )
    .expect("the test program builds");
    let _ = fs::remove_dir_all(work);
    built.image
}

/// Writes the deployment record of `program` into `dir`, which holds the configuration it describes.
fn write_record(dir: &Path, program: &[u8]) {
    let record = crate::deployment::image_record(dir, program).expect("the record of the program");
    fs::write(dir.join(DEPLOYMENT_RECORD_FILE), record).expect("write the record");
}

/// A deployment that brings the test runtime and `program`.
fn payload_of(program: &[u8]) -> Payload {
    Payload {
        files: vec![
            PayloadFile {
                path: "runtime.toml".to_string(),
                bytes: RUNTIME_TOML.as_bytes().to_vec(),
            },
            PayloadFile {
                path: IMAGE_FILE.to_string(),
                bytes: program.to_vec(),
            },
        ],
        ..Payload::default()
    }
}

/// Makes `bundles/<label>` the first bundle of the store at `root`, as a store holds it after its
/// first deployment: its program, its record and install sequence 1, with `current` naming it.
fn first_deployment(root: &Path, label: &str, program: &[u8]) -> PathBuf {
    let bundle = root.join(BUNDLES_DIR).join(label);
    fs::create_dir_all(&bundle).expect("create the first bundle");
    fs::write(bundle.join("runtime.toml"), RUNTIME_TOML).expect("write runtime.toml");
    fs::write(bundle.join(IMAGE_FILE), program).expect("write program.tpi");
    write_record(&bundle, program);
    fs::write(bundle.join(SEQUENCE_FILE), "1\n").expect("write the install sequence");
    replace_symlink(&root.join(CURRENT_LINK), &bundle).expect("point current at the first bundle");
    bundle
}

/// The folder a link names, resolved, so that two paths to one bundle compare equal.
fn resolved(link: &Path) -> PathBuf {
    fs::canonicalize(link).expect("the link names a bundle")
}

/// The identity of `program` installed with `sequence`.
fn identity(program: &[u8], sequence: u64) -> ProgramIdentity {
    ProgramIdentity {
        sequence,
        program_sha256: sha256(program),
        bytes: program.len(),
    }
}

/// Spec 34 §11.2 steps 6 and 7 (D2): a deployment admits its program before anything the runtime
/// starts from is written. A program that is refused leaves `current` on the first bundle, and
/// no second bundle appears. Catches a deployment that stages and commits first and refuses later.
#[test]
fn a_deploy_whose_program_does_not_admit_leaves_the_current_bundle_unchanged() {
    let root = scratch("refused");
    let first = compile(EMPTY_PROGRAM);
    first_deployment(&root, "first", &first);
    let project = root.join(CURRENT_LINK);
    let error = deploy(&project, &payload_of(&[1, 2, 3]), None)
        .expect_err("a program that is no program image is refused");
    assert!(
        error.to_string().contains("not a program image"),
        "unexpected refusal: {error}"
    );
    assert_eq!(
        identities(&project),
        Some(ProgramIdentities {
            active: Some(identity(&first, 1)),
            previous: None,
        })
    );
    assert_eq!(
        resolved(&project),
        resolved(&root.join(BUNDLES_DIR).join("first"))
    );
    let bundles: Vec<String> = fs::read_dir(root.join(BUNDLES_DIR))
        .expect("read the bundles")
        .map(|entry| {
            entry
                .expect("read a bundle entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(
        bundles,
        vec!["first".to_string()],
        "a refused deployment leaves no bundle"
    );
    let _ = fs::remove_dir_all(root);
}

/// Spec 34 §11.2 (D3): a rollback replaces `current` with one rename, then `previous` with one rename.
/// A stop between the two leaves `current` on the bundle the rollback selected, which the next start
/// runs, and `previous` still names that bundle. Catches a rollback that removes a link before it
/// renames it, which leaves no `current`, and one that renames `previous` first, which leaves the
/// rolled-back program unselected.
#[test]
fn rollback_is_one_rename_per_link_and_survives_a_stop_between_them() {
    let root = scratch("rollback");
    let first = compile(EMPTY_PROGRAM);
    let second = compile(COUNTING_PROGRAM);
    let first_bundle = first_deployment(&root, "first", &first);
    let project = root.join(CURRENT_LINK);
    deploy(&project, &payload_of(&second), Some("second")).expect("the second program deploys");
    assert_eq!(
        identities(&project),
        Some(ProgramIdentities {
            active: Some(identity(&second, 2)),
            previous: Some(identity(&first, 1)),
        })
    );

    let plan = plan_rollback(&root).expect("the rollback is planned");
    rollback_current(&plan).expect("the first rename");
    assert_eq!(resolved(&project), resolved(&first_bundle));
    // The stop: `previous` still names the first bundle, which `current` now names too, so the next
    // start runs the first program.
    assert_eq!(resolved(&root.join(PREVIOUS_LINK)), resolved(&first_bundle));
    assert_eq!(
        identities(&project).map(|reported| reported.active),
        Some(Some(identity(&first, 1)))
    );

    rollback_previous(&plan).expect("the second rename");
    assert_eq!(
        identities(&project),
        Some(ProgramIdentities {
            active: Some(identity(&first, 1)),
            previous: Some(identity(&second, 2)),
        })
    );
    let _ = fs::remove_dir_all(root);
}

/// Spec 34 §11.2 (cleanup): a stage writes its bundle under its label, and nothing the runtime starts
/// from changes until the commit. A stop before the commit leaves `current` on the first bundle, and
/// the staged bundle is on disk, unselected. Catches a stage that replaces `current` while it writes,
/// or a partial bundle that the next start runs.
#[test]
fn an_interrupted_stage_leaves_current_selected() {
    let root = scratch("interrupted");
    let first = compile(EMPTY_PROGRAM);
    let second = compile(COUNTING_PROGRAM);
    let first_bundle = first_deployment(&root, "first", &first);
    let project = root.join(CURRENT_LINK);
    let stage = root.join(BUNDLES_DIR).join("staged");
    build_stage(&resolved(&project), &stage, &payload_of(&second), 2)
        .expect("the stage is written");
    // The stop: the commit never runs.
    assert_eq!(resolved(&project), resolved(&first_bundle));
    assert_eq!(
        identities(&project).map(|reported| reported.active),
        Some(Some(identity(&first, 1)))
    );
    assert_eq!(
        fs::read(stage.join(IMAGE_FILE)).expect("the staged program is on disk"),
        second
    );
    let _ = fs::remove_dir_all(root);
}

/// Spec 34 §11.2 (cleanup): a folder that no link names is a stage that was interrupted, and it blocks
/// nothing. A deployment under its label removes it and commits the new bundle. Catches a leftover
/// that refuses its label with `deployment already exists` for ever.
#[test]
fn a_stage_interrupted_before_its_rename_does_not_block_its_label() {
    let root = scratch("leftover");
    let first = compile(EMPTY_PROGRAM);
    let second = compile(COUNTING_PROGRAM);
    first_deployment(&root, "first", &first);
    let project = root.join(CURRENT_LINK);
    let leftover = root.join(BUNDLES_DIR).join("second");
    fs::create_dir_all(&leftover).expect("the interrupted stage's folder");
    fs::write(leftover.join("runtime.toml"), "[resource\n").expect("a half-written file");
    deploy(&project, &payload_of(&second), Some("second"))
        .expect("the leftover does not block its label");
    assert_eq!(resolved(&project), resolved(&leftover));
    assert_eq!(
        identities(&project).map(|reported| reported.active),
        Some(Some(identity(&second, 2)))
    );
    let _ = fs::remove_dir_all(root);
}

/// Spec 34 §11.2 (program identities): `program.active` reports the bundle that `current` names, with
/// its install sequence, SHA-256 and length, and the bundle that `previous` names. Catches a report that
/// still shows the first program as active after a deployment, or that drops `previous`.
#[test]
fn program_active_on_a_computer_reports_current_and_previous() {
    let root = scratch("identities");
    let first = compile(EMPTY_PROGRAM);
    let second = compile(COUNTING_PROGRAM);
    first_deployment(&root, "first", &first);
    let project = root.join(CURRENT_LINK);
    deploy(&project, &payload_of(&second), Some("second")).expect("the second program deploys");
    assert_eq!(
        identities(&project),
        Some(ProgramIdentities {
            active: Some(identity(&second, 2)),
            previous: Some(identity(&first, 1)),
        })
    );
    let _ = fs::remove_dir_all(root);
}

/// Spec 34 §11.2 (program identities): a project folder with no store runs its own `program.tpi`, so
/// `program.active` reports that program as active, with sequence 0, its SHA-256 and length, and no
/// previous program. Catches a plain project that answers `unsupported request`, or that reports a
/// previous program it does not have.
#[test]
fn program_active_on_a_plain_project_reports_its_program_and_no_previous() {
    let project = scratch("plain-identities");
    let program = compile(COUNTING_PROGRAM);
    fs::write(project.join("runtime.toml"), RUNTIME_TOML).expect("a plain runtime.toml");
    fs::write(project.join(IMAGE_FILE), &program).expect("a plain program.tpi");
    write_record(&project, &program);
    assert_eq!(
        identities(&project),
        Some(ProgramIdentities {
            active: Some(ProgramIdentity {
                sequence: 0,
                program_sha256: sha256(&program),
                bytes: program.len(),
            }),
            previous: None,
        })
    );
    let _ = fs::remove_dir_all(project);
}

/// Spec 34 §11.2 and §5.1.1: a project folder whose record does not admit its program does not start, so
/// `program.active` reports no program for it. Catches a report that names a program the runtime refuses
/// to load.
#[test]
fn program_active_on_a_plain_project_whose_record_does_not_admit_its_program_reports_nothing() {
    let project = scratch("plain-refused-identities");
    let program = compile(EMPTY_PROGRAM);
    let other = compile(COUNTING_PROGRAM);
    fs::write(project.join("runtime.toml"), RUNTIME_TOML).expect("a plain runtime.toml");
    fs::write(project.join(IMAGE_FILE), &program).expect("a plain program.tpi");
    write_record(&project, &other);
    assert_eq!(
        identities(&project),
        Some(ProgramIdentities {
            active: None,
            previous: None,
        })
    );
    let _ = fs::remove_dir_all(project);
}

/// Spec 34 §11.2 step 7 and G17: the staged program and its deployment record are written as
/// `bundles/<label>/program.tpi` and `deployment-record.bin`, each through a temporary file and a
/// rename, and the commit is the `current` link. Catches a bundle without its record, a record of
/// another program, or a temporary file left beside the bundle's files.
#[test]
fn a_deployment_writes_its_program_and_record_into_its_bundle_and_commits_at_current() {
    let root = scratch("layout");
    let first = compile(EMPTY_PROGRAM);
    let second = compile(COUNTING_PROGRAM);
    first_deployment(&root, "first", &first);
    let project = root.join(CURRENT_LINK);
    let deployed =
        deploy(&project, &payload_of(&second), Some("second")).expect("the second program deploys");
    assert_eq!(
        deployed.written,
        vec![
            "runtime.toml".to_string(),
            IMAGE_FILE.to_string(),
            DEPLOYMENT_RECORD_FILE.to_string(),
        ]
    );
    let bundle = root.join(BUNDLES_DIR).join("second");
    assert_eq!(resolved(&project), resolved(&bundle));
    assert_eq!(
        fs::read(bundle.join(IMAGE_FILE)).expect("the program"),
        second
    );
    let record = DeploymentRecord::decode(
        &fs::read(bundle.join(DEPLOYMENT_RECORD_FILE)).expect("the record"),
    )
    .expect("the record decodes");
    assert_eq!(record.application.program_sha256, sha256(&second));
    for entry in fs::read_dir(&bundle).expect("list the bundle") {
        let name = entry
            .expect("read a bundle entry")
            .file_name()
            .to_string_lossy()
            .into_owned();
        assert!(!name.starts_with('.'), "a temporary file is left: {name}");
    }
    let _ = fs::remove_dir_all(root);
}

/// Spec 34 §11.2 step 6 (D2): a project folder with no store is refused before any of its files is
/// written, when its program does not admit. Catches an in-place deployment that replaces the
/// project's `runtime.toml` and program and only then finds the program refused.
#[test]
fn a_plain_project_whose_program_does_not_admit_keeps_its_files() {
    let project = scratch("plain-refused");
    let first = compile(EMPTY_PROGRAM);
    fs::write(project.join("runtime.toml"), RUNTIME_TOML).expect("a plain runtime.toml");
    fs::write(project.join(IMAGE_FILE), &first).expect("a plain program.tpi");
    let changed = RUNTIME_TOML.replace("cycle_interval_ms = 100", "cycle_interval_ms = 50");
    let payload = Payload {
        files: vec![
            PayloadFile {
                path: "runtime.toml".to_string(),
                bytes: changed.into_bytes(),
            },
            PayloadFile {
                path: IMAGE_FILE.to_string(),
                bytes: vec![1, 2, 3],
            },
        ],
        ..Payload::default()
    };
    let _ = deploy(&project, &payload, None)
        .expect_err("a program that is no program image is refused");
    assert_eq!(
        fs::read(project.join(IMAGE_FILE)).expect("the program"),
        first
    );
    assert_eq!(
        fs::read_to_string(project.join("runtime.toml")).expect("the runtime"),
        RUNTIME_TOML
    );
    assert!(!project.join(DEPLOYMENT_RECORD_FILE).exists());
    let _ = fs::remove_dir_all(project);
}

/// Specification 34 §11.2 and §5.1.1, admission step 5: a computer takes the configuration that comes with
/// a program, so a deployment whose `io.toml` enables PWM outputs is refused on macOS and Windows, whose
/// runtimes lack them, before a file of the project changes, and Linux's takes it. Catches a computer
/// that replaces the project it runs by one that its next start refuses.
#[test]
fn a_deployment_whose_configuration_the_computer_lacks_changes_nothing() {
    let project = scratch("plain-board-io");
    let first = compile(EMPTY_PROGRAM);
    fs::write(project.join("runtime.toml"), RUNTIME_TOML).expect("a plain runtime.toml");
    fs::write(project.join(IMAGE_FILE), &first).expect("a plain program.tpi");
    let next = compile(COUNTING_PROGRAM);
    let mut payload = payload_of(&next);
    payload.files.push(PayloadFile {
        path: "io.toml".to_string(),
        bytes: b"[io]\ndriver = \"pwm\"\nparams = {}\n".to_vec(),
    });
    let refused = deploy(&project, &payload, None).err();
    let expected = if cfg!(target_os = "linux") {
        (None, next)
    } else {
        let lacks = "the program needs pwm, which the device does not implement";
        (Some(format!("deployment refused: {lacks}")), first)
    };
    let installed = fs::read(project.join(IMAGE_FILE)).expect("the program");
    assert_eq!(
        (refused.map(|error| error.to_string()), installed),
        expected
    );
    let _ = fs::remove_dir_all(project);
}

/// The retained program of the retained-value tests: `r` is retained, and the file saves it.
const RETAINED_INT: &str = "PROGRAM Main\nVAR RETAIN\n    r : INT := 1;\nEND_VAR\nEND_PROGRAM\n";
/// The spec 11 §6.7.1 subrange: a retained `INT(0..10)` cannot restore the value 100.
const SUBRANGE_INT: &str =
    "PROGRAM Main\nVAR RETAIN\n    r : INT(0..10) := 1;\nEND_VAR\nEND_PROGRAM\n";
/// A wider subrange that restores the value 100.
const WIDER_INT: &str =
    "PROGRAM Main\nVAR RETAIN\n    r : INT(0..200) := 1;\nEND_VAR\nEND_PROGRAM\n";

/// Spec 34 §11.2 (`program.install`): a plain project folder takes the installed program in place,
/// and `program.active` then reports it with sequence 0, its SHA-256 and its length. Wrong behaviour:
/// the old program stays in the folder, or the identity reported is another program's.
#[test]
fn program_install_commits_and_program_active_reports_it() {
    let project = scratch("install-plain");
    let first = compile(EMPTY_PROGRAM);
    fs::write(project.join("runtime.toml"), RUNTIME_TOML).expect("a plain runtime.toml");
    fs::write(project.join(IMAGE_FILE), &first).expect("a plain program.tpi");
    let second = compile(COUNTING_PROGRAM);
    let installed = install(&project, Payload::default(), &second).expect("the program installs");
    assert_eq!(installed, identity(&second, 0));
    assert_eq!(
        fs::read(project.join(IMAGE_FILE)).expect("the program"),
        second
    );
    let active = identities(&project).expect("a plain folder reports its program");
    assert_eq!(active.active, Some(identity(&second, 0)));
    assert_eq!(active.previous, None);
    let _ = fs::remove_dir_all(project);
}

/// Spec 34 §11.2: an install into a store is a deployment of the program alone, so it takes the next
/// install sequence, makes the running bundle the previous one and reports the new bundle as active.
/// Wrong behaviour: the sequence repeats, or the previous program is lost.
#[test]
fn an_install_into_a_store_takes_the_next_sequence() {
    let root = scratch("install-store");
    let first = compile(EMPTY_PROGRAM);
    first_deployment(&root, "first", &first);
    let project = root.join(CURRENT_LINK);
    let second = compile(COUNTING_PROGRAM);
    let installed = install(&project, Payload::default(), &second).expect("the program installs");
    assert_eq!(installed, identity(&second, 2));
    let active = identities(&project).expect("the store reports its programs");
    assert_eq!(active.active, Some(identity(&second, 2)));
    assert_eq!(active.previous, Some(identity(&first, 1)));
    let _ = fs::remove_dir_all(root);
}

/// Spec 34 §11.2 ("A computer takes the project's configuration"): the files that an install brings
/// are part of it. The store's deployment writes them into the new bundle with the program, the
/// bundle's record is made from them (the program is admitted against them), and a rollback brings
/// back the files the previous program ran with. Worked by hand: the first bundle holds
/// `RUNTIME_TOML` (resource `main`, no `io.toml`); the install brings resource `Line1` and a
/// loopback driver. Wrong behaviour: the install writes the program alone, so the computer keeps its
/// resource name and its I/O; the files are written outside the deployment, so that a rollback
/// leaves the new files with the old program; or the record is made from the files of the bundle
/// that ran, so it carries the old resource name.
#[test]
fn an_install_writes_the_configuration_with_the_program() {
    let root = scratch("install-configuration");
    let first = compile(EMPTY_PROGRAM);
    first_deployment(&root, "first", &first);
    let project = root.join(CURRENT_LINK);
    let second = compile(COUNTING_PROGRAM);
    let runtime = RUNTIME_TOML.replace("name = \"main\"", "name = \"Line1\"");
    let io = "[io]\ndriver = \"loopback\"\n\n[io.params]\n";
    let configuration = Payload {
        files: vec![
            PayloadFile {
                path: "runtime.toml".to_string(),
                bytes: runtime.clone().into_bytes(),
            },
            PayloadFile {
                path: "io.toml".to_string(),
                bytes: io.as_bytes().to_vec(),
            },
        ],
        ..Payload::default()
    };

    let installed =
        install(&project, configuration, &second).expect("the program installs with its files");

    assert_eq!(installed, identity(&second, 2));
    assert_eq!(
        fs::read_to_string(project.join("runtime.toml")).expect("the bundle's runtime.toml"),
        runtime
    );
    assert_eq!(
        fs::read_to_string(project.join("io.toml")).expect("the bundle's io.toml"),
        io
    );
    let record = DeploymentRecord::decode(
        &fs::read(project.join(DEPLOYMENT_RECORD_FILE)).expect("the bundle's record"),
    )
    .expect("the record reads");
    assert_eq!(record.configuration.resource_name, "Line1");
    assert_eq!(record.configuration.io_drivers.len(), 1);
    assert_eq!(record.configuration.io_drivers[0].name, "loopback");

    rollback(&root).expect("the rollback runs");
    assert_eq!(
        identities(&project).map(|reported| reported.active),
        Some(Some(identity(&first, 1)))
    );
    assert_eq!(
        fs::read_to_string(project.join("runtime.toml")).expect("the first bundle's runtime.toml"),
        RUNTIME_TOML,
        "a rollback brings back the files the previous program ran with"
    );
    assert!(
        !project.join("io.toml").exists(),
        "the first bundle had no io.toml"
    );
    let _ = fs::remove_dir_all(root);
}

/// Spec 34 §11.2 (a deployment copies the running bundle) and spec 39 §16.4 item 6 (an installation
/// carries no HMI and leaves the active one as it is): an install into a store keeps the running
/// bundle's HMI in the new bundle, the active bundle in `hmi/` and the previous one in
/// `.hmi-previous/`, which the web server reads through `current`. Wrong behaviour: the new bundle
/// copies only the runtime's files, so the runtime serves no HMI from the moment `current` moves,
/// and the HMI is lost once the old bundle is removed.
#[test]
fn an_install_into_a_store_keeps_the_hmi_of_the_running_bundle() {
    let root = scratch("install-keeps-hmi");
    let first = compile(EMPTY_PROGRAM);
    let bundle = first_deployment(&root, "first", &first);
    let hmi = [
        ("hmi/screen.toml", "format = 1\n"),
        ("hmi/pages/overview.toml", "title = \"Overview\"\n"),
        (".hmi-previous/hmi/screen.toml", "format = 1\n"),
        (
            ".hmi-previous/hmi/pages/overview.toml",
            "title = \"Before\"\n",
        ),
    ];
    for (path, text) in hmi {
        let file = bundle.join(path);
        fs::create_dir_all(file.parent().expect("a folder")).expect("create the HMI folders");
        fs::write(file, text).expect("write an HMI file");
    }
    let project = root.join(CURRENT_LINK);
    install(&project, Payload::default(), &compile(COUNTING_PROGRAM))
        .expect("the program installs");
    assert_ne!(
        resolved(&project),
        resolved(&bundle),
        "current names the new bundle"
    );
    for (path, text) in hmi {
        assert_eq!(
            fs::read_to_string(project.join(path)).ok().as_deref(),
            Some(text),
            "{path}"
        );
    }
    let _ = fs::remove_dir_all(root);
}

/// Spec 11 §6.7.1 and 34 §11.2 (decision G13): the new program's warm start must restore the retained
/// values of the retain file, and a value it cannot restore refuses the install before any write. The
/// old program saves `r` as 100; the new one declares `r` as `INT(0..10)`, the subrange the spec gives
/// for the value 100. Wrong behaviour: the check passes, or it writes the retain file or the program.
#[test]
fn an_install_that_cannot_restore_its_retained_values_is_refused_before_any_write() {
    let project = scratch("install-retain");
    let runtime = RUNTIME_TOML.replace("mode = \"none\"", "mode = \"file\"\npath = \"retain.bin\"");
    fs::write(project.join("runtime.toml"), runtime).expect("a retaining runtime.toml");
    let old = compile(RETAINED_INT);
    fs::write(project.join(IMAGE_FILE), &old).expect("the old program.tpi");
    let mut saver = TestHarness::from_source(RETAINED_INT).expect("the old program builds");
    saver
        .runtime_mut()
        .set_retain_store(
            Some(Box::new(FileRetainStore::new(project.join("retain.bin")))),
            Some(Duration::from_millis(1)),
        )
        .expect("the retain file is set");
    saver.cycle();
    saver.set_input("r", Value::Int(100));
    saver
        .runtime_mut()
        .save_retain_store()
        .expect("the retained value is saved");
    let retain_before = fs::read(project.join("retain.bin")).expect("the retain file");

    let narrow = compile(SUBRANGE_INT);
    let refused = check_retained(&project, &narrow).expect_err("100 is outside 0..10");
    assert!(
        refused
            .to_string()
            .contains("outside declared subrange 0..10"),
        "unexpected refusal: {refused}"
    );
    assert_eq!(
        fs::read(project.join(IMAGE_FILE)).expect("the program"),
        old,
        "the check writes no program"
    );
    assert_eq!(
        fs::read(project.join("retain.bin")).expect("the retain file"),
        retain_before,
        "the check writes no retained value"
    );

    let wider = compile(WIDER_INT);
    check_retained(&project, &wider).expect("100 restores into 0..200");
    let _ = fs::remove_dir_all(project);
}

/// Holds the deployment lock of `folder` as another deployment, install or rollback holds it, here
/// as another process would: through a file opened anew.
fn hold_change_lock(folder: &Path) -> fs::File {
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join(DEPLOY_LOCK_FILE))
        .expect("open the deployment lock");
    file.lock().expect("take the deployment lock");
    file
}

/// Spec 34 §11.2: one deployment, install or rollback changes a project folder at a time. A
/// deployment into a store whose lock another change holds is refused with the specified text and
/// changes nothing: `current` names the first bundle, no `previous` link appears and no bundle is
/// staged. Once the lock is free, the same deployment commits with install sequence 2. Catches two
/// deployments that run at once (checklist G400): each removes every bundle but the two it keeps,
/// so one could remove the bundle that the other has just made `current`.
#[test]
fn a_deployment_while_another_changes_the_store_is_refused_and_changes_nothing() {
    let root = scratch("store-busy");
    let first = compile(EMPTY_PROGRAM);
    let second = compile(COUNTING_PROGRAM);
    let first_bundle = first_deployment(&root, "first", &first);
    let project = root.join(CURRENT_LINK);
    let held = hold_change_lock(&root);
    let refusal = deploy(&project, &payload_of(&second), Some("second"))
        .expect_err("the deployment is refused while another change holds the store");
    assert_eq!(refusal.to_string(), CHANGE_IN_PROGRESS);
    assert_eq!(resolved(&project), resolved(&first_bundle));
    assert!(
        fs::symlink_metadata(root.join(PREVIOUS_LINK)).is_err(),
        "no previous link appears"
    );
    assert!(
        !root.join(BUNDLES_DIR).join("second").exists(),
        "no bundle is staged"
    );
    drop(held);
    deploy(&project, &payload_of(&second), Some("second"))
        .expect("the deployment commits once the lock is free");
    assert_eq!(
        identities(&project),
        Some(ProgramIdentities {
            active: Some(identity(&second, 2)),
            previous: Some(identity(&first, 1)),
        })
    );
    let _ = fs::remove_dir_all(root);
}

/// Spec 34 §11.2: a rollback is one of the changes of a project folder that run one at a time. A
/// rollback of a store whose lock another change holds is refused with the specified text and
/// moves no link; once the lock is free it rolls back. Catches a rollback that swaps the links while
/// a deployment stages and commits in the same store.
#[test]
fn a_rollback_while_another_change_holds_the_store_is_refused_and_moves_no_link() {
    let root = scratch("rollback-busy");
    let first = compile(EMPTY_PROGRAM);
    let second = compile(COUNTING_PROGRAM);
    first_deployment(&root, "first", &first);
    let project = root.join(CURRENT_LINK);
    deploy(&project, &payload_of(&second), Some("second")).expect("the second program deploys");
    let deployed = Some(ProgramIdentities {
        active: Some(identity(&second, 2)),
        previous: Some(identity(&first, 1)),
    });
    let held = hold_change_lock(&root);
    let refusal =
        rollback(&root).expect_err("the rollback is refused while another change holds the store");
    assert_eq!(refusal.to_string(), CHANGE_IN_PROGRESS);
    assert_eq!(identities(&project), deployed);
    drop(held);
    rollback(&root).expect("the rollback runs once the lock is free");
    assert_eq!(
        identities(&project),
        Some(ProgramIdentities {
            active: Some(identity(&first, 1)),
            previous: Some(identity(&second, 2)),
        })
    );
    let _ = fs::remove_dir_all(root);
}

/// Spec 34 §11.2: a project folder without a store holds its deployment lock itself. An install
/// while another change holds that lock is refused with the specified text and writes nothing: the
/// folder's program is still the first. Once the lock is free, the install writes the second.
/// Catches two deployments in place whose files mix.
#[test]
fn an_install_into_a_plain_project_while_another_changes_it_is_refused_and_writes_nothing() {
    let project = scratch("plain-busy");
    let first = compile(EMPTY_PROGRAM);
    let second = compile(COUNTING_PROGRAM);
    fs::write(project.join("runtime.toml"), RUNTIME_TOML).expect("a plain runtime.toml");
    fs::write(project.join(IMAGE_FILE), &first).expect("a plain program.tpi");
    write_record(&project, &first);
    let held = hold_change_lock(&project);
    let refusal = install(&project, Payload::default(), &second)
        .expect_err("the install is refused while another change holds the folder");
    assert_eq!(refusal.to_string(), CHANGE_IN_PROGRESS);
    assert_eq!(
        fs::read(project.join(IMAGE_FILE)).expect("read program.tpi"),
        first
    );
    drop(held);
    install(&project, Payload::default(), &second)
        .expect("the install writes once the lock is free");
    assert_eq!(
        fs::read(project.join(IMAGE_FILE)).expect("read program.tpi"),
        second
    );
    let _ = fs::remove_dir_all(project);
}
