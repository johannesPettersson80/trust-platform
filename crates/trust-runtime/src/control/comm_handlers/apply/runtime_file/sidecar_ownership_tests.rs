//! The file that an ADS or OPC UA client sidecar path names (specification 11, "Communication apply
//! mutation and security"): never the project's `runtime.toml`, and for a Remove the sidecar that
//! `runtime.toml` names, whatever path the request gives.

use super::*;

/// The two protocols whose runtime section names a sidecar.
const PROTOCOLS: [&str; 2] = ["ads", "opcua_client"];

/// The parameters with which `protocol` saves one connection to the sidecar at `config_path`.
fn params_for(protocol: &str, config_path: &str) -> serde_json::Value {
    match protocol {
        "ads" => ads_params(json!(config_path)),
        _ => opcua_client_params(config_path),
    }
}

/// Applies `action` with `params` for `protocol` to `project`.
fn apply(
    project: &ApplyProject,
    protocol: &str,
    action: CommApplyAction,
    params: serde_json::Value,
) -> CommApplyResponse {
    apply_runtime_protocol(
        Some(&project.root),
        protocol.to_string(),
        request(protocol, action, params, false),
    )
}

/// A project whose `runtime.toml` names the sidecar `configs/client.toml` of `protocol`, which
/// holds one connection.
fn saved_project(label: &str, protocol: &str) -> ApplyProject {
    let project = ApplyProject::new(label);
    let saved = apply(
        &project,
        protocol,
        CommApplyAction::Upsert,
        params_for(protocol, "configs/client.toml"),
    );
    assert!(saved.applied, "{protocol}: {:?}", saved.field_errors);
    assert!(project.root.join("configs/client.toml").is_file());
    project
}

/// The field and the words of the one field error of a refused apply.
fn the_refusal(response: &CommApplyResponse) -> (&str, &str) {
    assert!(!response.applied, "the apply must be refused");
    match response.field_errors.as_slice() {
        [error] => (error.field.as_str(), error.message.as_str()),
        errors => panic!("one field error, not {errors:?}"),
    }
}

/// The words that refuse a sidecar path that names the project's `runtime.toml`.
const NAMES_RUNTIME_TOML: &str =
    "Sidecar path must not name the project's runtime.toml, which holds the runtime sections.";

/// Specification 11: a sidecar path that names the project's `runtime.toml`, also in another letter
/// case or through `./`, is refused on `config_path` before any file changes. Wrong behaviour
/// caught: a Save that writes the sidecar's text and the runtime section into one file, after
/// which the runtime cannot load the project (checklist G686).
#[test]
fn a_save_whose_sidecar_path_names_runtime_toml_is_refused_and_changes_nothing() {
    for protocol in PROTOCOLS {
        for path in ["runtime.toml", "./Runtime.TOML"] {
            let project = saved_project("save-runtime-toml", protocol);
            let runtime = project.read("runtime.toml");
            let sidecar = project.read("configs/client.toml");

            let response = apply(
                &project,
                protocol,
                CommApplyAction::Upsert,
                params_for(protocol, path),
            );

            assert_eq!(
                the_refusal(&response),
                ("config_path", NAMES_RUNTIME_TOML),
                "{protocol} {path}"
            );
            assert_eq!(project.read("runtime.toml"), runtime, "{protocol} {path}");
            assert_eq!(project.read("configs/client.toml"), sidecar);
            assert_eq!(names(&project.root), ["configs", "runtime.toml"]);
        }
    }
}

/// Specification 11: Remove deletes the runtime section and its owned sidecar, the one that
/// `runtime.toml` names, whatever path the request gives. Wrong behaviour caught: a Remove that
/// takes the request's path and removes `runtime.toml` itself as the sidecar, so that the project's
/// whole runtime configuration is gone (Codex on #1218), or another file of the project, such as
/// `io.toml`, while the owned sidecar stays.
#[test]
fn a_remove_removes_the_sidecar_that_runtime_toml_names_whatever_path_it_gives() {
    for protocol in PROTOCOLS {
        for path in ["runtime.toml", "io.toml"] {
            let project = saved_project("remove-owned-sidecar", protocol);
            project.write("io.toml", "[io]\ndriver = \"simulated\"\n");

            let response = apply(
                &project,
                protocol,
                CommApplyAction::Remove,
                json!({ "config_path": path }),
            );

            assert!(
                response.applied,
                "{protocol} {path}: {:?}",
                response.field_errors
            );
            let runtime = parse_doc(&project.read("runtime.toml"));
            let section = runtime
                .get("runtime")
                .and_then(|runtime| runtime.get(protocol));
            assert!(section.is_none(), "{protocol} {path}: {runtime}");
            assert_eq!(project.read("io.toml"), "[io]\ndriver = \"simulated\"\n");
            assert_eq!(
                names(&project.root),
                ["configs", "io.toml", "runtime.toml"],
                "{protocol} {path}"
            );
            assert!(names(&project.root.join("configs")).is_empty());
        }
    }
}

/// Specification 11: a `runtime.toml` that names itself as a protocol's sidecar, as a Save could
/// before checklist G686, cannot be removed as that sidecar: the Remove is refused on
/// `config_path` and `runtime.toml` stays as it was. Wrong behaviour caught: a Remove that writes
/// `runtime.toml` without the section and then removes it.
#[test]
fn a_remove_whose_owned_sidecar_is_runtime_toml_is_refused_and_changes_nothing() {
    for (protocol, section) in [("ads", "ads"), ("opcua_client", "opcua_client")] {
        let project = ApplyProject::new("remove-self-named");
        let runtime = format!(
            "[resource]\nname = \"Main\"\ncycle_interval_ms = 100\n\n[runtime.{section}]\nenabled = false\nconfig_path = \"runtime.toml\"\n"
        );
        project.write("runtime.toml", &runtime);

        let response = apply(&project, protocol, CommApplyAction::Remove, json!({}));

        assert_eq!(
            the_refusal(&response),
            ("config_path", NAMES_RUNTIME_TOML),
            "{protocol}"
        );
        assert_eq!(project.read("runtime.toml"), runtime, "{protocol}");
    }
}

/// Specification 11: a link that resolves to the project's `runtime.toml` is that file, and is
/// refused as a sidecar path as its name is. Wrong behaviour caught: a Save through a link that
/// replaces `runtime.toml` with the sidecar's text.
#[cfg(unix)]
#[test]
fn a_link_to_runtime_toml_is_refused_as_a_sidecar_path() {
    for protocol in PROTOCOLS {
        let project = saved_project("link-runtime-toml", protocol);
        std::os::unix::fs::symlink(
            project.root.join("runtime.toml"),
            project.root.join("configs/link.toml"),
        )
        .expect("link to runtime.toml");
        let runtime = project.read("runtime.toml");

        let response = apply(
            &project,
            protocol,
            CommApplyAction::Upsert,
            params_for(protocol, "configs/link.toml"),
        );

        assert_eq!(
            the_refusal(&response),
            ("config_path", NAMES_RUNTIME_TOML),
            "{protocol}"
        );
        assert_eq!(project.read("runtime.toml"), runtime, "{protocol}");
    }
}

/// Specification 11: a missing sidecar is an idempotent success for Remove, also when its folder is
/// gone too. Wrong behaviour caught: a Remove that syncs the missing folder of the missing sidecar,
/// which fails on Linux and macOS and takes the runtime section's removal back (Codex on #1218).
#[test]
fn a_remove_succeeds_when_the_sidecar_and_its_folder_are_gone() {
    for protocol in PROTOCOLS {
        let project = saved_project("remove-folder-gone", protocol);
        fs::remove_dir_all(project.root.join("configs")).expect("remove the sidecar's folder");

        let response = apply(&project, protocol, CommApplyAction::Remove, json!({}));

        assert!(response.applied, "{protocol}: {:?}", response.field_errors);
        let runtime = parse_doc(&project.read("runtime.toml"));
        let section = runtime
            .get("runtime")
            .and_then(|runtime| runtime.get(protocol));
        assert!(section.is_none(), "{protocol}: {runtime}");
        assert_eq!(names(&project.root), ["runtime.toml"], "{protocol}");
    }
}
