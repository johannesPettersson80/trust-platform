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

mod state;

use std::path::PathBuf;

use trust_runtime::config::fleet_manifest::FleetStartFailure;
use trust_runtime_client::{TargetProbe, VersionAdvice};

use self::state::{state, State};
use super::chips;
use super::lifecycle::{self, Contact, Owner, Subject};
use super::list;
use super::refused;
use super::slots;
use super::states;
use super::status::RuntimeStatus;
use super::story::{self, Trouble};
use super::types::{
    Action, Emphasis, Inspector, ItemId, Pill, Problem, Row, Runtime, RuntimeIcon, Section, Tone,
    Wrong,
};
use super::updating;
use crate::address;
use crate::controller::{names, Transition};
use crate::gather::Reach;
use crate::inputs::Facts;
use crate::request::RunMode;
use crate::texts::cards;
use crate::texts::computers as computer_texts;
use crate::texts::graph as texts;
use crate::texts::states as words;
use crate::texts::story as sentences;
use crate::topology::{self, RuntimeOrigin, Topology};

/// Where a runtime is drawn, beside the panel's other runtimes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Place<'a> {
    /// The heading of its computer.
    pub(crate) computer: &'a str,
    /// The identity of its computer.
    pub(crate) item: &'a ItemId,
    /// Whether its computer is a chip.
    pub(crate) chip: bool,
    /// The container it runs in.
    pub(crate) container: Option<&'a str>,
    /// The address of its computer, unless that is this one.
    pub(crate) site: Option<&'a str>,
    /// Whether it runs on the computer that the user sits at.
    pub(crate) here: bool,
    /// The operating system of its computer, such as `windows`; empty while nobody knows it, and for a
    /// chip.
    pub(crate) system: &'a str,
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
            let name = name(runtime, facts).to_lowercase();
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
    let base_name = called(runtime, owner, endpoint.as_deref(), facts);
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
    let mut state = state(&subject);
    if owner == Owner::Simulator && state.trouble.is_none() {
        let what_it_is = sentences::simulator(subject.reaches_devices);
        state.about.get_or_insert(what_it_is);
    }
    let status = match contact {
        Contact::Answered(status) => Some(status),
        _ => None,
    };
    let icon = icon(owner, endpoint.as_deref(), facts);
    let address = endpoint.as_deref().and_then(address::host_and_port);
    let speed = (owner == Owner::Simulator && state.running)
        .then_some(facts.simulator_speed_text.trim())
        .filter(|speed| !speed.is_empty());
    let mut primary = lifecycle::primary_actions(&subject);
    // The update the runtime and this tool need when their versions differ (specification 34
    // TARGET-05).
    let advice = status
        .and_then(|status| status.version.as_deref())
        .and_then(|version| VersionAdvice::for_versions(facts.tool_version, version));
    let update = updating::offered(advice.as_ref(), status, place, &name, endpoint.as_deref());
    let mut secondary = lifecycle::secondary_actions(&subject, runtime.run_target, update);
    let problem = state.trouble.map(|trouble| {
        let reason = if owner == Owner::Simulator && trouble == Trouble::NotStarted {
            facts.simulator_failure.clone()
        } else {
            // A runtime that draws no picture of itself, such as a chip, names its fault in its `status`.
            let fault = status.filter(|_| trouble == Trouble::Faulted);
            let fault = fault.and_then(|status| status.fault.as_deref());
            sentences::sentence(&clean_detail(&runtime.detail))
                .or_else(|| sentences::sentence(fault?))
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
        let anew = endpoint
            .as_deref()
            .filter(|_| matches!(trouble, Trouble::TokenMissing | Trouble::TokenRejected))
            .and_then(|endpoint| updating::anew(endpoint, facts));
        let token = match (&anew, place.chip) {
            (Some(_), _) => sentences::TOKEN_OF_A_CHIP_HERE,
            (None, true) => sentences::TOKEN_OF_A_CHIP,
            (None, false) => sentences::TOKEN_WHERE,
        };
        let mut problem = story::runtime_problem(
            trouble,
            reason.as_deref(),
            address.as_deref(),
            token,
            silent_for.copied(),
            &actions,
        );
        problem.fix.extend(anew);
        problem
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
    let next = next_step(&state, [&primary, &secondary], problem.as_ref());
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
    // On this computer an address says nothing that the user needs.
    let address = address.filter(|_| !place.here);
    let elsewhere = endpoint.as_deref().filter(|_| !place.here);
    Runtime {
        list: list::runtime_cells(&list::RuntimeCells {
            name: &name,
            state: &state.word,
            address: address.as_deref(),
            computer: place.computer,
            detail: &detail,
            version: status.and_then(|status| status.version.as_deref()),
            platform: status.and_then(|status| status.platform.as_deref()),
        }),
        inspector: Inspector {
            kind: texts::RUNTIME_KIND.to_owned(),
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
                rows: inspector_rows(speed, elsewhere, place, status),
            }],
            settings: false,
            activity: false,
        },
        context_menu: lifecycle::context_menu(&subject, runtime.run_target),
        slot: slots::of_runtime(
            &id,
            &name,
            subject
                .heard
                .then_some(computer_texts::ADD_THE_RUNTIME_FIRST),
        ),
        sub: sub(owner, place, subject.reaches_devices),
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
        wrong: mistake.map(|mistake| Wrong {
            text: sentences::mistake_in(&mistake.file, None, refused::is_missing(&mistake.message)),
            tone: Tone::Error,
        }),
        restart_to_apply: runtime.restart_to_apply,
        folder,
        system: place.system.to_ascii_lowercase(),
        run_target: runtime.run_target,
        connections: Vec::new(),
        branches: Vec::new(),
        built_in: Vec::new(),
        services: Vec::new(),
        next,
        dimmed: false,
        hidden: false,
    }
}

/// What stands under the name: what the simulator is for, or that it `reaches_devices` of the
/// project, and the container of a runtime in one. The frame around the card says where it runs.
fn sub(owner: Owner<'_>, place: Place<'_>, reaches_devices: bool) -> Option<String> {
    if owner == Owner::Simulator {
        let hardware = if reaches_devices {
            texts::REACHES_REAL_DEVICES
        } else {
            texts::TRY_YOUR_PROGRAM
        };
        return Some(hardware.to_owned());
    }
    named_container(place).map(texts::in_container)
}

/// The button of the state on the card, out of everything that the panel of a runtime offers: what
/// helps, the start of its program, or the stop of one that runs (specification 25 §5.5). Where it
/// cannot be used now it is there too, grey, and says why. A certificate is compared in the panel, and
/// a runtime that does not answer is asked again by itself. One whose program's state nobody knows has
/// no button: whether its program starts or stops is not known either.
fn next_step(
    state: &State,
    [primary, secondary]: [&[Action]; 2],
    problem: Option<&Problem>,
) -> Option<Action> {
    const FIRST: [&str; 10] = [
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
    const AFTER_A_FAULT: [&str; 3] = ["restart", "program_start", "start"];
    const WHILE_IT_RUNS: [&str; 2] = ["stop", "program_stop"];
    const GREY: [&str; 7] = [
        "start",
        "stop",
        "restart",
        "program_start",
        "program_stop",
        "program_resume",
        "transfer",
    ];
    if state.is_unknown() {
        return None;
    }
    let all = || {
        let fixes = problem.into_iter().flat_map(|problem| &problem.fix);
        primary.iter().chain(fixes)
    };
    let offered = |id: &&str| all().find(|action| action.id == **id && action.enabled);
    if state.trouble == Some(Trouble::Faulted) {
        // Only what starts the program again helps, so that nothing else takes its place, not even the
        // `Stop` that a program after a fault still has in the panel.
        let grey = |id: &&str| all().chain(secondary).find(|action| action.id == **id);
        let next = AFTER_A_FAULT.iter().find_map(offered);
        return next
            .or_else(|| AFTER_A_FAULT.iter().find_map(grey))
            .cloned();
    }
    let mut first = FIRST.iter().filter_map(offered);
    let next = first
        .find(|action| action.emphasis == Emphasis::Primary)
        .or_else(|| WHILE_IT_RUNS.iter().find_map(offered));
    let has_button = matches!(state.trouble, None | Some(Trouble::NotStarted));
    next.or_else(|| all().find(|action| has_button && GREY.contains(&action.id.as_str())))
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
        debugging: endpoint
            .is_some_and(|endpoint| facts.debugged.iter().any(|debugged| debugged == endpoint)),
        source: match owner {
            Owner::Managed(managed) => facts
                .managed_sources
                .get(&managed.name)
                .map(PathBuf::as_path),
            Owner::Simulator | Owner::Session => None,
        },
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
        heard: runtime.origin == RuntimeOrigin::Discovered,
        announced: runtime.origin == RuntimeOrigin::Discovered && runtime.announced.is_some(),
        reaches_devices: runtime.endpoints.iter().any(|endpoint| {
            (endpoint.still_runs || !endpoint.is_off())
                && states::is_real(&endpoint.protocol, endpoint.params.as_ref())
        }),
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
    let (contact, endpoint) = contact(runtime, owner, facts);
    let name = called(runtime, owner, endpoint.as_deref(), facts);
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

/// Whether the runtime's program has its devices, or `None` while nothing proves it: its connections then
/// claim neither (specification 25 §5.5). One that is paused has them, and its outputs keep their values.
pub(crate) fn runs_known(runtime: &topology::Runtime, facts: &Facts) -> Option<bool> {
    let state = own_state(runtime, facts);
    state
        .proven
        .then_some(state.started && state.trouble.is_none())
}

/// Whether the runtime itself says nothing here: nothing answers, it asks for its token or shows a
/// certificate that nobody trusts yet, or nobody has asked it. What is known of its devices then comes
/// from another runtime or from an earlier answer.
pub(crate) fn says_nothing(runtime: &topology::Runtime, facts: &Facts) -> bool {
    let state = own_state(runtime, facts);
    state.word == words::NOT_ASKED
        || matches!(
            state.trouble,
            Some(
                Trouble::Unreachable
                    | Trouble::Unanswered
                    | Trouble::TokenMissing
                    | Trouble::TokenRejected
                    | Trouble::UnknownCertificate(_)
            )
        )
}

/// Shows on the canvas which runtime is the run target, once there are two to tell apart
/// (specification 25 §5.7).
pub(crate) fn sign_run_target(computers: &mut [super::types::Computer]) {
    let several = computers
        .iter()
        .map(|computer| computer.runtimes.len())
        .sum::<usize>()
        > 1;
    for runtime in computers
        .iter_mut()
        .flat_map(|computer| &mut computer.runtimes)
    {
        runtime.run_target &= several;
    }
}

/// The kind icon: the simulator, the truST firmware of a chip when the runtime reports a chip as
/// its platform, else a runtime on a computer.
fn icon(owner: Owner<'_>, endpoint: Option<&str>, facts: &Facts) -> RuntimeIcon {
    let chip = endpoint.and_then(|endpoint| chips::at(endpoint, facts));
    match (owner, chip) {
        (Owner::Simulator, _) => RuntimeIcon::Simulator,
        (_, Some(_)) => RuntimeIcon::Chip,
        _ => RuntimeIcon::Computer,
    }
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

/// The name of `runtime` everywhere on the page (specification 25 §5.1).
pub(crate) fn name(runtime: &topology::Runtime, facts: &Facts) -> String {
    let owner = owner(runtime, facts);
    let (_, endpoint) = contact(runtime, owner, facts);
    called(runtime, owner, endpoint.as_deref(), facts)
}

/// What the runtime of `owner` at `endpoint` is called: by the name that the user gave it or that it had
/// when it was added, which is kept by its address, else by its own. What a program calls its resource
/// changes with every download, and the name of a card does not.
fn called(
    runtime: &topology::Runtime,
    owner: Owner<'_>,
    endpoint: Option<&str>,
    facts: &Facts,
) -> String {
    let kept = endpoint
        .filter(|_| owner == Owner::Session)
        .and_then(|endpoint| facts.labels.get(endpoint))
        .map(|label| label.trim())
        .filter(|label| !label.is_empty());
    kept.map_or_else(|| display_name(runtime, owner), str::to_owned)
}

/// The name that a runtime has itself: `Simulator` for the simulator, whatever its Structured Text
/// resource is called (specification 25 §5.6), and `Runtime` for one without a name.
fn display_name(runtime: &topology::Runtime, owner: Owner<'_>) -> String {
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
/// §5.9): a managed runtime's own; and the open project for the simulator, for every runtime that has it
/// or runs it as the run target, and for one without a program, whose first one comes from here. A runtime
/// of another project has none here.
pub(crate) fn folder(
    runtime: &topology::Runtime,
    facts: &Facts,
    endpoint: Option<&str>,
) -> Option<PathBuf> {
    match owner(runtime, facts) {
        Owner::Managed(managed) => facts.managed_folders.get(&managed.name).cloned(),
        Owner::Simulator => facts.project_folder.clone(),
        Owner::Session => {
            let here = endpoint.is_some_and(|endpoint| {
                let status = facts.statuses.get(endpoint);
                facts.with_the_project.contains(endpoint)
                    || status.is_some_and(RuntimeStatus::has_no_program)
            });
            let here = here || !facts.separate_project && is_project(runtime, facts, endpoint);
            facts.project_folder.clone().filter(|_| here)
        }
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
        link: None,
    }
}

/// The address that reaches the runtime from elsewhere. What reaches it from this computer only is
/// nothing that the user types or needs: a local control socket, and the loopback address of a
/// runtime that runs `here`.
fn address_row(endpoint: Option<&str>, here: bool) -> Option<Row> {
    let endpoint = endpoint.filter(|endpoint| !(here && address::on_this_computer(endpoint)))?;
    let address = address::host_and_port(endpoint)?;
    Some(Row {
        copy: Some(address.clone()),
        ..row(texts::ROW_ADDRESS, address)
    })
}

/// The facts below the tiles: where the runtime runs and is reached, how fast it simulates, and what
/// the user may do with it.
fn inspector_rows(
    speed: Option<&str>,
    endpoint: Option<&str>,
    place: Place<'_>,
    status: Option<&RuntimeStatus>,
) -> Vec<Row> {
    let mut rows = vec![Row {
        link: Some(place.item.clone()),
        ..row(cards::RUNS_ON, place.computer)
    }];
    rows.extend(address_row(endpoint, place.here));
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
