//! The words of the mesh's form, which are the settings' own.

use super::*;

/// The description that `runtime.toml`'s schema gives the mesh's setting `key`, which the hover
/// shows (specification 14 §6.6.12): its lines joined into one text, as the hover joins them,
/// without its code marks, which the form does not draw, and without its last sentence on the
/// setting's absence, which the form shows as its default.
fn mesh_setting_description(key: &str) -> String {
    /// The first object in `value`, depth first, whose `properties` hold `key`.
    fn holding<'a>(value: &'a JsonValue, key: &str) -> Option<&'a JsonValue> {
        match value {
            JsonValue::Object(object) => {
                if object
                    .get("properties")
                    .is_some_and(|properties| properties.get(key).is_some())
                {
                    return Some(value);
                }
                object.values().find_map(|child| holding(child, key))
            }
            JsonValue::Array(items) => items.iter().find_map(|item| holding(item, key)),
            _ => None,
        }
    }
    let schema = crate::config::runtime_toml_schema();
    let mesh = holding(&schema, "zenohd_version").expect("the mesh section of runtime.toml");
    let description = mesh["properties"][key]["description"]
        .as_str()
        .unwrap_or_else(|| panic!("the description of runtime.mesh.{key}"))
        .replace('`', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    description
        .split(" Absent:")
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// The mesh's `publish` and `subscribe` name variables of the program, a global, a program
/// instance's variable, a member or an array element (specification 25 §12.6; the `runtime.toml`
/// reference), so the form calls them that, and its help is the settings' own description, which
/// the hover shows. Catches the labels "Publish topics" and "Subscribe mappings" and the help
/// "Topic patterns this runtime publishes.", which sent a user looking for topics and wildcards,
/// and a help that drifts from the description of the setting that the form writes.
#[test]
fn the_mesh_form_calls_its_names_variables_with_the_settings_description() {
    let protocols = protocols();
    let mesh = protocol(&protocols, "mesh");
    let publish = field_by_id(mesh, "publish");
    assert_eq!(
        (publish.label, publish.help.to_owned()),
        ("Published variables", mesh_setting_description("publish"))
    );
    let subscribe = field_by_id(mesh, "subscribe");
    assert_eq!(
        (subscribe.label, subscribe.help.to_owned()),
        ("Subscriptions", mesh_setting_description("subscribe"))
    );
}
