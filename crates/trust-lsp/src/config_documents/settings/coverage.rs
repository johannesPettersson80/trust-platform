//! Specification 25 §5.9: every setting that a reader takes can be set in the panel. The settings are
//! counted from the readers' schemas, apart from the code that shows them, so a key that a reader
//! gains and the panel does not show fails here.
use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{json, Value};
use trust_devices::settings::SettingsOwner;

use super::super::describe;
use super::documents::{self, files, schema};
use super::fields;
use super::places;
use super::tests::{connection, Project};
use super::tree::Node;

// Populate one item at each repeated level. Missing scalar properties must
// have controls too. The schema walker deliberately knows no canvas types.
pub(super) fn sample(
    root: &Value,
    schema: &Value,
    path: &str,
    paths: &mut BTreeSet<String>,
) -> Value {
    let schema = describe::resolved(root, schema);
    if let Some(props) = schema.get("properties").and_then(Value::as_object) {
        let mut table = json!({});
        for (key, prop) in props {
            let item = sample(root, prop, &format!("{path}.{key}"), paths);
            if !item.is_null() {
                table[key] = item;
            }
        }
        return table;
    }
    if let Some(items) = schema.get("items") {
        paths.insert(path.to_owned());
        let item = sample(root, items, &format!("{path}.0"), paths);
        return Value::Array(vec![item]);
    }
    if let Some(map) = schema.get("additionalProperties").filter(|s| s.is_object()) {
        paths.insert(path.to_owned());
        let item = sample(root, map, &format!("{path}.example"), paths);
        return json!({"example":item});
    }
    if let Some(branches) = schema.get("anyOf").and_then(Value::as_array) {
        for branch in branches {
            let branch = describe::resolved(root, branch);
            if branch.get("properties").is_some() || branch.get("items").is_some() {
                return sample(root, branch, path, paths);
            }
        }
    }
    // A driver's params are a table, described and checked separately for
    // every name that io.toml allows. The container has no scalar value.
    if !describe::has_type(schema, "object") {
        paths.insert(path.to_owned());
    }
    Value::Null
}

fn covered(name: &str, root: &Value, path: &str, build: impl FnOnce(Value) -> Value) {
    let mut keys = BTreeSet::new();
    let values = build(sample(root, root, path, &mut keys));
    let io = schema("io.toml").unwrap();
    let owner = if path.is_empty() { root } else { &io };
    let mut ids = BTreeSet::new();
    for field in fields::fields(owner, &values) {
        let key = &field.key;
        assert!(ids.insert(field.id.clone()), "{name} repeats {key}");
        assert!(
            matches!(
                field.kind,
                "boolean" | "number" | "secret" | "choice" | "text" | "map" | "entry" | "list"
            ),
            "{name} {key} has no control"
        );
        if keys.remove(&format!(".{key}")) {
            check_edit(name, &values, &field);
        }
    }
    if name == "io.toml" {
        // The sample above contains a driver list. The alternative top-level
        // driver is only offered on an empty or single-driver document.
        let single = json!({"io":{}});
        let selector = fields::fields(owner, &single)
            .into_iter()
            .find(|f| f.id == r#"["io","driver"]"#)
            .expect("an empty file must offer a single driver");
        check_edit(name, &single, &selector);
        assert!(keys.remove(".io.driver"));
        // A single property has two valid spellings. Test the alias against
        // a driver that actually uses it, including preservation on edit.
        let mut legacy = json!({"io":{"drivers":[{"driver":"loopback"}]}});
        let fields = fields::fields(owner, &legacy);
        let alias = fields
            .iter()
            .find(|f| f.id == r#"["io","drivers","0","driver"]"#)
            .expect("driver alias must be editable");
        assert!(!fields
            .iter()
            .any(|f| f.id == r#"["io","drivers","0","name"]"#));
        alias.edit(&mut legacy, "set", "simulated").unwrap();
        assert_eq!(legacy, json!({"io":{"drivers":[{"driver":"simulated"}]}}));
        assert!(keys.remove(".io.drivers.0.driver"));
    }
    assert!(keys.is_empty(), "{name} missing settings {keys:?}");
}

// Exercise the control for every reachable leaf. The schema fixture contains
// the parents and one entry of each list. Only the addressed leaf may move.
// Actual driver ranges and cross-field refusals are tested on real projects.
fn check_edit(name: &str, values: &Value, field: &fields::Field) {
    let key = &field.key;
    let (action, input) = match field.kind {
        "list" => ("add", ""),
        "map" => ("add", "second"),
        "entry" => ("remove", ""),
        "boolean" => ("set", "true"),
        "number" => ("set", "7"),
        "choice" => ("set", field.choices[0].value.as_str()),
        _ => ("set", "sample"),
    };
    let mut changed = values.clone();
    field
        .edit(&mut changed, action, input)
        .unwrap_or_else(|e| panic!("{name} {key}: {e}"));
    if name != "device.toml" {
        check_file_edit(name, key, values, &changed);
    }
    let elements: Vec<_> = key.split('.').collect();
    let (last, parents) = elements.split_last().unwrap();
    let mut current = &mut changed;
    let mut original = values;
    for part in parents {
        if let Ok(index) = part.parse::<usize>() {
            current = &mut current[index];
            original = &original[index];
        } else {
            current = &mut current[*part];
            original = &original[*part];
        }
    }
    // Undo exactly the named change. Any unintended edit still remains.
    if let Ok(index) = last.parse::<usize>() {
        if action == "remove" {
            current
                .as_array_mut()
                .unwrap()
                .insert(index, original[index].clone());
        } else {
            assert_ne!(current[index], original[index], "{name} {key}");
            current[index] = original[index].clone();
        }
    } else {
        assert_ne!(current[*last], original[*last], "{name} {key}");
        if let Some(old) = original.get(*last) {
            current[*last] = old.clone();
        } else {
            current.as_object_mut().unwrap().remove(*last);
        }
    }
    assert_eq!(&changed, values, "{name} {key} also changed another field");
}

// Prove that the same writer used by Save can persist every edit. These are
// structural samples, not runnable PLC configurations. TOML has no null, so
// use an empty string for an unfilled list entry on both sides.
fn check_file_edit(name: &str, key: &str, before: &Value, after: &Value) {
    use trust_runtime::config::edit_project_settings;
    fn filled(value: &Value) -> Value {
        match value {
            Value::Null => Value::from(""),
            Value::Object(table) => {
                Value::Object(table.iter().map(|(k, v)| (k.clone(), filled(v))).collect())
            }
            Value::Array(list) => Value::Array(list.iter().map(filled).collect()),
            other => other.clone(),
        }
    }
    let before = filled(before);
    let after = filled(after);
    let heading = "# untouched fixture\n";
    let text = format!("{heading}{}", toml::to_string(&before).unwrap());
    assert_eq!(
        edit_project_settings(&text, before.as_object().unwrap()).unwrap(),
        text,
        "{name} {key}"
    );
    let saved = edit_project_settings(&text, after.as_object().unwrap())
        .unwrap_or_else(|error| panic!("{name} {key}: {error}"));
    assert!(saved.starts_with(heading), "{name} {key} lost the heading");
    let restored = json!(saved.parse::<toml::Table>().unwrap());
    assert_eq!(restored, after, "{name} {key} did not reopen unchanged");
}

#[test]
fn every_reader_property_and_every_driver_has_an_editor() {
    let chip = trust_runtime::config::device_settings_schema();
    covered("device.toml", &chip, "", |v| v);
    for name in files() {
        let root = schema(name).expect("configuration schema");
        covered(name, &root, "", |v| v);
    }
    let io = schema("io.toml").unwrap();
    let names = &io["$defs"]["IoDriverSection"]["properties"]["name"];
    let drivers = describe::choices(&io, names);
    assert!(
        !drivers.is_empty(),
        "the driver list disappeared from io.toml"
    );
    for choice in drivers {
        let driver = choice.text.unwrap();
        let settings = fields::driver_schema(&driver)
            .unwrap_or_else(|| panic!("{driver} has no parameter editor"));
        covered(
            &driver,
            &settings,
            ".io.drivers.0.params",
            |params| json!({"io":{"drivers":[{"name":driver,"params":params}]}}),
        );
    }
}

/// The IDs of `nodes` and of everything in them. Two spellings that a reader takes for one value are one
/// choice: a setting that offers the same name twice leaves the user to guess the difference.
fn shown(nodes: &[Node], ids: &mut Vec<String>) {
    for node in nodes {
        let names: BTreeSet<_> = node.choices.iter().map(|choice| &choice.label).collect();
        let offered = node.choices.len();
        assert_eq!(names.len(), offered, "{} offers {names:?} twice", node.key);
        ids.push(node.id.clone());
        shown(&node.nodes, ids);
    }
}

/// A file of `name` with one entry in every list, as its reader's schema describes it.
pub(super) fn full(name: &str) -> String {
    fn filled(value: &Value) -> Value {
        match value {
            Value::Null => Value::from(""),
            Value::Object(table) => {
                Value::Object(table.iter().map(|(k, v)| (k.clone(), filled(v))).collect())
            }
            Value::Array(list) => Value::Array(list.iter().map(filled).collect()),
            other => other.clone(),
        }
    }
    let schema = schema(name).unwrap();
    let mut values = filled(&sample(&schema, &schema, "", &mut BTreeSet::new()));
    if name == "io.toml" {
        // The sample writes both forms of a single driver; a file has one of them.
        values["io"]
            .as_object_mut()
            .unwrap()
            .retain(|key, _| key != "driver" && key != "params");
        let driver = values["io"]["drivers"][0].as_object_mut().unwrap();
        driver.remove("driver");
        driver.insert("name".into(), "modbus-tcp".into());
    }
    toml::to_string(&values).unwrap()
}

#[test]
fn every_setting_of_every_file_is_shown_once_by_the_item_that_owns_it() {
    // A setting that no item shows can only be edited in the file; one that two items show has two
    // places to change it. A table that the section list does not name would pile up under `Other
    // settings`, where nobody looks for it.
    let project = Project::new();
    let mut owners = vec![SettingsOwner::Runtime, SettingsOwner::Project];
    for name in files().filter(|name| *name != documents::REGISTRY) {
        project.write(name, &full(name));
        if [
            "ads.toml",
            "opcua_client.toml",
            "s7.toml",
            "enip.toml",
            "io.toml",
        ]
        .contains(&name)
        {
            owners.push(connection(name, 0));
        }
    }
    let mut seen = Vec::new();
    let mut unplaced = Vec::new();
    for owner in &owners {
        let scope = project.scope(owner.clone());
        let documents: Vec<_> = places::documents(&scope)
            .into_iter()
            .filter(|name| *name != documents::REGISTRY)
            .map(|name| {
                documents::Document::open(&project.0.canonicalize().unwrap(), name, None)
                    .unwrap_or_else(|error| panic!("{name}: {error}"))
            })
            .collect();
        for section in places::sections(&scope, &documents) {
            if section.group == "Other settings" {
                unplaced.extend(
                    section
                        .nodes
                        .iter()
                        .map(|node| format!("{} {}", section.document, node.key)),
                );
            }
            let mut ids = Vec::new();
            shown(&section.nodes, &mut ids);
            seen.extend(ids.into_iter().map(|id| (section.document, id)));
        }
    }
    assert!(unplaced.is_empty(), "no section names {unplaced:?}");
    let unique: BTreeSet<_> = seen.iter().cloned().collect();
    for place in &unique {
        let places = seen.iter().filter(|other| *other == place).count();
        assert_eq!(places, 1, "{place:?} is shown in {places} places");
    }
    let mut missing = Vec::new();
    for name in files().filter(|name| *name != documents::REGISTRY) {
        let schema = schema(name).unwrap();
        let values = json!(full(name).parse::<toml::Table>().unwrap());
        for field in fields::fields(&schema, &values) {
            // An entry of a list of connections is the item itself.
            let is_item = field.kind == "entry" && field.path.last().is_some_and(|key| key == "0")
                || field.key == "io.drivers"
                || field.key == "connections";
            // The version of a file's format belongs to its reader.
            if !is_item && field.key != "format" && !unique.contains(&(name, field.id.clone())) {
                missing.push(format!("{name} {}", field.key));
            }
        }
    }
    assert!(missing.is_empty(), "no item shows {missing:#?}");
}

#[test]
fn every_driver_parameter_has_an_enabled_canvas_case() {
    // §5.16. Disabled drivers bypass the reader's validation. A saved but
    // unusable draft must never be the only coverage for a parameter.
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../editors/vscode/src/test/fixtures/canvas-mappings/edits.json");
    let cases: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let io = schema("io.toml").unwrap();
    let names = &io["$defs"]["IoDriverSection"]["properties"]["name"];
    let mut missing = std::collections::BTreeMap::new();
    for choice in describe::choices(&io, names) {
        let name = choice.text.unwrap();
        let schema = fields::driver_schema(&name).unwrap();
        let mut keys = BTreeSet::new();
        let params = sample(&schema, &schema, ".io.drivers.0.params", &mut keys);
        let values = json!({"io":{"drivers":[{"name":name,"params":params}]}});
        for field in fields::fields(&io, &values) {
            if matches!(field.kind, "list" | "entry" | "map") {
                keys.remove(&format!(".{}", field.key));
            }
        }
        missing.insert(name, keys);
    }
    for (group, rows) in cases.as_object().unwrap() {
        if !group.starts_with("active-") {
            continue;
        }
        for (index, row) in rows.as_array().unwrap().iter().enumerate() {
            assert_eq!(row[0], "io.toml");
            let source = row[1].as_str().unwrap();
            let mut values = json!(source.parse::<toml::Table>().unwrap());
            let driver = &values["io"]["drivers"][0];
            assert_eq!(driver["enabled"], true);
            let keys = missing.get_mut(driver["name"].as_str().unwrap()).unwrap();
            let fields = fields::fields(&io, &values);
            for (key, input) in row[2].as_object().unwrap() {
                assert!(key.starts_with("io.drivers.0.params."));
                let field = fields
                    .iter()
                    .find(|field| field.key == *key)
                    .unwrap_or_else(|| panic!("{group} {index} missing control {key}"));
                let before = values.clone();
                field
                    .edit(&mut values, "set", input.as_str().unwrap())
                    .unwrap();
                assert!(before != values, "{group} {index} no change for {key}");
                keys.remove(&format!(".{key}"));
            }
            let edited =
                trust_runtime::config::edit_project_settings(source, values.as_object().unwrap())
                    .unwrap();
            trust_runtime::web::check_io_settings(&edited)
                .unwrap_or_else(|e| panic!("{group} {index} invalid enabled driver: {e}"));
            assert!(json!(edited.parse::<toml::Table>().unwrap()) == values);
        }
    }
    assert!(!missing.is_empty());
    missing.retain(|_, keys| !keys.is_empty());
    assert!(
        missing.is_empty(),
        "untested enabled parameters {missing:?}"
    );
}

/// Specification 25 §5.9: every setting of every file takes a value that a user types, and the file holds
/// it afterwards. Catches a setting that was added without a case, a control that keeps its value, and a
/// save that loses one.
#[test]
fn each_project_setting_takes_a_value_and_the_file_holds_it() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../editors/vscode/src/test/fixtures/canvas-mappings/edits.json");
    let cases: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    for file in files() {
        let schema = schema(file).unwrap();
        let mut keys = BTreeSet::new();
        let values = sample(&schema, &schema, "", &mut keys);
        for field in fields::fields(&schema, &values) {
            if matches!(field.kind, "list" | "map" | "entry") {
                keys.remove(&format!(".{}", field.key));
            }
        }
        for case in cases
            .as_object()
            .unwrap()
            .values()
            .flat_map(|group| group.as_array().unwrap())
            .filter(|case| case[0] == file)
        {
            let source = case[1].as_str().unwrap();
            let mut values = json!(source.parse::<toml::Table>().unwrap());
            for (key, input) in case[2].as_object().unwrap() {
                fields::fields(&schema, &values)
                    .into_iter()
                    .find(|field| field.key == *key)
                    .unwrap_or_else(|| panic!("{file} has no control for {key}"))
                    .edit(&mut values, "set", input.as_str().unwrap())
                    .unwrap_or_else(|e| panic!("{file} refuses {input} for {key}: {e}"));
                // The independent schema sample calls every user-named
                // entry "example". Real designs require valid names.
                let path = match file {
                    "plant.toml" => key
                        .replace("Main.Pump", "example")
                        .replace(".Enabled", ".example")
                        .replace(".Run", ".example")
                        .replace(".Sensor", ".example"),
                    "hmi/screen.toml" => key.replace(".accent", ".example"),
                    _ => key.clone(),
                };
                keys.remove(&format!(".{path}"));
            }
            let edited =
                trust_runtime::config::edit_project_settings(source, values.as_object().unwrap())
                    .unwrap();
            assert!(
                json!(edited.parse::<toml::Table>().unwrap()) == values,
                "{file} holds what was set: {edited}"
            );
        }
        assert!(keys.is_empty(), "{file} lacks cases for {keys:?}");
    }
}

#[test]
fn the_reference_the_contract_and_the_inspector_cover_the_same_files() {
    // Specification 25 §5.9. A loop over just the canvas's file list cannot
    // detect a supported reader missing from the list altogether.
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let read = |name: &str| std::fs::read_to_string(docs.join(name)).unwrap();
    let reference = read("public/reference/config/index.md");
    let documented: BTreeSet<_> = reference
        .lines()
        .filter_map(|line| {
            line.strip_prefix("| `")?
                .split_once("` |")
                .map(|(name, _)| name)
        })
        .filter(|name| name.ends_with(".toml"))
        .collect();
    let mut available = files().collect::<BTreeSet<_>>();
    assert_eq!(files().count(), available.len(), "duplicate inspector file");
    assert!(
        available.insert("device.toml"),
        "device settings must stay on the controller"
    );
    assert_eq!(documented, available);
    let contract = read("specs/25-vscode-product-contract.md");
    let map = contract
        .split_once("### 5.9 ")
        .unwrap()
        .1
        .split_once("#### Ownership and actions")
        .unwrap()
        .0;
    for name in available {
        assert!(
            map.contains(&format!("`{name}`")),
            "Missing owner for {name}"
        );
    }
}
