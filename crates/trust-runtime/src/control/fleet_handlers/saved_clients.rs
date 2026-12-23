//! What the files of a running runtime hold of its clients (specification 11 §6.8.1a). The program
//! keeps the connections that it started with, so that one that was added or changed since then is
//! in the files alone.

use std::path::Path;

use serde_json::Value;

use super::{
    endpoint_id,
    offline::{build_project_fleet_topology, REFUSED},
};
use crate::fleet_topology::FleetEndpoint;

/// The clients that read their connections at the start of the program.
const CLIENTS: [&str; 4] = ["s7", "enip", "ads", "opcua_client"];

/// The clients of the runtime `runtime_id` as the files in `project` hold them, where its program
/// does not use all of that yet, and whether it uses a connection that they do not hold any more.
/// `endpoints` are the connections of the program.
pub(super) fn saved_clients(
    project: Option<&Path>,
    runtime_id: &str,
    endpoints: &[FleetEndpoint],
) -> (Vec<FleetEndpoint>, bool) {
    let files = project.and_then(|project| build_project_fleet_topology(project).ok());
    let Some(files) = files.and_then(|files| files.hosts.into_iter().next()?.runtimes.pop()) else {
        return (Vec::new(), false);
    };
    let mistaken = !files.problems.is_empty();
    // The files may have got another name for the runtime, too.
    let named = endpoint_id(&files.runtime_id, "");
    let saved: Vec<FleetEndpoint> = files
        .endpoints
        .into_iter()
        .filter(|endpoint| CLIENTS.contains(&endpoint.protocol.as_str()))
        .map(|endpoint| FleetEndpoint {
            id: endpoint_id(
                runtime_id,
                endpoint.id.strip_prefix(&named).unwrap_or(&endpoint.id),
            ),
            ..endpoint
        })
        .collect();
    let in_files: Vec<_> = saved.iter().flat_map(connections).collect();
    let in_use: Vec<_> = endpoints
        .iter()
        .filter(|endpoint| CLIENTS.contains(&endpoint.protocol.as_str()))
        .flat_map(connections)
        .collect();
    let refused = saved.iter().any(|endpoint| endpoint.health == REFUSED);
    let unsaved = in_use.iter().any(|used| !in_files.contains(used));
    let waiting = in_files.iter().any(|saved| !in_use.contains(saved));
    let tells = waiting || unsaved || refused;
    // A program does not start with a file that its reader refuses: a restart would not help.
    let restart = unsaved && !refused && !mistaken;
    (if tells { saved } else { Vec::new() }, restart)
}

/// The connections of the client `endpoint`: its protocol, the settings of each, and whether they
/// are turned off. An ADS or OPC UA client lists its servers, and an S7 or EtherNet/IP connection is
/// an endpoint of its own.
fn connections(endpoint: &FleetEndpoint) -> Vec<(&str, &Value, bool)> {
    let Some(params) = &endpoint.params else {
        return Vec::new();
    };
    let off = endpoint.health == "disabled";
    let listed = |key: &str| {
        let entries = params.get(key).and_then(Value::as_array);
        entries.into_iter().flatten()
    };
    if matches!(endpoint.protocol.as_str(), "ads" | "opcua_client") {
        listed("connections")
            .chain(listed("refused_connections"))
            .map(|settings| (endpoint.protocol.as_str(), settings, off))
            .collect()
    } else {
        vec![(endpoint.protocol.as_str(), params, off)]
    }
}

#[cfg(test)]
#[path = "saved_clients_tests.rs"]
mod tests;
