// Specification 11, the configuration loading contract: a refusal of a configuration file's text by
// TOML's reading names the file, the line and the column, and quotes no line of the text; for the
// value of a secret key it names the key and not the value. This holds for the reading of the
// stored file that a communication apply or a plant's edit changes (checklist G573).

/// A stored `simulation.toml` that breaks off the string of a plant's name on line 3. TOML's own
/// error text quotes that line, with its text `Tank by the north wall`, under its message.
const SIMULATION_NOT_TOML: &str = "[[plants]]\nid = \"tank\"\nname = \"Tank by the north wall\n";

#[test]
fn a_plant_read_and_validate_quote_no_line_of_a_stored_simulation_toml_that_is_not_toml() {
    // plant.read and plant.validate read the stored file that plant.save changes; each refuses it
    // as `invalid saved simulation.toml`, by its line 3, in one line without the line's text.
    // Catches a refusal that passes on TOML's own error text, several lines that quote line 3, as
    // both did before (G573's check).
    let root = temp_dir("plant-stored-refusal");
    write_file(
        &root.join("simulation.toml"),
        "[simulation]\nenabled = true\n",
    );
    let mut state = control_test_state("PROGRAM Main\nEND_PROGRAM");
    state.project_root = Some(root.clone());
    let read = |id: u64| {
        handle_request_value(
            json!({
                "id": id,
                "type": "plant.read",
                "params": { "contract": "trust.plant", "schema_version": 1 }
            }),
            &state,
            None,
        )
    };
    let project_id = read(6301)
        .result
        .and_then(|value| value.get("project_id").cloned())
        .expect("project identity");
    write_file(&root.join("simulation.toml"), SIMULATION_NOT_TOML);

    let refused_read = read(6302);
    let refused_validate = handle_request_value(
        json!({
            "id": 6303,
            "type": "plant.validate",
            "params": {
                "contract": "trust.plant",
                "schema_version": 1,
                "project_id": project_id,
                "plant": {
                    "id": "pump",
                    "model": "first_order",
                    "command_sources": ["%QW0"],
                    "feedback_targets": ["%IW0"],
                    "parameters": { "gain": 1.0, "time_constant_s": 5.0 }
                }
            }
        }),
        &state,
        None,
    );
    fs::remove_dir_all(&root).ok();

    for (operation, response) in [
        ("plant.read", refused_read),
        ("plant.validate", refused_validate),
    ] {
        assert!(!response.ok, "{operation} refuses the stored file");
        let error = response.error.unwrap_or_default();
        assert!(
            error.starts_with("invalid saved simulation.toml: TOML parse error at line 3, column "),
            "{operation}: {error}"
        );
        assert!(!error.contains("north wall"), "{operation}: {error}");
        assert!(!error.contains('\n'), "{operation}: {error}");
    }
}

#[test]
fn a_communication_apply_quotes_no_line_of_a_stored_ads_toml_that_is_not_toml() {
    // An ADS connection that comm.apply adds joins the connections of the stored `ads.toml`, which
    // breaks off a password's string on line 3. The refusal names line 3 and the key, and not the
    // password's text `s3cret`. Catches a merge that passes on TOML's own error text, which quotes
    // the line with the password, as it did before (G573's check).
    let root = temp_dir("comm-ads-stored-refusal");
    write_file(
        &root.join("ads.toml"),
        "[[connections]]\nname = \"line1\"\npassword = \"s3cret\n",
    );

    let answer = crate::control::offline_comm_apply_json(
        &root,
        json!({
            "protocol": "ads",
            "action": "add",
            "params": {
                "enabled": true,
                "config_path": "ads.toml",
                "connections": [{
                    "name": "line2",
                    "target_net_id": "5.23.91.12.1.1",
                    "host": "192.168.10.5",
                    "ams_port": 851,
                    "transport": "plain",
                    "insecure_transport": true,
                    "points": [{
                        "symbol": "MAIN.Temperature",
                        "var": "line2_temp",
                        "type": "REAL"
                    }]
                }]
            }
        }),
    );
    fs::remove_dir_all(&root).ok();

    let answer = format!("{answer:?}");
    assert!(
        answer.contains("ads.toml: TOML parse error at line 3, column "),
        "{answer}"
    );
    assert!(
        answer.contains("the value of `password` is not valid"),
        "{answer}"
    );
    assert!(!answer.contains("s3cret"), "{answer}");
}
