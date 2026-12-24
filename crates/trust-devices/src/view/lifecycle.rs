//! The actions of a runtime (specification 25 §5.1, §5.11, §5.12 and §6.1, decision O4). The panel
//! shows what can be done now, the main action first; what is not done every day is under `More`.
//! Every disabled action carries its reason.
//!
//! - Start and Stop follow what the program does, never how its devices are. The extension owns
//!   the simulator's and the managed runtimes' processes; every other runtime's program starts and
//!   stops over its control endpoint, by the controller bar's rules, reasons, roles and
//!   confirmations (specification 25 §6.1), so that the panel and the bar are one rule set. A
//!   runtime whose `shutdown` ends its process is never stopped from here (decision O4).
//! - `Live Values` and `Debug` connect by themselves, so nobody has to know that a session comes
//!   first; `Connect` and `Disconnect` stay under `More`.
//! - A runtime that cannot be reached, or asks for a token, offers only what helps. One that nobody
//!   connected yet opens its form, with the address that is known of it, and never a session: only the
//!   form can ask for its token and for the trust in its certificate.
//! - `Restart` stops the program and starts it again, which loads the saved settings of its devices
//!   (specification 34 STATE-08).

use std::path::Path;

use serde_json::{json, Map};
use trust_runtime::security::required_role_for_control_request;
use trust_runtime_client::{AuthFailure, UnknownCertificate};

use super::status::{ProgramState, RuntimeStatus};
use super::types::{
    Action, Confirm, Emphasis, HostEffect, ItemId, ManagedAction, Op, Pane, RunTarget,
    SessionTarget, UiOp,
};
use trust_runtime::config::fleet_manifest::FleetStartFailure;

use crate::address;
use crate::controller::{self, Control, ProgramBar, Transition};
use crate::found;
use crate::panes::forms::{self, FormRequest, RuntimeSetup};
use crate::texts::computers as computer_texts;
use crate::texts::forms as form_texts;
use crate::texts::found as found_texts;
use crate::texts::graph as texts;
use crate::topology::{ManagedRuntime, ManagedState, SimulatorState};

/// The run target that selects the simulator.
const SIMULATOR_RUN_TARGET: &str = "simulator";

/// Who owns a runtime's process, which decides its lifecycle action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Owner<'a> {
    /// The local simulator.
    Simulator,
    /// A runtime this computer manages.
    Managed(&'a ManagedRuntime),
    /// Any other runtime: the extension owns only its session.
    Session,
}

/// How the panel reached a runtime whose session it owns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Contact<'a> {
    /// It answered `status`.
    Answered(&'a RuntimeStatus),
    /// Nothing asked it: another runtime reported it, or only the configuration describes it.
    NotAsked,
    /// Nothing answered at its endpoint.
    Unreachable,
    /// It refused the token.
    AuthFailed(AuthFailure),
    /// It answered with a certificate that this computer does not trust yet.
    UnknownCertificate(UnknownCertificate),
    /// Its endpoint is missing or turned off.
    NoEndpoint,
    /// It did not answer before the gather's deadline.
    Unanswered,
}

/// What the actions of one runtime are decided from.
#[derive(Debug, Clone, Copy)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the flags are independent facts of the runtime"
)]
pub(crate) struct Subject<'a> {
    /// The runtime's identity.
    pub(crate) id: &'a ItemId,
    /// Its name.
    pub(crate) name: &'a str,
    /// Who owns its process.
    pub(crate) owner: Owner<'a>,
    /// How the panel reached it.
    pub(crate) contact: Contact<'a>,
    /// The control endpoint that its session and program actions use.
    pub(crate) endpoint: Option<&'a str>,
    /// The control endpoint that selects it as the run target.
    pub(crate) run_target_endpoint: Option<&'a str>,
    /// Whether the extension holds a session to it.
    pub(crate) attached: bool,
    /// Whether a debug session of the window is attached to it.
    pub(crate) debugging: bool,
    /// The source that shows what it runs, for a managed runtime.
    pub(crate) source: Option<&'a Path>,
    /// The simulator's lifecycle, for the simulator.
    pub(crate) simulator: SimulatorState,
    /// Whether the simulator's last start failed.
    pub(crate) simulator_failed: bool,
    /// Whether the simulator runs the program of another project, which its next start ends.
    pub(crate) simulates_another: bool,
    /// Whether the simulator itself reported the runtime.
    pub(crate) simulator_answered: bool,
    /// The health word that the runtime itself reported.
    pub(crate) own_word: &'a str,
    /// Whether the user added it by its address, so that it can be removed again.
    pub(crate) added: bool,
    /// What happens to it at this moment.
    pub(crate) transition: Option<Transition>,
    /// Whether its start waits for the compiler.
    pub(crate) preparing_compiler: bool,
    /// Why its last start failed, for a managed runtime.
    pub(crate) failed_start: Option<&'a FleetStartFailure>,
    /// Whether nobody added it yet: only its announcement or another runtime speaks of it.
    pub(crate) heard: bool,
    /// Whether all that is known of it is that it announces itself in the network.
    pub(crate) announced: bool,
    /// Whether its project has a device that it reaches over a cable or a network.
    pub(crate) reaches_devices: bool,
    /// The address of its computer, unless that is this one.
    pub(crate) site: Option<&'a str>,
}

impl Subject<'_> {
    /// The bar's controls of a runtime that answered.
    fn bar(&self) -> Option<ProgramBar> {
        self.status()
            .map(|status| controller::program_bar(self.name, status, self.debugging))
    }

    fn payload(&self) -> serde_json::Value {
        json!({ "runtime": self.id.as_str(), "endpoint": self.endpoint })
    }

    fn status(&self) -> Option<&RuntimeStatus> {
        match self.contact {
            Contact::Answered(status) => Some(status),
            _ => None,
        }
    }

    /// Whether the simulator runs: it reported itself, or its debug session runs.
    fn simulator_running(&self) -> bool {
        self.simulator_answered
            || (self.simulator == SimulatorState::Running && !self.simulator_failed)
    }
}

fn enabled(id: &str, label: &str, emphasis: Emphasis, op: Op) -> Action {
    Action {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: true,
        reason: None,
        emphasis,
        confirm: None,
        op,
    }
}

/// A disabled action: always with its reason, and drawn neutral.
fn disabled(id: &str, label: &str, reason: impl Into<String>, op: Op) -> Action {
    Action {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: false,
        reason: Some(reason.into()),
        emphasis: Emphasis::Quiet,
        confirm: None,
        op,
    }
}

fn rust(action: &str, payload: serde_json::Value) -> Op {
    Op::Rust {
        action: action.to_owned(),
        payload,
    }
}

fn host(effect: HostEffect) -> Op {
    Op::Host { effect }
}

fn open_add(runtime: Option<&ItemId>) -> Op {
    Op::Ui {
        ui: UiOp::Open {
            pane: Pane::Add {
                runtime: runtime.cloned(),
            },
        },
    }
}

/// The inspector's larger actions: what helps while the runtime cannot be asked, else the
/// program's Start or Stop, `Live Values`, the transfer of the project, and `Debug` (specification
/// 25 §5.12).
pub(crate) fn primary_actions(subject: &Subject<'_>) -> Vec<Action> {
    if let Some(step) = subject.transition {
        return vec![moving(step), live_values(subject)];
    }
    match subject.owner {
        // The simulator always runs under the debugger, so it needs no Debug of its own.
        Owner::Simulator => vec![simulator_action(subject), live_values(subject)],
        Owner::Managed(managed) => {
            let mut actions = managed_actions(subject, managed);
            actions.push(live_values(subject));
            if let Some(bar) = subject.bar() {
                // Every Start of it runs its saved project: a change of it is all there is to bring.
                if subject.status().is_some_and(program_runs) {
                    actions.extend(sent(subject, &bar.online_change));
                }
                actions.extend(debug(subject, &bar));
            }
            actions
        }
        Owner::Session => session_actions(subject),
    }
}

/// The button of a runtime that starts, stops or restarts at this moment. The state beside it says
/// which, and nothing can be asked of the runtime until it is done.
fn moving(step: Transition) -> Action {
    let (id, label) = match step {
        Transition::Starting => ("start", texts::START),
        Transition::Stopping => ("stop", texts::STOP),
        Transition::Restarting => ("restart", texts::RESTART),
    };
    disabled(
        id,
        label,
        texts::READY_IN_A_MOMENT,
        Op::Ui { ui: UiOp::Refresh },
    )
}

/// The confirmation, the role reason and the availability that the bar decided for `control`.
fn from_bar(id: &str, control: Control, emphasis: Emphasis, op: Op) -> Action {
    let mut action = match control.reason {
        Some(reason) if !control.enabled => disabled(id, control.label, reason, op),
        _ => enabled(id, control.label, emphasis, op),
    };
    // A disabled action is never chosen, so it asks nothing.
    action.confirm = control
        .confirm
        .filter(|_| action.enabled)
        .map(|text| Confirm {
            text,
            confirm: control.label.to_owned(),
            cancel: form_texts::CANCEL.to_owned(),
        });
    action
}

/// Start and Stop of the simulator: Start again after a failed start, and none while it starts.
fn simulator_action(subject: &Subject<'_>) -> Action {
    if subject.simulator_running() {
        return enabled(
            "stop",
            texts::STOP,
            Emphasis::Secondary,
            host(HostEffect::StopSimulator),
        );
    }
    if subject.simulator == SimulatorState::Starting && !subject.simulator_failed {
        return disabled(
            "start",
            texts::START,
            texts::SIMULATOR_STARTING,
            host(HostEffect::StartSimulator),
        );
    }
    if subject.simulates_another {
        let start = host(HostEffect::RestartSimulator);
        return Action {
            confirm: Some(question(texts::CONFIRM_SIMULATE_THIS, texts::START)),
            ..enabled("start", texts::START, Emphasis::Primary, start)
        };
    }
    let start = host(HostEffect::StartSimulator);
    enabled("start", texts::START, Emphasis::Primary, start)
}

/// The question `text`, which the button `confirm` answers with yes.
fn question(text: &str, confirm: &str) -> Confirm {
    Confirm {
        text: text.to_owned(),
        confirm: confirm.to_owned(),
        cancel: form_texts::CANCEL.to_owned(),
    }
}

/// What the extension does with the managed runtime by the one way that the side panel has too.
fn managed_op(managed: &ManagedRuntime, action: ManagedAction) -> Op {
    host(HostEffect::Managed {
        name: managed.name.clone(),
        action,
    })
}

/// Start and Stop of a managed runtime through the fleet lifecycle: neither while it starts or
/// stops, and Start disabled while its status is unavailable, which is never shown as stopped
/// (specification 25 §5.1 and §6.5). A runtime whose port another program holds does not run, so
/// it can be started (§5.10). While its process runs without its program, the program's own Start
/// comes first.
fn managed_actions(subject: &Subject<'_>, managed: &ManagedRuntime) -> Vec<Action> {
    let start = managed_op(managed, ManagedAction::Start);
    let stop = managed_op(managed, ManagedAction::Stop);
    match managed.state {
        ManagedState::Running => {
            let mut actions = Vec::new();
            if let Some(bar) = subject.bar()
                && bar.start.enabled
            {
                actions.push(program_action(subject, &bar, bar.start.clone()));
            }
            actions.push(enabled("stop", texts::STOP, Emphasis::Secondary, stop));
            actions
        }
        ManagedState::Unavailable if managed.ports.is_some() => {
            vec![enabled("start", texts::START, Emphasis::Primary, start)]
        }
        ManagedState::Stopped => vec![enabled("start", texts::START, Emphasis::Primary, start)],
        ManagedState::Starting => vec![disabled(
            "start",
            texts::START,
            texts::MANAGED_UPDATING,
            start,
        )],
        ManagedState::Stopping => {
            vec![disabled("stop", texts::STOP, texts::MANAGED_UPDATING, stop)]
        }
        ManagedState::Unavailable => vec![disabled(
            "start",
            texts::START,
            texts::MANAGED_UNAVAILABLE,
            start,
        )],
    }
}

/// Keeps the certificate that the runtime at `endpoint` shows, and trusts no other from then on.
fn trust_certificate(endpoint: &str, certificate: UnknownCertificate) -> Action {
    enabled(
        "trust_certificate",
        texts::TRUST_RUNTIME,
        if certificate.changed {
            Emphasis::Danger
        } else {
            Emphasis::Primary
        },
        Op::Rust {
            action: "runtime.trust".to_owned(),
            payload: json!({ "endpoint": endpoint, "certificate": certificate.sum() }),
        },
    )
}

/// What a runtime offers whose process the extension does not own. One that asks for a token takes
/// the token, one that does not answer is asked again, one that nothing asked is connected; one
/// that answered is started, stopped, watched, changed and debugged.
fn session_actions(subject: &Subject<'_>) -> Vec<Action> {
    match subject.contact {
        Contact::AuthFailed(_) => subject
            .endpoint
            .map(|endpoint| {
                enabled(
                    "set_auth_token",
                    texts::SET_AUTH_TOKEN,
                    Emphasis::Primary,
                    host(HostEffect::PromptToken {
                        endpoint: endpoint.to_owned(),
                    }),
                )
            })
            .into_iter()
            .collect(),
        Contact::UnknownCertificate(certificate) => subject
            .endpoint
            .map(|endpoint| trust_certificate(endpoint, certificate))
            .into_iter()
            .collect(),
        Contact::Unreachable | Contact::Unanswered => vec![enabled(
            "try_again",
            texts::TRY_AGAIN,
            Emphasis::Secondary,
            Op::Ui { ui: UiOp::Refresh },
        )],
        Contact::NotAsked | Contact::NoEndpoint => vec![add_to_project(subject)],
        Contact::Answered(status) => {
            let bar = controller::program_bar(subject.name, status, subject.debugging);
            if status.has_no_program() {
                // Before the first download nothing can start, and nothing has a value.
                let mut download = transfer(subject, &bar);
                if let Some(download) = download.as_mut().filter(|download| download.enabled) {
                    download.emphasis = Emphasis::Primary;
                }
                return download.into_iter().collect();
            }
            // One of Start and Stop applies, both while the program is paused. Where neither may
            // be used, the one that the program's state asks for says why.
            let runs = program_runs(status);
            let none = !bar.start.enabled && !bar.stop.enabled;
            let mut actions = Vec::new();
            if bar.start.enabled || (none && !runs) {
                actions.push(program_action(subject, &bar, bar.start.clone()));
            }
            if bar.stop.enabled || (none && runs) {
                actions.push(program_action(subject, &bar, bar.stop.clone()));
            }
            actions.push(live_values(subject));
            actions.extend(transfer(subject, &bar));
            actions.extend(debug(subject, &bar));
            actions
        }
    }
}

/// `Add` of a runtime that nobody asked yet: its form, with the address and the name that are known.
fn add_to_project(subject: &Subject<'_>) -> Action {
    let known = subject.endpoint.and_then(address::typed);
    let mut prefill = Map::new();
    if let Some(endpoint) = &known {
        prefill.insert("endpoint".to_owned(), json!(endpoint));
    }
    prefill.insert("label".to_owned(), json!(subject.name));
    let (id, label) = if known.is_some() {
        ("add", texts::ADD)
    } else {
        ("enter_address", texts::ENTER_ADDRESS)
    };
    enabled(
        id,
        label,
        Emphasis::Primary,
        forms::opened(&FormRequest {
            setup: Some(RuntimeSetup::Runtime),
            computer: subject.site.map(str::to_owned),
            prefill: Some(prefill),
            ..FormRequest::default()
        }),
    )
}

/// `Connect` of a runtime that answers: VS Code's session with it.
fn connect(subject: &Subject<'_>) -> Action {
    enabled(
        "connect",
        texts::CONNECT,
        Emphasis::Secondary,
        host(HostEffect::Connect {
            endpoint: subject.endpoint.unwrap_or_default().to_owned(),
            label: subject.name.to_owned(),
        }),
    )
}

/// The panel's action of one of the bar's program controls: `program_start`, `program_resume` or
/// `program_stop`, which sends the Rust action of the same name. It names the state it was decided
/// from, and acts only while the runtime still answers that state.
fn program_action(subject: &Subject<'_>, bar: &ProgramBar, control: Control) -> Action {
    let id = format!("program_{}", control.id);
    let op = rust(
        &format!("runtime.{id}"),
        json!({
            "runtime": subject.id.as_str(),
            "endpoint": subject.endpoint,
            "expected": bar.expected,
        }),
    );
    let emphasis = if control.id == "stop" {
        Emphasis::Secondary
    } else {
        Emphasis::Primary
    };
    from_bar(&id, control, emphasis, op)
}

/// Whether the runtime has a program under way, also one that is paused or that stopped on a fault.
fn program_runs(status: &RuntimeStatus) -> bool {
    matches!(
        status.state,
        Some(ProgramState::Running | ProgramState::Paused | ProgramState::Faulted)
    )
}

/// The transfer of the open project, as the toolbar shows it: `Online Change` of a program that is under way,
/// also while a debugger holds it, else `Download`.
fn transfer(subject: &Subject<'_>, bar: &ProgramBar) -> Option<Action> {
    let under_way = subject.status().is_some_and(program_runs);
    sent(
        subject,
        if under_way {
            &bar.online_change
        } else {
            &bar.download
        },
    )
}

/// The transfer `control` of the project of the runtime. The bar asks its question and sends it once this
/// runtime is the run target.
fn sent(subject: &Subject<'_>, control: &Control) -> Option<Action> {
    let target = run_target(subject)?;
    let op = host(HostEffect::Control {
        target,
        control: control.id.to_owned(),
    });
    Some(match &control.reason {
        Some(reason) if !control.enabled => disabled("transfer", control.label, reason, op),
        _ => enabled("transfer", control.label, Emphasis::Secondary, op),
    })
}

/// `Restart`: the program stops and starts again with the saved settings of its devices.
fn restart(subject: &Subject<'_>) -> Option<Action> {
    if subject.transition.is_some() {
        return None;
    }
    let ready = |op: Op, text: &str| Action {
        confirm: Some(question(text, texts::RESTART)),
        ..enabled("restart", texts::RESTART, Emphasis::Secondary, op)
    };
    match subject.owner {
        Owner::Simulator => subject.simulator_running().then(|| {
            ready(
                host(HostEffect::RestartSimulator),
                texts::CONFIRM_RESTART_SIMULATOR,
            )
        }),
        Owner::Managed(managed) => (managed.state == ManagedState::Running).then(|| {
            ready(
                managed_op(managed, ManagedAction::Restart),
                &texts::confirm_restart(Some(managed.retains)),
            )
        }),
        Owner::Session => {
            let bar = subject.bar()?;
            let op = rust(
                "runtime.program_restart",
                json!({
                    "runtime": subject.id.as_str(),
                    "endpoint": subject.endpoint,
                    "expected": bar.expected,
                }),
            );
            let faulted =
                subject.status().and_then(|status| status.state) == Some(ProgramState::Faulted);
            match bar.restart.reason {
                // Nobody here knows whether a runtime elsewhere saves them.
                None => Some(ready(op, &texts::confirm_restart(None))),
                // The one button that helps after a fault says why it cannot be used.
                Some(reason) if faulted => Some(disabled("restart", texts::RESTART, reason, op)),
                Some(_) => None,
            }
        }
    }
}

/// `Live Values` of a runtime that runs; it connects first when nothing is connected to it
/// (specification 25 §4.4).
fn live_values(subject: &Subject<'_>) -> Action {
    // VS Code is connected to the simulator while it runs.
    let first = (!subject.attached && subject.owner != Owner::Simulator)
        .then_some(subject.endpoint)
        .flatten()
        .map(|endpoint| SessionTarget {
            endpoint: endpoint.to_owned(),
            label: subject.name.to_owned(),
        });
    let op = host(HostEffect::OpenLiveValues { connect: first });
    let stopped = match subject.owner {
        Owner::Simulator if !subject.simulator_running() => {
            Some(texts::LIVE_VALUES_START_SIMULATOR)
        }
        Owner::Managed(managed) if managed.state != ManagedState::Running => {
            Some(texts::LIVE_VALUES_START_RUNTIME)
        }
        _ => None,
    };
    match stopped {
        Some(reason) => disabled("live_values", texts::LIVE_VALUES, reason, op),
        None => enabled("live_values", texts::LIVE_VALUES, Emphasis::Secondary, op),
    }
}

/// `Debug` of a runtime that answered, by the bar's rule.
fn debug(subject: &Subject<'_>, bar: &ProgramBar) -> Option<Action> {
    Some(from_bar(
        "debug",
        bar.debug.clone(),
        Emphasis::Secondary,
        host(HostEffect::Control {
            target: run_target(subject)?,
            control: bar.debug.id.to_owned(),
        }),
    ))
}

/// The identity that selects the runtime as the run target: `simulator`, a managed runtime's
/// name, or the runtime's control endpoint.
pub(crate) fn run_target_id(subject: &Subject<'_>) -> Option<String> {
    match subject.owner {
        Owner::Simulator => Some(SIMULATOR_RUN_TARGET.to_owned()),
        Owner::Managed(managed) => Some(managed.name.clone()),
        Owner::Session => subject.run_target_endpoint.map(str::to_owned),
    }
}

/// The run target as the extension selects it.
fn run_target(subject: &Subject<'_>) -> Option<RunTarget> {
    Some(RunTarget {
        id: run_target_id(subject)?,
        endpoint: match subject.owner {
            Owner::Simulator => None,
            Owner::Managed(_) => subject.endpoint.map(str::to_owned),
            Owner::Session => subject.run_target_endpoint.map(str::to_owned),
        },
        label: subject.name.to_owned(),
    })
}

fn set_as_run_target(subject: &Subject<'_>) -> Action {
    match run_target(subject) {
        Some(target) => enabled(
            "set_run_target",
            texts::SET_AS_RUN_TARGET,
            Emphasis::Secondary,
            host(HostEffect::SetRunTarget { target }),
        ),
        None => disabled(
            "set_run_target",
            texts::SET_AS_RUN_TARGET,
            texts::RUN_TARGET_WITHOUT_ENDPOINT,
            host(HostEffect::SetRunTarget {
                target: RunTarget {
                    id: String::new(),
                    endpoint: None,
                    label: subject.name.to_owned(),
                },
            }),
        ),
    }
}

/// The seconds that `Identify` asks the runtime to blink its identify output for (specification
/// 25 §5.12). The runtime accepts 1 to 60 (specification 11, "Identify"); the panel always asks
/// for ten.
pub(crate) const IDENTIFY_SECONDS: u64 = 10;

/// `Identify`: the runtime blinks its identify output for [`IDENTIFY_SECONDS`] seconds, so that
/// someone can find the box (specification 25 §5.12). It needs a runtime that answered `status`,
/// over the control endpoint, and the Operator role that the operation registry names for
/// `identify` (specification 11). Whether the runtime has an identify output is the runtime's to
/// answer: a runtime without one refuses the request, and the refusal is the notice.
fn identify(subject: &Subject<'_>) -> Action {
    // The action finds the control endpoint from what the session showed, so the payload names
    // only the runtime and shows no address.
    let op = rust(
        "runtime.identify",
        json!({ "runtime": subject.id.as_str() }),
    );
    let Some(status) = subject.status().filter(|_| subject.endpoint.is_some()) else {
        return disabled("identify", texts::IDENTIFY, texts::IDENTIFY_UNREACHABLE, op);
    };
    let required = required_role_for_control_request(
        "identify",
        Some(&json!({ "duration_s": IDENTIFY_SECONDS })),
    );
    if let Some(role) = status.role
        && !role.allows(required)
    {
        let reason = texts::role_needed(texts::IDENTIFY, required.as_str(), role.as_str());
        return disabled("identify", texts::IDENTIFY, reason, op);
    }
    enabled("identify", texts::IDENTIFY, Emphasis::Secondary, op)
}

/// `Logs`, only where a log backend exists: the simulator's debug log and a managed runtime's
/// log file (specification 25 §5.1).
fn logs(subject: &Subject<'_>) -> Option<Action> {
    let op = match subject.owner {
        Owner::Simulator => host(HostEffect::OpenDebugLog),
        Owner::Managed(managed) => managed_op(managed, ManagedAction::Logs),
        Owner::Session => return None,
    };
    Some(enabled("logs", texts::LOGS, Emphasis::Secondary, op))
}

/// `Open program` of a runtime of this computer, whose program is not the open project's
/// (specification 25 §5.12).
pub(crate) fn open_program(source: &Path) -> Action {
    enabled(
        "open_program",
        texts::OPEN_PROGRAM,
        Emphasis::Secondary,
        host(HostEffect::OpenDocument {
            path: source.display().to_string(),
            line: None,
        }),
    )
}

/// What is not done every day: `Open program`, `Set as run target` of a runtime that is not it, `Restart`,
/// `Identify` where the runtime can answer it, `Connect` or `Disconnect`, the `update` of an older truST,
/// `Logs`, and `Remove` where the user added the runtime.
pub(crate) fn secondary_actions(
    subject: &Subject<'_>,
    selected: bool,
    update: Option<Action>,
) -> Vec<Action> {
    let mut actions: Vec<Action> = subject.source.map(open_program).into_iter().collect();
    if !selected {
        actions.push(set_as_run_target(subject));
    }
    actions.extend(restart(subject));
    if subject.status().is_some() && subject.owner != Owner::Simulator {
        actions.push(identify(subject));
    }
    if subject.owner == Owner::Session {
        if subject.attached {
            actions.push(enabled(
                "disconnect",
                texts::DISCONNECT,
                Emphasis::Secondary,
                host(HostEffect::Disconnect {
                    endpoint: subject.endpoint.unwrap_or_default().to_owned(),
                }),
            ));
        } else if subject.status().is_some() {
            actions.push(connect(subject));
        }
    }
    actions.extend(update);
    actions.extend(logs(subject));
    if subject.added {
        actions.push(Action {
            confirm: Some(Confirm {
                text: texts::confirm_remove_runtime(subject.name),
                confirm: texts::REMOVE_RUNTIME.to_owned(),
                cancel: form_texts::CANCEL.to_owned(),
            }),
            ..enabled(
                "remove",
                texts::REMOVE_RUNTIME,
                Emphasis::Danger,
                rust("runtime.remove", subject.payload()),
            )
        });
    }
    actions
}

/// The right-click menu of a runtime (specification 25 §5.11): the device it gets next, what its
/// panel offers first, and `Set as run target`.
pub(crate) fn context_menu(subject: &Subject<'_>, selected: bool) -> Vec<Action> {
    let open = open_add(Some(subject.id));
    let label = texts::ADD_DEVICE_OR_CONNECTION_MENU;
    let mut actions = vec![if subject.heard {
        disabled("add", label, computer_texts::ADD_THE_RUNTIME_FIRST, open)
    } else {
        enabled("add", label, Emphasis::Secondary, open)
    }];
    actions.extend(primary_actions(subject));
    if !selected {
        actions.push(set_as_run_target(subject));
    }
    actions
}

/// The toolbar's actions: `Add` and `Search for devices`.
pub(crate) fn toolbar_actions() -> [Action; 2] {
    [
        enabled("add", texts::ADD, Emphasis::Primary, open_add(None)),
        enabled(
            "discover",
            found_texts::SEARCH,
            Emphasis::Secondary,
            found::start_here(),
        ),
    ]
}
