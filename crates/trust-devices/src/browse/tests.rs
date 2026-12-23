//! The choice of what the program uses of a device, from the pane to the project's files
//! (specification 25 §5.4 and §11.2). The project is a real one in a folder of its own; the runtime
//! that reads the devices is scripted, so nothing reaches the network.

pub(crate) mod bench;
mod controller;
mod publish;
mod server;

use std::collections::BTreeMap;

use serde_json::Map;

use super::Resolved;
use crate::view::types::BrowseKind;

/// The port `port` of one controller.
fn resolved_port(port: u16) -> Resolved {
    Resolved {
        runtime: None,
        runtime_name: String::new(),
        connections: Vec::new(),
        protocol: "ads".to_owned(),
        kind: BrowseKind::AdsTags,
        name: "Press".to_owned(),
        params: Map::new(),
        names: BTreeMap::new(),
        port,
        device: "press".to_owned(),
        signed_in: false,
        refusal: None,
    }
}
