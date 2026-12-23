//! The variables of the program that the EtherNet/IP client fills (specification 11,
//! "Communication apply mutation and security"): those of the points whose `type` is given.

use std::path::Path;

use super::config::EnipConfig;
use crate::bundle_builder::device_variables::{declare, ClientFile, Device, FileChange, Variable};

/// Where the client's variables are declared, seen from the project's folder.
pub const ENIP_DECLARATIONS: &str = "src/generated/ethernet_ip.st";

/// The files with declarations that change once the client is `client`; `None` for a client that is
/// removed.
#[must_use]
pub fn enip_declarations(project: &Path, client: Option<&EnipConfig>) -> Vec<FileChange> {
    let devices: Vec<Device<'_>> = client
        .into_iter()
        .flat_map(|client| &client.connections)
        .map(|connection| Device {
            name: &connection.name,
            address: &connection.host,
            variables: connection
                .points
                .iter()
                .filter_map(|point| {
                    Some(Variable {
                        name: &point.var,
                        place: None,
                        data_type: point.ty?.to_owned(),
                        source: &point.tag,
                    })
                })
                .collect(),
        })
        .collect();
    let file = ClientFile {
        path: ENIP_DECLARATIONS,
        client: "EtherNet/IP client fills",
    };
    declare(project, file, &devices)
}
