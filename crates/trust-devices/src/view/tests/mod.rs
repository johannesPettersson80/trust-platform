//! Native tests of the view projection. They port the assertions of the panel's TypeScript tests
//! `network-canvas.test.ts` and `runtime-controls-contract.test.ts` with their numbers and texts,
//! and pin the rules of specification 25 §5.1, §5.5, §5.11 and §5.12. `golden` writes and
//! byte-compares the views that the webview's render tests read.

mod browse_entry;
mod computers;
mod connections;
mod devices;
mod discover;
mod discover_cards;
mod discover_choices;
mod discover_compare;
mod discover_compare_lists;
mod discover_follow;
mod discover_search;
pub(crate) mod fixtures;
mod golden;
mod golden_discover;
mod graph_scenarios;
mod health;
mod inputs;
mod issues;
mod names;
mod peers;
mod program;
mod runtimes;
mod scenarios;
mod search;
mod socket_blocks;
mod toolbar;
