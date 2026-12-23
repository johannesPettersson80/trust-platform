//! The view projection: a pure function from one gather and the extension's facts to
//! the whole panel, `DevicesView`. It reads no file, socket or clock; the time is passed in.
//!
//! - `types`: the contract.
//! - `health`: the health rules, the rollup and the product words of the states.
//! - `computers` and `runtimes`: the frames and the cards, with their inspectors; `lifecycle`:
//!   a runtime's actions; `list`: the list's columns and rows.
//! - `slots`: the places where something can be added; `routes`: what carries the control connection
//!   to another computer.
//! - `states`: the one word of every connection's state; `story`: what the state of an item means,
//!   what is wrong with it and what helps.
//! - `status`, `address` and `chips`: what a `status` answer says, how addresses are shown, and
//!   which platform names a chip.
//!
//! - `branches`: the wiring that the canvas draws under and between the runtimes.
//! - `connections`: the connection pills and their inspectors; `devices`: the devices and
//!   systems at their other ends, and what reaches what; `search`: the protocol filter and the
//!   search; `issues`: the issues list, the banner and the summary strip.
//!
//! The add dialog and the forms are built in [the `panes` namespace](crate::panes), which answers the
//! pane types of `types`, and the shelf of what was found in `found`.

pub(crate) mod branches;
pub(crate) mod chips;
pub(crate) mod computers;
pub(crate) mod connections;
pub(crate) mod devices;
pub mod health;
pub(crate) mod hits;
mod installing;
pub(crate) mod issues;
pub(crate) mod lifecycle;
pub(crate) mod list;
mod order;
mod plants;
pub(crate) mod refused;
mod routes;
pub(crate) mod runtimes;
pub(crate) mod search;
mod shared;
pub(crate) mod slots;
pub(crate) mod states;
pub(crate) mod status;
pub(crate) mod story;
pub mod types;
pub(crate) mod updating;

use std::path::{Path, PathBuf};

use crate::found::{self, Around, Canvas};
use crate::gather::Gathered;
use crate::inputs;
use crate::request::{RunMode, ViewRequest};
use crate::texts::graph as texts;
use crate::topology::{self, Topology};
use types::{
    AddDialog, AddGroup, DevicesView, ProjectBar, ProjectChoice, Toolbar, ViewSwitch,
    SCHEMA_VERSION,
};

/// The whole panel for one gather. `this_computer` is the host ID that this
/// computer's runtimes report, when the caller knows it; `now_ms` is the time of the view, in
/// milliseconds since the Unix epoch.
#[must_use]
pub fn project(
    gathered: &Gathered,
    request: &ViewRequest,
    this_computer: Option<&str>,
    now_ms: u64,
) -> DevicesView {
    project_around(gathered, request, this_computer, now_ms, &Around::default())
}

/// [`project`] with what was found `around` this computer.
#[must_use]
pub(crate) fn project_around(
    gathered: &Gathered,
    request: &ViewRequest,
    this_computer: Option<&str>,
    now_ms: u64,
    around: &Around,
) -> DevicesView {
    let inputs = inputs::read(gathered, &request.host, this_computer, around);
    let mut facts = inputs.facts;
    let mut topology = topology::merge(&inputs.topology);
    topology.issues.extend(inputs.issues);
    facts.separate_project = stands_alone(&topology, &facts);
    // The Simulator is always there, so there is always a way back to it (specification 25 §5.6).
    let simulated = |runtime: &topology::Runtime| {
        runtimes::owner(runtime, &facts) == lifecycle::Owner::Simulator
    };
    if !topology.runtimes().any(simulated) {
        topology::add_simulator(&mut topology, &inputs.topology);
    }
    topology::settle(&mut topology, |runtime| {
        runtimes::settled_key(runtime, &facts)
    });
    facts.places = order::settle(&mut topology, &inputs.topology, &facts);
    render(&topology, &facts, gathered, request, now_ms, around)
}

/// Whether the project's configuration is drawn beside the run target, not as it: another runtime
/// of the panel is the one at the run target's control endpoint, such as a managed runtime. The
/// configuration is then the simulator's, which runs the open project.
fn stands_alone(topology: &Topology, facts: &inputs::Facts) -> bool {
    let Some(target) = facts
        .project_target
        .as_ref()
        .map(|target| target.endpoint.trim())
        .filter(|endpoint| !endpoint.is_empty() && facts.mode == RunMode::Online)
    else {
        return false;
    };
    let configured =
        |runtime: &topology::Runtime| runtime.origin == topology::RuntimeOrigin::Configured;
    topology.runtimes().any(configured)
        && topology.runtimes().any(|runtime| {
            !configured(runtime)
                && runtime
                    .control_endpoint
                    .as_deref()
                    .is_some_and(|endpoint| endpoint.trim() == target)
        })
}

fn render(
    topology: &Topology,
    facts: &inputs::Facts,
    gathered: &Gathered,
    request: &ViewRequest,
    now_ms: u64,
    around: &Around,
) -> DevicesView {
    let mut computers = computers::computers(topology, facts, now_ms);
    connections::fill(
        &mut computers,
        topology,
        &connections::Context::new(facts, &request.host.io_state, now_ms),
        |runtime| {
            crate::panes::forms::Catalog::for_runtime(gathered, runtime.control_endpoint.as_deref())
        },
    );
    plants::fill(&mut computers, &gathered.plants);
    let mut graph = devices::graph(topology, &computers, now_ms);
    let issues = issues::issues(topology, facts, &computers, &graph.devices);
    let filter = search::apply_filter(
        topology,
        &mut computers,
        &mut graph,
        &issues,
        &request.view.hidden_protocols,
        request.view.selected.as_deref(),
    );
    let mut search =
        search::apply_search(&mut computers, &mut graph, &issues, &request.view.search);
    let between = branches::fill(&mut computers, &graph.devices, &graph.links);
    shared::describe(&mut graph.devices, &between, &computers);
    story::devices_in_trouble(&mut computers, &between.peers);
    search.hits = hits::find(&computers, &graph.devices, &between, &request.view.search);
    branches::list_in_panels(&mut computers);
    runtimes::sign_run_target(&mut computers);
    story::one_main_button(&mut computers, &mut graph.devices);
    let list = list::table(&computers, &graph.devices, &between);
    let running = topology
        .runtimes()
        .filter(|runtime| runtimes::runs(runtime, facts))
        .count();
    let canvas = Canvas {
        topology,
        facts,
        computers: &computers,
    };
    let shelf = found::shelf(canvas, around, &request.view);
    let search_options = request
        .view
        .search_options
        .then(|| found::options(canvas, around, &request.host.settings.ads_discovery_ports));
    let [add, discover] = lifecycle::toolbar_actions();
    let add_dialog = crate::panes::add::add_dialog(topology, facts, gathered, request);
    search.add = hits::offered(&add_dialog, &request.view.search);
    DevicesView {
        schema_version: SCHEMA_VERSION,
        generated_ms: now_ms,
        toolbar: Toolbar {
            add,
            discover,
            view_switch: ViewSwitch {
                topology: texts::VIEW_TOPOLOGY.to_owned(),
                list: texts::VIEW_LIST.to_owned(),
            },
        },
        project: project_bar(
            &gathered.project.projects,
            gathered.project.chosen.as_deref(),
        ),
        summary: issues::summary(&computers, running, &issues),
        banner: issues::banner(topology),
        no_project: no_project(gathered, &computers),
        issues,
        filter,
        search,
        networks: computers::networks(topology, &computers),
        computers,
        devices: graph.devices,
        shared: between.shared,
        peers: between.peers,
        shelf,
        search_options,
        add: add_dialog,
        list,
        explanations: texts::EXPLANATIONS
            .iter()
            .map(|(action, what)| ((*action).to_owned(), (*what).to_owned()))
            .collect(),
        notices: Vec::new(),
    }
}

/// What stands in place of the plant while no project is open: how to get one. A runtime that the user
/// has added is drawn all the same.
fn no_project(gathered: &Gathered, computers: &[types::Computer]) -> Option<types::Banner> {
    let mut runtimes = computers.iter().flat_map(|computer| &computer.runtimes);
    let only_the_simulator = runtimes.all(|runtime| runtime.icon == types::RuntimeIcon::Simulator);
    if gathered.project.chosen.is_some() || !only_the_simulator {
        return None;
    }
    let step = |id: &str, label: &str, emphasis, effect| types::Action {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: true,
        reason: None,
        emphasis,
        confirm: None,
        op: types::Op::Host { effect },
    };
    Some(types::Banner {
        tone: types::Tone::Neutral,
        text: texts::OPEN_A_PROJECT.to_owned(),
        actions: vec![
            step(
                "create_project",
                texts::CREATE_PROJECT,
                types::Emphasis::Primary,
                types::HostEffect::NewProject,
            ),
            step(
                "open_folder",
                texts::OPEN_FOLDER,
                types::Emphasis::Secondary,
                types::HostEffect::OpenFolder,
            ),
        ],
    })
}

/// The add dialog before its catalog is read: its title and its search entry.
pub(crate) fn empty_add_dialog() -> AddDialog {
    AddDialog {
        title: texts::ADD_DIALOG_TITLE.to_owned(),
        found_heading: crate::texts::found::AROUND_THIS_COMPUTER.to_owned(),
        runtimes: AddGroup {
            label: texts::RUNTIMES_GROUP.to_owned(),
            entries: Vec::new(),
        },
        groups: Vec::new(),
        catalog_state: None,
        close_label: texts::ADD_DIALOG_CLOSE.to_owned(),
    }
}

/// The project name and the projects of the workspace (specification 25 §5.11).
pub(crate) fn project_bar(projects: &[PathBuf], chosen: Option<&Path>) -> ProjectBar {
    let name = |path: &Path| {
        if projects
            .iter()
            .any(|other| other != path && other.file_name() == path.file_name())
        {
            return path.display().to_string();
        }
        path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    };
    let Some(chosen) = chosen else {
        return ProjectBar {
            name: texts::NO_PROJECT.to_owned(),
            root: String::new(),
            choices: Vec::new(),
        };
    };
    ProjectBar {
        name: name(chosen),
        root: chosen.display().to_string(),
        choices: projects
            .iter()
            .map(|path| ProjectChoice {
                name: name(path),
                root: path.display().to_string(),
                selected: path == chosen,
            })
            .collect(),
    }
}

#[cfg(test)]
pub(crate) mod tests;
