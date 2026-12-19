//! Inputs to the one-event assessment, separate from the source declarations.

use serde::{Deserialize, Serialize};

use crate::{Task, Version};

/// Parsed runtime settings. An empty override list is distinct from no list.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Deployment {
    pub resource: String,
    pub cycle_interval_ns: u64,
    pub task_overrides: Option<Vec<Task>>,
}

/// These facts describe a template, never a connection to a controller.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Inventory {
    pub version: Version,
    pub evidence: Evidence,
    pub observed_at: Option<String>,
    pub template_sha256: Option<String>,
    pub engineering: Option<String>,
    pub cpu_order_number: Option<String>,
    pub configured_firmware: Option<String>,
    pub event: Option<Event>,
    pub bindings: Option<Vec<Link>>,
}

/// An observation is asserted by the inventory author, not authenticated here.
#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    Proposed,
    Observed,
}

/// Siemens event times are in microseconds. The source task interval is in nanoseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Micros(pub u64);

/// A target interrupt class is independent of the source task priority.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct PriorityClass(pub u16);

/// Identifier of a target process image partition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Partition(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    CyclicInterrupt,
    ProgramCycle,
    Other,
}

/// No CPU-specific defaults. In particular, zero phase is a value, not an omission.
#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub kind: Option<EventKind>,
    pub ob_number: Option<u16>,
    pub interval_us: Option<Micros>,
    pub phase_us: Option<Micros>,
    pub priority_class: Option<PriorityClass>,
    pub class_confirmed: Option<bool>,
    pub partition: Option<Partition>,
    pub dedicated_partition: Option<bool>,
    pub inputs_before: Option<bool>,
    pub outputs_after: Option<bool>,
    pub exclusive_owner: Option<bool>,
    pub ob1_calls: Option<bool>,
    pub shared_effects: Option<bool>,
}

/// A leaf as assigned in the target template.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub path: String,
    pub address: Option<String>,
    pub partition: Option<Partition>,
}
