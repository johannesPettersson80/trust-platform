//! The computers and chips (specification 25 §5.5, §5.11 and §5.12): each is a frame that holds
//! all its runtimes side by side, headed `This computer`, `Computer <IP>`, the configured label
//! of a target that did not answer, or the chip's name and address, with its platform and its
//! reachability. The networks group the frames by subnet (decision O29).
//!
//! A computer's state is the machine's reachability and never a rollup of its runtimes or
//! connections. A container that holds one runtime is the chip on that runtime's card; only a
//! container of several runtimes is drawn as a frame.

use super::chips;
use super::health;
use super::installing;
use super::list::{self, ComputerCells};
use super::routes;
use super::runtimes::{self, Place};
use super::slots;
use super::types::{
    Action, Computer, ComputerKind, Container, Emphasis, HoverCard, Inspector, ItemId, Look,
    Network, Op, Pill, Problem, Row, Runtime, Section, Slot, Tone, UiOp,
};
use crate::address;
use crate::inputs::Facts;
use crate::texts::computers as computer_texts;
use crate::texts::graph as texts;
use crate::texts::states;
use crate::topology::{self, Host, HostOrigin, Topology};

/// Every computer of the topology, in its order: the project's own first.
pub(crate) fn computers(topology: &Topology, facts: &Facts, now_ms: u64) -> Vec<Computer> {
    let shared = runtimes::SharedNames::of(topology, facts);
    topology
        .hosts
        .iter()
        .map(|host| {
            computer(
                host,
                topology.this_computer.as_deref(),
                facts,
                now_ms,
                &shared,
            )
        })
        .chain(installing::frames(topology, facts))
        .collect()
}

/// The bands of the computers that share an IPv4 subnet, in the order of their first computer.
/// A computer without such an address belongs to no band (decision O29), and neither does the one
/// that the user sits at: its frame says `This computer`, whatever network it is on.
pub(crate) fn networks(topology: &Topology, computers: &[Computer]) -> Vec<Network> {
    let mut networks: Vec<Network> = Vec::new();
    for (host, computer) in topology.hosts.iter().zip(computers) {
        if topology.this_computer.as_deref() == Some(host.id.as_str()) {
            continue;
        }
        let Some(subnet) = address::subnet(host) else {
            continue;
        };
        let id = format!("network:{subnet}");
        match networks.iter().position(|network| network.id == id) {
            Some(index) => networks[index].computers.push(computer.id.clone()),
            None => networks.push(Network {
                id,
                label: texts::network(&subnet),
                computers: vec![computer.id.clone()],
            }),
        }
    }
    networks
}

/// The identity of a computer's frame, in the scheme of the owner-scoped identities so that it never
/// equals another item's: its host ID, which is global, or the address that the user put it on the
/// canvas with, which stays the same whether a runtime there answers or not.
pub(crate) fn computer_id(host: &Host) -> ItemId {
    host.kept.as_ref().map_or_else(
        || ItemId(topology::encode(&[Some("host"), Some(host.id.as_str())])),
        |kept| kept_id(&kept.address),
    )
}

/// The identity of the computer that the user put on the canvas with `address`.
pub(crate) fn kept_id(address: &str) -> ItemId {
    ItemId(topology::encode(&[Some("computer"), Some(address)]))
}

/// The chip a host is: the chip that one of its runtimes reports as its platform.
fn chip_model(host: &Host, facts: &Facts) -> Option<String> {
    host.all_runtimes()
        .filter_map(|runtime| runtime.control_endpoint.as_deref())
        .filter_map(|endpoint| facts.statuses.get(endpoint.trim()))
        .filter_map(|status| status.platform.as_deref())
        .find_map(chips::model)
}

#[allow(
    clippy::too_many_lines,
    reason = "one card in the order in which it is read; its parts share the facts that it settles first"
)]
fn computer(
    host: &Host,
    this_computer: Option<&str>,
    facts: &Facts,
    now_ms: u64,
    shared: &runtimes::SharedNames,
) -> Computer {
    let id = computer_id(host);
    let chip = chip_model(host, facts);
    let heading = heading(host, this_computer, chip.as_deref());
    let platform = platform(host, chip.as_deref());
    let running = host
        .all_runtimes()
        .any(|runtime| runtimes::runs(runtime, facts));
    let here = heading == texts::THIS_COMPUTER;
    let site = address::reached_at(host).filter(|_| !here);
    let installation = facts.installs.iter().find(|install| match &install.chip {
        Some(chip) => installing::is_on(chip, host),
        None => Some(&install.computer) == site.as_ref(),
    });
    let failure = installation.and_then(|install| install.failure.as_deref());
    let busy = installation.is_some() && failure.is_none();
    let pill = |word: &str, tone: Tone, live: bool| Pill {
        word: word.to_owned(),
        tone,
        live,
    };
    let reachability = if busy {
        pill(computer_texts::INSTALLING, Tone::Neutral, true)
    } else if failure.is_some() && host.origin == HostOrigin::Kept {
        pill(computer_texts::NOT_INSTALLED, Tone::Error, false)
    } else if host.origin == HostOrigin::Unanswered && late(host, facts) {
        pill(states::NO_ANSWER, Tone::Neutral, false)
    } else if here {
        health::reachability_pill("connected")
    } else {
        health::reachability_pill(health::host_health(host, running))
    };
    let (cards, containers) = cards(
        host,
        &heading,
        hardware(host, chip.as_deref()),
        site.as_deref(),
        facts,
        shared,
    );
    let counts = (
        cards.len(),
        host.all_runtimes()
            .map(|runtime| runtime.endpoints.len())
            .sum::<usize>(),
    );
    let address = addresses(host);
    let caption = {
        let beside = site.as_deref().filter(|site| !heading.contains(site));
        texts::joined(&[
            beside.unwrap_or_default(),
            platform.as_deref().unwrap_or_default(),
        ])
    };
    let short = {
        let named = host
            .kept
            .as_ref()
            .is_some_and(|kept| !kept.name.trim().is_empty());
        let heading = (named || platform.is_none()).then_some(heading.as_str());
        texts::joined(&[
            heading.unwrap_or_default(),
            platform.as_deref().unwrap_or_default(),
        ])
    };
    let route = (!here)
        .then(|| routes::to(host, &reachability, facts))
        .flatten();
    let slot = match (&site, chip.is_some() || busy) {
        (_, true) => None,
        _ if here => Some(slots::here()),
        (Some(site), false) => Some(slots::elsewhere(&heading, site)),
        (None, false) => None,
    };
    let kind_word = if chip.is_some() {
        texts::KIND_CHIP
    } else {
        texts::KIND_COMPUTER
    };
    let subnet = address::subnet(host).map(|subnet| texts::network(&subnet));
    let last_seen = host
        .last_seen_ms
        .map(|seen| texts::ago(now_ms.saturating_sub(seen) / 1_000));
    Computer {
        list: list::computer_cells(&ComputerCells {
            chip: chip.is_some(),
            name: &heading,
            state: &reachability.word,
            address: address.as_deref(),
            platform: platform.as_deref(),
            network: subnet.as_deref(),
            last_seen: last_seen.as_deref(),
            host_name: reported(host)
                .then(|| host.hostname.trim())
                .filter(|name| !name.is_empty()),
        }),
        hover: HoverCard {
            title: heading.clone(),
            rows: hover_rows(host, &reachability.word, counts),
        },
        inspector: Inspector {
            breadcrumb: texts::breadcrumb(kind_word),
            kind: kind_word.to_owned(),
            title: heading.clone(),
            health: Some(reachability.clone()),
            about: if busy {
                installation.map(|install| install.step.clone())
            } else {
                (host.origin == HostOrigin::Kept && cards.is_empty() && failure.is_none())
                    .then(|| computer_texts::NO_RUNTIME_ABOUT.to_owned())
            },
            problem: failure.map(|reason| Problem {
                tone: Tone::Error,
                title: computer_texts::INSTALL_FAILED.to_owned(),
                text: Some(reason.to_owned()),
                fix: installation
                    .and_then(|install| Some((install, install.chip.as_ref()?)))
                    .map(|(install, chip)| installing::after_failure(install, chip))
                    .unwrap_or_default(),
            }),
            tiles: Vec::new(),
            primary: if cards.is_empty() {
                offered(slot.as_ref())
            } else {
                Vec::new()
            },
            secondary: site
                .as_deref()
                .filter(|_| !busy)
                .map(|site| own_actions(host, &id, &heading, site, facts))
                .unwrap_or_default()
                .into_iter()
                .chain([focus(&id)])
                .collect(),
            sections: [
                on_it(&cards),
                Section {
                    heading: None,
                    rows: inspector_rows(
                        host,
                        address.as_deref(),
                        route.as_ref().map(|route| route.label.as_str()),
                    ),
                },
            ]
            .into_iter()
            .filter(|section| !section.rows.is_empty())
            .collect(),
            edit: None,
            settings: false,
            activity: false,
        },
        here,
        route,
        caption,
        short,
        slot,
        id,
        kind: if chip.is_some() {
            ComputerKind::Chip
        } else {
            ComputerKind::Computer
        },
        heading,
        platform,
        chip,
        reachability,
        look: Look::Normal,
        containers,
        runtimes: cards,
        dimmed: false,
        hidden: false,
    }
}

/// Whether nothing is known of the computer yet: none of its runtimes answered in time, and none ever
/// did.
fn late(host: &Host, facts: &Facts) -> bool {
    host.all_runtimes().all(|runtime| {
        let endpoint = runtime.control_endpoint.as_deref().map(str::trim);
        endpoint.is_some_and(|endpoint| facts.late.contains(endpoint))
    })
}

/// What can be added at `slot`, as the buttons of an empty computer's panel, the usual way first.
fn offered(slot: Option<&Slot>) -> Vec<Action> {
    let mut actions = slot.map(|slot| slot.actions.clone()).unwrap_or_default();
    if let Some(first) = actions.first_mut() {
        first.emphasis = Emphasis::Primary;
    }
    actions
}

/// What the user can do with a computer of their own at `site`: change it or take it off the canvas.
fn own_actions(host: &Host, id: &ItemId, heading: &str, site: &str, facts: &Facts) -> Vec<Action> {
    let added: Vec<&str> = host
        .all_runtimes()
        .filter_map(|runtime| runtime.control_endpoint.as_deref())
        .map(str::trim)
        .filter(|endpoint| facts.added_endpoints.iter().any(|added| added == endpoint))
        .collect();
    slots::of_computer(id, heading, site, host.kept.is_some(), &added)
}

/// The cards of every runtime on the host, side by side: those outside containers, then those in
/// each container, and the containers.
fn cards(
    host: &Host,
    heading: &str,
    hardware: Option<&str>,
    site: Option<&str>,
    facts: &Facts,
    shared: &runtimes::SharedNames,
) -> (Vec<Runtime>, Vec<Container>) {
    let bare = Place {
        computer: heading,
        hardware,
        container: None,
        container_framed: false,
        site,
        shared,
    };
    let mut cards: Vec<Runtime> = host
        .runtimes
        .iter()
        .map(|runtime| runtimes::runtime(runtime, bare, facts))
        .collect();
    let mut containers = Vec::with_capacity(host.containers.len());
    for container in &host.containers {
        let framed = container.runtimes.len() > 1;
        let place = Place {
            computer: heading,
            hardware,
            container: Some(container.name.as_str()),
            container_framed: framed,
            site,
            shared,
        };
        cards.extend(
            container
                .runtimes
                .iter()
                .map(|runtime| runtimes::runtime(runtime, place, facts)),
        );
        containers.push(container_view(container, framed));
    }
    (cards, containers)
}

/// Whether a report gives the host, so that it has a host name of its own.
fn reported(host: &Host) -> bool {
    host.origin == HostOrigin::Reported
}

/// The heading of a computer (specification 25 §5.5 and §5.12).
///
/// - A computer that the user put on the canvas has the name that they gave it, else its address.
/// - A computer that did not answer is headed by its address as one that did; one behind a port of
///   this computer by its runtime's label, and never `This computer`.
/// - This computer is `This computer`: the host drawn for it, or the reported host that stands
///   for it.
/// - A chip is headed by the chip's name and address.
/// - Another computer is `Computer <IP>` by its first address that is not a loopback address;
///   without one, `Computer <host name>`. A reported host without any machine facts keeps its
///   name, and one known only by loopback names is this computer.
pub(crate) fn heading(host: &Host, this_computer: Option<&str>, chip: Option<&str>) -> String {
    let hostname = host.hostname.trim();
    let kept = host.kept.as_ref();
    if let Some(named) = kept.filter(|kept| !kept.name.trim().is_empty()) {
        return topology::computer_title(named);
    }
    if let Some(model) = chip {
        return texts::chip_heading(model, address::remote_address(host).as_deref());
    }
    if let Some(kept) = kept {
        return topology::computer_title(kept);
    }
    match host.origin {
        HostOrigin::Unanswered | HostOrigin::Kept => return hostname.to_owned(),
        HostOrigin::ThisComputer => return texts::THIS_COMPUTER.to_owned(),
        HostOrigin::Reported => {}
    }
    if this_computer == Some(host.id.as_str()) {
        return texts::THIS_COMPUTER.to_owned();
    }
    let machine_facts =
        !host.arch.trim().is_empty() || !host.os.trim().is_empty() || !host.ips.is_empty();
    if !machine_facts && !hostname.is_empty() {
        return hostname.to_owned();
    }
    if host.ips.iter().any(|ip| !address::is_loopback(ip))
        && let Some(remote) = address::remote_address(host)
    {
        return texts::computer_at(&remote);
    }
    if !hostname.is_empty() && !address::is_loopback(hostname) {
        return texts::computer_at(hostname);
    }
    texts::THIS_COMPUTER.to_owned()
}

/// The platform line: the chip, or the board, operating system and architecture.
fn platform(host: &Host, chip: Option<&str>) -> Option<String> {
    if let Some(model) = chip {
        return Some(texts::chip_platform(model));
    }
    let board = host.board.as_deref().map(short_board);
    let line = texts::joined(&[board.unwrap_or_default(), &system(host)]);
    (!line.is_empty()).then_some(line)
}

/// What the computer is, in a few words: the chip or the board.
fn hardware<'a>(host: &'a Host, chip: Option<&'a str>) -> Option<&'a str> {
    chip.or(host.board.as_deref().map(short_board))
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

/// The part of a board's name that a card has room for, such as `Raspberry Pi 5` of `Raspberry Pi 5
/// Model B Rev 1.1`; the panel shows the whole name.
fn short_board(board: &str) -> &str {
    let end = [" Model ", " Rev "]
        .iter()
        .filter_map(|mark| board.find(mark))
        .min()
        .unwrap_or(board.len());
    board[..end].trim()
}

/// The operating system and architecture, such as `Linux aarch64`.
fn system(host: &Host) -> String {
    let os = texts::operating_system(&host.os);
    [os.as_str(), host.arch.trim()]
        .into_iter()
        .filter(|part| !part.is_empty() && !part.eq_ignore_ascii_case("unknown"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The addresses a computer reports, else the address of one of its runtimes.
fn addresses(host: &Host) -> Option<String> {
    let reported: Vec<&str> = host
        .ips
        .iter()
        .map(|ip| ip.trim())
        .filter(|ip| !ip.is_empty())
        .collect();
    if reported.is_empty() {
        address::remote_address(host)
    } else {
        Some(reported.join(", "))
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

/// The facts on hover; `counts` are the runtimes and the connections.
fn hover_rows(host: &Host, state: &str, counts: (usize, usize)) -> Vec<Row> {
    let mut rows = Vec::new();
    if reported(host) && !host.hostname.trim().is_empty() {
        rows.push(row(texts::ROW_HOST_NAME, host.hostname.trim()));
    }
    let system = system(host);
    if !system.is_empty() {
        rows.push(row(texts::ROW_SYSTEM, system));
    }
    rows.push(row(texts::ROW_STATE, state));
    for (label, count) in [
        (texts::ROW_RUNTIMES, counts.0),
        (texts::ROW_CONNECTIONS, counts.1),
    ] {
        if count > 0 {
            rows.push(row(label, count.to_string()));
        }
    }
    rows
}

/// The runtimes on the computer, each with its state.
fn on_it(cards: &[Runtime]) -> Section {
    Section {
        heading: Some(texts::ROW_RUNTIMES.to_owned()),
        rows: cards
            .iter()
            .map(|card| Row {
                tone: Some(card.state.tone),
                ..row(&card.name, card.state.word.as_str())
            })
            .collect(),
    }
}

/// The computer's facts, each when it is reported (specification 25 §5.12); `over` is what carries
/// the control connection to it.
fn inspector_rows(host: &Host, address: Option<&str>, over: Option<&str>) -> Vec<Row> {
    let mut rows = Vec::new();
    if let Some(address) = address {
        rows.push(row(texts::ROW_ADDRESS, address));
    }
    if let Some(over) = over {
        rows.push(row(computer_texts::ROW_REACHED_OVER, over));
    }
    if reported(host) && !host.hostname.trim().is_empty() {
        rows.push(row(texts::ROW_HOST_NAME, host.hostname.trim()));
    }
    if let Some(board) = host
        .board
        .as_deref()
        .filter(|board| !board.trim().is_empty())
    {
        rows.push(row(texts::ROW_BOARD, board.trim()));
    }
    let system = system(host);
    if !system.is_empty() {
        rows.push(row(texts::ROW_SYSTEM, system));
    }
    if let Some(celsius) = host.temp_c.filter(|celsius| celsius.is_finite()) {
        rows.push(row(texts::ROW_TEMPERATURE, texts::temperature(celsius)));
    }
    if let Some(uptime) = host.uptime_s {
        rows.push(row(texts::ROW_UP_FOR, texts::duration(uptime)));
    }
    if let Some(load) = host.load.filter(|load| load.is_finite()) {
        rows.push(row(texts::ROW_LOAD, texts::load(load)));
    }
    rows
}

fn focus(id: &ItemId) -> Action {
    Action {
        id: "focus".to_owned(),
        label: texts::FOCUS.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op: Op::Ui {
            ui: UiOp::Focus { item: id.clone() },
        },
    }
}

/// A container: a frame only with more than one runtime.
fn container_view(container: &topology::Container, framed: bool) -> Container {
    let id = ItemId(container.id.clone());
    let status = Some(container.status.trim().to_owned()).filter(|status| !status.is_empty());
    let mut rows = Vec::new();
    if !container.image.trim().is_empty() {
        rows.push(row(texts::ROW_IMAGE, container.image.trim()));
    }
    if let Some(status) = &status {
        rows.push(row(texts::ROW_STATE, status.clone()));
    }
    let hover = HoverCard {
        title: container.name.clone(),
        rows: rows.clone(),
    };
    let optional = [
        (texts::ROW_RESTART_POLICY, container.restart_policy.clone()),
        (texts::ROW_CPU_LIMIT, container.cpu_limit.clone()),
        (texts::ROW_MEMORY_LIMIT, container.mem_limit.clone()),
        (
            texts::ROW_MOUNTS,
            container.mounts.as_ref().map(|mounts| mounts.join(", ")),
        ),
    ];
    for (label, value) in optional {
        if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
            rows.push(row(label, value));
        }
    }
    rows.push(row(
        texts::ROW_RUNTIMES,
        container.runtimes.len().to_string(),
    ));
    Container {
        inspector: Inspector {
            breadcrumb: texts::breadcrumb(texts::KIND_CONTAINER),
            kind: texts::KIND_CONTAINER.to_owned(),
            title: container.name.clone(),
            health: None,
            about: None,
            problem: None,
            tiles: Vec::new(),
            primary: Vec::new(),
            secondary: vec![focus(&id)],
            sections: vec![Section {
                heading: None,
                rows,
            }],
            edit: None,
            settings: false,
            activity: false,
        },
        id,
        name: container.name.clone(),
        status,
        framed,
        runtimes: container
            .runtimes
            .iter()
            .map(|runtime| ItemId(runtime.id.clone()))
            .collect(),
        hover,
    }
}
