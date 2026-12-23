//! The variables of the program that the OPC UA client fills (specification 11, "Communication apply
//! mutation and security").

use std::path::Path;

use super::{opcua_client_global_storage_name, OpcUaClientConfig};
use crate::bundle_builder::device_variables::{declare, ClientFile, Device, FileChange, Variable};

/// Where the client's variables are declared, seen from the project's folder.
pub const CLIENT_DECLARATIONS: &str = "src/generated/opcua_client.st";

/// The files with declarations that change once the client is `client`; `None` for a client that is
/// removed.
#[must_use]
pub fn client_declarations(project: &Path, client: Option<&OpcUaClientConfig>) -> Vec<FileChange> {
    let devices: Vec<Device<'_>> = client
        .into_iter()
        .flat_map(|client| &client.connections)
        .map(|connection| Device {
            name: &connection.name,
            address: &connection.endpoint_url,
            variables: connection
                .points
                .iter()
                .map(|point| Variable {
                    name: opcua_client_global_storage_name(point.var.as_str()),
                    place: None,
                    data_type: point.data_type.as_config_value().to_owned(),
                    source: &point.node_id,
                })
                .collect(),
        })
        .collect();
    let file = ClientFile {
        path: CLIENT_DECLARATIONS,
        client: "OPC UA client fills",
    };
    declare(project, file, &devices)
}
