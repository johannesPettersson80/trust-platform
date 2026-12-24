//! How a search stands: what it has found so far, and how each kind of thing ended (specification 11, "One
//! search"). One that runs on this computer says it in its own types, one inside a runtime in the JSON of
//! `comm.search.status`.

use serde_json::Value;
use trust_runtime::search::compare::read_status;
use trust_runtime::search::{
    FoundDevice, SearchState, SearchStatus, SourceId, SourceProgress, SourceState,
};

/// How a search stands.
#[derive(Debug, Clone)]
pub(crate) struct Status {
    /// Whether it still runs.
    pub(crate) state: SearchState,
    /// How long it has run, in milliseconds.
    pub(crate) elapsed_ms: u64,
    /// How long it may run.
    pub(crate) deadline_ms: u64,
    /// The kinds that it searches for.
    pub(crate) sources: Vec<SourceProgress>,
    /// What it found.
    pub(crate) devices: Vec<FoundDevice>,
    /// Whether it found something that this version of truST has no name for.
    pub(crate) unknown: bool,
}

impl Default for Status {
    /// A search that has not answered yet.
    fn default() -> Self {
        Self {
            state: SearchState::Running,
            elapsed_ms: 0,
            deadline_ms: 0,
            sources: Vec::new(),
            devices: Vec::new(),
            unknown: false,
        }
    }
}

impl Status {
    /// The status of a search of this computer.
    #[must_use]
    pub(crate) fn of(status: SearchStatus) -> Self {
        Self {
            state: status.state,
            elapsed_ms: status.elapsed_ms,
            deadline_ms: status.deadline_ms,
            sources: status.sources,
            devices: status.devices,
            unknown: false,
        }
    }

    /// The status that a runtime answered. What this version of truST cannot read is left out and noted.
    #[must_use]
    pub(crate) fn read(answer: &Value) -> Self {
        let (_, mut devices) = read_status(answer);
        let listed = |key: &str| {
            answer[key]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
        };
        let sources: Vec<SourceProgress> = listed("sources").iter().filter_map(source).collect();
        let finds: usize = listed("devices")
            .iter()
            .map(|device| device["finds"].as_array().map_or(0, Vec::len))
            .sum();
        let unknown = sources.len() < listed("sources").len()
            || devices
                .iter()
                .map(|device| device.finds.len())
                .sum::<usize>()
                < finds;
        devices.retain(|device| !device.finds.is_empty());
        Self {
            state: match answer["state"].as_str() {
                Some("done") => SearchState::Done,
                Some("cancelled") => SearchState::Cancelled,
                _ => SearchState::Running,
            },
            elapsed_ms: answer["elapsed_ms"].as_u64().unwrap_or_default(),
            deadline_ms: answer["deadline_ms"].as_u64().unwrap_or_default(),
            sources,
            devices,
            unknown,
        }
    }

    /// Whether it still runs.
    #[must_use]
    pub(crate) fn running(&self) -> bool {
        self.state == SearchState::Running
    }

    /// How much of its time has passed, in percent.
    #[must_use]
    pub(crate) fn progress(&self) -> Option<u8> {
        self.running().then(|| {
            let part = self.elapsed_ms.saturating_mul(100) / self.deadline_ms.max(1);
            u8::try_from(part.min(100)).unwrap_or(100)
        })
    }

    /// The kinds that it searched for: all that were not skipped.
    #[must_use]
    pub(crate) fn searched(&self) -> Vec<SourceId> {
        self.sources
            .iter()
            .filter(|source| source.state != SourceState::Skipped)
            .map(|source| source.id)
            .collect()
    }
}

/// One kind of a runtime's answer; `None` for one that this version of truST does not know.
fn source(answer: &Value) -> Option<SourceProgress> {
    let name = answer["id"].as_str()?;
    Some(SourceProgress {
        id: SourceId::ALL.into_iter().find(|id| id.as_str() == name)?,
        state: match answer["state"].as_str()? {
            "searching" => SourceState::Searching,
            "found" => SourceState::Found,
            "timed_out" => SourceState::TimedOut,
            "cancelled" => SourceState::Cancelled,
            "skipped" => SourceState::Skipped,
            _ => return None,
        },
        count: answer["count"]
            .as_u64()
            .map(|count| u32::try_from(count).unwrap_or(u32::MAX)),
        reason: answer["reason"].as_str().map(str::to_owned),
        warnings: Vec::new(),
    })
}
