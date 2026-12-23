//! The connections of every runtime (specification 25 §5.2, §5.4, §5.5, §5.8 and §5.13). Each
//! is a pill on its runtime with the protocol, its own name, a status dot, the role word of
//! today's tiles and the `DRAFT` and `Disabled` marks, and an inspector titled with its name that
//! says what its state means, what is wrong and what helps, and what it is set to.
//!
//! - `fields`: the summary of the settings from the catalog of the connection's runtime
//!   (`forms::Catalog`), with each protocol's allowlist and product labels; a secret only says
//!   whether it is set.
//! - `servers`: where a server listens, its clients, what proves it and what it exposes.
//! - `clients`: a device whose variables the program reads: the way there and the variables.
//! - `live`: the connector rows, the live values, the last time seen and the response time.
//! - `same_inputs`: that another device fills some of the inputs too, and whose values count.
//! - `sockets`: a socket block's link name and latest error.
//!
//! `Test` needs the connection's runtime to answer; otherwise it stays visible but disabled with
//! its reason.

mod clients;
mod fields;
mod live;
mod same_inputs;
mod servers;
mod sockets;
mod terminals;

pub(crate) use clients::signals;

use std::collections::BTreeMap;

use serde_json::{json, Value};

use super::devices;
use super::health;
use super::lifecycle::Owner;
use super::list;
use super::refused;
use super::runtimes;
use super::states::{self, Reported};
use super::story::{self, Evidence};
use super::types::{
    Action, Computer, Confirm, Connection, Emphasis, Inspector, ItemId, Op, Pill, Row, RuntimeIcon,
    Section, Tone, UiOp,
};
use crate::address::without_scheme;
use crate::in_use::{Change, InUse};
use crate::inputs::Facts;
use crate::panes::browse as browse_pane;
use crate::panes::forms::{self, Catalog, CatalogProtocol, FormRequest, RuntimeSetup};
use crate::request::IoValue;
use crate::session;
use crate::texts::browse as browse_texts;
use crate::texts::cards;
use crate::texts::connections::{self as texts, protocol_name};
use crate::texts::forms as form_texts;
use crate::texts::graph;
use crate::texts::loss::Loss;
use crate::texts::settings::project_elsewhere;
use crate::texts::story as story_texts;
use crate::topology::{self, Endpoint, Topology};
use live::Live;

pub(crate) use live::{last_seen, response_time};

/// The protocols whose values are the simulator's process image.
const PROCESS_IMAGE: [&str; 2] = ["simulated", "loopback"];

/// What a runtime reports about a driver that works.
const HEALTHY: &str = "Driver is healthy.";

/// The actions of a runtime that let its program run.
const STARTS: [&str; 3] = ["start", "program_start", "program_resume"];

/// What the connections are drawn from besides the topology.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Context<'a> {
    /// What the view reads beside the topology.
    pub(crate) facts: &'a Facts,
    /// The simulator's current I/O values.
    pub(crate) io_values: &'a [IoValue],
    /// The time of the view, in milliseconds since the Unix epoch.
    pub(crate) now_ms: u64,
}

impl<'a> Context<'a> {
    /// The context of one view.
    pub(crate) fn new(facts: &'a Facts, io_values: &'a [IoValue], now_ms: u64) -> Self {
        Self {
            facts,
            io_values,
            now_ms,
        }
    }
}

/// The runtime that a connection belongs to.
#[allow(
    clippy::struct_excessive_bools,
    reason = "the flags are independent facts of the runtime"
)]
pub(crate) struct Owning {
    /// The runtime's identity.
    id: ItemId,
    /// The name its card shows.
    name: String,
    /// Whether a device can be asked from where its program reaches it: the runtime answers, or it
    /// belongs to this computer, which then asks itself, also before anything was started.
    asks: bool,
    /// Whether it answered, so that it can be asked about the connections of its program.
    answers: bool,
    /// Whether its program runs, when its state is proven (`runtimes::runs_known`).
    runs: Option<bool>,
    /// Whether the runtime itself says nothing here (`runtimes::says_nothing`).
    silent: bool,
    /// Whether its program stopped on a fault.
    faulted: bool,
    /// Whether the simulator owns it, so that the simulator's I/O values are its own.
    simulator: bool,
    /// Whether its project is on this computer.
    here: bool,
    /// Whether it is the truST of a chip, which gets its devices with its program.
    chip: bool,
    /// The devices of each client of its program, by their names.
    servers: BTreeMap<String, Vec<String>>,
    /// What a device says whose inputs another one fills too, by the device's ID.
    same_inputs: BTreeMap<String, String>,
    /// How it puts saved settings to use.
    used: InUse,
    /// The runtime's own start, which connects its devices.
    start: Option<Action>,
}

/// Fills every runtime card of `computers` with the connections of its runtime.
pub(crate) fn fill(
    computers: &mut [Computer],
    topology: &Topology,
    context: &Context<'_>,
    catalog_for: impl Fn(&topology::Runtime) -> Option<Catalog>,
) {
    let runtimes: BTreeMap<&str, &topology::Runtime> = topology
        .runtimes()
        .map(|runtime| (runtime.id.as_str(), runtime))
        .collect();
    for card in computers
        .iter_mut()
        .flat_map(|computer| computer.runtimes.iter_mut())
    {
        let Some(runtime) = runtimes.get(card.id.as_str()) else {
            continue;
        };
        let owning = Owning {
            id: card.id.clone(),
            name: card.name.clone(),
            asks: crate::actions::write::can_ask(card),
            answers: card.answers && card.control_endpoint.is_some(),
            runs: runtimes::runs_known(runtime, context.facts),
            silent: runtimes::says_nothing(runtime, context.facts),
            faulted: card.started && card.state.tone == Tone::Error,
            simulator: runtimes::owner(runtime, context.facts) == Owner::Simulator,
            here: card.folder.is_some(),
            chip: card.icon == RuntimeIcon::Chip,
            servers: servers_of(runtime),
            same_inputs: same_inputs::of(runtime),
            used: InUse::of_card(card),
            start: card
                .inspector
                .primary
                .iter()
                .find(|action| action.enabled && STARTS.contains(&action.id.as_str()))
                .cloned(),
        };
        let catalog = catalog_for(runtime);
        card.connections = runtime
            .endpoints
            .iter()
            .map(|endpoint| connection(endpoint, &owning, catalog.as_ref(), context))
            .collect();
    }
}

/// The devices of each client of `runtime`, by the names of their cards.
fn servers_of(runtime: &topology::Runtime) -> BTreeMap<String, Vec<String>> {
    let mut servers: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for endpoint in &runtime.endpoints {
        let protocol = endpoint.protocol.trim();
        if topology::is_client(protocol) {
            let address = endpoint.address.as_deref();
            let name = cards::card_name(&display_name(endpoint), protocol, address);
            servers.entry(protocol.to_owned()).or_default().push(name);
        }
    }
    servers
}

/// The name a connection is shown with: `Simulated I/O` and `Loopback I/O` for local I/O, whose
/// role the band shows (specification 25 §5.7), else its own name or its protocol.
pub(crate) fn display_name(endpoint: &Endpoint) -> String {
    let protocol = endpoint.protocol.trim().to_ascii_lowercase();
    if PROCESS_IMAGE.contains(&protocol.as_str()) {
        return protocol_name(&protocol);
    }
    if let Some(name) = sockets::name(endpoint) {
        return name;
    }
    let name = endpoint.name.trim();
    if name.is_empty() {
        protocol.replace('_', " ")
    } else {
        name.to_owned()
    }
}

/// A row without a tone, a copy button, a link or the whole width.
pub(crate) fn row(label: &str, value: impl Into<String>) -> Row {
    Row {
        label: label.to_owned(),
        value: value.into(),
        tone: None,
        wide: false,
        copy: None,
        link: None,
    }
}

/// What one connection shows.
struct Shown {
    /// Its identity.
    id: ItemId,
    /// Its name.
    name: String,
    /// Its protocol's product name.
    protocol_name: String,
    /// The product word of its health.
    state_word: String,
    /// Its dot's tone.
    dot: Tone,
    /// Whether its dot pulses: only while it is connected.
    live: bool,
}

/// The pill of the connection that a runtime `used` last, on the runtime `owning`, whose catalog is
/// `catalog`.
fn connection(
    used: &Endpoint,
    owning: &Owning,
    catalog: Option<&Catalog>,
    context: &Context<'_>,
) -> Connection {
    let protocol = used.protocol.trim();
    // What belongs to the computer of a run target may be off here and on there for good.
    let follows = topology::is_device(protocol) || !owning.used.has_a_copy();
    let switched = used.as_switched(follows);
    let endpoint = &*switched;
    let role = endpoint.role.as_deref().unwrap_or_default().trim();
    let health = endpoint.health.trim();
    let lost = loss(endpoint);
    let reported = Reported {
        protocol,
        role,
        health,
        runs: owning.runs,
        silent: owning.silent,
        simulator: owning.simulator,
        lost: lost.is_some(),
    };
    let mut state = states::connection(reported);
    if state.tone == Tone::Ok && servers::lets_nobody_in(protocol, endpoint.params.as_ref()) {
        state = Pill {
            word: texts::NOBODY_MAY_CONNECT.to_owned(),
            tone: Tone::Warning,
            live: false,
        };
    }
    let shown = shown(endpoint, &state);
    let schema = catalog.and_then(|catalog| catalog.protocol(protocol));
    let io_values: &[IoValue] =
        if owning.simulator && PROCESS_IMAGE.contains(&protocol) && is_connected(health) {
            context.io_values
        } else {
            &[]
        };
    let live = Live::of(endpoint, io_values, context.now_ms);
    let waits = waits(used, reported, owning);
    let detail = said(
        endpoint,
        reported,
        lost,
        &owning.name,
        schema,
        waits.as_ref().map(|(text, _)| text.as_str()),
    );
    let values = live.values_cell();
    Connection {
        list: list::cells(
            "connection",
            [
                (list::KIND, Some(graph::KIND_CONNECTION)),
                (list::NAME, Some(shown.name.as_str())),
                (list::STATE, Some(shown.state_word.as_str())),
                (list::ADDRESS, endpoint.address.as_deref()),
                (list::TYPE, Some(shown.protocol_name.as_str())),
                (list::BELONGS_TO, Some(owning.name.as_str())),
                (list::DETAIL, Some(detail.as_str())),
                (list::VALUES, values.as_deref()),
                (list::LAST_SEEN, live.last_seen.as_deref()),
                (list::RESPONSE_TIME, live.response_time.as_deref()),
            ],
        ),
        inspector: inspector(
            endpoint,
            owning,
            schema,
            &shown,
            (reported, lost, waits),
            &live,
        ),
        protocol: protocol.to_owned(),
        params: endpoint.settings().cloned(),
        link: sockets::link(endpoint).filter(|_| owning.answers),
        live: shown.live,
        address: place(endpoint).map(str::to_owned),
        state,
        detail: Some(detail).filter(|detail| !detail.is_empty()),
        marks: health::connection_marks(protocol, role, health),
        still_runs: endpoint.still_runs,
        subdevices: endpoint
            .children
            .iter()
            .map(|child| devices::subdevice_id(&endpoint.id, &child.id))
            .collect(),
        dimmed: false,
        hidden: false,
        dot: shown.dot,
        id: shown.id,
        name: shown.name,
        protocol_name: shown.protocol_name,
    }
}

/// How the device got lost, while its runtime reports that something is wrong with it. The runtime
/// of a PLC or a server says itself whether it is connected; a driver says only what went wrong.
fn loss(endpoint: &Endpoint) -> Option<Loss> {
    let protocol = endpoint.protocol.trim();
    let health = endpoint.health.trim();
    if clients::does_not_know_trust(endpoint).is_some() || terminals::trouble(endpoint).is_some() {
        return None;
    }
    let own_word = topology::is_client(protocol) || states::is_socket(protocol);
    if !health.eq_ignore_ascii_case("error")
        && (own_word || !health.eq_ignore_ascii_case("degraded"))
    {
        return None;
    }
    let cause = endpoint
        .live
        .as_ref()
        .and_then(|live| live.get("cause")?.as_str());
    match cause {
        None | Some("" | "None" | "Other") => Loss::of_words(&own_words(endpoint)),
        Some(cause) => Loss::of_cause(cause),
    }
}

/// What the runtime itself says about a failure.
fn own_words(endpoint: &Endpoint) -> String {
    sockets::reason(endpoint).unwrap_or_else(|| endpoint.detail.clone())
}

/// What a connection has to say beside its state, in one sentence: what it `waits` for, how its device
/// got `lost`, else what its runtime reported, unless that only repeats that all is well.
fn said(
    endpoint: &Endpoint,
    reported: Reported<'_>,
    lost: Option<Loss>,
    runtime: &str,
    schema: Option<&CatalogProtocol>,
    waits: Option<&str>,
) -> String {
    if let (Some(refusal), "refused") = (&endpoint.refusal, reported.health) {
        return refused::reason(refusal, schema);
    }
    if let Some(waits) = waits.filter(|_| states::waits_for_restart(reported)) {
        return waits.to_owned();
    }
    if let Some(about) = story::connection_about(reported, runtime) {
        return about;
    }
    if let Some(lost) = lost {
        return lost.title(reported.protocol);
    }
    if let Some(trouble) = terminals::trouble(endpoint) {
        return trouble.reason;
    }
    let detail = runtimes::clean_detail(&endpoint.detail);
    if is_connected(&endpoint.health) && detail.eq_ignore_ascii_case(HEALTHY) {
        String::new()
    } else {
        detail
    }
}

fn is_disabled(health: &str) -> bool {
    health.trim().eq_ignore_ascii_case("disabled")
}

fn is_connected(health: &str) -> bool {
    health.trim().eq_ignore_ascii_case("connected")
}

/// What `endpoint` shows: its name, its protocol's product name, the product word of its health, and
/// its dot, which pulses only while it is connected and no draft.
fn shown(endpoint: &Endpoint, state: &Pill) -> Shown {
    let protocol = endpoint.protocol.trim();
    Shown {
        id: ItemId(endpoint.id.clone()),
        name: display_name(endpoint),
        protocol_name: protocol_name(protocol),
        state_word: state.word.clone(),
        dot: state.tone,
        live: state.live,
    }
}

/// The connection's inspector: what its state means here, what is wrong and what helps, its
/// actions, the facts that matter most, and the summary of its settings.
#[allow(
    clippy::too_many_lines,
    reason = "one panel in the order in which it is read; its parts share the facts that it settles first"
)]
fn inspector(
    endpoint: &Endpoint,
    owning: &Owning,
    schema: Option<&CatalogProtocol>,
    shown: &Shown,
    (reported, lost, waits): (Reported<'_>, Option<Loss>, Option<Waits>),
    live: &Live,
) -> Inspector {
    let protocol = endpoint.protocol.trim();
    // The variables of a client belong to the program, and so does everything that a chip has: only the
    // project changes them.
    let elsewhere = (!owning.here && (owning.chip || topology::is_client(protocol)))
        .then(|| project_elsewhere(&owning.name));
    let editable = elsewhere.is_none();
    let form = schema.map(|_| FormRequest {
        protocol: Some(protocol.to_owned()),
        runtime: Some(owning.id.as_str().to_owned()),
        connection: Some(shown.id.as_str().to_owned()),
        ..FormRequest::default()
    });
    let facts = match schema {
        _ if clients::reads_variables(endpoint) => clients::sections(endpoint, live),
        Some(schema) => vec![
            Section {
                heading: None,
                rows: servers::rows(protocol, endpoint.params.as_ref(), endpoint.live.as_ref()),
            },
            Section {
                heading: Some(texts::SETTINGS.to_owned()),
                rows: fields::summary_rows(protocol, schema, endpoint.settings()),
            },
        ],
        None => vec![Section {
            heading: None,
            rows: sockets::rows(endpoint, live.now_ms)
                .into_iter()
                .chain(heartbeat(endpoint))
                .collect(),
        }],
    };
    let address = endpoint
        .address
        .as_deref()
        .map(str::trim)
        .filter(|address| !address.is_empty());
    let facts = with_address(facts, address, states::is_service(protocol));
    let same_inputs = owning.same_inputs.get(&endpoint.id).map(|text| Row {
        wide: true,
        ..row(texts::ROW_SAME_INPUTS, text.as_str())
    });
    let exact = lost
        .and_then(|_| exact_words(endpoint))
        .into_iter()
        .chain(same_inputs)
        .collect();
    let values = if clients::reads_variables(endpoint) {
        Vec::new()
    } else {
        live.value_rows()
    };
    let sections = in_order(facts, owning, exact, values);
    let state = Pill {
        word: shown.state_word.clone(),
        tone: shown.dot,
        live: shown.live,
    };
    let mut primary = actions(
        endpoint,
        owning,
        schema,
        &shown.id,
        &shown.name,
        form.as_ref(),
    );
    if let (Some(reason), Some(settings)) = (&elsewhere, primary.first_mut())
        && form.is_some()
    {
        *settings = grey(settings.clone(), reason);
    }
    let down = states::is_service(protocol)
        .then(|| story_texts::does_not_run(&endpoint.detail))
        .flatten();
    let unknown = clients::does_not_know_trust(endpoint)
        .map(|(reason, check)| (reason.to_owned(), check.to_owned()));
    let evidence = match (unknown.or(down), lost) {
        // The choice of the variables shows the certificate and saves it as a file; a server of the
        // runtime has its port in its settings.
        (Some((reason, check)), _) => Evidence {
            reason,
            check: Some(check),
            fix: &["browse", "settings"],
        },
        (None, Some(lost)) => Evidence {
            reason: lost.title(protocol),
            check: Some(what_helps(lost, endpoint, address, owning)),
            fix: &["diagnose", "test"],
        },
        (None, None) => terminals::trouble(endpoint).unwrap_or_else(|| Evidence {
            reason: sockets::reason(endpoint)
                .unwrap_or_else(|| runtimes::clean_detail(&endpoint.detail)),
            check: sockets::check(endpoint).or_else(|| {
                story_texts::reported_by_the_device(protocol, &endpoint.detail)
                    .then(|| story_texts::ASK_ITS_MANUAL.to_owned())
            }),
            fix: &["diagnose", "test"],
        }),
    };
    let problem = story::connection_problem(reported, &state, evidence, address, waits, &primary);
    let problem = problem.map(|mut problem| {
        if owning.faulted && fields::stops_the_program(endpoint, schema) {
            problem.text = Some(story_texts::and_stops_the_program(problem.text.as_deref()));
            problem
                .fix
                .extend(editable.then(|| refused::settings(&shown.id, Some("on_error"))));
        }
        problem
    });
    let problem = sockets::missing_entry(endpoint)
        .map(|(list, entry)| story::not_allowed(list, &entry, &shown.id, &owning.id, owning.here))
        .or(problem);
    let problem = endpoint.refusal.as_ref().map_or(problem, |refusal| {
        Some(refused::connection(
            refused::reason(refusal, schema),
            &shown.id,
            &owning.name,
            owning.runs,
        ))
    });
    let barred =
        !states::left_out(reported) && servers::lets_nobody_in(protocol, endpoint.params.as_ref());
    let problem = problem
        .filter(|_| shown.state_word != texts::NOBODY_MAY_CONNECT)
        .or_else(|| barred.then(|| refused::nobody_in(&shown.id)));
    let unchosen = lost.is_none() && editable && clients::none_chosen(endpoint);
    let problem = if unchosen && !is_disabled(reported.health) {
        let choose = primary.iter().find(|action| action.id == "browse");
        Some(story::none_chosen(
            endpoint.refusal.is_some(),
            &owning.name,
            owning.runs,
            // Where the device lists none, they are typed in its settings.
            choose
                .cloned()
                .unwrap_or_else(|| refused::settings(&shown.id, Some("points"))),
        ))
    } else {
        problem
    };
    // What the problem offers is not offered a second time below it.
    if let Some(problem) = &problem {
        primary.retain(|action| !problem.fix.iter().any(|fix| fix.id == action.id));
    }
    let about = story::connection_about(reported, &owning.name);
    let made_up = states::is_made_up(protocol, endpoint.params.as_ref());
    let more = more(owning, schema, &shown.id, &shown.name, endpoint, reported);
    let more = more.into_iter().map(|action| match &elsewhere {
        Some(reason) => grey(action, reason),
        None => action,
    });
    // What is turned off is turned on first.
    let (switch, secondary): (Vec<_>, Vec<_>) =
        more.partition(|action| action.id == "enable" && action.enabled);
    primary.splice(0..0, switch);
    // A device that waits for its runtime offers the start of it: nothing else connects it.
    if about.is_some() && !is_disabled(reported.health) {
        if states::left_out(reported) {
            primary.insert(
                0,
                action(
                    "add_runtime",
                    story_texts::ADD_A_RUNTIME,
                    Emphasis::Secondary,
                    forms::setup(RuntimeSetup::Runtime),
                ),
            );
        } else if owning.runs == Some(false) {
            primary.splice(0..0, owning.start.clone());
        }
    }
    Inspector {
        kind: cards::what(protocol),
        title: cards::card_name(&shown.name, protocol, address),
        health: Some(state),
        about: if made_up {
            Some(texts::made_up(about.as_deref()))
        } else {
            about
        },
        problem,
        tiles: story::connection_tiles(
            // One that works is seen all the time.
            live.last_seen.as_deref().filter(|_| !shown.live),
            live.response_time.as_deref(),
            endpoint.connector.as_ref(),
        ),
        primary,
        secondary,
        sections,
        settings: false,
        activity: owning.answers && sockets::link(endpoint).is_some(),
    }
}

/// What saved settings wait for, with the button that puts them to use.
type Waits = (String, Option<Action>);

/// What the saved settings of `endpoint` still wait for, while its program has none of them or earlier
/// ones (specification 25 §5.6).
fn waits(endpoint: &Endpoint, reported: Reported<'_>, owning: &Owning) -> Option<Waits> {
    let protocol = endpoint.protocol.trim();
    let new = states::waits_for_restart(reported);
    let not_stored = endpoint.differs_there();
    if states::left_out(reported) || !(new || not_stored || endpoint.runs_with_others()) {
        return None;
    }
    // One that is new gives the program the variables that it is declared with.
    let variables = new && not_stored && topology::declares_variables(protocol);
    let change = Change::of(protocol).with_variables(variables);
    owning
        .used
        .still_waits(&change, !not_stored, owning.runs != Some(false))
}

/// How long ago a Rust service gave its last heartbeat, as its runtime tells it (specification 11
/// §6.8.1a).
fn heartbeat(endpoint: &Endpoint) -> Option<Row> {
    let told = endpoint.detail.trim().strip_prefix("last heartbeat ")?;
    Some(row(texts::ROW_HEARTBEAT, told))
}

/// The panel's sections in the order in which they are read: the runtime that uses the connection
/// and where the connection leads, what is `said` of it, the live `values`, then the rest.
fn in_order(
    mut facts: Vec<Section>,
    owning: &Owning,
    said: Vec<Row>,
    values: Vec<Row>,
) -> Vec<Section> {
    if facts.first().is_none_or(|first| first.heading.is_some()) {
        facts.insert(
            0,
            Section {
                heading: None,
                rows: Vec::new(),
            },
        );
    }
    let runtime = Row {
        link: Some(owning.id.clone()),
        ..row(cards::RUNTIME, owning.name.as_str())
    };
    facts[0].rows.insert(0, runtime);
    facts[0].rows.extend(said);
    facts.insert(
        1,
        Section {
            heading: Some(texts::SECTION_LIVE_VALUES.to_owned()),
            rows: values,
        },
    );
    facts.retain(|section| !section.rows.is_empty());
    facts
}

/// What to check about a device that is `lost`, and that nobody has to connect it again. A program
/// that the loss stopped connects nothing, and one that opens its sockets through a library
/// decides itself.
fn what_helps(lost: Loss, endpoint: &Endpoint, address: Option<&str>, owning: &Owning) -> String {
    let check = lost.what_helps(endpoint.protocol.trim(), address.map(without_scheme));
    if owning.faulted || sockets::name(endpoint).is_some() {
        check
    } else {
        format!("{check} {}", story_texts::TRIES_AGAIN)
    }
}

/// The exact words of the runtime about a loss, for whoever looks them up. The name that a driver
/// gives one of its steps says nothing to anybody else, and a socket block lists its own.
fn exact_words(endpoint: &Endpoint) -> Option<Row> {
    let words = own_words(endpoint);
    let words = story_texts::reason_of(&words);
    let known = words.is_empty()
        || story_texts::driver_step(words).is_some()
        || states::is_socket(endpoint.protocol.trim());
    (!known).then(|| Row {
        wide: true,
        ..row(texts::ROW_LAST_ERROR, words)
    })
}

/// Where the connection is: its address, or the interface of the computer that it is on, such as
/// `can0`.
fn place(endpoint: &Endpoint) -> Option<&str> {
    if states::is_made_up(&endpoint.protocol, endpoint.params.as_ref()) {
        return Some(texts::WITHOUT_HARDWARE);
    }
    let interface = |key: &str| endpoint.params.as_ref()?.get(key)?.as_str();
    endpoint
        .address
        .as_deref()
        .or_else(|| match endpoint.protocol.as_str() {
            "can" => interface("line"),
            "ethercat" => interface("adapter"),
            _ => None,
        })
        .map(str::trim)
        .filter(|place| !place.is_empty())
}

/// `facts` with the device's address first, whole and with its copy button, and nowhere else. A
/// `service` that says where it is reached needs no second address.
fn with_address(mut facts: Vec<Section>, address: Option<&str>, service: bool) -> Vec<Section> {
    let Some(address) = address else {
        return facts;
    };
    for section in facts.iter_mut().filter(|section| section.heading.is_some()) {
        section.rows.retain(|row| row.value != address);
    }
    let first = facts
        .first_mut()
        .filter(|section| section.heading.is_none());
    let told = facts_tell(first.as_deref(), address, service);
    let row = Row {
        copy: Some(address.to_owned()),
        ..row(graph::ROW_ADDRESS, address)
    };
    match first {
        _ if told => {}
        Some(first) => first.rows.insert(0, row),
        None => facts.insert(
            0,
            Section {
                heading: None,
                rows: vec![row],
            },
        ),
    }
    facts
}

/// Whether the first facts say already where the connection is reached.
fn facts_tell(first: Option<&Section>, address: &str, service: bool) -> bool {
    first.is_some_and(|section| {
        section.rows.iter().any(|row| row.value.contains(address))
            || (service && !section.rows.is_empty())
    })
}

/// What is not done every day with a connection: turning it off or on again, and removing it. Both are offered
/// where the catalog of its runtime allows them.
fn more(
    owning: &Owning,
    schema: Option<&CatalogProtocol>,
    id: &ItemId,
    name: &str,
    endpoint: &Endpoint,
    reported: Reported<'_>,
) -> Vec<Action> {
    let Some(schema) = schema else {
        return Vec::new();
    };
    let protocol = endpoint.protocol.trim();
    let mut payload = json!({
        "runtime": owning.id.as_str(),
        "connection": id.as_str(),
        "protocol": protocol,
    });
    if let Some(Value::Object(params)) = endpoint.settings() {
        payload["shown"] = Value::String(session::fingerprint(params));
    }
    // The devices of a client are on or off together, so the question names them.
    let together = owning
        .servers
        .get(protocol)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut actions = Vec::new();
    if is_disabled(reported.health) {
        actions.push(switch(
            action(
                "enable",
                texts::TURN_ON,
                Emphasis::Primary,
                rust("connection.enable", payload.clone()),
            ),
            texts::TURN_ON_ALL,
            together,
            |names| texts::turns_on_all(&protocol_name(protocol), &owning.name, names),
        ));
    } else if schema.allows("disable") {
        actions.push(switch(
            action(
                "disable",
                texts::TURN_OFF,
                Emphasis::Secondary,
                rust("connection.disable", payload.clone()),
            ),
            texts::TURN_OFF_ALL,
            together,
            |names| texts::turns_off_all(&protocol_name(protocol), &owning.name, names),
        ));
    }
    if schema.allows("remove") {
        actions.push(Action {
            confirm: Some(Confirm {
                text: texts::confirm_remove(&cards::card_name(
                    name,
                    protocol,
                    endpoint.address.as_deref(),
                )),
                confirm: texts::REMOVE_CONNECTION.to_owned(),
                cancel: form_texts::CANCEL.to_owned(),
            }),
            ..action(
                "remove",
                texts::REMOVE_CONNECTION,
                Emphasis::Danger,
                rust("connection.remove", payload),
            )
        });
    }
    actions
}

/// The switch `one` of a device; for one of several devices of a client the switch of `all` of them, whose
/// `question` names them (specification 25 §5.3).
fn switch(
    one: Action,
    all: &str,
    devices: &[String],
    question: impl Fn(&[&str]) -> String,
) -> Action {
    if devices.len() < 2 {
        return one;
    }
    let names: Vec<&str> = devices.iter().map(String::as_str).collect();
    Action {
        label: all.to_owned(),
        confirm: Some(Confirm {
            text: question(&names),
            confirm: all.to_owned(),
            cancel: form_texts::CANCEL.to_owned(),
        }),
        ..one
    }
}

fn action(id: &str, label: &str, emphasis: Emphasis, op: Op) -> Action {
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

/// An action that its runtime must answer for: disabled, neutral and with `reason` while it does
/// not.
fn needs_runtime(id: &str, label: &str, reason: &str, answers: bool, op: Op) -> Action {
    let action = action(id, label, Emphasis::Secondary, op);
    if answers {
        action
    } else {
        grey(action, reason)
    }
}

/// `action`, which cannot be chosen now, with the `reason`.
fn grey(action: Action, reason: &str) -> Action {
    Action {
        enabled: false,
        reason: Some(reason.to_owned()),
        emphasis: Emphasis::Quiet,
        confirm: None,
        ..action
    }
}

fn rust(action: &str, payload: Value) -> Op {
    Op::Rust {
        action: action.to_owned(),
        payload,
    }
}

/// What a connection's panel offers first (specification 25 §5.13): its settings, `Test` where its
/// protocol can be tested, `Diagnose` for a connection of a socket block, and the choice of what the
/// program uses of it.
fn actions(
    endpoint: &Endpoint,
    owning: &Owning,
    schema: Option<&CatalogProtocol>,
    id: &ItemId,
    name: &str,
    form: Option<&FormRequest>,
) -> Vec<Action> {
    let protocol = endpoint.protocol.trim();
    let mut actions = Vec::new();
    if let Some(form) = form {
        // Its runtime answers this form. `settings::offer` leads to the project's own files instead
        // where the project is on this computer.
        actions.push(action(
            "settings",
            texts::SETTINGS,
            Emphasis::Secondary,
            rust("form.open", form.payload()),
        ));
    }
    if endpoint.supports_test || schema.is_some_and(|schema| schema.supports_test) {
        actions.push(needs_runtime(
            "test",
            texts::TEST,
            texts::TEST_NEEDS_RUNTIME,
            owning.asks,
            rust(
                "connection.test",
                json!({
                    "runtime": owning.id.as_str(),
                    "connection": id.as_str(),
                    "protocol": protocol,
                }),
            ),
        ));
    }
    if sockets::link(endpoint).is_some() {
        actions.push(needs_runtime(
            "diagnose",
            texts::DIAGNOSE,
            texts::LINK_NEEDS_RUNTIME,
            owning.answers,
            rust(
                "connection.diagnose",
                json!({ "runtime": owning.id.as_str(), "connection": id.as_str() }),
            ),
        ));
    }
    actions.extend(choose(endpoint, owning, id, name));
    actions
}

/// The choice of what the program uses of the device. A device is asked by the runtime that reaches
/// it; the program's own variables are always there to choose from. What truST declares for the program is
/// chosen where its project is.
fn choose(endpoint: &Endpoint, owning: &Owning, id: &ItemId, name: &str) -> Option<Action> {
    let protocol = endpoint.protocol.trim();
    let capability = browse_pane::capability(protocol)?;
    let op = Op::Ui {
        ui: UiOp::Open {
            pane: browse_pane::of_connection(id, name, capability),
        },
    };
    let elsewhere = topology::declares_variables(protocol) && !owning.here;
    let reason = if elsewhere {
        project_elsewhere(&owning.name)
    } else {
        browse_texts::NOT_BROWSED.to_owned()
    };
    Some(needs_runtime(
        "browse",
        browse_texts::title(capability.kind),
        &reason,
        !elsewhere && (capability.local || owning.asks),
        op,
    ))
}
