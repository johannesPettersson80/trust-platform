//! The files of the clients of other controllers and servers through a deployment (specification 34
//! §11.2, "A computer takes the project's clients"): the files of all four go along when a deployment
//! copies the running bundle, the ones that it brings take their place, a rollback brings the earlier
//! ones back, and a folder without a store changes as one change.

use super::*;
use crate::deployment::clients::tests::{ENIP, PROGRAM, RUNTIME, S7};

/// The S7 file of the project that a deployment brings: another PLC than the running bundle's.
fn another_press() -> String {
    S7.replace("10.0.1.7", "10.0.1.8")
}

/// `runtime.toml` with the clients `on`, whose files lie at the default paths.
fn runtime_with(on: &[&str]) -> String {
    let sections = on
        .iter()
        .map(|client| format!("\n[runtime.{client}]\nenabled = true\n"));
    format!("{RUNTIME}{}", sections.collect::<String>())
}

/// A store whose first bundle runs an S7 and an EtherNet/IP client.
fn store_with_clients(name: &str, program: &[u8]) -> PathBuf {
    let root = scratch(name);
    let bundle = first_deployment(&root, "first", program);
    fs::write(bundle.join("runtime.toml"), runtime_with(&["s7", "enip"])).expect("runtime.toml");
    fs::write(bundle.join("s7.toml"), S7).expect("s7.toml");
    fs::write(bundle.join("enip.toml"), ENIP).expect("enip.toml");
    write_record(&bundle, program);
    root
}

fn file(path: &str, bytes: &[u8]) -> PayloadFile {
    PayloadFile {
        path: path.to_owned(),
        bytes: bytes.to_vec(),
    }
}

fn read(project: &Path, path: &str) -> String {
    fs::read_to_string(project.join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// Wrong behaviour caught: a program that is installed alone leaves the files of the S7 and the
/// EtherNet/IP client in the old bundle, so the runtime names two files that are not there and does
/// not start.
#[test]
fn a_deployment_of_a_program_keeps_the_files_of_every_client() {
    let program = compile(PROGRAM);
    let root = store_with_clients("clients-kept", &program);
    let project = root.join(CURRENT_LINK);
    let first = resolved(&project);

    install(&project, Payload::default(), &program).expect("the program installs");

    assert_ne!(resolved(&project), first, "current names the new bundle");
    assert_eq!(read(&project, "s7.toml"), S7);
    assert_eq!(read(&project, "enip.toml"), ENIP);
    let _ = fs::remove_dir_all(root);
}

/// Wrong behaviour caught: the running bundle's S7 file written over the one that the deployment
/// brings, a client that the project turned off kept with its file, and a rollback that starts the
/// earlier program with the later PLC.
#[test]
fn a_client_file_that_a_deployment_brings_stays_until_a_rollback() {
    let program = compile(PROGRAM);
    let root = store_with_clients("clients-brought", &program);
    let project = root.join(CURRENT_LINK);
    let runtime = runtime_with(&["s7"]);
    let configuration = Payload {
        files: vec![
            file("s7.toml", another_press().as_bytes()),
            file("runtime.toml", runtime.as_bytes()),
        ],
        removed: vec!["enip.toml".to_owned()],
    };

    install(&project, configuration, &program).expect("the program installs with its clients");

    assert_eq!(read(&project, "s7.toml"), another_press());
    assert_eq!(read(&project, "runtime.toml"), runtime);
    assert!(!project.join("enip.toml").exists());

    rollback(&root).expect("the rollback runs");

    assert_eq!(read(&project, "s7.toml"), S7);
    assert_eq!(read(&project, "enip.toml"), ENIP);
    assert_eq!(
        read(&project, "runtime.toml"),
        runtime_with(&["s7", "enip"])
    );
    let _ = fs::remove_dir_all(root);
}

/// A folder without a store: its files are replaced in place, after its program is admitted, as one
/// change. The deployment cannot take the file of the EtherNet/IP client away, because a folder with
/// something in it stands there. Wrong behaviour caught: a project that is left with the new program and
/// the old configuration, or with an S7 file of a project that does not run there.
#[test]
fn a_plain_folder_changes_all_of_its_files_or_none() {
    let old = compile(PROGRAM);
    let project = scratch("clients-in-place");
    let runtime = runtime_with(&["s7"]);
    fs::write(project.join("runtime.toml"), &runtime).expect("runtime.toml");
    fs::write(project.join("s7.toml"), S7).expect("s7.toml");
    fs::write(project.join(IMAGE_FILE), &old).expect("program.tpi");
    write_record(&project, &old);
    let record = fs::read(project.join(DEPLOYMENT_RECORD_FILE)).expect("the record");
    let new = compile(&PROGRAM.replace(
        "PROGRAM Main",
        "PROGRAM Main\nVAR\n    Count : DINT;\nEND_VAR",
    ));
    assert_ne!(new, old);
    let configuration = |removed: &[&str]| Payload {
        files: vec![
            file("s7.toml", another_press().as_bytes()),
            file("runtime.toml", format!("{runtime}# new\n").as_bytes()),
        ],
        removed: removed.iter().map(|path| (*path).to_owned()).collect(),
    };
    fs::create_dir_all(project.join("enip.toml/kept")).expect("a folder where a file should be");

    install(&project, configuration(&["enip.toml"]), &new).expect_err("the folder cannot go");

    assert_eq!(read(&project, "runtime.toml"), runtime);
    assert_eq!(read(&project, "s7.toml"), S7);
    assert_eq!(
        fs::read(project.join(IMAGE_FILE)).expect("program.tpi"),
        old
    );
    assert_eq!(
        fs::read(project.join(DEPLOYMENT_RECORD_FILE)).expect("the record"),
        record
    );

    install(&project, configuration(&[]), &new).expect("nothing stands in the way");

    assert_eq!(read(&project, "runtime.toml"), format!("{runtime}# new\n"));
    assert_eq!(read(&project, "s7.toml"), another_press());
    assert_eq!(
        fs::read(project.join(IMAGE_FILE)).expect("program.tpi"),
        new
    );
    let _ = fs::remove_dir_all(project);
}
