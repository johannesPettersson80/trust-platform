//! What a runtime's answer to `status` says, as far as the panel shows it (specification 11,
//! §6.8.1): the program's state, its up time, cycle times and fault count, the access role and
//! rights of the connection, whether debugging is on, the truST version and platform that newer
//! runtimes report (decision O5), and what `shutdown` does to it (decision O4). A value that is
//! missing or malformed is unknown.

use serde_json::Value;
use trust_runtime::security::AccessRole;

use crate::controller::Installed;

/// The state of a runtime's program, as `status` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProgramState {
    /// `running`.
    Running,
    /// `paused`.
    Paused,
    /// `faulted`.
    Faulted,
    /// `stopped`.
    Stopped,
    /// `ready`: waiting for its start.
    Ready,
    /// `boot`: being set up.
    Boot,
}

impl ProgramState {
    /// The word that `status` names the state with.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Faulted => "faulted",
            Self::Stopped => "stopped",
            Self::Ready => "ready",
            Self::Boot => "boot",
        }
    }

    pub(crate) fn read(word: &str) -> Option<Self> {
        match word.trim().to_ascii_lowercase().as_str() {
            "running" => Some(Self::Running),
            "paused" => Some(Self::Paused),
            "faulted" => Some(Self::Faulted),
            "stopped" => Some(Self::Stopped),
            "ready" => Some(Self::Ready),
            "boot" => Some(Self::Boot),
            _ => None,
        }
    }
}

/// What `shutdown` does to a runtime, as the `program_control` of its `status` names it
/// (decision O4). This is a lifecycle fact that every runtime reports, not a board flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ProgramControl {
    /// `keeps_control`: the runtime still answers after `shutdown`, so `restart` starts its
    /// program again, as the truST firmware of a chip does (specification 34 STATE-08).
    KeepsControl,
    /// `process`: `shutdown` ends the process, as it ends trust-runtime on a computer. A runtime
    /// that does not report the field counts as one.
    #[default]
    Process,
}

/// The facts of one `status` answer.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct RuntimeStatus {
    /// The runtime's identity (`runtime_id`), when it reports one.
    pub(crate) runtime_id: Option<String>,
    /// The resource whose program its last start loaded.
    pub(crate) resource: Option<String>,
    /// The program's state.
    pub(crate) state: Option<ProgramState>,
    /// What a stopped runtime reported in `program.active`, when asked.
    pub(crate) installed: Installed,
    /// The time since the program started, in milliseconds.
    pub(crate) uptime_ms: Option<u64>,
    /// The last cycle time, in milliseconds.
    pub(crate) cycle_last_ms: Option<f64>,
    /// The longest cycle time, in milliseconds.
    pub(crate) cycle_max_ms: Option<f64>,
    /// The faults since the program started.
    pub(crate) faults: Option<u64>,
    /// The role of the connection that asked.
    pub(crate) role: Option<AccessRole>,
    /// Whether that role may write values.
    pub(crate) may_write: bool,
    /// Whether that role may force values.
    pub(crate) may_force: bool,
    /// Whether the debug surface is on.
    pub(crate) debug_enabled: Option<bool>,
    /// The truST version.
    pub(crate) version: Option<String>,
    /// The platform, such as `linux-x86_64` or `stm32u5a9`.
    pub(crate) platform: Option<String>,
    /// What `shutdown` does to the runtime.
    pub(crate) program_control: ProgramControl,
    /// Why a debugger holds the program (`debug_hold`), such as `breakpoint`; `status` reports a
    /// held program as `paused`.
    pub(crate) hold: Option<String>,
    /// The fault that stopped the program, as `fault` reports it.
    pub(crate) fault: Option<String>,
    /// Whether the runtime runs a simulated clock (`simulation_enabled`).
    pub(crate) simulation_enabled: bool,
    /// Whether every attached I/O is simulated as well (`simulated`), so that the clock may run
    /// faster than real time; `None` when the runtime does not say.
    pub(crate) simulated: Option<bool>,
    /// The speed the simulated clock is set to (`simulation_time_scale`), a whole number from 1 to
    /// 100; `None` when the runtime reports no such speed.
    pub(crate) simulation_time_scale: Option<u32>,
    /// The runtime's words for its speed (`simulation_speed_text`): empty at 1×, `×N` above it and
    /// `×A of ×N` while it falls behind (specification 35, B9.2).
    pub(crate) simulation_speed_text: String,
}

impl RuntimeStatus {
    /// Only Start of a stopped program depends on the program store (specification 25 §5.1).
    pub(crate) fn needs_program(&self) -> bool {
        self.state == Some(ProgramState::Stopped)
            && self.program_control == ProgramControl::KeepsControl
    }

    /// Whether the runtime waits for its first program: it is stopped, and its store holds none.
    pub(crate) fn has_no_program(&self) -> bool {
        self.state == Some(ProgramState::Stopped) && self.installed == Installed::Empty
    }

    /// Whether its program is started, so that its cycle and its time mean something.
    pub(crate) fn is_started(&self) -> bool {
        !matches!(
            self.state,
            Some(ProgramState::Boot | ProgramState::Ready | ProgramState::Stopped)
        )
    }

    /// Reads a `status` result.
    pub(crate) fn read(value: &Value) -> Self {
        let text = |key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };
        let metrics = value.get("metrics");
        let cycle = metrics.and_then(|metrics| metrics.get("cycle_ms"));
        let milliseconds = |key: &str| {
            cycle
                .and_then(|cycle| cycle.get(key))
                .and_then(Value::as_f64)
                .filter(|value| value.is_finite() && *value >= 0.0)
        };
        let access = value.get("access");
        let right = |key: &str| {
            access
                .and_then(|access| access.get("io"))
                .and_then(|io| io.get(key))
                .and_then(Value::as_bool)
                .unwrap_or(false)
        };
        Self {
            runtime_id: text("runtime_id"),
            resource: text("resource"),
            state: value
                .get("state")
                .and_then(Value::as_str)
                .and_then(ProgramState::read),
            installed: Installed::Unknown,
            uptime_ms: value.get("uptime_ms").and_then(Value::as_u64),
            cycle_last_ms: milliseconds("last"),
            cycle_max_ms: milliseconds("max"),
            faults: metrics
                .and_then(|metrics| metrics.get("faults"))
                .and_then(Value::as_u64),
            role: access
                .and_then(|access| access.get("role"))
                .and_then(Value::as_str)
                .and_then(AccessRole::parse),
            may_write: right("write"),
            may_force: right("force"),
            debug_enabled: value.get("debug_enabled").and_then(Value::as_bool),
            version: text("version"),
            platform: text("platform"),
            program_control: if text("program_control").as_deref() == Some("keeps_control") {
                ProgramControl::KeepsControl
            } else {
                ProgramControl::Process
            },
            hold: value
                .get("debug_hold")
                .filter(|hold| !hold.is_null())
                .map(|hold| {
                    hold.get("reason")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                }),
            fault: text("fault"),
            simulation_enabled: value.get("simulation_enabled").and_then(Value::as_bool)
                == Some(true),
            simulated: value.get("simulated").and_then(Value::as_bool),
            simulation_time_scale: value
                .get("simulation_time_scale")
                .and_then(Value::as_u64)
                .and_then(|scale| u32::try_from(scale).ok())
                .filter(|scale| (1..=100).contains(scale)),
            simulation_speed_text: text("simulation_speed_text").unwrap_or_default(),
        }
    }
}
