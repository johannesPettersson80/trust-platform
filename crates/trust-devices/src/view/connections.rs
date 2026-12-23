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
//! - `sockets`: a socket block's link name and latest error.
//!
//! `Test` needs the connection's runtime to answer; otherwise it stays visible but disabled with
//! its reason.

mod clients;
mod fields;
mod live;
mod servers;
mod sockets;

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
    Action, Computer, Confirm, Connection, Emphasis, HoverCard, Inspector, ItemId, Look, Op, Pill,
    Problem, Row, Section, Tone, UiOp,
};
use crate::address::without_scheme;
use crate::inputs::Facts;
use crate::panes::browse as browse_pane;
use crate::panes::forms::{self, Catalog, CatalogProtocol, FormRequest, RuntimeSetup};
use crate::request::IoValue;
use crate::session;
use crate::texts::browse as browse_texts;
use crate::texts::cards;
use crate::texts::connections as texts;
use crate::texts::forms as form_texts;
use crate::texts::graph;
use crate::texts::loss::Loss;
use crate::texts::story as story_texts;
use crate::topology::{self, Endpoint, Topology};
use live::Live;

pub(crate) use live::{last_seen, response_time};

/// The protocols of local I/O: no wire leaves them.
const LOCAL_IO: [&str; 3] = ["gpio", "simulated", "loopback"];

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
    /// Whether its program stopped on a fault.
    faulted: bool,
    /// Whether the simulator owns it, so that the simulator's I/O values are its own.
    simulator: bool,
    /// Whether its project is on this computer.
    here: bool,
    /// How many servers each client of its program has.
    servers: BTreeMap<String, usize>,
    /// The runtime's own restart, which puts saved settings into use.
    restart: Option<Action>,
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
            faulted: card.started && card.state.tone == Tone::Error,
            simulator: runtimes::owner(runtime, context.facts) == Owner::Simulator,
            here: card.folder.is_some(),
            servers: servers_of(runtime),
            restart: card
                .inspector
                .secondary
                .iter()
                .find(|action| action.id == "restart")
                .cloned(),
            start: card
                .inspector
                .primary
                .iter()
                .find(|action| action.enabled && STARTS.contains(&action.id.as_str()))
                .map(|start| Action {
                    label: texts::start_runtime(&card.name),
                    ..start.clone()
                }),
        };
        let catalog = catalog_for(runtime);
        card.connections = runtime
            .endpoints
            .iter()
            .map(|endpoint| connection(endpoint, &owning, catalog.as_ref(), context))
            .collect();
    }
}

/// How many servers each client of `runtime` has.
fn servers_of(runtime: &topology::Runtime) -> BTreeMap<String, usize> {
    let mut servers = BTreeMap::new();
    for endpoint in &runtime.endpoints {
        let protocol = endpoint.protocol.trim();
        if topology::is_client(protocol) {
            *servers.entry(protocol.to_owned()).or_default() += 1;
        }
    }
    servers
}

/// The name a connection is shown with: `Simulated I/O` and `Loopback I/O` for local I/O, whose
/// role the band shows (specification 25 §5.7), else its own name or its protocol.
pub(crate) fn display_name(endpoint: &Endpoint) -> String {
    let protocol = endpoint.protocol.trim().to_ascii_lowercase();
    if PROCESS_IMAGE.contains(&protocol.as_str()) {
        return texts::protocol_name(&protocol);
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

/// The role word of a connection's band (specification 25 §5.13): `DRAFT` for a draft of the add
/// flow, else the word of its protocol and role, and the role itself in capitals for a protocol
/// without one.
pub(crate) fn role_word(protocol: &str, role: &str) -> String {
    if role == "draft" {
        return texts::DRAFT.to_owned();
    }
    let word = match protocol {
        "ethercat" => texts::ROLE_MASTER,
        "opcua" => {
            if role == "client" {
                texts::ROLE_CLIENT
            } else {
                texts::ROLE_SERVER
            }
        }
        "ads" => {
            if role == "server" {
                texts::ROLE_SERVER
            } else {
                texts::ROLE_CLIENT
            }
        }
        "modbus_tcp" | "modbus" | "service" => texts::ROLE_CLIENT,
        "ads_server" | "web" => texts::ROLE_SERVER,
        "mqtt" => texts::ROLE_PUB_SUB,
        "mesh" => texts::ROLE_PEER,
        "discovery" => texts::ROLE_ADVERTISE,
        "realtime" | "realtime_t0" => texts::ROLE_SAME_HOST,
        "runtime_cloud" | "federation" => texts::ROLE_POLICY,
        "gpio" | "simulated" | "loopback" => texts::ROLE_IO,
        _ if role == "owned_driver" && trust_runtime::io::link_protocol(protocol).is_some() => {
            texts::ROLE_IO
        }
        _ => return role.to_uppercase(),
    };
    word.to_owned()
}

/// A row without a tone, a copy button or the whole width.
pub(crate) fn row(label: &str, value: impl Into<String>) -> Row {
    Row {
        label: label.to_owned(),
        value: value.into(),
        tone: None,
        wide: false,
        copy: None,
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
    /// Its role word.
    role_word: String,
    /// The product word of its health.
    state_word: String,
    /// Its dot's tone.
    dot: Tone,
    /// Whether its dot pulses: only while it is connected.
    live: bool,
}

/// The pill of `endpoint` on the runtime `owning`, whose catalog is `catalog`.
fn connection(
    endpoint: &Endpoint,
    owning: &Owning,
    catalog: Option<&Catalog>,
    context: &Context<'_>,
) -> Connection {
    let protocol = endpoint.protocol.trim();
    let role = endpoint.role.as_deref().unwrap_or_default().trim();
    let health = endpoint.health.trim();
    let draft = health::draft_like(protocol, role, health);
    let lost = loss(endpoint);
    let reported = Reported {
        protocol,
        role,
        health,
        runs: owning.runs,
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
    let connector = live::connector_rows(endpoint.connector.as_ref());
    let detail = said(endpoint, reported, lost, &owning.name, schema);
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
        hover: HoverCard {
            title: shown.name.clone(),
            rows: hover_rows(&shown, &connector, &detail),
        },
        inspector: inspector(endpoint, owning, schema, &shown, (reported, lost), &live),
        protocol: protocol.to_owned(),
        params: endpoint.params.clone(),
        link: sockets::link(endpoint).filter(|_| owning.answers),
        live: shown.live,
        address: place(endpoint).map(str::to_owned),
        state,
        detail: Some(detail).filter(|detail| !detail.is_empty()),
        marks: health::connection_marks(protocol, role, health),
        look: if draft {
            Look::Draft
        } else {
            health::look_of(health)
        },
        wire_port: !LOCAL_IO.contains(&protocol),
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
        role_word: shown.role_word,
    }
}

/// How the device got lost, while its runtime reports that something is wrong with it. The runtime
/// of a PLC or a server says itself whether it is connected; a driver says only what went wrong.
fn loss(endpoint: &Endpoint) -> Option<Loss> {
    let protocol = endpoint.protocol.trim();
    let health = endpoint.health.trim();
    if clients::does_not_know_trust(endpoint).is_some() {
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

/// What a connection has to say beside its state, in one sentence: what it waits for, how its device
/// got `lost`, else what its runtime reported, unless that only repeats that all is well.
fn said(
    endpoint: &Endpoint,
    reported: Reported<'_>,
    lost: Option<Loss>,
    runtime: &str,
    schema: Option<&CatalogProtocol>,
) -> String {
    if let (Some(refusal), "refused") = (&endpoint.refusal, reported.health) {
        return refused::reason(refusal, schema);
    }
    if let Some(about) = story::connection_about(reported, runtime) {
        return about;
    }
    if let Some(lost) = lost {
        return lost.title(reported.protocol);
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

/// What `endpoint` shows: its name, its protocol's product name, its role word, the product word
/// of its health, and its dot, which pulses only while it is connected and no draft.
fn shown(endpoint: &Endpoint, state: &Pill) -> Shown {
    let protocol = endpoint.protocol.trim();
    let role = endpoint.role.as_deref().unwrap_or_default().trim();
    Shown {
        id: ItemId(endpoint.id.clone()),
        name: display_name(endpoint),
        protocol_name: texts::protocol_name(protocol),
        role_word: role_word(protocol, role),
        state_word: state.word.clone(),
        dot: state.tone,
        live: state.live,
    }
}

/// The facts on hover: the protocol, role and state, the connector rows and the detail.
fn hover_rows(shown: &Shown, connector: &[Row], detail: &str) -> Vec<Row> {
    let mut rows = vec![row(texts::ROW_PROTOCOL, shown.protocol_name.as_str())];
    if !shown.role_word.is_empty() {
        rows.push(row(texts::ROW_ROLE, shown.role_word.as_str()));
    }
    rows.push(row(graph::ROW_STATE, shown.state_word.as_str()));
    rows.extend(connector.iter().cloned());
    if !detail.is_empty() {
        rows.push(row(graph::ROW_DETAIL, detail));
    }
    rows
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
    (reported, lost): (Reported<'_>, Option<Loss>),
    live: &Live,
) -> Inspector {
    let protocol = endpoint.protocol.trim();
    // The variables of a client belong to the program: only its project changes them.
    let editable = owning.here || !topology::is_client(protocol);
    let form = schema.filter(|_| editable).map(|_| FormRequest {
        protocol: Some(protocol.to_owned()),
        runtime: Some(owning.id.as_str().to_owned()),
        connection: Some(shown.id.as_str().to_owned()),
        ..FormRequest::default()
    });
    let mut sections = Vec::new();
    let live_rows = live.value_rows();
    if !live_rows.is_empty() && !clients::reads_variables(endpoint) {
        sections.push(Section {
            heading: Some(texts::SECTION_LIVE_VALUES.to_owned()),
            rows: live_rows,
        });
    }
    let facts = match schema {
        _ if clients::reads_variables(endpoint) => clients::sections(endpoint, live),
        Some(schema) => vec![
            Section {
                heading: None,
                rows: servers::rows(protocol, endpoint.params.as_ref(), endpoint.live.as_ref()),
            },
            Section {
                heading: Some(texts::SETTINGS.to_owned()),
                rows: fields::summary_rows(protocol, schema, endpoint.params.as_ref()),
            },
        ],
        None => vec![Section {
            heading: None,
            rows: sockets::rows(endpoint),
        }],
    };
    let address = endpoint
        .address
        .as_deref()
        .map(str::trim)
        .filter(|address| !address.is_empty());
    let mut facts = with_address(facts, address, states::is_service(protocol));
    if let (Some(first), Some(words)) =
        (facts.first_mut(), lost.and_then(|_| exact_words(endpoint)))
    {
        first.rows.push(words);
    }
    sections.extend(facts.into_iter().filter(|section| !section.rows.is_empty()));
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
    let helps: Vec<Action> = primary
        .iter()
        .chain(owning.restart.as_ref())
        .cloned()
        .collect();
    let evidence = match (clients::does_not_know_trust(endpoint), lost) {
        // The choice of the variables shows the certificate and saves it as a file.
        (Some((reason, check)), _) => Evidence {
            reason: reason.to_owned(),
            check: Some(check.to_owned()),
            fix: &["browse"],
        },
        (None, Some(lost)) => Evidence {
            reason: lost.title(protocol),
            check: Some(what_helps(lost, endpoint, address, owning)),
            fix: &["diagnose", "test"],
        },
        (None, None) => Evidence {
            reason: sockets::reason(endpoint)
                .unwrap_or_else(|| runtimes::clean_detail(&endpoint.detail)),
            check: sockets::check(endpoint),
            fix: &["diagnose", "test"],
        },
    };
    let problem =
        story::connection_problem(reported, &state, evidence, address, &owning.name, &helps);
    let problem = problem.map(|problem| Problem {
        text: if owning.faulted && fields::stops_the_program(endpoint, schema) {
            Some(story_texts::and_stops_the_program(problem.text.as_deref()))
        } else {
            problem.text
        },
        ..problem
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
    // What the problem offers is not offered a second time below it.
    if let Some(problem) = &problem {
        primary.retain(|action| !problem.fix.iter().any(|fix| fix.id == action.id));
    }
    let about = story::connection_about(reported, &owning.name);
    // A device that waits for its runtime offers the start of it: nothing else connects it.
    if about.is_some() && !is_disabled(reported.health) {
        if states::left_out(reported) {
            primary.insert(
                0,
                action(
                    "add_runtime",
                    story_texts::ADD_A_RUNTIME,
                    Emphasis::Secondary,
                    forms::setup(RuntimeSetup::Local),
                ),
            );
        } else if owning.runs == Some(false) {
            primary.splice(0..0, owning.start.clone());
        }
    }
    Inspector {
        breadcrumb: graph::breadcrumb(&shown.protocol_name),
        kind: cards::at(&cards::what(protocol), &owning.name),
        title: cards::card_name(&shown.name, protocol, address),
        health: Some(state),
        about,
        problem,
        tiles: story::connection_tiles(
            // One that works is seen all the time.
            live.last_seen.as_deref().filter(|_| !shown.live),
            live.response_time.as_deref(),
            endpoint.connector.as_ref(),
        ),
        primary,
        secondary: more(
            owning,
            schema.filter(|_| editable),
            &shown.id,
            &shown.name,
            endpoint,
            reported,
        ),
        sections,
        edit: form.as_ref().map(forms::form_id),
        settings: false,
        activity: owning.answers && sockets::link(endpoint).is_some(),
    }
}

/// What to check about a device that is `lost`, and that nobody has to connect it again. A program
/// that the loss stopped connects nothing, and one that opens its sockets through a library
/// decides itself.
fn what_helps(lost: Loss, endpoint: &Endpoint, address: Option<&str>, owning: &Owning) -> String {
    let check = lost.what_helps(endpoint.protocol.trim(), address.map(without_scheme));
    if owning.faulted || sockets::name(endpoint).is_some() {
        check
    } else {
        format!("{check} {}", story_texts::tries_again(&owning.name))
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

/// What is not done every day with a connection: turning it off, and removing it. Both are offered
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
    if let Some(Value::Object(params)) = &endpoint.params {
        payload["shown"] = Value::String(session::fingerprint(params));
    }
    // The servers of a client are on or off together.
    let (turn_on, turn_off) = match owning.servers.get(protocol) {
        Some(2..) => texts::turn_all(protocol),
        _ => (texts::TURN_ON.to_owned(), texts::TURN_OFF.to_owned()),
    };
    let mut actions = Vec::new();
    if is_disabled(reported.health) {
        actions.push(action(
            "enable",
            &turn_on,
            Emphasis::Primary,
            rust("connection.enable", payload.clone()),
        ));
    } else if schema.allows("disable") {
        actions.push(action(
            "disable",
            &turn_off,
            Emphasis::Secondary,
            rust("connection.disable", payload.clone()),
        ));
    }
    if schema.allows("remove") {
        actions.push(Action {
            confirm: Some(Confirm {
                text: texts::confirm_remove(name),
                confirm: texts::REMOVE.to_owned(),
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
    if answers {
        action(id, label, Emphasis::Secondary, op)
    } else {
        Action {
            enabled: false,
            reason: Some(reason.to_owned()),
            ..action(id, label, Emphasis::Quiet, op)
        }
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
/// it; the program's own variables are always there to choose from. The variables of a client are
/// chosen where its project is.
fn choose(endpoint: &Endpoint, owning: &Owning, id: &ItemId, name: &str) -> Option<Action> {
    let protocol = endpoint.protocol.trim();
    if topology::is_client(protocol) && !owning.here {
        return None;
    }
    let capability = browse_pane::capability(protocol)?;
    let op = Op::Ui {
        ui: UiOp::Open {
            pane: browse_pane::of_connection(id, name, capability),
        },
    };
    Some(needs_runtime(
        "browse",
        browse_texts::title(capability.kind),
        browse_texts::NOT_BROWSED,
        capability.local || owning.asks,
        op,
    ))
}
