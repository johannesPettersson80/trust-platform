//! Runtime-to-runtime mesh communication over Zenoh.

#![allow(missing_docs)]

mod catalogue;
mod hmi_operations;
mod hmi_reads;
mod mapping;
mod models;
mod name_check;
mod presence;
mod security;
mod startup_publish;
mod version;

pub(crate) use mapping::published_values;
pub(crate) use models::{query_identities, MeshIdentityReply};
pub use models::{
    MeshLivelinessEvent, MeshLivelinessSnapshot, MeshQosProfile, MeshReadiness, MeshService,
    MeshTopologyEvidence,
};
pub use name_check::{
    unmatched_mesh_names, MESH_NAME_UNMATCHED_EVENT, MESH_NAME_UNMATCHED_EVENT_ID,
};
pub use presence::{MeshPeerChange, MeshPeers, MeshPresenceWatch, MESH_PEER_GRACE};
pub use startup_publish::{start_mesh, start_mesh_with_tls};
pub use version::{validate_zenoh_version_policy, ZENOHD_BASELINE_VERSION, ZENOH_BASELINE_VERSION};

#[cfg(test)]
mod tests {
    include!("tests.rs");
}

#[cfg(test)]
mod security_tests;

#[cfg(test)]
mod peers_tests;

#[cfg(test)]
mod site_tests;

#[cfg(test)]
mod hmi_remote_tests;

#[cfg(test)]
mod name_check_tests;
