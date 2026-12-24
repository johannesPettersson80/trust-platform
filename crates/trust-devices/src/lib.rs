//! The Devices & Connections panel engine (specification 25 §5.15). It gathers the chosen
//! project, the runtimes it reaches and their discovery results, merges them into one topology,
//! and answers the whole panel view. The extension only draws what this crate answers.

#![allow(clippy::module_name_repetitions)]

/// The panel's action path: one action that a view offered, decoded and performed here.
pub mod actions;
mod address;
/// The browse panes: opening a browse at the runtime that owns a connection, and adding its
/// selection (specification 25 §5.4 and §11.2).
pub mod browse;
/// The settings that a chip keeps of its own (specification 34 TARGET-02).
pub mod chip;
/// The sidebar's controller bar: the state, controls and next step of the selected target
/// (specification 25 §6.1), from the same rules as the panel's runtime actions.
pub mod controller;
/// The engine that the `trust-lsp.devices*` commands answer through: the sessions
/// behind a lock, the background threads, and the pending results of slow actions.
pub mod engine;
/// What the I/O devices of a runtime exchange with its program (specification 25 §5.14).
pub mod exchange;
mod found;
pub mod gather;
pub mod in_use;
mod inputs;
mod ownership;
/// The panes of the panel: the add dialog and the forms.
pub mod panes;
/// The simulated plants of a project, and the window that sets one up (specification 47).
pub mod plants;
pub mod request;
pub mod session;
/// Whose settings an item shows: its project, its files and its table (specification 25 §5.9).
pub mod settings;
pub mod targets;
pub mod texts;
pub mod topology;
/// What a socket block's connection carries, and its test step by step (specification 49 §8).
pub mod traffic;
/// `Undo` of the panel's last saved change (specification 25 §5.9).
pub mod undo;
pub mod view;
/// The words of a setting and of a reader's refusal (specification 25 §5.9).
pub mod words;

#[cfg(test)]
mod fake_runtime;
#[cfg(test)]
mod test_project;
