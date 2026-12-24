//! The computers and chips (specification 25 §5.2, §5.5, §5.11 and §5.12). Every one is a frame that holds its
//! runtimes side by side, headed `This computer`, the name that the user gave it, or `Computer <IP>`, with its
//! address and its platform, and with `Add runtime`. In one without a runtime, and in one that gets truST, a
//! free place says so. The networks group the computers by subnet (decision O29).
//!
//! A computer's state is the machine's reachability and never a rollup of its runtimes or
//! connections. A container is a fact of the runtimes in it, and no box of its own.

use super::chips;
use super::health;
use super::installing;
use super::list::{self, ComputerCells};
use super::routes;
use super::runtimes::{self, Place};
use super::slots::{self, Site};
use super::types::{
    Action, Computer, ComputerKind, Emphasis, Inspector, ItemId, Network, Pill, Problem, Row,
    Runtime, Section, Tone, Vacancy,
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
    networks.retain(|network| network.computers.len() > 1);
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

/// The chip a host is: the one that a runtime of it runs on.
fn chip_model(host: &Host, facts: &Facts) -> Option<String> {
    host.all_runtimes()
        .filter_map(|runtime| runtime.control_endpoint.as_deref())
        .find_map(|endpoint| chips::at(endpoint, facts))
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
    let running = host
        .all_runtimes()
        .any(|runtime| runtimes::runs(runtime, facts));
    let here = heading == texts::THIS_COMPUTER;
    let make = Make::of(host, here, facts);
    let platform = platform(&make, chip.as_deref());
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
    let mut cards = cards(
        host,
        Place {
            computer: &heading,
            item: &id,
            chip: chip.is_some(),
            container: None,
            site: site.as_deref(),
            here,
            system: match (chip.is_some(), here) {
                (true, _) => "",
                (false, true) if unknown(&host.os) => std::env::consts::OS,
                (false, _) if unknown(&host.os) => "",
                (false, _) => host.os.trim(),
            },
            shared,
        },
        facts,
    );
    let address = addresses(host);
    let carried_by = (!here).then(|| routes::carried_by(host)).flatten();
    let caption = caption(
        &make,
        &heading,
        site.as_deref(),
        on_a_cable(host),
        chip.as_deref(),
    );
    let problem = failure.map(|reason| Problem {
        tone: Tone::Error,
        title: computer_texts::INSTALL_FAILED.to_owned(),
        text: Some(reason.to_owned()),
        fix: installation
            .map(installing::after_failure)
            .unwrap_or_default(),
    });
    // The runtime of a chip is what truST installs there, so its card says how that goes. A computer gets one
    // more runtime beside the others, or none yet.
    let mut vacancy = installation.map(|install| Vacancy {
        state: if busy {
            reachability.clone()
        } else {
            pill(computer_texts::NOT_INSTALLED, Tone::Error, false)
        },
        text: Some(failure.unwrap_or(&install.step).to_owned()).filter(|text| !text.is_empty()),
        next: problem
            .as_ref()
            .and_then(|problem| problem.fix.first().cloned()),
    });
    if let ([card], Some(install), true) = (cards.as_mut_slice(), installation, chip.is_some()) {
        installing::tell(
            card,
            &reachability,
            busy.then_some(&install.step),
            problem.as_ref(),
        );
        vacancy = None;
    }
    if cards.is_empty() && vacancy.is_none() {
        vacancy = Some(Vacancy {
            state: reachability.clone(),
            text: Some(computer_texts::ADD_ONE.to_owned()),
            next: None,
        });
    }
    let add = add_runtime(host, here, site.as_deref(), chip.is_some(), busy);
    // It is what comes next on a computer that has nothing else to offer.
    let first = cards.is_empty() && failure.is_none() && add.enabled;
    let add = Action {
        emphasis: if first {
            Emphasis::Primary
        } else {
            Emphasis::Secondary
        },
        ..add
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
        inspector: Inspector {
            kind: kind_word.to_owned(),
            title: heading.clone(),
            health: Some(reachability.clone()),
            about: if busy {
                installation.map(|install| install.step.clone())
            } else {
                (host.origin == HostOrigin::Kept && cards.is_empty() && failure.is_none())
                    .then(|| computer_texts::NO_RUNTIME_ABOUT.to_owned())
            },
            problem,
            tiles: Vec::new(),
            primary: vec![add.clone()],
            secondary: site
                .as_deref()
                .filter(|_| !busy)
                .map(|site| own_actions(host, &id, &heading, site, facts))
                .unwrap_or_default(),
            sections: [
                on_it(&cards),
                Section {
                    heading: None,
                    rows: inspector_rows(
                        host,
                        &make,
                        address.as_deref(),
                        carried_by.as_deref(),
                        chip.as_deref(),
                    ),
                },
            ]
            .into_iter()
            .filter(|section| !section.rows.is_empty())
            .collect(),
            settings: false,
            activity: false,
        },
        here,
        caption,
        add,
        vacancy,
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
        runtimes: cards,
        dimmed: false,
        hidden: false,
    }
}

/// What a computer is, as a runtime on it reports it, and this computer as the tools read it themselves while
/// nothing on it runs.
struct Make<'a> {
    os: &'a str,
    arch: &'a str,
    board: Option<&'a str>,
}

impl<'a> Make<'a> {
    fn of(host: &'a Host, here: bool, facts: &'a Facts) -> Self {
        let own = &facts.this_computer;
        let (os, arch) = if here && unknown(&host.os) {
            (&own.os, &own.arch)
        } else {
            (&host.os, &host.arch)
        };
        let board = host.board.as_deref();
        Self {
            os,
            arch,
            board: board.or_else(|| own.board.as_deref().filter(|_| here)),
        }
    }
}

/// Whether it is reached over a USB cable, whose port on this computer is no address of it.
fn on_a_cable(host: &Host) -> bool {
    host.all_runtimes()
        .filter_map(|runtime| runtime.control_endpoint.as_deref())
        .any(|endpoint| endpoint.trim().starts_with("serial://"))
}

/// What stands under the computer's name, the last first where there is no room for all: where it is, unless
/// the `heading` says it, its board, and its system. For one on a cable that is the `cable`.
fn caption(
    make: &Make<'_>,
    heading: &str,
    site: Option<&str>,
    cable: bool,
    chip: Option<&str>,
) -> Vec<String> {
    let beside = match site {
        _ if cable => Some(computer_texts::USB_SERIAL),
        Some(site) if heading.contains(site) => None,
        site => site,
    };
    let (board, system) = match chip {
        Some(model) if heading.contains(model) => (texts::KIND_CHIP.to_owned(), String::new()),
        Some(model) => (model.to_owned(), String::new()),
        None => (
            make.board.map(short_board).unwrap_or_default().to_owned(),
            texts::operating_system(make.os),
        ),
    };
    [beside.unwrap_or_default().to_owned(), board, system]
        .into_iter()
        .filter(|part| !unknown(part))
        .collect()
}

/// `Add runtime` in the head of the computer's frame. It never goes away: where no runtime can be added now it
/// says why.
fn add_runtime(host: &Host, here: bool, site: Option<&str>, chip: bool, busy: bool) -> Action {
    let site = match site {
        _ if here => Site::Here,
        Some(address) => Site::There {
            address,
            system: Some(host.os.trim())
                .filter(|system| !unknown(system))
                .unwrap_or_default(),
        },
        None => Site::Unknown,
    };
    let why = if busy {
        Some(computer_texts::BEING_INSTALLED)
    } else {
        chip.then_some(computer_texts::CHIP_RUNS_ONE)
    };
    slots::add_runtime(&site, why)
}

/// Whether nothing is known of the computer yet: none of its runtimes answered in time, and none ever
/// did.
fn late(host: &Host, facts: &Facts) -> bool {
    host.all_runtimes().all(|runtime| {
        let endpoint = runtime.control_endpoint.as_deref().map(str::trim);
        endpoint.is_some_and(|endpoint| facts.late.contains(endpoint))
    })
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

/// The cards of every runtime on the host, side by side in their order, those in containers too.
fn cards(host: &Host, place: Place<'_>, facts: &Facts) -> Vec<Runtime> {
    let bare = host.runtimes.iter().map(|runtime| (runtime, None));
    let contained = host.containers.iter().flat_map(|container| {
        let name = container.name.as_str();
        container.runtimes.iter().map(move |own| (own, Some(name)))
    });
    let mut runtimes: Vec<_> = bare.chain(contained).collect();
    runtimes
        .sort_by_key(|(runtime, _)| facts.places.get(&runtime.id).copied().unwrap_or(usize::MAX));
    runtimes
        .into_iter()
        .map(|(runtime, container)| runtimes::runtime(runtime, Place { container, ..place }, facts))
        .collect()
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
/// - A chip is headed by the chip's name, and by its address where it has one.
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
        let address = address::remote_address(host).filter(|_| !on_a_cable(host));
        return texts::chip_heading(model, address.as_deref());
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

/// The platform line: the chip, or the board and the operating system.
fn platform(make: &Make<'_>, chip: Option<&str>) -> Option<String> {
    if let Some(model) = chip {
        return Some(texts::chip_platform(model));
    }
    let board = make.board.map(short_board);
    let os = texts::operating_system(make.os);
    let os = Some(os.as_str()).filter(|os| !unknown(os));
    let line = texts::joined(&[board.unwrap_or_default(), os.unwrap_or_default()]);
    (!line.is_empty()).then_some(line)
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

/// Whether a report says nothing under a fact of the computer. A chip has no operating system.
fn unknown(fact: &str) -> bool {
    let fact = fact.trim();
    ["", "unknown", "none"]
        .iter()
        .any(|nothing| fact.eq_ignore_ascii_case(nothing))
}

/// The operating system and architecture, such as `Linux aarch64`; empty without a system.
fn system(make: &Make<'_>) -> String {
    let os = texts::operating_system(make.os);
    if unknown(&os) {
        return String::new();
    }
    [os.as_str(), make.arch.trim()]
        .into_iter()
        .filter(|part| !unknown(part))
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

pub(super) fn row(label: &str, value: impl Into<String>) -> Row {
    Row {
        label: label.to_owned(),
        value: value.into(),
        tone: None,
        wide: false,
        copy: None,
        link: None,
    }
}

/// The runtimes on the computer, each with its state and the way to it.
fn on_it(cards: &[Runtime]) -> Section {
    Section {
        heading: Some(texts::ROW_RUNTIMES.to_owned()),
        rows: cards
            .iter()
            .map(|card| Row {
                tone: Some(card.state.tone),
                link: Some(card.id.clone()),
                ..row(&card.name, card.state.word.as_str())
            })
            .collect(),
    }
}

/// The computer's facts, each when it is reported (specification 25 §5.12); `over` is what carries
/// the control connection to it.
fn inspector_rows(
    host: &Host,
    make: &Make<'_>,
    address: Option<&str>,
    over: Option<&str>,
    chip: Option<&str>,
) -> Vec<Row> {
    let mut rows = Vec::new();
    if let Some(address) = address.filter(|address| !address::is_loopback(address)) {
        rows.push(row(texts::ROW_ADDRESS, address));
    }
    if let Some(over) = over {
        rows.push(row(computer_texts::ROW_REACHED_OVER, over));
    }
    if reported(host) && !host.hostname.trim().is_empty() {
        rows.push(row(texts::ROW_HOST_NAME, host.hostname.trim()));
    }
    // A chip is a board by itself.
    if let Some(board) = chip.or(make.board).map(str::trim)
        && !board.is_empty()
    {
        rows.push(row(texts::ROW_BOARD, board));
    }
    let system = system(make);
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
