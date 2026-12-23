//! Native tests of the view projection: the rules of specification 25 §5.1, §5.5, §5.6 and §5.11 to
//! §5.13. `golden` writes and byte-compares the views that the webview's render tests read.

mod branches;
mod browse_entry;
mod clients;
mod computers;
mod connections;
mod devices;
pub(crate) mod fixtures;
mod golden;
mod graph_scenarios;
mod health;
mod hits;
mod inputs;
mod installing;
mod issues;
mod kept_computers;
mod names;
mod own_runtime;
mod peers;
mod plant_scenario;
mod plants;
mod program;
mod routes;
mod runtimes;
mod scenarios;
mod search;
mod settled;
mod shelf_scenario;
mod socket_blocks;
mod toolbar;
mod updating;
