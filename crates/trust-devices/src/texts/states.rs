//! The words of the states (specification 25 §5.5), one for each state everywhere.

/// A device that answers.
pub const CONNECTED: &str = "Connected";
/// A service that works.
pub const ON: &str = "On";
/// A device that the program runs with, and of which its runtime does not say whether it answers.
pub const IN_USE: &str = "In use";
/// A service of a runtime that does not run.
pub const OFF: &str = "Off";
/// A device whose runtime does not run.
pub const NOT_CONNECTED: &str = "Not connected";
/// A client that has not reached its device yet.
pub const CONNECTING: &str = "Connecting";
/// A server that waits for its first client.
pub const NO_CLIENT_YET: &str = "Ready, no client yet";
/// Discovery that has found no other runtime.
pub const NOBODY_FOUND: &str = "On, nobody found yet";
/// A policy, which has no state of its own.
pub const RULES_SET: &str = "Rules set";
/// Settings that the running runtime does not use yet.
pub const NOT_ACTIVE_YET: &str = "Not active yet";
/// A device that the program has no inputs and outputs for, so that nobody has asked it.
pub const NOT_USED_YET: &str = "Not used yet";
/// A device whose saved settings its runtime would refuse.
pub const CHECK_SETTINGS: &str = "Check settings";
/// A device or runtime that works but needs attention.
pub const WARNING: &str = "Warning";
/// A device that the program has lost, or that it has not reached.
pub const NO_CONNECTION: &str = "No connection";
/// A device or runtime that does not work.
pub const FAULT: &str = "Fault";
/// A device of a runtime that the panel cannot reach.
pub const RUNTIME_NOT_REACHABLE: &str = "Runtime not reachable";
/// A runtime that asks for a token.
pub const LOGIN_REQUIRED: &str = "Login required";
/// A connection that the user turned off.
pub const TURNED_OFF: &str = "Turned off";
/// A device or a connection that the program switched off, with `Enable` of its block.
pub const SWITCHED_OFF: &str = "Switched off";
/// A connection that the program closed itself.
pub const CLOSED: &str = "Closed";
/// A connection or a service whose settings are missing.
pub const NOT_SET_UP: &str = "Not set up";
/// A protocol that the runtime was built without.
pub const NOT_IN_BUILD: &str = "Not in this runtime's build";
/// A runtime where nothing answers.
pub const NOT_REACHABLE: &str = "Not reachable";
/// A runtime whose certificate this computer does not trust yet.
pub const NOT_TRUSTED: &str = "Not trusted yet";
/// A runtime that did not answer in time.
pub const NO_ANSWER: &str = "No answer";
/// A managed runtime at whose address another runtime answers.
pub const PORT_IN_USE: &str = "Port in use";
/// A runtime that the panel has not asked.
pub const NOT_ASKED: &str = "Not connected";
/// A runtime whose start failed.
pub const DID_NOT_START: &str = "Did not start";
