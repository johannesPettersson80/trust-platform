//! The sidebar's controller bar (specification 25 §6.1). From the facts of the selected target it
//! decides the state in words, every control with its label, whether it is available and why
//! not, the confirmation it asks and the control request it sends, the speed row, and the line
//! that says why the target needs attention. The language server gathers the facts and sends the
//! request the user chose; the extension draws this answer and maps each control's `id` to its
//! icon.

use serde::Serialize;
use serde_json::{json, Value};
use trust_runtime::security::required_role_for_control_request;
use trust_runtime_client::{ControlEndpoint, ControlError};

use crate::texts::{controller as texts, graph};
use crate::view::status::{ProgramControl, ProgramState, RuntimeStatus};

pub mod names;
mod sending;
mod speed;
#[cfg(test)]
mod tests;

pub use sending::Sending;
pub use speed::{speed_request, SpeedRow};

/// The restart mode that `Start` sends after a Stop: `warm`, so the RETAIN variables keep the
/// values they had when the program stopped and every other variable takes its initial value, as
/// a power cycle starts a project that keeps retained values (specification 34 STATE-08) and as an
/// S7-1500 CPU always starts (specification 25 §5.1). A cold start would give RETAIN its initial
/// value at every Stop and Start while a power cycle keeps it.
pub(crate) const START_MODE: &str = "warm";

/// Who owns the target's process, which decides what Start and Stop do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// The local Simulator: Start launches it with the saved project and Stop ends it.
    Simulator,
    /// A runtime that the extension launches, as it launches the Simulator.
    Managed,
    /// Any other runtime: the extension owns only its session.
    Session,
}

/// The process of the Simulator or of a managed runtime, as the extension's lifecycle reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Process {
    /// Not running.
    Stopped,
    /// Being launched.
    Starting,
    /// Running.
    Running,
    /// Being ended.
    Stopping,
    /// Not known.
    Unavailable,
}

/// What `program.active` answered about the installed program.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Installed {
    /// No answer: not queried, or the runtime reports the lookup unsupported.
    #[default]
    Unknown,
    /// The lookup failed: timeout, malformed answer or refusal.
    Unavailable,
    /// The store holds no program.
    Empty,
    /// The installed program, by its install sequence and the SHA-256 of its image.
    Program {
        /// The install sequence.
        sequence: u64,
        /// The SHA-256 of the installed image, in hexadecimal.
        sha256: String,
    },
}

impl Installed {
    /// Identity checked again before acting (specification 25 §6.1). A plain project folder
    /// reports sequence zero even when another client replaces its program (34 §11.2).
    #[must_use]
    pub fn identity(&self) -> Value {
        match self {
            Self::Program { sequence, sha256 } => {
                json!({ "sequence": sequence, "program_sha256": sha256 })
            }
            Self::Empty => json!("empty"),
            Self::Unavailable => json!("unavailable"),
            Self::Unknown => Value::Null,
        }
    }

    /// Both the panel and its last check before Start use the same lookup result.
    pub(crate) fn from_lookup(reply: &Result<Value, ControlError>) -> Self {
        match reply {
            Ok(reply) => Self::from_result(reply),
            Err(ControlError::Refused { error, code }) => Self::refused(error, code.as_deref()),
            Err(ControlError::Transport { .. } | ControlError::Malformed(_)) => Self::Unavailable,
        }
    }

    /// Reads a `program.active` result; a missing `active` member is unavailable.
    #[must_use]
    pub fn from_result(reply: &Value) -> Self {
        match reply.get("active") {
            Some(active) => Self::read(Some(active)),
            None => Self::Unavailable,
        }
    }

    /// Classifies a refused `program.active`: only an explicit unsupported request is `Unknown`.
    #[must_use]
    pub fn refused(error: &str, code: Option<&str>) -> Self {
        if error.trim() == "unsupported request" || code == Some("unsupported_request") {
            Self::Unknown
        } else {
            Self::Unavailable
        }
    }

    /// Reads the `active` member of a `program.active` result: `null` is an empty store.
    #[must_use]
    pub fn read(active: Option<&Value>) -> Self {
        match active {
            None => Self::Unknown,
            Some(Value::Null) => Self::Empty,
            Some(active) => match (
                active["sequence"].as_u64(),
                active["program_sha256"].as_str(),
            ) {
                (Some(sequence), Some(sha256))
                    if sha256.len() == 64
                        && sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) =>
                {
                    Self::Program {
                        sequence,
                        sha256: sha256.to_owned(),
                    }
                }
                _ => Self::Unavailable,
            },
        }
    }
}

/// The facts that the bar is decided from.
#[derive(Debug, Clone)]
pub struct Facts<'a> {
    /// Who owns the target's process.
    pub owner: Owner,
    /// The target's name, as the confirmations name it.
    pub name: &'a str,
    /// The control endpoint of a runtime that the extension does not launch.
    pub endpoint: Option<&'a str>,
    /// The process of the Simulator or of a managed runtime.
    pub process: Process,
    /// Whether the extension holds a connection to a runtime that it does not launch.
    pub connected: bool,
    /// The target's answer to `status`, when it was read.
    pub status: Option<&'a Value>,
    /// The installed program.
    pub installed: Installed,
    /// Whether a debug session of the extension is attached to the target.
    pub debugging: bool,
    /// Whether a saved Structured Text change waits for the Simulator's Online Change.
    pub saved_change: bool,
    /// The project's name, as a Download's and an Online Change's confirmations name it.
    pub project: &'a str,
    /// How many of the project's files have unsaved changes, which the saved project leaves out.
    pub unsaved: usize,
    /// The compile gate's reasons, for the controls that run the saved project here.
    pub gate: Gate<'a>,
    /// Why a runtime that the extension does not launch cannot be connected now, when the
    /// extension knows that it does not answer.
    pub absent: Option<Absent<'a>>,
    /// Why the extension's last start of the process that it launches failed, as its lifecycle
    /// reports it; the bar shows it while the process stays stopped.
    pub failure: Option<&'a str>,
    /// What the target is, where the bar shows it differently.
    pub kind: TargetKind,
}

/// What the target is, where the bar shows it differently (specification 25 §6.1 item 1).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TargetKind {
    /// A runtime.
    #[default]
    Runtime,
    /// The open project's own runtime, whose location names its resource beside where it runs.
    ProjectRuntime,
}

/// A runtime that the extension does not launch and knows not to answer, as the selection says
/// it (specification 25 §5.1): its probe failed, or the project's own runtime is not running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Absent<'a> {
    /// The state in words, such as `Not reachable`.
    pub state: &'a str,
    /// Why Connect waits, and what to do.
    pub reason: &'a str,
}

/// The compile gate's answer (specification 25 §6.6, `trust-lsp.compileGate`): why Start, the
/// Simulator's update and Debug may not run, for the errors in Problems or the last Compile. It
/// disables the Start of the Simulator and of a managed runtime, which build the saved project, the
/// Simulator's Online Change and every target's Debug, whose source must match the program.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Gate<'a> {
    /// Why Start may not run.
    pub start: Option<&'a str>,
    /// Why the Simulator's update may not run.
    pub update: Option<&'a str>,
    /// Why Debug may not run.
    pub debug: Option<&'a str>,
}

/// The colour of the state's dot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Tone {
    /// Running.
    Running,
    /// Paused, by a pause or at a breakpoint.
    Paused,
    /// Faulted.
    Faulted,
    /// Any other state.
    Neutral,
}

/// The control request that a control sends to the target's control endpoint.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Request {
    /// The request's operation.
    pub kind: &'static str,
    /// Its parameters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

/// One control of the bar.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Control {
    /// What the control does: `connect`, `disconnect`, `start`, `resume`, `stop`, `restart`,
    /// `warmRestart`, `coldRestart`, `download`, `onlineChange`, `debug` or `endDebug`.
    pub id: &'static str,
    /// Its label.
    pub label: &'static str,
    /// Whether it is available.
    pub enabled: bool,
    /// Why it is not available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Whether it is the main action of the state (Connect, Download, Start or Resume) and can
    /// act now. The side panel draws no control filled.
    pub primary: bool,
    /// The question it asks before it acts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm: Option<String>,
    /// The control request it sends. A control without one is performed by the extension, as
    /// the launch of the Simulator is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<Request>,
    /// The items of its menu.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Control>,
}

impl Control {
    fn new(id: &'static str, label: &'static str) -> Self {
        Self {
            id,
            label,
            enabled: true,
            reason: None,
            primary: false,
            confirm: None,
            request: None,
            items: Vec::new(),
        }
    }

    fn disabled(id: &'static str, label: &'static str, reason: impl Into<String>) -> Self {
        Self::new(id, label).off(reason)
    }

    fn off(mut self, reason: impl Into<String>) -> Self {
        self.enabled = false;
        self.reason = Some(reason.into());
        self.primary = false;
        self
    }

    fn sends(mut self, kind: &'static str, params: Option<Value>) -> Self {
        self.request = Some(Request { kind, params });
        self
    }

    fn asks(mut self, question: String) -> Self {
        self.confirm = Some(question);
        self
    }

    /// Disabled with the role reason when the connection's role may not send its request.
    fn within(self, status: &RuntimeStatus, what: &str) -> Self {
        if !self.enabled {
            return self;
        }
        let Some(request) = &self.request else {
            return self;
        };
        let required = required_role_for_control_request(request.kind, request.params.as_ref());
        match status.role {
            None => self.off(texts::NO_ROLE),
            Some(role) if !role.allows(required) => {
                self.off(graph::role_needed(what, required.as_str(), role.as_str()))
            }
            Some(_) => self,
        }
    }
}

/// A program command awaiting confirmation from an external controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Transition {
    Starting,
    Stopping,
}

/// The bar of one target.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bar {
    /// Shared with the runtime card so it never needs to interpret the translated status line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) transition: Option<Transition>,
    /// Where the target runs, in words, under its name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    /// The state in words.
    pub state: String,
    /// The colour of the state, as the status bar shows it.
    pub tone: Tone,
    /// The colour of the status line's dot. A runtime that the window connects to has a green dot
    /// while it is connected, whatever the state of its program, a red one when its program
    /// faulted or it does not answer, and a neutral one before Connect, as the owner approved the
    /// bar on 14 December 2026. Any other target's dot has the colour of its state.
    pub dot: Tone,
    /// `Connect` or `Disconnect`, for a runtime that the extension does not launch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<Control>,
    /// `Start`, or `Resume` while the program is paused.
    pub start: Control,
    /// `Stop`.
    pub stop: Control,
    /// `Restart`, with its menu of a warm and a cold restart.
    pub restart: Control,
    /// `Download`.
    pub download: Control,
    /// `Online Change`.
    pub online_change: Control,
    /// `Debug`, or `End Debug` while a debug session of the extension is attached.
    pub debug: Control,
    /// The simulation speed row; `None` hides it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<SpeedRow>,
    /// Why the target needs attention: it does not answer, could not start or faulted, its
    /// debugging is disabled, or a compile error holds Start back. The usual next step is shown
    /// by the speed row and the controls' reasons instead, as in the approved bar.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    /// The id of the control that the toolbar's run place shows: `stop` while the program runs,
    /// is held by a debugger, is faulted, is starting or is stopping; else `start`, which reads
    /// `Resume` while the program is paused.
    pub run: &'static str,
    /// The id of the control that the toolbar's transfer place shows: `onlineChange` while the
    /// program has a scan to act on, else `download`.
    pub transfer: &'static str,
    /// The status line's words: the state, after `Connected · ` for a runtime that the window is
    /// connected to, and without the debugger, which `debugger` shows.
    pub line: String,
    /// The mark at the end of the status line while a debugger is attached or holds the program.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debugger: Option<DebuggerMark>,
}

/// The status line's mark of a debugger: `kind` `attached` or `breakpoint`, and its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DebuggerMark {
    /// `attached` while a debug session of the extension is attached, `breakpoint` while a
    /// debugger holds the program.
    pub kind: &'static str,
    /// The mark's words.
    pub label: &'static str,
}

impl Bar {
    /// The control `id`, a Restart menu item included.
    #[must_use]
    pub fn control(&self, id: &str) -> Option<&Control> {
        let controls = [
            self.session.as_ref(),
            Some(&self.start),
            Some(&self.stop),
            Some(&self.restart),
            Some(&self.download),
            Some(&self.online_change),
            Some(&self.debug),
        ];
        controls
            .into_iter()
            .flatten()
            .flat_map(|control| std::iter::once(control).chain(control.items.iter()))
            .find(|control| control.id == id)
    }
}

/// Where the target's program stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    NotConnected,
    Unknown,
    NoProgram,
    Stopped,
    Running,
    Paused,
    Held,
    Faulted,
    Starting,
    Stopping,
}

impl Phase {
    fn of(facts: &Facts<'_>, status: Option<&RuntimeStatus>) -> Self {
        let from_status = |status: Option<&RuntimeStatus>| match status.and_then(|s| s.state) {
            Some(ProgramState::Stopped) if facts.installed == Installed::Empty => Self::NoProgram,
            Some(ProgramState::Stopped) => Self::Stopped,
            Some(ProgramState::Running) => Self::Running,
            Some(ProgramState::Paused) if status.is_some_and(|s| s.hold.is_some()) => Self::Held,
            Some(ProgramState::Paused) => Self::Paused,
            Some(ProgramState::Faulted) => Self::Faulted,
            Some(ProgramState::Boot | ProgramState::Ready) => Self::Starting,
            None => Self::Unknown,
        };
        match facts.owner {
            Owner::Session if !facts.connected => Self::NotConnected,
            Owner::Session if facts.process == Process::Starting => Self::Starting,
            Owner::Session if facts.process == Process::Stopping => Self::Stopping,
            Owner::Session => from_status(status),
            Owner::Simulator | Owner::Managed => match facts.process {
                Process::Stopped => Self::Stopped,
                Process::Starting => Self::Starting,
                Process::Stopping => Self::Stopping,
                Process::Unavailable => Self::Unknown,
                Process::Running if status.is_none() => Self::Running,
                Process::Running => match from_status(status) {
                    Self::NoProgram | Self::Stopped | Self::Unknown => Self::Running,
                    phase => phase,
                },
            },
        }
    }

    /// Whether the program runs, is paused or is faulted: it has a scan to act on.
    fn live(self) -> bool {
        matches!(
            self,
            Self::Running | Self::Paused | Self::Held | Self::Faulted
        )
    }

    fn words(self) -> &'static str {
        match self {
            Self::NotConnected => texts::NOT_CONNECTED,
            Self::Unknown => texts::STATUS_UNAVAILABLE,
            Self::NoProgram => texts::NO_PROGRAM,
            Self::Stopped => texts::STOPPED,
            Self::Running => texts::RUNNING,
            Self::Paused => texts::PAUSED,
            Self::Held => texts::PAUSED_IN_DEBUGGER,
            Self::Faulted => texts::FAULTED,
            Self::Starting => texts::STARTING,
            Self::Stopping => texts::STOPPING,
        }
    }

    /// The control that the toolbar's run place shows (specification 25 §6.1).
    fn run(self, owner: Owner) -> &'static str {
        match self {
            // Resume is a program control. A local launch still owns a process to stop.
            Self::Paused if owner != Owner::Session => "stop",
            Self::Running | Self::Held | Self::Faulted | Self::Starting | Self::Stopping => "stop",
            Self::NotConnected | Self::Unknown | Self::NoProgram | Self::Stopped | Self::Paused => {
                "start"
            }
        }
    }

    /// The control that the toolbar's transfer place shows (specification 25 §6.1).
    fn transfer(self) -> &'static str {
        if self.live() {
            "onlineChange"
        } else {
            "download"
        }
    }

    fn tone(self) -> Tone {
        match self {
            Self::Running => Tone::Running,
            Self::Paused | Self::Held => Tone::Paused,
            Self::Faulted => Tone::Faulted,
            _ => Tone::Neutral,
        }
    }

    /// Why a control that needs a program to act on is not available, when the phase decides
    /// it alone.
    fn blocked(self) -> Option<&'static str> {
        match self {
            Self::NotConnected => Some(texts::CONNECT_FIRST),
            Self::Unknown => Some(texts::WAIT_FOR_STATE),
            Self::Starting => Some(texts::IS_STARTING),
            Self::Stopping => Some(texts::IS_STOPPING),
            _ => None,
        }
    }
}

/// The reason `debug_hold` names for a hold at a breakpoint (specification 13, "Stopped Events").
const BREAKPOINT_HOLD: &str = "breakpoint";

/// The bar of the target that `facts` describe.
#[must_use]
pub fn bar(facts: &Facts<'_>) -> Bar {
    let status = facts.status.map(RuntimeStatus::read);
    let phase = Phase::of(facts, status.as_ref());
    // A runtime known not to answer is not connected for that reason: Connect waits for it.
    let absent = facts.absent.filter(|_| phase == Phase::NotConnected);
    // A process that the extension launches and could not start stays stopped, with the reason.
    let failure = facts
        .failure
        .filter(|_| facts.owner != Owner::Session && phase == Phase::Stopped);
    let words = absent.map_or(phase.words(), |absent| absent.state);
    let mut state = words.to_owned();
    if facts.debugging && phase.live() {
        state.push_str(texts::DEBUGGING);
    }
    // The status line names a debugger's hold with its mark, after the state `Paused`.
    let shown = if phase == Phase::Held {
        texts::PAUSED
    } else {
        words
    };
    // The status line of a runtime that the window connects to says whether it is connected
    // (`Disconnected`, `Connected · Running`), as the owner approved the bar on 14 December 2026.
    let line = match facts.owner {
        Owner::Session if facts.connected && phase == Phase::NoProgram => {
            texts::connected_line(texts::EMPTY)
        }
        Owner::Session if facts.connected => texts::connected_line(shown),
        Owner::Session if absent.is_none() => texts::DISCONNECTED.to_owned(),
        _ => shown.to_owned(),
    };
    // Only a hold that the runtime reports as a breakpoint's is marked `Breakpoint`: a pause or
    // a step of the debugger holds the program as well, and is no breakpoint.
    let at_breakpoint = phase == Phase::Held
        && status.as_ref().and_then(|status| status.hold.as_deref()) == Some(BREAKPOINT_HOLD);
    let debugger = if at_breakpoint {
        Some(DebuggerMark {
            kind: "breakpoint",
            label: texts::BREAKPOINT,
        })
    } else {
        (facts.debugging && phase.live()).then_some(DebuggerMark {
            kind: "attached",
            label: texts::DEBUGGER_ATTACHED,
        })
    };
    let speed = speed::row(facts, phase, status.as_ref(), absent.is_some());
    let launches = facts.owner != Owner::Session;
    let simulator = facts.owner == Owner::Simulator;
    let tone = if absent.is_some() || failure.is_some() {
        Tone::Faulted
    } else {
        phase.tone()
    };
    let dot = match facts.owner {
        Owner::Session if tone == Tone::Faulted => Tone::Faulted,
        Owner::Session if facts.connected => Tone::Running,
        Owner::Session => Tone::Neutral,
        Owner::Simulator | Owner::Managed => tone,
    };
    let mut bar = Bar {
        transition: match (facts.owner, facts.process, phase) {
            (Owner::Session, Process::Starting, Phase::Starting) => Some(Transition::Starting),
            (Owner::Session, Process::Stopping, Phase::Stopping) => Some(Transition::Stopping),
            _ => None,
        },
        location: location(facts),
        state,
        tone,
        dot,
        session: (facts.owner == Owner::Session).then(|| session(facts, absent)),
        start: gated(
            start(facts, phase, status.as_ref()),
            facts.gate.start.filter(|_| launches),
        ),
        stop: stop(facts, phase, status.as_ref()),
        restart: restart(facts, phase, status.as_ref()),
        download: download(facts, phase, status.as_ref()),
        online_change: gated(
            online_change(facts, phase, status.as_ref()),
            facts.gate.update.filter(|_| simulator),
        ),
        debug: gated(debug(facts, phase, status.as_ref()), facts.gate.debug),
        speed,
        next: absent
            .map(|absent| absent.reason.to_owned())
            .or_else(|| failure.map(texts::start_failed))
            .or_else(|| next(facts, phase, status.as_ref())),
        run: phase.run(facts.owner),
        transfer: phase.transfer(),
        line,
        debugger,
    };
    mark_primary(&mut bar, phase);
    // A main action that the compile gate holds back says why in the attention line.
    if let Some(reason) = main_control(&mut bar, phase)
        .filter(|control| !control.enabled && control.id == "start")
        .and_then(|control| control.reason.clone())
        .filter(|reason| facts.gate.start == Some(reason.as_str()))
    {
        bar.next = Some(reason);
    }
    bar
}

/// The program's `Start` (or `Resume`) and `Stop` of a runtime that the extension does not launch
/// and that answered `status` with its endpoint's credential, as Devices & Connections offers them
/// (specification 25 §5.1): the bar's own two controls, decided from that answer as the bar decides
/// them for a connected runtime. A stopped runtime's `program.active` distinguishes a program
/// that can start from an empty store.
#[must_use]
pub(crate) fn program_controls(name: &str, status: &RuntimeStatus) -> [Control; 2] {
    let facts = Facts {
        owner: Owner::Session,
        name,
        endpoint: None,
        process: Process::Unavailable,
        connected: true,
        status: None,
        installed: status.installed.clone(),
        debugging: false,
        saved_change: false,
        project: "",
        unsaved: 0,
        gate: Gate::default(),
        absent: None,
        failure: None,
        kind: TargetKind::Runtime,
    };
    let phase = Phase::of(&facts, Some(status));
    [
        start(&facts, phase, Some(status)),
        stop(&facts, phase, Some(status)),
    ]
}

/// A control acts only while the runtime reports the same controller, state, hold and installed
/// program.
#[must_use]
pub(crate) fn program_expected(status: &RuntimeStatus) -> Value {
    let mut expected = json!({
        "state": status.state.map(ProgramState::word),
        "held": status.hold.is_some(),
    });
    if let Some(runtime_id) = &status.runtime_id {
        expected["runtimeId"] = json!(runtime_id);
    }
    if status.installed != Installed::Unknown {
        expected["installed"] = status.installed.identity();
    }
    expected
}

/// `control`, disabled with the compile gate's `reason` when it would run.
fn gated(control: Control, reason: Option<&str>) -> Control {
    match reason {
        Some(reason) if control.enabled => control.off(reason),
        _ => control,
    }
}

/// Where the target runs, in words (specification 25 §6.1 item 1): `on this computer` for the
/// Simulator, a managed runtime and a runtime at a loopback or local socket endpoint; the host and
/// port of any other TCP endpoint; `on serial port <port>` for a chip on a serial port. A socket
/// path is never shown, and an endpoint that does not parse has no words. The project's own
/// runtime names the resource its `status` reports before them: `Line3 · on this computer`.
fn location(facts: &Facts<'_>) -> Option<String> {
    let place = place(facts)?;
    let resource = facts
        .status
        .filter(|_| facts.kind == TargetKind::ProjectRuntime)
        .and_then(|status| status.get("resource"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|resource| !resource.is_empty());
    Some(match resource {
        Some(resource) => texts::resource_at(resource, &place),
        None => place,
    })
}

/// Where the target runs, in the words of [`location`].
fn place(facts: &Facts<'_>) -> Option<String> {
    if facts.owner != Owner::Session {
        return Some(texts::ON_THIS_COMPUTER.to_owned());
    }
    match ControlEndpoint::parse(facts.endpoint?.trim())? {
        ControlEndpoint::Tcp(address) | ControlEndpoint::Tls(address) if is_loopback(&address) => {
            Some(texts::ON_THIS_COMPUTER.to_owned())
        }
        ControlEndpoint::Tcp(address) | ControlEndpoint::Tls(address) => Some(address),
        #[cfg(unix)]
        ControlEndpoint::Unix(_) => Some(texts::ON_THIS_COMPUTER.to_owned()),
        ControlEndpoint::Serial(port) => Some(texts::on_serial_port(&port)),
    }
}

/// Whether the host of the TCP address `address`, `<host>:<port>`, is this computer: `localhost`
/// or a loopback address.
fn is_loopback(address: &str) -> bool {
    let host = address.rsplit_once(':').map_or(address, |(host, _)| host);
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

fn session(facts: &Facts<'_>, absent: Option<Absent<'_>>) -> Control {
    if facts.connected {
        return Control::new("disconnect", graph::DISCONNECT);
    }
    let connect = Control::new("connect", graph::CONNECT);
    match absent {
        Some(absent) => connect.off(absent.reason),
        None => connect,
    }
}

/// The reason why a program control of a runtime whose Stop ends its process is not available.
fn process_runtime(facts: &Facts<'_>, status: Option<&RuntimeStatus>) -> Option<&'static str> {
    (facts.owner == Owner::Session
        && status.is_some_and(|status| status.program_control == ProgramControl::Process))
    .then_some(texts::PROCESS_RUNTIME)
}

fn start(facts: &Facts<'_>, phase: Phase, status: Option<&RuntimeStatus>) -> Control {
    let start = Control::new("start", texts::START);
    if facts.owner != Owner::Session {
        return match phase {
            Phase::Stopped => start,
            Phase::Faulted => start.off(texts::FAULTED_STOP_FIRST),
            Phase::Paused => start.off(texts::PAUSED_CONTINUE),
            Phase::Held => start.off(texts::HELD_CONTINUE),
            _ => match phase.blocked() {
                Some(reason) => start.off(reason),
                None => start.off(texts::IS_RUNNING),
            },
        };
    }
    if let Some(reason) = phase.blocked().or(process_runtime(facts, status)) {
        return start.off(reason);
    }
    let Some(status) = status else {
        return start.off(texts::WAIT_FOR_STATE);
    };
    match phase {
        Phase::Paused => {
            let resume = Control::new("resume", texts::RESUME).sends("resume", None);
            if status.debug_enabled == Some(true) {
                resume.within(status, texts::RESUMING_THE_PROGRAM)
            } else {
                resume.off(texts::DEBUG_DISABLED)
            }
        }
        Phase::Held => Control::disabled("resume", texts::RESUME, texts::HELD_CONTINUE),
        Phase::NoProgram => start.off(texts::NO_PROGRAM_INSTALLED),
        Phase::Stopped if facts.installed == Installed::Unavailable => {
            start.off(texts::INSTALLED_UNVERIFIED)
        }
        // The Start of Devices & Connections, a warm restart (specification 25 §5.1).
        Phase::Stopped => start
            .sends("restart", Some(json!({ "mode": START_MODE })))
            .within(status, graph::STARTING_THE_PROGRAM),
        Phase::Faulted => start.off(texts::FAULTED_STOP_FIRST),
        _ => start.off(texts::IS_RUNNING),
    }
}

fn stop(facts: &Facts<'_>, phase: Phase, status: Option<&RuntimeStatus>) -> Control {
    let stop = Control::new("stop", texts::STOP);
    // Stop ends a launched process even while its resource waits for the start gate.
    if facts.owner != Owner::Session && facts.process == Process::Running {
        return stop;
    }
    if let Some(reason) = phase.blocked() {
        return stop.off(reason);
    }
    if !phase.live() {
        return stop.off(texts::IS_STOPPED);
    }
    if let Some(reason) = process_runtime(facts, status) {
        return stop.off(reason);
    }
    let Some(status) = status else {
        return stop.off(texts::WAIT_FOR_STATE);
    };
    stop.sends("shutdown", None)
        .asks(texts::confirm_stop(facts.name))
        .within(status, graph::STOPPING_THE_PROGRAM)
}

fn restart(facts: &Facts<'_>, phase: Phase, status: Option<&RuntimeStatus>) -> Control {
    // Its two restarts are in its menu also while they cannot run, each with the reason, so that
    // a restart chosen from the side panel's title menu says why (specification 25 §6.1).
    let restartable = restartable(facts, phase, status);
    let item = |id, label, mode, question: String| {
        let item = Control::new(id, label);
        match restartable {
            Ok(status) => item
                .sends("restart", Some(json!({ "mode": mode })))
                .asks(question)
                .within(status, texts::RESTARTING_THE_PROGRAM),
            Err(reason) => item.off(reason),
        }
    };
    let items = vec![
        item(
            "warmRestart",
            texts::WARM_RESTART,
            "warm",
            texts::confirm_warm_restart(facts.name),
        ),
        item(
            "coldRestart",
            texts::COLD_RESTART,
            "cold",
            texts::confirm_cold_restart(facts.name),
        ),
    ];
    // The two restarts need the same role, so the menu is available exactly when its items are.
    let mut restart = Control::new("restart", texts::RESTART);
    if let Some(reason) = items.iter().find_map(|item| item.reason.clone()) {
        restart = restart.off(reason);
    }
    restart.items = items;
    restart
}

/// The state that a restart of the target starts from, or why no restart can run.
fn restartable<'a>(
    facts: &Facts<'_>,
    phase: Phase,
    status: Option<&'a RuntimeStatus>,
) -> Result<&'a RuntimeStatus, &'static str> {
    if facts.owner != Owner::Session && !(phase.live() && status.is_some()) {
        return Err(phase.blocked().unwrap_or(texts::NOT_RUNNING));
    }
    if let Some(reason) = phase.blocked().or(process_runtime(facts, status)) {
        return Err(reason);
    }
    if phase == Phase::NoProgram {
        return Err(texts::NO_PROGRAM_INSTALLED);
    }
    status.ok_or(texts::WAIT_FOR_STATE)
}

fn download(facts: &Facts<'_>, phase: Phase, status: Option<&RuntimeStatus>) -> Control {
    let download = Control::new("download", texts::DOWNLOAD);
    if facts.owner != Owner::Session {
        return download.off(texts::START_RUNS_SAVED);
    }
    if let Some(reason) = phase.blocked().or(process_runtime(facts, status)) {
        return download.off(reason);
    }
    let Some(status) = status else {
        return download.off(texts::WAIT_FOR_STATE);
    };
    match phase {
        Phase::NoProgram | Phase::Stopped if facts.installed == Installed::Unavailable => {
            download.off(texts::INSTALLED_UNVERIFIED)
        }
        Phase::NoProgram | Phase::Stopped => download
            .sends("program.install", None)
            .asks(texts::confirm_download(
                facts.name,
                facts.project,
                facts.unsaved,
            ))
            .within(status, texts::INSTALLING_A_PROGRAM),
        _ => download.off(texts::DOWNLOAD_STOP_FIRST),
    }
}

fn online_change(facts: &Facts<'_>, phase: Phase, status: Option<&RuntimeStatus>) -> Control {
    let change = Control::new("onlineChange", texts::ONLINE_CHANGE);
    if let Some(reason) = phase.blocked() {
        return change.off(reason);
    }
    if facts.owner == Owner::Simulator {
        return if !phase.live() {
            change.off(texts::NOT_RUNNING)
        } else if facts.saved_change {
            change
        } else {
            change.off(texts::NO_SAVED_CHANGE)
        };
    }
    match phase {
        Phase::Held => change.off(texts::HELD_ONLINE_CHANGE),
        Phase::Running | Phase::Paused | Phase::Faulted
            if facts.installed == Installed::Unavailable =>
        {
            change.off(texts::INSTALLED_UNVERIFIED)
        }
        Phase::Running | Phase::Paused | Phase::Faulted => match status {
            Some(status) => change
                .sends("bytecode.reload", None)
                .asks(texts::confirm_online_change(
                    facts.name,
                    facts.project,
                    phase == Phase::Faulted,
                    facts.unsaved,
                ))
                .within(status, texts::CHANGING_THE_PROGRAM),
            None => change.off(texts::WAIT_FOR_STATE),
        },
        _ if facts.owner == Owner::Managed => change.off(texts::NOT_RUNNING),
        _ => change.off(texts::ONLINE_CHANGE_STOPPED),
    }
}

fn debug(facts: &Facts<'_>, phase: Phase, status: Option<&RuntimeStatus>) -> Control {
    if facts.debugging {
        return Control::new("endDebug", texts::END_DEBUG);
    }
    let debug = Control::new("debug", texts::DEBUG);
    if let Some(reason) = phase.blocked() {
        return debug.off(reason);
    }
    match facts.owner {
        // The Simulator always runs under the debugger: Debug launches it as Start does.
        Owner::Simulator if phase.live() => debug.off(texts::SIMULATOR_DEBUGS),
        Owner::Simulator => debug,
        Owner::Managed if !phase.live() => debug.off(texts::NOT_RUNNING),
        Owner::Session if !phase.live() => debug.off(texts::DEBUG_NEEDS_PROGRAM),
        Owner::Managed | Owner::Session => match status {
            None if facts.owner == Owner::Managed => debug,
            None => debug.off(texts::WAIT_FOR_STATE),
            Some(status) if status.debug_enabled != Some(true) => debug.off(texts::DEBUG_DISABLED),
            Some(status) if status.role.is_none() => debug.off(texts::NO_ROLE),
            Some(_) => debug,
        },
    }
}

/// The attention line of a faulted program and of a connected runtime that keeps debugging
/// disabled; `None` for every other state.
fn next(facts: &Facts<'_>, phase: Phase, status: Option<&RuntimeStatus>) -> Option<String> {
    let step = (phase == Phase::Faulted)
        .then(|| texts::next_faulted(status.and_then(|status| status.fault.as_deref())));
    let debugging_disabled = facts.owner == Owner::Session
        && phase.live()
        && status.is_some_and(|status| status.debug_enabled == Some(false));
    match (step, debugging_disabled) {
        (Some(step), true) => Some(format!("{step} {}", texts::DEBUG_DISABLED)),
        (None, true) => Some(texts::DEBUG_DISABLED.to_owned()),
        (step, false) => step,
    }
}

/// Marks the main action of the state: Connect, Download, Start or Resume.
fn mark_primary(bar: &mut Bar, phase: Phase) {
    if let Some(control) = main_control(bar, phase) {
        control.primary = control.enabled;
    }
}

/// The main action of the state.
fn main_control(bar: &mut Bar, phase: Phase) -> Option<&mut Control> {
    match phase {
        Phase::NotConnected => bar.session.as_mut(),
        Phase::NoProgram => Some(&mut bar.download),
        Phase::Stopped | Phase::Paused => Some(&mut bar.start),
        _ => None,
    }
}
