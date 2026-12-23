//! The variables of the program that the S7 client fills (specification 11, "Communication apply
//! mutation and security").

use std::path::Path;

use super::config::S7Config;
use crate::bundle_builder::device_variables::{declare, ClientFile, Device, FileChange, Variable};

/// Where the client's variables are declared, seen from the project's folder.
pub const S7_DECLARATIONS: &str = "src/generated/s7.st";

/// The files with declarations that change once the client is `client`; `None` for a client that is
/// removed.
#[must_use]
pub fn s7_declarations(project: &Path, client: Option<&S7Config>) -> Vec<FileChange> {
    let devices: Vec<Device<'_>> = client
        .into_iter()
        .flat_map(|client| &client.connections)
        .map(|connection| Device {
            name: &connection.name,
            address: &connection.host,
            variables: connection
                .points
                .iter()
                .map(|point| Variable {
                    name: &point.var,
                    place: None,
                    data_type: point.ty.to_string(),
                    source: &point.address_text,
                })
                .collect(),
        })
        .collect();
    let file = ClientFile {
        path: S7_DECLARATIONS,
        client: "S7 client fills",
    };
    declare(project, file, &devices)
}
