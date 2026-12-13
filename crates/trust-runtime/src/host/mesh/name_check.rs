//! The mesh names that take nothing (specification 11, "A mesh name that takes nothing is warned
//! about"): each text of `publish` that names no value the mesh can publish, and each entry of
//! `subscribe` whose value names nothing that a sample can be written to. The runtime warns of each
//! at its start, and `trust-runtime validate` finds the same before a start.

use indexmap::IndexMap;
use serde_json::json;
use smol_str::SmolStr;
use trust_runtime_core::native::reflect::resolve_for_write;

use crate::runtime::program_access::{PathError, ProgramRead};

/// The warning event the runtime logs for each mesh name that takes nothing.
pub const MESH_NAME_UNMATCHED_EVENT: &str = "mesh_name_unmatched";

/// The id of that event.
pub const MESH_NAME_UNMATCHED_EVENT_ID: &str = "TRUST-RT-MESH-NAME-001";

/// The data of the warning event of each name of `publish` and `subscribe` that takes nothing in
/// `program`, in the file's order, the texts of `publish` first:
/// - a text of `publish` whose value the mesh does not read, as it reads a published name
///   (`published_values`): it names no variable, member or element, or an instance, which holds
///   no value of its own;
/// - an entry of `subscribe` whose value a sample's write does not reach, as a write resolves a
///   path (specification 44 §13.3): it names no variable, member or element, a constant or a
///   member or an element of one, or an instance.
///
/// Each reason is the words of the [`PathError`] that refuses the path.
#[must_use]
pub fn unmatched_mesh_names(
    program: &dyn ProgramRead,
    publish: &[SmolStr],
    subscribe: &IndexMap<SmolStr, SmolStr>,
) -> Vec<serde_json::Value> {
    let published = publish.iter().filter_map(|name| {
        let refusal = match program.locate(name) {
            Err(error) => error,
            Ok(at) if program.read_at(&at).is_err() => PathError::NoValue(name.clone()),
            Ok(_) => return None,
        };
        Some(json!({
            "event_id": MESH_NAME_UNMATCHED_EVENT_ID,
            "setting": "publish",
            "name": name.as_str(),
            "reason": refusal.to_string(),
        }))
    });
    let image = program.program_image();
    let subscribed = subscribe.iter().filter_map(|(subscription, name)| {
        let refusal = resolve_for_write(&image, name, &|_| None).err()?;
        Some(json!({
            "event_id": MESH_NAME_UNMATCHED_EVENT_ID,
            "setting": "subscribe",
            "subscription": subscription.as_str(),
            "name": name.as_str(),
            "reason": refusal.to_string(),
        }))
    });
    published.chain(subscribed).collect()
}
