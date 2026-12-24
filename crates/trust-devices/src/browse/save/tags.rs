//! The tags of a `TwinCAT` controller: each of its ports is a connection of its own, whose tags are
//! imported with what the runtime read (specification 11, "ADS symbol-import apply and merge").

use serde_json::{json, Value};
use trust_runtime::control::{
    offline_ads_import_symbols_json, offline_ads_remove_symbols_json, ADS_DECLARATIONS,
};

use super::{Choice, Refused, Saved};
use crate::browse::{twincat, used};
use crate::session::KnownConnection;
use crate::texts::browse as texts;
use crate::topology;
use crate::view::types::{BrowseKind, ItemId};

const PROTOCOL: &str = "ads";

pub(super) fn save(choice: &Choice<'_>) -> Result<Saved, Refused> {
    let folder = choice.program()?;
    let before = used::of(&choice.resolved);
    let stays = |key: &String| !choice.remove.contains(key);
    if choice.add.is_empty() && !before.iter().any(|used| stays(&used.key)) {
        return Err(Refused::Last);
    }
    let mut saved = Saved {
        declared: Some(ADS_DECLARATIONS.to_owned()),
        ..Saved::default()
    };
    let mut new_connections = 0;
    let mut ports: Vec<u16> = choice
        .add
        .iter()
        .chain(&choice.remove)
        .filter_map(|key| Some(used::tag_of(key)?.0))
        .collect();
    ports.sort_unstable();
    ports.dedup();
    for port in ports {
        let of_port = |key: &String| match used::tag_of(key) {
            Some((of, path)) if of == port => Some(path.to_owned()),
            _ => None,
        };
        let added: Vec<String> = choice.add.iter().filter_map(of_port).collect();
        let had: Vec<&used::Used> = before
            .iter()
            .filter(|used| of_port(&used.key).is_some())
            .collect();
        let connection = connection(choice, port);
        if added.is_empty() {
            let paths: Vec<String> = choice.remove.iter().filter_map(of_port).collect();
            let target = twincat::server(&choice.resolved.params, port);
            answered(offline_ads_remove_symbols_json(
                folder,
                json!({
                    "host": target.get("ip"),
                    "target_net_id": target.get("ams_net_id"),
                    "ams_port": port,
                    "paths": paths,
                }),
            ))?;
            saved.removed.extend(
                had.iter()
                    .filter(|used| choice.remove.contains(&used.key))
                    .map(|used| variable(used)),
            );
            saved.item = connection
                .map(|connection| connection.id.clone())
                .or(saved.item);
            continue;
        }
        let mut symbols = added;
        symbols.extend(
            had.iter()
                .filter(|used| stays(&used.key))
                .map(|used| used.source.clone()),
        );
        let (name, item) = if let Some(connection) = connection {
            (connection.name.clone(), Some(connection.id.clone()))
        } else {
            let place = connections(choice).count() + new_connections;
            new_connections += 1;
            (new_name(choice, port), place_of(choice, place))
        };
        let answer = answered(offline_ads_import_symbols_json(
            folder,
            import(choice, port, &name, &symbols)?,
        ))?;
        saved.added.extend(used::texts(
            answer.as_object().unwrap_or(&serde_json::Map::new()),
            "added_variables",
        ));
        // A tag that the controller no longer has cannot be imported with the others.
        saved.removed.extend(
            had.iter()
                .filter(|used| !stays(&used.key) || !offered(choice, port, &used.source))
                .map(|used| variable(used)),
        );
        saved.item = item.or(saved.item);
    }
    saved.program = !(saved.added.is_empty() && saved.removed.is_empty());
    Ok(saved)
}

/// The connections of the project to controllers.
fn connections<'a>(choice: &'a Choice<'_>) -> impl Iterator<Item = &'a KnownConnection> {
    choice
        .runtime
        .connections
        .iter()
        .filter(|connection| connection.protocol == PROTOCOL)
}

/// The connection that the project has to `port` of this controller.
fn connection<'a>(choice: &'a Choice<'_>, port: u16) -> Option<&'a KnownConnection> {
    choice
        .resolved
        .connections
        .iter()
        .find(|connection| twincat::port(&connection.params) == port)
}

fn place_of(choice: &Choice<'_>, place: usize) -> Option<ItemId> {
    topology::connection_id(choice.runtime.id.as_str(), &format!("{PROTOCOL}:{place}")).map(ItemId)
}

fn new_name(choice: &Choice<'_>, port: u16) -> String {
    let taken: Vec<&str> = connections(choice)
        .map(|connection| connection.name.as_str())
        .collect();
    let name = match choice.resolved.name.trim() {
        "" => texts::ADS_DEVICE,
        name => name,
    };
    twincat::connection_name(name, port, &taken)
}

/// The import of `symbols` into the connection `name`: with the tags as the runtime read them and
/// with this side's identity as the search found it.
fn import(
    choice: &Choice<'_>,
    port: u16,
    name: &str,
    symbols: &[String],
) -> Result<Value, Refused> {
    let browsed = choice
        .answers
        .iter()
        .find(|(of, _)| *of == port)
        .map(|(_, browsed)| browsed)
        .ok_or_else(|| texts::WAIT_FOR_RESULTS.to_owned())?;
    let mut target = twincat::server(&choice.resolved.params, port);
    target.insert("name".to_owned(), json!(name));
    let mut import = json!({
        "connection_name": name,
        "symbols": symbols,
        "target": target,
        "write_acknowledged": choice.writable,
    });
    let local = browsed
        .route
        .as_ref()
        .and_then(|route| route.plan.as_ref()?.get("local").cloned())
        .or_else(|| twincat::local_identity(&choice.resolved.params, port));
    if let Some(local) = local {
        import["local"] = local;
    }
    if let Some(mut snapshot) = browsed.snapshot.clone() {
        snapshot["route_name"] = json!(name);
        import["snapshot"] = snapshot;
    }
    Ok(import)
}

/// Whether the controller still has the tag `path` at `port`.
fn offered(choice: &Choice<'_>, port: u16, path: &str) -> bool {
    let mut offered = false;
    for (of, browsed) in &choice.answers {
        if *of == port {
            super::entries(BrowseKind::AdsTags, &browsed.tree, &mut |node| {
                offered |= node.path.eq_ignore_ascii_case(path);
            });
        }
    }
    offered
}

fn variable(used: &used::Used) -> String {
    used.variable.clone().unwrap_or_else(|| used.source.clone())
}

/// What an import or a removal answered, or why the project did not take it.
fn answered(answer: Result<Value, String>) -> Result<Value, Refused> {
    let answer = answer?;
    if answer["applied"] == true {
        return Ok(answer);
    }
    let reason = answer["message"].as_str().unwrap_or_default();
    Err(Refused::Because(reason.to_owned()))
}
