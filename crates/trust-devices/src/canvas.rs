//! The rules of today's Devices & Connections canvas (`editors/vscode/src/networkCanvas`;
//! specification 25 §5.15). The canvas gathers what the runtimes answer, sends it here, and draws
//! the answer; every rule of the canvas is in this module, which reuses the panel engine's topology
//! merge, health rules, computer headings, form conversion and connection planners, so that the
//! canvas and the redesigned panel keep one copy of each rule.
//!
//! - `topology`: `trust-lsp.devicesTopology`: the runtimes' answers merged into one topology, with
//!   the fleet view the canvas draws (identities, health roll-ups, headings, names, faults, the
//!   summary, the dimming of the search, and each connection's browse target), and what the merged
//!   topology says about the ADS devices that the last search found.
//! - `act`: `trust-lsp.devicesCanvasAct`: one action of the canvas, performed here: a form applied,
//!   tested or saved, an ADS device, ADS tags, exposed globals, `EtherCAT` channels or an OPC UA
//!   client connection written into the project, a typed ADS port checked, a runtime address
//!   added to the fleet, and a socket block's link tested step by step (specification 49 §8
//!   item 4).
//! - `traffic`: `trust-lsp.devicesTraffic`: a socket block's traffic read as rows, and its capture
//!   saved to the file the user chose (specification 49 §8 item 3).
//! - `add`: the add picker's groups of the catalog that the canvas holds, by the panel's rule.
//! - `catalog`: that catalog, with the words it lacks from the tool's own.

mod act;
mod add;
mod add_eligibility;
mod ads;
mod ads_tags;
mod browse;
mod catalog;
mod comm;
mod computer_choices;
mod computer_hosts;
mod computers;
mod controls;
mod device_search;
mod diagnose;
mod fleet;
mod form_scope;
mod hosts;
mod identify;
mod local;
mod plans;
mod topology;
mod traffic;
mod views;
mod wire;
mod words;

pub use act::{CanvasActRequest, CanvasNotice, CanvasNoticeAction, CanvasReply, LiveRuntime};
pub use add::{CanvasAddEntry, CanvasAddGroup};
pub use ads_tags::PortSelection;
pub use fleet::{
    CanvasActionState, CanvasFleet, ExternalView, FleetContainerView, FleetEndpointView,
    FleetFault, FleetHostView, FleetLinkView, FleetRuntimeView, TrafficTarget,
};
pub use form_scope::{act, FormScope};
pub use local::{
    CanvasBanner, CanvasBannerAction, CanvasFailure, CanvasManaged, CanvasSession, CanvasSetup,
    CanvasSimulator,
};
pub use topology::{
    topology, Answer, CanvasRuntime, CanvasTopology, CanvasTopologyRequest, DiscoveredAds,
};
pub use traffic::{traffic, CanvasTrafficRequest, TrafficAction};
pub use views::{AdsClientSummaryView, AdsDeviceView, AdsPortView, BrowseErrorView};
pub use words::AddDraftView;

/// The schema version of the canvas's answers.
pub const CANVAS_SCHEMA_VERSION: u32 = 1;

#[cfg(test)]
mod add_eligibility_tests;
#[cfg(test)]
mod add_form_action_tests;
#[cfg(test)]
mod add_tests;
#[cfg(test)]
mod browse_tests;
#[cfg(test)]
mod client_form_tests;
#[cfg(test)]
mod client_section_form_tests;
#[cfg(test)]
mod computer_tests;
#[cfg(test)]
mod device_search_tests;
#[cfg(test)]
mod form_params_tests;
#[cfg(test)]
mod hardware_tests;
#[cfg(test)]
mod host_names_tests;
#[cfg(test)]
mod inventory_tests;
#[cfg(test)]
mod local_tests;
#[cfg(test)]
mod mesh_form_tests;
#[cfg(test)]
mod node_rows_tests;
#[cfg(test)]
mod plans_tests;
#[cfg(test)]
mod runtime_rows_tests;
#[cfg(test)]
mod save_tests;
#[cfg(test)]
mod server_login_tests;
#[cfg(test)]
mod summary_tests;
#[cfg(test)]
mod tests;
