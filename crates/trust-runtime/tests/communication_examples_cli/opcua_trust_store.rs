//! `comm opcua-trust` on the OPC UA client's certificate store of a project (specification 11, "OPC UA
//! client configuration, trust, and one-shot operation integrity", and the `comm` command's
//! `opcua-trust` list).

use super::*;

/// The OPC UA client's certificate store of the project at `folder`.
fn store(folder: &Path) -> PathBuf {
    folder
        .join("security")
        .join("opcua")
        .join("client-connections")
}

/// The answer of `trust-runtime comm opcua-trust <action> --project <project> --json`, without the
/// environment variable that names another store.
fn opcua_trust(action: &str, project: &Path) -> Value {
    successful_json(
        runtime_process::trust_runtime_command()
            .env_remove("TRUST_RUNTIME_OPCUA_CLIENT_PKI_DIR")
            .args(["comm", "opcua-trust", action, "--project"])
            .arg(project)
            .arg("--json")
            .output()
            .expect("run comm opcua-trust"),
        "comm opcua-trust",
    )
}

/// `comm opcua-trust list --project` names the project's store, `security/opcua/client-connections`
/// in the project folder, and lists the one server certificate that it trusts; `clear --project`
/// removes it and leaves another project's store as it was. Catches a command that ignores
/// `--project` and acts on the store of the operations without a project, in the temporary folder.
#[test]
fn opcua_trust_lists_and_clears_the_store_of_the_project_that_it_names() {
    let root = unique_temp_dir("comm-cli-opcua-project-store");
    let project = root.join("project");
    let other = root.join("other");
    for folder in [&project, &other] {
        let trusted = store(folder).join("trusted");
        std::fs::create_dir_all(&trusted).expect("a trusted folder");
        std::fs::write(trusted.join("server.der"), b"certificate").expect("a trusted certificate");
    }

    let list = opcua_trust("list", &project);
    assert_eq!(
        list["pki_dir"].as_str(),
        Some(store(&project).display().to_string().as_str())
    );
    assert_eq!(list["trusted"].as_array().map(Vec::len), Some(1), "{list}");
    assert_eq!(
        list.pointer("/trusted/0/file_name").and_then(Value::as_str),
        Some("server.der")
    );

    let clear = opcua_trust("clear", &project);
    assert_eq!(clear["cleared"].as_u64(), Some(1), "{clear}");
    assert!(!store(&project).join("trusted").join("server.der").exists());
    assert!(
        store(&other).join("trusted").join("server.der").exists(),
        "another project's store keeps its certificate"
    );

    let _ = std::fs::remove_dir_all(&root);
}
