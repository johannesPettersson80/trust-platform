use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(1);

struct TempProject {
    root: PathBuf,
}

impl TempProject {
    fn new(label: &str) -> Self {
        let root = trust_test_support::unique_temp_path(&format!(
            "trust-web-setup-{}-{label}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).expect("create project");
        Self { root }
    }

    fn write(&self, relative: &str, text: &str) {
        let path = self.root.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent");
        }
        std::fs::write(path, text).expect("write fixture");
    }
}

impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn request(
    driver: Option<&str>,
    params: Option<serde_json::Value>,
    drivers: Option<Vec<IoDriverConfigRequest>>,
) -> IoConfigRequest {
    IoConfigRequest {
        driver: driver.map(ToOwned::to_owned),
        params,
        drivers,
        safe_state: None,
        use_system_io: None,
    }
}

fn driver(name: &str, params: Option<serde_json::Value>) -> IoDriverConfigRequest {
    IoDriverConfigRequest {
        name: name.to_string(),
        params,
        enabled: None,
    }
}

#[test]
fn explicit_bundle_root_is_preserved() {
    let root = PathBuf::from("/tmp/trust-explicit-project");
    assert_eq!(default_bundle_root(&Some(root.clone())), root);
}

#[test]
fn default_resource_name_uses_final_component_and_sanitizes_punctuation() {
    assert_eq!(
        default_resource_name(Path::new("/tmp/Plant A-17")).as_str(),
        "Plant_A_17"
    );
    assert_eq!(default_resource_name(Path::new("/")).as_str(), "trust-plc");
}

#[test]
fn json_to_toml_preserves_supported_scalar_shapes() {
    assert_eq!(
        json_to_toml(&Value::Null),
        toml::Value::String(String::new())
    );
    assert_eq!(json_to_toml(&json!(true)), toml::Value::Boolean(true));
    assert_eq!(json_to_toml(&json!(-17)), toml::Value::Integer(-17));
    assert_eq!(json_to_toml(&json!(17)), toml::Value::Integer(17));
    assert_eq!(json_to_toml(&json!(1.5)), toml::Value::Float(1.5));
    assert_eq!(
        json_to_toml(&json!("value")),
        toml::Value::String("value".to_string())
    );
}

#[test]
fn json_to_toml_recurses_through_arrays_and_objects() {
    let converted = json_to_toml(&json!({
        "enabled": true,
        "pins": [1, 2],
        "nested": {"label": "A"}
    }));
    assert_eq!(converted["enabled"], toml::Value::Boolean(true));
    assert_eq!(
        converted["pins"],
        toml::Value::Array(vec![toml::Value::Integer(1), toml::Value::Integer(2)])
    );
    assert_eq!(
        converted["nested"]["label"],
        toml::Value::String("A".to_string())
    );
}

#[test]
fn explicit_driver_list_takes_precedence_over_legacy_driver() {
    let payload = request(
        Some("legacy"),
        Some(json!({"ignored": true})),
        Some(vec![driver("first", None), driver("second", None)]),
    );
    let configs = driver_configs_from_payload(&payload, &[]).expect("drivers");
    assert_eq!(
        configs
            .iter()
            .map(|config| config.name.as_str())
            .collect::<Vec<_>>(),
        vec!["first", "second"]
    );
}

#[test]
fn empty_driver_list_is_rejected_even_when_legacy_driver_exists() {
    let payload = request(Some("legacy"), None, Some(Vec::new()));
    assert!(driver_configs_from_payload(&payload, &[])
        .unwrap_err()
        .to_string()
        .contains("io.drivers must contain at least one driver"));
}

#[test]
fn driver_names_are_trimmed_and_all_entries_are_enabled() {
    let payload = request(
        None,
        None,
        Some(vec![
            driver("  loopback  ", None),
            driver(" simulated ", None),
        ]),
    );
    let configs = driver_configs_from_payload(&payload, &[]).expect("drivers");
    assert_eq!(configs[0].name.as_str(), "loopback");
    assert_eq!(configs[1].name.as_str(), "simulated");
    assert!(configs.iter().all(|config| config.enabled));
}

#[test]
fn blank_driver_name_is_rejected_with_its_index() {
    let payload = request(
        None,
        None,
        Some(vec![driver("ok", None), driver(" \t ", None)]),
    );
    let error = driver_configs_from_payload(&payload, &[]).expect_err("blank name");
    assert!(error.to_string().contains("io.drivers[1].name"));
}

#[test]
fn omitted_driver_params_default_to_empty_table() {
    let payload = request(None, None, Some(vec![driver("loopback", None)]));
    let configs = driver_configs_from_payload(&payload, &[]).expect("drivers");
    assert!(configs[0].params.as_table().expect("table").is_empty());
}

#[test]
fn driver_params_preserve_nested_object() {
    let payload = request(
        None,
        None,
        Some(vec![driver(
            "simulated",
            Some(json!({"mode": "sine", "nested": {"rate": 2}})),
        )]),
    );
    let configs = driver_configs_from_payload(&payload, &[]).expect("drivers");
    assert_eq!(configs[0].params["mode"].as_str(), Some("sine"));
    assert_eq!(configs[0].params["nested"]["rate"].as_integer(), Some(2));
}

#[test]
fn non_object_driver_params_are_rejected() {
    for params in [json!(null), json!(17), json!("text"), json!([1, 2])] {
        let payload = request(None, None, Some(vec![driver("loopback", Some(params))]));
        assert!(driver_configs_from_payload(&payload, &[]).is_err());
    }
}

#[test]
fn legacy_driver_requires_trimmed_nonempty_name() {
    assert!(driver_configs_from_payload(&request(None, None, None), &[]).is_err());
    assert!(driver_configs_from_payload(&request(Some(" \t "), None, None), &[]).is_err());
    let configs =
        driver_configs_from_payload(&request(Some(" loopback "), None, None), &[]).expect("driver");
    assert_eq!(configs[0].name.as_str(), "loopback");
}

#[test]
fn legacy_driver_params_must_be_object() {
    assert!(driver_configs_from_payload(
        &request(Some("loopback"), Some(json!([1, 2])), None),
        &[]
    )
    .is_err());
}

#[test]
fn io_toml_renderer_preserves_driver_and_safe_state_order() {
    let configs = driver_configs_from_payload(
        &request(
            None,
            None,
            Some(vec![driver("loopback", None), driver("simulated", None)]),
        ),
        &[],
    )
    .expect("drivers");
    let text = render_io_toml(
        &configs,
        vec![
            IoSafeStateEntry {
                address: "%QX0.0".to_string(),
                value: "FALSE".to_string(),
            },
            IoSafeStateEntry {
                address: "%QW2".to_string(),
                value: "17".to_string(),
            },
        ],
    );
    assert!(text.find("loopback").expect("loopback") < text.find("simulated").expect("simulated"));
    assert!(text.find("%QX0.0").expect("first safe") < text.find("%QW2").expect("second safe"));
    crate::config::validate_io_toml_text(&text).expect("valid rendered I/O");
}

#[test]
fn safe_state_value_projection_covers_boolean_integer_and_bit_string_widths() {
    let cases = [
        (crate::value::Value::Bool(false), "FALSE"),
        (crate::value::Value::Bool(true), "TRUE"),
        (crate::value::Value::SInt(-1), "-1"),
        (crate::value::Value::Int(-2), "-2"),
        (crate::value::Value::DInt(-3), "-3"),
        (crate::value::Value::LInt(-4), "-4"),
        (crate::value::Value::USInt(1), "1"),
        (crate::value::Value::UInt(2), "2"),
        (crate::value::Value::UDInt(3), "3"),
        (crate::value::Value::ULInt(4), "4"),
        (crate::value::Value::Byte(255), "255"),
        (crate::value::Value::Word(65_535), "65535"),
        (crate::value::Value::DWord(u32::MAX), "4294967295"),
        (crate::value::Value::LWord(u64::MAX), "18446744073709551615"),
    ];
    for (value, expected) in cases {
        assert_eq!(format_io_safe_state_value(&value), expected);
    }
}

#[test]
fn io_response_uses_first_driver_as_legacy_projection() {
    let text = render_io_toml(
        &driver_configs_from_payload(
            &request(
                None,
                None,
                Some(vec![
                    driver("loopback", Some(json!({"first": true}))),
                    driver("simulated", Some(json!({"second": true}))),
                ]),
            ),
            &[],
        )
        .expect("drivers"),
        Vec::new(),
    );
    let fixture = TempProject::new("response");
    fixture.write("io.toml", &text);
    let config = IoConfig::load(fixture.root.join("io.toml")).expect("I/O config");
    let response = io_config_to_response(config, "project", false);
    assert_eq!(response.driver, "loopback");
    assert_eq!(response.params["first"], true);
    assert_eq!(response.drivers.len(), 2);
    assert_eq!(response.source, "project");
    assert!(!response.use_system_io);
}

#[test]
fn project_io_file_takes_precedence_in_load_response() {
    let fixture = TempProject::new("load-project");
    let text = render_io_toml(
        &driver_configs_from_payload(&request(Some("loopback"), None, None), &[]).expect("driver"),
        Vec::new(),
    );
    fixture.write("io.toml", &text);
    let response = load_io_config(&Some(fixture.root.clone())).expect("load project I/O");
    assert_eq!(response.source, "project");
    assert_eq!(response.driver, "loopback");
    assert!(!response.use_system_io);
}

#[test]
fn saving_project_io_writes_validated_configuration() {
    let fixture = TempProject::new("save-project");
    let mut payload = request(None, None, Some(vec![driver("loopback", Some(json!({})))]));
    payload.safe_state = Some(vec![IoSafeStateEntry {
        address: "%QX0.0".to_string(),
        value: "FALSE".to_string(),
    }]);
    let message = save_io_config(&Some(fixture.root.clone()), &payload).expect("save");
    assert!(message.contains("I/O config saved"));
    let text = std::fs::read_to_string(fixture.root.join("io.toml")).expect("read I/O");
    crate::config::validate_io_toml_text(&text).expect("valid I/O");
    assert!(text.contains("%QX0.0"));
}

#[cfg(unix)]
#[test]
fn selecting_system_io_removes_a_linked_io_toml_and_never_the_file_it_leads_to() {
    // Specification 11, 6.9.7: "Selecting system I/O removes the project's `io.toml` whatever it
    // holds; a symbolic link is removed, never the file that it leads to, and so is a link that
    // leads nowhere." Wrong behaviour: a removal that follows the link, one that keeps the link
    // because a read refuses it, or one that asks through the link whether the file exists, so
    // that a link that leads nowhere stays (until 16 December 2026, checklist G512).
    let fixture = TempProject::new("use-system-link");
    let outside = TempProject::new("use-system-link-outside");
    outside.write("io.toml", "[io]\ndriver = \"loopback\"\n");
    std::os::unix::fs::symlink(outside.root.join("io.toml"), fixture.root.join("io.toml"))
        .expect("link io.toml");
    let mut payload = request(Some("loopback"), None, None);
    payload.use_system_io = Some(true);
    save_io_config(&Some(fixture.root.clone()), &payload).expect("use system");
    assert!(
        std::fs::symlink_metadata(fixture.root.join("io.toml")).is_err(),
        "the link is removed"
    );
    assert_eq!(
        std::fs::read_to_string(outside.root.join("io.toml")).expect("the outside file"),
        "[io]\ndriver = \"loopback\"\n"
    );

    std::os::unix::fs::symlink(
        outside.root.join("missing.toml"),
        fixture.root.join("io.toml"),
    )
    .expect("link io.toml to nothing");
    save_io_config(&Some(fixture.root.clone()), &payload).expect("use system again");
    assert!(
        std::fs::symlink_metadata(fixture.root.join("io.toml")).is_err(),
        "a link that leads nowhere is removed"
    );
}

/// The revision that the Web IDE's I/O saves name is read by the web interface's rules
/// (specification 11, 6.9.7): a linked `io.toml` has none, and the refusal names the file and the
/// reason. Wrong behaviour caught (G489 with G519): the revision was read through the link, so that
/// a save at another revision was a conflict that named the revision of a file outside the project.
#[cfg(unix)]
#[test]
fn an_io_revision_is_never_read_through_a_link() {
    let fixture = TempProject::new("io-revision-link");
    let outside = TempProject::new("io-revision-link-outside");
    outside.write("io.toml", "[io]\ndriver = \"loopback\"\n");
    std::os::unix::fs::symlink(outside.root.join("io.toml"), fixture.root.join("io.toml"))
        .expect("link io.toml");
    let error = io_config_revision(&Some(fixture.root.clone())).expect_err("linked io.toml");
    assert_eq!(
        error.to_string(),
        "invalid config 'io.toml is a symbolic link'"
    );
}

/// An `io.toml` over the file limit of 262,144 bytes has no revision either: it is refused, here at
/// 262,145 bytes, without being read (specification 11, 6.9.7). Wrong behaviour caught (G489 with
/// G519): the revision was read from the whole file, however large, before the configuration's
/// read refused it.
#[test]
fn an_io_revision_is_never_read_from_a_file_over_the_limit() {
    let fixture = TempProject::new("io-revision-large");
    fixture.write("io.toml", &"#".repeat(262_145));
    let error =
        io_config_revision(&Some(fixture.root.clone())).expect_err("io.toml over the limit");
    assert_eq!(
        error.to_string(),
        "invalid config 'io.toml exceeds the file limit (262145 > 262144 bytes)'"
    );
}

#[cfg(windows)]
#[test]
fn a_source_name_that_windows_takes_for_the_io_configuration_is_refused() {
    // Specification 11, 6.10: the I/O configuration is no source "under any name that leads to
    // it". Windows drops a name's trailing dots, so `io.toml.` opens `src/io.toml`, whose stored
    // secrets the source route would serve. Wrong behaviour: a check of the requested name alone.
    let fixture = TempProject::new("io-source-windows-name");
    fixture.write(
        "src/io.toml",
        "[io]\ndriver = 'mqtt'\n[io.params]\npassword = 'stored-secret'\n",
    );
    assert!(read_source_file(&fixture.root, "io.toml.").is_err());
}

#[test]
fn selecting_system_io_removes_only_project_io_file() {
    let fixture = TempProject::new("use-system");
    fixture.write("io.toml", "project");
    fixture.write("keep.txt", "keep");
    let mut payload = request(Some("loopback"), None, None);
    payload.use_system_io = Some(true);
    let message = save_io_config(&Some(fixture.root.clone()), &payload).expect("use system");
    assert!(message.contains("Using system I/O config"));
    assert!(!fixture.root.join("io.toml").exists());
    assert_eq!(
        std::fs::read_to_string(fixture.root.join("keep.txt")).expect("keep"),
        "keep"
    );
}

#[test]
fn source_listing_is_sorted_case_insensitive_and_regular_file_only() {
    let fixture = TempProject::new("source-list");
    fixture.write("src/zeta.st", "");
    fixture.write("src/Alpha.ST", "");
    fixture.write("src/ignored.txt", "");
    std::fs::create_dir_all(fixture.root.join("src/fake.st")).expect("fake directory");
    assert_eq!(
        list_sources(&fixture.root),
        vec!["Alpha.ST".to_string(), "zeta.st".to_string()]
    );
}

#[test]
fn missing_source_directory_lists_empty() {
    let fixture = TempProject::new("source-list-missing");
    assert!(list_sources(&fixture.root).is_empty());
}

#[test]
fn source_read_accepts_contained_nested_file() {
    let fixture = TempProject::new("source-read");
    fixture.write("src/nested/main.st", "PROGRAM Main\nEND_PROGRAM\n");
    assert_eq!(
        read_source_file(&fixture.root, "nested/main.st").expect("read source"),
        "PROGRAM Main\nEND_PROGRAM\n"
    );
}

#[test]
fn source_read_rejects_parent_traversal() {
    let fixture = TempProject::new("source-traversal");
    fixture.write("src/main.st", "");
    fixture.write("outside.st", "secret");
    assert!(read_source_file(&fixture.root, "../outside.st").is_err());
}

#[cfg(unix)]
#[test]
fn source_read_rejects_symbolic_escape() {
    let fixture = TempProject::new("source-symlink");
    fixture.write("src/main.st", "");
    fixture.write("outside.st", "secret");
    std::os::unix::fs::symlink(
        fixture.root.join("outside.st"),
        fixture.root.join("src/linked.st"),
    )
    .expect("symlink");
    assert!(read_source_file(&fixture.root, "linked.st").is_err());
}

#[test]
fn setup_apply_writes_valid_runtime_and_project_io_without_system_mutation() {
    let fixture = TempProject::new("apply");
    let payload = SetupApplyRequest {
        project_path: Some(fixture.root.display().to_string()),
        resource_name: Some("Line_A".to_string()),
        cycle_ms: Some(20),
        driver: Some("loopback".to_string()),
        write_system_io: Some(false),
        overwrite_system_io: Some(false),
        use_system_io: Some(false),
    };
    let message = apply_setup(&Some(fixture.root.clone()), payload).expect("apply setup");
    assert!(message.contains("Setup applied"));
    crate::config::RuntimeConfig::load(fixture.root.join("runtime.toml")).expect("runtime");
    crate::config::IoConfig::load(fixture.root.join("io.toml")).expect("I/O");
    assert_eq!(
        std::fs::read_to_string(fixture.root.join(".gitignore")).expect("gitignore"),
        crate::control::endpoint::ENDPOINT_DIR_GITIGNORE,
        "the project ignores its endpoint folder (spec 11, section 6.8.0a)"
    );
}

#[test]
fn setup_apply_keeps_an_existing_gitignore_and_adds_the_endpoint_folder() {
    let fixture = TempProject::new("apply-gitignore");
    fixture.write(".gitignore", "target/\n");
    let payload = SetupApplyRequest {
        project_path: Some(fixture.root.display().to_string()),
        resource_name: Some("Line_A".to_string()),
        cycle_ms: Some(20),
        driver: Some("loopback".to_string()),
        write_system_io: Some(false),
        overwrite_system_io: Some(false),
        use_system_io: Some(false),
    };

    apply_setup(&Some(fixture.root.clone()), payload).expect("apply setup");

    assert_eq!(
        std::fs::read_to_string(fixture.root.join(".gitignore")).expect("gitignore"),
        format!(
            "target/\n{}",
            crate::control::endpoint::ENDPOINT_DIR_GITIGNORE
        )
    );
}

#[test]
fn setup_apply_system_selection_removes_existing_project_io() {
    let fixture = TempProject::new("apply-system");
    fixture.write("io.toml", "old project I/O");
    let payload = SetupApplyRequest {
        project_path: Some(fixture.root.display().to_string()),
        resource_name: Some("Line_A".to_string()),
        cycle_ms: Some(20),
        driver: Some("loopback".to_string()),
        write_system_io: Some(false),
        overwrite_system_io: Some(false),
        use_system_io: Some(true),
    };
    apply_setup(&Some(fixture.root.clone()), payload).expect("apply setup");
    assert!(!fixture.root.join("io.toml").exists());
    assert!(fixture.root.join("runtime.toml").is_file());
}

#[test]
fn legacy_source_route_cannot_read_an_io_configuration() {
    let fixture = TempProject::new("io-source-boundary");
    fixture.write(
        "src/io.toml",
        "[io]\ndriver = 'mqtt'\n[io.params]\npassword = 'stored-secret'\n",
    );
    assert!(read_source_file(&fixture.root, "io.toml").is_err());
}

// The legacy HMI's SVG asset route is removed (specification 39, decision 12); the source route keeps
// refusing an alias of the I/O configuration.
#[cfg(unix)]
#[test]
fn a_source_alias_cannot_read_io_configuration() {
    let fixture = TempProject::new("io-source-alias");
    fixture.write(
        "src/io.toml",
        "[io]\ndriver = 'mqtt'\n[io.params]\npassword = 'stored-secret'\n",
    );
    std::os::unix::fs::symlink("io.toml", fixture.root.join("src/alias.st")).unwrap();
    assert!(read_source_file(&fixture.root, "alias.st").is_err());
}

/// The IDE's saves of the I/O configuration at one revision that arrive together are written one at
/// a time: in every round exactly one of them is written, each other one is a conflict, and io.toml
/// holds the one written (specification 11, I/O configuration routes). Wrong behaviour caught (G519
/// review): saves that read the revision before any of them wrote were all written, each over the
/// one before.
#[test]
fn io_saves_at_one_revision_are_written_one_at_a_time() {
    const SAVES: usize = 8;
    const ROUNDS: usize = 25;
    let fixture = TempProject::new("io-concurrent-saves");
    fixture.write("io.toml", "[io]\ndriver = \"simulated\"\nparams = {}\n");
    let root = Some(fixture.root.clone());
    for round in 0..ROUNDS {
        let revision = io_config_revision(&root).expect("revision");
        let start = std::sync::Arc::new(std::sync::Barrier::new(SAVES));
        let saves: Vec<_> = (0..SAVES)
            .map(|save| {
                let root = root.clone();
                let start = std::sync::Arc::clone(&start);
                let revision = revision.clone();
                std::thread::spawn(move || {
                    // Each save keeps a safe state at its own address, %QX<round>.<save>.
                    let mut payload = request(None, None, Some(vec![driver("simulated", None)]));
                    payload.safe_state = Some(vec![IoSafeStateEntry {
                        address: format!("%QX{round}.{save}"),
                        value: "FALSE".to_string(),
                    }]);
                    start.wait();
                    save_io_config_at_revision(&root, &payload, &revision)
                })
            })
            .collect();
        let results: Vec<_> = saves
            .into_iter()
            .map(|save| save.join().expect("save thread"))
            .collect();
        let written: Vec<usize> = (0..SAVES).filter(|&save| results[save].is_ok()).collect();
        assert_eq!(written.len(), 1, "round {round}: saves written {written:?}");
        for (save, result) in results.iter().enumerate() {
            if let Err(error) = result {
                assert!(
                    error.to_string().contains("conflict:"),
                    "round {round}, save {save}: {error}"
                );
            }
        }
        let stored = std::fs::read_to_string(fixture.root.join("io.toml")).expect("read io.toml");
        for save in 0..SAVES {
            assert_eq!(
                stored.contains(&format!("\"%QX{round}.{save}\"")),
                save == written[0],
                "round {round}, save {save}:\n{stored}"
            );
        }
    }
}
