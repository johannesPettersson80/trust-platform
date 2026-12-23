//! The runtime cards and their inspectors (specification 25 §5.1, §5.2, §5.5 and §5.12): every
//! runtime is drawn and handled the same way, whether it is the simulator, a runtime this
//! computer manages, a runtime on another computer or the truST firmware of a chip.
//!
//! - The name: the simulator is always `Simulator`, whatever its resource is called. A name that
//!   another runtime of the panel has too is followed by where the runtime runs ([`SharedNames`]).
//! - The state: what the runtime's own program does, and nothing else. A device that fails colours
//!   its own card and line; the runtime that uses it keeps `Running`, so that its Stop stays in
//!   place and the fault is looked for where it is. A runtime is never shown as running or stopped
//!   without the evidence: one where nothing answers is `Not reachable`, one that did not answer in
//!   time `No answer`, one that asks for a token `Login required`, and one that nothing asked `Not
//!   connected`.
//! - The inspector: what the state means here, what is wrong and what helps (`story`), the actions
//!   (`lifecycle`), the few facts that matter most, and the rest of the facts.

use std::path::PathBuf;

use trust_runtime::config::fleet_manifest::FleetStartFailure;
use trust_runtime_client::{AuthFailure, TargetProbe, VersionAdvice};

use super::chips;
use super::lifecycle::{self, Contact, Owner, Subject};
use super::list;
use super::refused;
use super::slots;
use super::status::{ProgramState, RuntimeStatus};
use super::story::{self, Trouble};
use super::types::{
    Action, Emphasis, EmptyHint, HoverCard, Inspector, ItemId, Look, Pill, Problem, Row, Runtime,
    RuntimeIcon, Section, Tone,
};
use super::updating;
use crate::address;
use crate::controller::{names, Transition};
use crate::gather::Reach;
use crate::inputs::Facts;
use crate::request::RunMode;
use crate::texts::graph as texts;
use crate::texts::states as words;
use crate::texts::story as sentences;
use crate::topology::{self, ManagedState, RuntimeOrigin, SimulatorState, Topology};

/// Where a runtime is drawn, beside the panel's other runtimes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Place<'a> {
    /// The heading of its computer.
    pub(crate) computer: &'a str,
    /// What the computer is, such as `Raspberry Pi 5` or `ESP32-C6`.
    pub(crate) hardware: Option<&'a str>,
    /// The container it runs in.
    pub(crate) container: Option<&'a str>,
    /// Whether that container is drawn as a frame; otherwise it is a chip on the card.
    pub(crate) container_framed: bool,
    /// The address of its computer, unless that is this one.
    pub(crate) site: Option<&'a str>,
    /// The names that another runtime of the panel has too.
    pub(crate) shared: &'a SharedNames,
}

/// The names that more than one runtime of the panel has. Each runtime of such a name is followed
/// by where it runs, so that the two can be told apart: names are unique in Devices & Connections,
/// as TIA Portal and CODESYS keep device names unique, and two runtimes that report one name show
/// their places (specification 25 §5.1). Names are compared without regard to case.
#[derive(Debug, Default)]
pub(crate) struct SharedNames(Vec<String>);

impl SharedNames {
    /// The names that two or more runtimes of `topology` have, as their cards name them.
    pub(crate) fn of(topology: &Topology, facts: &Facts) -> Self {
        let mut seen: Vec<String> = Vec::new();
        let mut shared: Vec<String> = Vec::new();
        for runtime in topology.hosts.iter().flat_map(topology::Host::all_runtimes) {
            let name = display_name(runtime, owner(runtime, facts)).to_lowercase();
            if !seen.contains(&name) {
                seen.push(name);
            } else if !shared.contains(&name) {
                shared.push(name);
            }
        }
        Self(shared)
    }

    /// `name` as the card of a runtime of `owner` at `endpoint` shows it: followed by where it runs
    /// when another runtime has that name too: the host and port of a TCP endpoint, else `this
    /// computer` for a runtime this computer starts or a local socket reaches. A socket path is never
    /// shown, and a runtime without an endpoint keeps its name.
    fn shown(&self, name: &str, owner: Owner<'_>, endpoint: Option<&str>) -> String {
        if !self.0.contains(&name.to_lowercase()) {
            return name.to_owned();
        }
        let place = match owner {
            Owner::Simulator | Owner::Managed(_) => Some(names::place(None)),
            Owner::Session => endpoint.map(|endpoint| names::place(Some(endpoint))),
        };
        place.map_or_else(|| name.to_owned(), |place| texts::placed_name(name, &place))
    }
}

/// The card of `runtime`, drawn at `place`.
pub(crate) fn runtime(runtime: &topology::Runtime, place: Place<'_>, facts: &Facts) -> Runtime {
    let owner = owner(runtime, facts);
    card_for(runtime, place, facts, owner, transition(owner, facts))
}

/// What VS Code does to the runtime of `owner` at this moment.
fn transition(owner: Owner<'_>, facts: &Facts) -> Option<Transition> {
    let managed = match owner {
        Owner::Simulator => None,
        Owner::Managed(managed) => Some(managed.name.as_str()),
        Owner::Session => return None,
    };
    facts
        .transitions
        .iter()
        .find(|host| host.managed.as_deref() == managed)
        .map(|host| host.step)
}

/// The card of `runtime`, drawn at `place`, whose program `owner` starts and stops it. Today's
/// canvas names the owner itself, as a Connect refused for its token makes the runtime connected
/// to the session's (specification 25 §5.1 and §5.15).
#[allow(
    clippy::too_many_lines,
    reason = "one card in the order in which it is read; its parts share the facts that it settles first"
)]
pub(crate) fn card_for(
    runtime: &topology::Runtime,
    place: Place<'_>,
    facts: &Facts,
    owner: Owner<'_>,
    transition: Option<Transition>,
) -> Runtime {
    let id = ItemId(runtime.id.clone());
    let (contact, endpoint) = contact(runtime, owner, facts);
    // The project's configuration that stands for the run target has the name the user gave it.
    let label = endpoint
        .as_deref()
        .filter(|_| runtime.origin == RuntimeOrigin::Configured && owner == Owner::Session)
        .and_then(|endpoint| facts.labels.get(endpoint))
        .map(|label| label.trim())
        .filter(|label| !label.is_empty());
    let base_name = label.map_or_else(|| display_name(runtime, owner), str::to_owned);
    let name = place.shared.shown(&base_name, owner, endpoint.as_deref());
    let answered = matches!(contact, Contact::Answered(_));
    let folder = folder(runtime, facts, endpoint.as_deref());
    let subject = Subject {
        transition,
        site: place.site,
        ..subject_of(
            runtime,
            &id,
            &name,
            owner,
            contact,
            endpoint.as_deref(),
            facts,
        )
    };
    let state = state(&subject);
    let status = match contact {
        Contact::Answered(status) => Some(status),
        _ => None,
    };
    let icon = icon(owner, status);
    let address = endpoint.as_deref().and_then(address::host_and_port);
    let speed = (owner == Owner::Simulator && state.running)
        .then_some(facts.simulator_speed_text.trim())
        .filter(|speed| !speed.is_empty());
    let mut primary = lifecycle::primary_actions(&subject);
    let mut secondary = lifecycle::secondary_actions(&subject, runtime.run_target);
    // The update the runtime and this tool need when their versions differ (specification 34
    // TARGET-05).
    let advice = status
        .and_then(|status| status.version.as_deref())
        .and_then(|version| VersionAdvice::for_versions(facts.tool_version, version));
    let update = updating::offered(advice.as_ref(), status, place, &name, endpoint.as_deref());
    secondary.splice(..0, update);
    let problem = state.trouble.map(|trouble| {
        let reason = if owner == Owner::Simulator && trouble == Trouble::NotStarted {
            facts.simulator_failure.clone()
        } else {
            sentences::sentence(&clean_detail(&runtime.detail))
        };
        let silent_for = endpoint
            .as_deref()
            .and_then(|endpoint| facts.silent_for.get(endpoint));
        let actions: Vec<_> = primary.iter().chain(&secondary).cloned().collect();
        if trouble == Trouble::NotStarted {
            let managed = match owner {
                Owner::Managed(managed) => Some(managed),
                Owner::Simulator | Owner::Session => None,
            };
            let ports = managed
                .and_then(|managed| managed.ports)
                .map(FleetStartFailure::ports);
            if let Some(failure) = ports.as_ref().or(subject.failed_start) {
                return story::not_started(&id, managed, failure, folder.as_deref(), &actions);
            }
        }
        story::runtime_problem(
            trouble,
            reason.as_deref(),
            address.as_deref(),
            silent_for.copied(),
            &actions,
        )
    });
    // A mistake in the project's files belongs to the runtime where it belongs to none of its devices.
    let mistake = runtime.problems.first();
    let problem = problem.or_else(|| {
        let mistake = mistake?;
        Some(refused::file(
            mistake,
            &id,
            &name,
            state.live,
            folder.as_deref(),
        ))
    });
    // The way to it is the step that comes first: a start would fail.
    if state.trouble.is_none() && mistake.is_some() {
        for action in &mut primary {
            action.emphasis = Emphasis::Secondary;
        }
    }
    // What stopped a program on a fault is read first, in the panel.
    let next = match state.trouble {
        Some(Trouble::Faulted) => None,
        _ => next_step(&primary, problem.as_ref()),
    };
    // What the problem offers is not offered a second time below it.
    if let Some(problem) = &problem {
        let offered = |action: &Action| problem.fix.iter().any(|fix| fix.id == action.id);
        primary.retain(|action| !offered(action));
        secondary.retain(|action| !offered(action));
    }
    let detail = problem
        .as_ref()
        .map(|problem| sentences::whole(&problem.title, problem.text.as_deref(), state.trouble))
        .or_else(|| state.about.map(str::to_owned))
        .unwrap_or_default();
    let pill = Pill {
        word: state.word.clone(),
        tone: state.tone,
        live: state.live,
    };
    let update = advice.as_ref().map(texts::update_advice);
    Runtime {
        list: list::runtime_cells(&list::RuntimeCells {
            name: &name,
            state: &state.word,
            address: address.as_deref(),
            kind: kind_word(icon),
            computer: place.computer,
            detail: &detail,
            version: status.and_then(|status| status.version.as_deref()),
            platform: status.and_then(|status| status.platform.as_deref()),
        }),
        hover: HoverCard {
            title: name.clone(),
            rows: hover_rows(runtime, &state, speed, address.as_deref(), place, &detail),
        },
        inspector: Inspector {
            breadcrumb: texts::breadcrumb(texts::KIND_RUNTIME),
            kind: sentences::runtime_kind(
                icon,
                place
                    .hardware
                    .filter(|_| icon == RuntimeIcon::Chip)
                    .unwrap_or(place.computer),
            ),
            title: name.clone(),
            health: Some(pill.clone()),
            about: state.about.map(str::to_owned),
            problem,
            tiles: story::runtime_tiles(
                status,
                update.as_deref(),
                owner == Owner::Simulator,
                transition.is_some(),
            ),
            primary,
            secondary,
            sections: vec![Section {
                heading: None,
                rows: inspector_rows(speed, endpoint.as_deref(), place, icon, status),
            }],
            edit: None,
            settings: false,
            activity: false,
        },
        context_menu: lifecycle::context_menu(&subject, runtime.run_target),
        slot: slots::of_runtime(&id, &name),
        empty_hint: empty_hint(runtime, owner, state.running, facts),
        sub: (owner == Owner::Simulator).then(|| texts::NO_HARDWARE_NEEDED.to_owned()),
        container_chip: named_container(place)
            .filter(|_| !place.container_framed)
            .map(str::to_owned),
        cycle: status
            .and_then(|status| status.cycle_last_ms)
            .filter(|_| state.live)
            .map(|last| texts::milliseconds(&format_ms(last))),
        state: pill,
        started: state.started,
        id,
        name,
        base_name,
        icon,
        address,
        control_endpoint: endpoint,
        answers: answered,
        runs_copy: folder.is_some() && owner == Owner::Session,
        mistake: mistake.map(|mistake| sentences::mistake_in(&mistake.file, None)),
        restart_to_apply: runtime.restart_to_apply,
        folder,
        run_target: runtime.run_target,
        look: state.look,
        connections: Vec::new(),
        branches: Vec::new(),
        services: Vec::new(),
        next,
        dimmed: false,
        hidden: false,
    }
}

/// The one step that comes next, out of everything that the panel of a runtime offers. A step that
/// asks or tells something first, such as the certificate to compare, is taken in the panel.
fn next_step(primary: &[Action], problem: Option<&Problem>) -> Option<Action> {
    const STEPS: [&str; 10] = [
        "set_auth_token",
        "use_port",
        "open_file",
        "settings",
        "start",
        "program_start",
        "program_resume",
        "transfer",
        "add",
        "enter_address",
    ];
    let offered = || {
        primary
            .iter()
            .chain(problem.into_iter().flat_map(|problem| &problem.fix))
    };
    STEPS
        .iter()
        .find_map(|step| {
            offered().find(|action| {
                action.id == *step
                    && action.enabled
                    && action.emphasis == Emphasis::Primary
                    && action.confirm.is_none()
            })
        })
        .cloned()
}

/// What the actions and the state of `runtime` are decided from.
fn subject_of<'a>(
    runtime: &'a topology::Runtime,
    id: &'a ItemId,
    name: &'a str,
    owner: Owner<'a>,
    contact: Contact<'a>,
    endpoint: Option<&'a str>,
    facts: &'a Facts,
) -> Subject<'a> {
    Subject {
        id,
        name,
        owner,
        contact,
        endpoint,
        run_target_endpoint: trimmed(runtime.control_endpoint.as_deref()),
        attached: runtime.attached,
        simulator: facts.simulator,
        simulator_failed: facts.simulator_failure.is_some(),
        simulates_another: facts.simulates_another,
        simulator_answered: runtime.origin == RuntimeOrigin::Simulator,
        own_word: &runtime.health,
        added: endpoint
            .is_some_and(|endpoint| facts.added_endpoints.iter().any(|added| added == endpoint)),
        transition: transition(owner, facts),
        preparing_compiler: facts.preparing_compiler,
        failed_start: match owner {
            Owner::Managed(managed) => facts.failed_starts.get(&Some(managed.name.clone())),
            Owner::Simulator => facts.failed_starts.get(&None),
            Owner::Session => None,
        },
        announced: runtime.origin == RuntimeOrigin::Discovered && runtime.announced.is_some(),
        site: None,
    }
}

/// The container that the runtime runs in, by the name that somebody gave it. A container without
/// one is known by a number that says nothing to anybody.
fn named_container(place: Place<'_>) -> Option<&str> {
    let number = |name: &str| name.len() >= 12 && name.chars().all(|c| c.is_ascii_hexdigit());
    let name = place.container.map(str::trim)?;
    (!name.is_empty() && !number(name)).then_some(name)
}

/// The state of `runtime`, as its card shows it.
fn own_state(runtime: &topology::Runtime, facts: &Facts) -> State {
    let id = ItemId(runtime.id.clone());
    let owner = owner(runtime, facts);
    let name = display_name(runtime, owner);
    let (contact, endpoint) = contact(runtime, owner, facts);
    state(&subject_of(
        runtime,
        &id,
        &name,
        owner,
        contact,
        endpoint.as_deref(),
        facts,
    ))
}

/// Whether the runtime's program runs, as its card's state shows it: the summary strip counts
/// it (specification 25 §5.11).
pub(crate) fn runs(runtime: &topology::Runtime, facts: &Facts) -> bool {
    own_state(runtime, facts).running
}

/// Whether the runtime's program runs, or `None` while nothing proves it: its connections then
/// claim neither (specification 25 §5.5).
pub(crate) fn runs_known(runtime: &topology::Runtime, facts: &Facts) -> Option<bool> {
    let state = own_state(runtime, facts);
    (state.look != Look::Pending).then_some(state.running)
}

/// The kind icon: the simulator, the truST firmware of a chip when the runtime reports a chip as
/// its platform, else a runtime on a computer.
fn icon(owner: Owner<'_>, status: Option<&RuntimeStatus>) -> RuntimeIcon {
    let chip = status
        .and_then(|status| status.platform.as_deref())
        .and_then(chips::model);
    match (owner, chip) {
        (Owner::Simulator, _) => RuntimeIcon::Simulator,
        (_, Some(_)) => RuntimeIcon::Chip,
        _ => RuntimeIcon::Computer,
    }
}

fn kind_word(icon: RuntimeIcon) -> &'static str {
    match icon {
        RuntimeIcon::Simulator => texts::RUNTIME_KIND_SIMULATOR,
        RuntimeIcon::Computer => texts::RUNTIME_KIND_COMPUTER,
        RuntimeIcon::Chip => texts::RUNTIME_KIND_CHIP,
    }
}

/// `No devices yet` on a runtime without connections, said only where it is certain: on the
/// simulator, and on a runtime whose state says that its program runs (`running`). A stopped
/// runtime, and one whose state nothing proves, may have connections that show once it runs
/// (specification 25 §5.12), and a file with a mistake may hold some that cannot be read.
fn empty_hint(
    runtime: &topology::Runtime,
    owner: Owner<'_>,
    running: bool,
    facts: &Facts,
) -> Option<EmptyHint> {
    // Beside a run target the Simulator is only the way back to it.
    let simulates = owner == Owner::Simulator && facts.mode == RunMode::Simulate;
    let known = runtime.endpoints.is_empty() && runtime.problems.is_empty();
    (known && (simulates || running)).then(|| EmptyHint {
        title: texts::NO_DEVICES_YET.to_owned(),
        text: texts::NO_DEVICES_HINT.to_owned(),
    })
}

/// Who owns the runtime's process. The project's configured runtime is the simulator's while the
/// project runs in the simulator.
pub(crate) fn owner<'a>(runtime: &'a topology::Runtime, facts: &Facts) -> Owner<'a> {
    if let Some(managed) = &runtime.managed {
        return Owner::Managed(managed);
    }
    match runtime.origin {
        RuntimeOrigin::Simulator | RuntimeOrigin::SimulatorFallback => Owner::Simulator,
        // The simulator runs the open project, unless the run target stands for its configuration.
        RuntimeOrigin::Configured if facts.mode == RunMode::Simulate || facts.separate_project => {
            Owner::Simulator
        }
        _ => Owner::Session,
    }
}

/// The name a runtime is shown with: `Simulator` for the simulator, whatever its Structured Text
/// resource is called (specification 25 §5.6), and `Runtime` for one without a name.
pub(crate) fn display_name(runtime: &topology::Runtime, owner: Owner<'_>) -> String {
    if owner == Owner::Simulator {
        return texts::SIMULATOR.to_owned();
    }
    let name = match owner {
        Owner::Managed(local) => local.name.trim(),
        _ => runtime.name.trim(),
    };
    // Until a controller answers, the client can supply its address as the
    // fallback label. The card and line already show the address separately.
    let address_only = matches!(
        runtime.origin,
        RuntimeOrigin::AuthFailed(_)
            | RuntimeOrigin::UnknownCertificate(_)
            | RuntimeOrigin::Unreachable
    ) && runtime.control_endpoint.as_deref().is_some_and(|endpoint| {
        endpoint == name || address::host_and_port(endpoint).as_deref() == Some(name)
    });
    if name.is_empty() || address_only {
        texts::KIND_RUNTIME.to_owned()
    } else {
        name.to_owned()
    }
}

fn trimmed(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|text| !text.is_empty())
}

/// The project folder on this computer whose files hold the runtime's settings (specification 25
/// §5.14): the open project for the simulator and for the run target that runs it, and a managed
/// runtime's own. A runtime of another project has none here.
pub(crate) fn folder(
    runtime: &topology::Runtime,
    facts: &Facts,
    endpoint: Option<&str>,
) -> Option<PathBuf> {
    match owner(runtime, facts) {
        Owner::Managed(managed) => facts.managed_folders.get(&managed.name).cloned(),
        Owner::Simulator => facts.project_folder.clone(),
        Owner::Session => (!facts.separate_project && is_project(runtime, facts, endpoint))
            .then(|| facts.project_folder.clone())
            .flatten(),
    }
}

/// What tells the runtime from every other one of the panel, whatever it does: the simulator, a
/// managed runtime by its name, and any other by its control endpoint. `None` for one that only
/// another runtime has seen.
pub(crate) fn settled_key(runtime: &topology::Runtime, facts: &Facts) -> Option<String> {
    let owner = owner(runtime, facts);
    match owner {
        Owner::Simulator => Some(SIMULATOR_KEY.to_owned()),
        Owner::Managed(managed) => Some(managed_key(&managed.name)),
        Owner::Session => contact(runtime, owner, facts)
            .1
            .map(|endpoint| endpoint_key(&endpoint)),
    }
}

/// The key of the simulator.
const SIMULATOR_KEY: &str = "simulator";

/// The key of the runtime `name` that this computer manages.
pub(crate) fn managed_key(name: &str) -> String {
    format!("managed:{name}")
}

/// The key of the runtime at the control endpoint `endpoint`.
pub(crate) fn endpoint_key(endpoint: &str) -> String {
    format!("at:{}", endpoint.trim())
}

/// Whether the runtime is the open project's own runtime: the project's configured runtime, the
/// simulator that runs the project, or the runtime that answered at the project's control
/// endpoint (specification 25 §5.14).
pub(crate) fn is_project(
    runtime: &topology::Runtime,
    facts: &Facts,
    endpoint: Option<&str>,
) -> bool {
    match runtime.origin {
        RuntimeOrigin::Configured | RuntimeOrigin::Simulator | RuntimeOrigin::SimulatorFallback => {
            true
        }
        _ => facts
            .project_target
            .as_ref()
            .is_some_and(|target| trimmed(Some(target.endpoint.as_str())) == endpoint),
    }
}

/// How the panel reached the runtime, and the endpoint that its session and program actions use.
/// The project's configured runtime in online mode is the runtime at the project's control
/// endpoint, so that target's answer is its own.
fn contact<'f>(
    runtime: &topology::Runtime,
    owner: Owner<'_>,
    facts: &'f Facts,
) -> (Contact<'f>, Option<String>) {
    let own = trimmed(runtime.control_endpoint.as_deref());
    let answered = |endpoint: Option<&str>| {
        endpoint
            .and_then(|endpoint| facts.statuses.get(endpoint))
            .map_or(Contact::NotAsked, Contact::Answered)
    };
    match runtime.origin {
        RuntimeOrigin::AuthFailed(failure) => {
            return (Contact::AuthFailed(failure), own.map(str::to_owned));
        }
        RuntimeOrigin::UnknownCertificate(certificate) => {
            return (
                Contact::UnknownCertificate(certificate),
                own.map(str::to_owned),
            );
        }
        RuntimeOrigin::Unreachable => {
            let late = own.is_some_and(|endpoint| facts.late.contains(endpoint));
            let contact = if late {
                Contact::Unanswered
            } else {
                Contact::Unreachable
            };
            return (contact, own.map(str::to_owned));
        }
        // The project's files name the endpoint of its own runtime. The simulator has another one, and
        // whoever answers at the project's is not the simulator.
        RuntimeOrigin::Configured | RuntimeOrigin::SimulatorFallback
            if owner == Owner::Simulator =>
        {
            return (Contact::NotAsked, None);
        }
        RuntimeOrigin::Configured if owner == Owner::Session => {
            if let Some(target) = &facts.project_target {
                let endpoint = trimmed(Some(target.endpoint.as_str())).or(own);
                let contact = match &target.reach {
                    Reach::Probe(TargetProbe::Unreachable) => Contact::Unreachable,
                    Reach::Probe(TargetProbe::AuthFailed(failure)) => Contact::AuthFailed(*failure),
                    Reach::Probe(TargetProbe::UnknownCertificate(certificate)) => {
                        Contact::UnknownCertificate(*certificate)
                    }
                    Reach::Probe(TargetProbe::MissingEndpoint) => Contact::NoEndpoint,
                    Reach::Unanswered => Contact::Unanswered,
                    Reach::Probe(TargetProbe::Reachable(_)) | Reach::Managed(_) => {
                        answered(endpoint)
                    }
                };
                return (contact, endpoint.map(str::to_owned));
            }
        }
        _ => {}
    }
    (answered(own), own.map(str::to_owned))
}

/// A runtime's state as its card and inspector show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct State {
    /// The word.
    pub(crate) word: String,
    /// Its tone.
    pub(crate) tone: Tone,
    /// Whether its dot pulses: only while the runtime runs.
    pub(crate) live: bool,
    /// Dashed while the state is not proven.
    pub(crate) look: Look,
    /// Whether the program runs.
    pub(crate) running: bool,
    /// Whether the program was started: it runs, is held, or stopped on a fault.
    pub(crate) started: bool,
    /// What is wrong, when something is.
    pub(crate) trouble: Option<Trouble>,
    /// What the state means here, when the word alone does not say it.
    pub(crate) about: Option<&'static str>,
}

impl State {
    fn fixed(word: &str, tone: Tone) -> Self {
        Self {
            word: word.to_owned(),
            tone,
            live: false,
            look: Look::Normal,
            running: false,
            started: false,
            trouble: None,
            about: None,
        }
    }

    /// A state that nothing proves yet: dashed and never green.
    fn pending(word: &str) -> Self {
        Self {
            look: Look::Pending,
            ..Self::fixed(word, Tone::Neutral)
        }
    }

    fn running() -> Self {
        Self {
            live: true,
            running: true,
            started: true,
            ..Self::fixed(texts::RUNNING, Tone::Ok)
        }
    }

    fn stopped() -> Self {
        Self::fixed(texts::STOPPED, Tone::Neutral)
    }

    /// A runtime whose program state the panel cannot know, and why.
    fn unknown(word: &str, trouble: Trouble) -> Self {
        Self {
            tone: Tone::Warning,
            trouble: Some(trouble),
            ..Self::pending(word)
        }
    }

    fn fault(word: &str, trouble: Trouble) -> Self {
        Self {
            trouble: Some(trouble),
            ..Self::fixed(word, Tone::Error)
        }
    }

    /// The simulator that reported itself without a program state: its own word names its
    /// lifecycle, and a word about its connections comes from a program that runs.
    fn of_simulator(word: &str) -> Self {
        match word.trim().to_ascii_lowercase().as_str() {
            "stopped" => Self::stopped(),
            "pending" | "starting" | "" => Self::pending(texts::STARTING),
            "unknown" => Self::pending(texts::UNKNOWN),
            _ => Self::running(),
        }
    }
}

/// The state of a runtime (specification 25 §5.1, §5.5 and §6.5): the managed runtime's lifecycle,
/// the simulator's, why the runtime could not be asked, and the program state that its `status`
/// names. The states of its devices are not in it.
pub(crate) fn state(subject: &Subject<'_>) -> State {
    if let Some(step) = subject.transition {
        return match step {
            Transition::Stopping => State::pending(texts::STOPPING),
            // The start goes on by itself once the compiler is there.
            _ if subject.preparing_compiler => State {
                about: Some(sentences::PREPARING_COMPILER),
                ..State::pending(texts::PREPARING_COMPILER)
            },
            Transition::Starting => State::pending(texts::STARTING),
            Transition::Restarting => State::pending(texts::RESTARTING),
        };
    }
    match subject.owner {
        Owner::Managed(managed) => match managed.state {
            ManagedState::Stopped if subject.failed_start.is_some() => {
                return State::fault(words::DID_NOT_START, Trouble::NotStarted)
            }
            ManagedState::Stopped => return State::stopped(),
            ManagedState::Starting => return State::pending(texts::STARTING),
            ManagedState::Stopping => return State::pending(texts::STOPPING),
            ManagedState::Unavailable if managed.ports.is_some() => {
                return State::unknown(words::PORT_IN_USE, Trouble::NotStarted)
            }
            ManagedState::Unavailable => {
                return State::unknown(words::NO_ANSWER, Trouble::Unanswered)
            }
            // Its process runs; its `status` says whether its program does.
            ManagedState::Running => {
                return match subject.contact {
                    Contact::Answered(status) if status.state.is_some() => of_program(status),
                    _ => State::running(),
                }
            }
        },
        Owner::Simulator if !subject.simulator_answered => {
            if subject.simulator_failed {
                return State::fault(words::DID_NOT_START, Trouble::NotStarted);
            }
            return match subject.simulator {
                SimulatorState::Running => State::running(),
                SimulatorState::Starting => State::pending(texts::STARTING),
                SimulatorState::NotStarted if subject.failed_start.is_some() => {
                    State::fault(words::DID_NOT_START, Trouble::NotStarted)
                }
                SimulatorState::NotStarted => State {
                    about: Some(if subject.simulates_another {
                        sentences::SIMULATES_ANOTHER
                    } else {
                        sentences::SIMULATOR
                    }),
                    ..State::stopped()
                },
            };
        }
        Owner::Simulator | Owner::Session => {}
    }
    match subject.contact {
        Contact::AuthFailed(AuthFailure::Missing) => {
            State::unknown(words::LOGIN_REQUIRED, Trouble::TokenMissing)
        }
        Contact::AuthFailed(AuthFailure::Rejected) => {
            State::unknown(words::LOGIN_REQUIRED, Trouble::TokenRejected)
        }
        Contact::UnknownCertificate(certificate) => {
            State::unknown(words::NOT_TRUSTED, Trouble::UnknownCertificate(certificate))
        }
        Contact::Unreachable => State::unknown(words::NOT_REACHABLE, Trouble::Unreachable),
        Contact::Unanswered => State::unknown(words::NO_ANSWER, Trouble::Unanswered),
        Contact::Answered(status) if status.state.is_some() => of_program(status),
        Contact::Answered(_) | Contact::NotAsked | Contact::NoEndpoint => {
            if subject.owner == Owner::Simulator {
                return State::of_simulator(subject.own_word);
            }
            if matches!(subject.contact, Contact::Answered(_)) {
                return State {
                    about: Some(sentences::STATE_NOT_REPORTED),
                    ..State::pending(texts::UNKNOWN)
                };
            }
            State {
                about: Some(if subject.announced {
                    sentences::ANNOUNCED
                } else if subject.endpoint.is_some() {
                    sentences::SEEN_BY_ANOTHER
                } else {
                    sentences::NO_ADDRESS
                }),
                ..State::pending(words::NOT_ASKED)
            }
        }
    }
}

/// The state that a runtime's `status` names.
fn of_program(status: &RuntimeStatus) -> State {
    match status.state {
        Some(ProgramState::Running) => State::running(),
        Some(ProgramState::Stopped) if status.has_no_program() => State {
            about: Some(sentences::NO_PROGRAM),
            ..State::fixed(crate::texts::controller::NO_PROGRAM, Tone::Neutral)
        },
        Some(ProgramState::Stopped) => State::stopped(),
        Some(ProgramState::Faulted) => State {
            started: true,
            ..State::fault(words::FAULT, Trouble::Faulted)
        },
        Some(ProgramState::Paused) => State {
            started: true,
            about: Some(sentences::PAUSED),
            ..State::fixed(texts::PAUSED, Tone::Warning)
        },
        Some(ProgramState::Ready) => State {
            about: Some(sentences::READY),
            ..State::fixed(texts::READY, Tone::Neutral)
        },
        Some(ProgramState::Boot) => State::pending(texts::STARTING),
        None => State::pending(texts::UNKNOWN),
    }
}

/// A detail as the panel words it: without the prefix that says where a configuration comes from,
/// `Configured in …;` or `Loaded from project files;`, and with a driver's own name for one of its
/// steps in plain words.
pub(crate) fn clean_detail(detail: &str) -> String {
    const LOADED: &str = "loaded from project files;";
    let detail = detail.trim();
    let lower = detail.to_ascii_lowercase();
    let rest = if lower.starts_with("configured in ") {
        detail.split_once(';').map_or(detail, |(_, rest)| rest)
    } else if lower.starts_with(LOADED) {
        detail.get(LOADED.len()..).unwrap_or(detail)
    } else {
        detail
    };
    let rest = rest.trim();
    sentences::driver_step(rest).unwrap_or(rest).to_owned()
}

/// Milliseconds with three significant digits at most, without trailing zeros: `4.2`, `1.02`,
/// `10`.
pub(crate) fn format_ms(ms: f64) -> String {
    let text = if ms >= 100.0 {
        format!("{ms:.0}")
    } else if ms >= 10.0 {
        format!("{ms:.1}")
    } else {
        format!("{ms:.2}")
    };
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

fn row(label: &str, value: impl Into<String>) -> Row {
    Row {
        label: label.to_owned(),
        value: value.into(),
        tone: None,
        wide: false,
        copy: None,
    }
}

/// The address that reaches the runtime from elsewhere. A local control socket reaches it from
/// this computer only, and is nothing that the user types or needs.
fn address_row(endpoint: Option<&str>) -> Option<Row> {
    let address = address::host_and_port(endpoint?)?;
    Some(Row {
        copy: Some(address.clone()),
        ..row(texts::ROW_ADDRESS, address)
    })
}

/// The facts below the tiles: where the runtime is reached, what its computer is, how fast it
/// simulates, and what the user may do with it. The line under its name says where it runs.
fn inspector_rows(
    speed: Option<&str>,
    endpoint: Option<&str>,
    place: Place<'_>,
    icon: RuntimeIcon,
    status: Option<&RuntimeStatus>,
) -> Vec<Row> {
    let mut rows: Vec<Row> = address_row(endpoint).into_iter().collect();
    if let Some(hardware) = place.hardware.filter(|_| icon == RuntimeIcon::Computer) {
        rows.push(row(texts::ROW_HARDWARE, hardware));
    }
    if let Some(speed) = speed {
        rows.push(row(texts::ROW_SPEED, speed));
    }
    if let Some(container) = named_container(place) {
        rows.push(row(texts::ROW_CONTAINER, container));
    }
    // Everybody may do everything until somebody limits it, and only the limit is worth a line.
    if let Some((status, role)) = status
        .and_then(|status| Some((status, status.role?)))
        .filter(|(status, _)| !status.may_force)
    {
        rows.push(row(
            texts::ROW_ACCESS,
            sentences::limited_access(role.as_str(), status.may_write),
        ));
    }
    rows
}

fn hover_rows(
    runtime: &topology::Runtime,
    state: &State,
    speed: Option<&str>,
    address: Option<&str>,
    place: Place<'_>,
    detail: &str,
) -> Vec<Row> {
    let mut rows = vec![row(texts::ROW_STATE, state.word.clone())];
    if let Some(speed) = speed {
        rows.push(row(texts::ROW_SPEED, speed));
    }
    if let Some(address) = address {
        rows.push(row(texts::ROW_ADDRESS, address));
    }
    rows.push(row(
        texts::ROW_CONNECTIONS,
        runtime.endpoints.len().to_string(),
    ));
    if let Some(container) = named_container(place) {
        rows.push(row(texts::ROW_CONTAINER, container));
    }
    if !detail.is_empty() {
        rows.push(row(texts::ROW_DETAIL, detail));
    }
    rows
}
