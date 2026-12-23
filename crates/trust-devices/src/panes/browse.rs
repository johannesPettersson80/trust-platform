//! The choice of what the program uses of a device (specification 25 §5.4 and §11.2): from what the
//! device answered and what the project already uses to the pane that the webview draws. This module
//! reads no socket, file or clock.

mod help;

use std::collections::HashSet;

use serde_json::{json, Map, Value};

use crate::browse::used::{self, Used};
use crate::browse::{data_type, Answer, Below, Browsed, BrowsedNode, Resolved};
use crate::request::BrowseRequest;
use crate::texts::browse as texts;
use crate::texts::cards::card_name;
use crate::texts::connections::terminal;
use crate::view::devices::without_place;
use crate::view::types::{
    Action, BrowseKind, BrowsePart, BrowseView, Emphasis, ErrorBox, FieldOption, ItemId, Op, Pane,
    PortInput, SaveButton, SearchBox, Toggle, TreeNode, UiOp,
};

/// The pane's identity: one choice is open at a time.
pub(crate) const PANE: &str = "browse";

/// How many entries a list may have before it needs a search.
const EASY_TO_SEE: usize = 8;
/// How many matches of a search the pane draws; more than that nobody reads.
const MOST_MATCHES: usize = 200;

/// What a protocol offers as a choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Capability {
    /// What the pane shows.
    pub(crate) kind: BrowseKind,
    /// The `comm.browse_symbols` kind that the device is asked for.
    pub(crate) wire_kind: &'static str,
    /// Whether it shows the program's own variables instead of a device's.
    pub(crate) local: bool,
}

/// The choice that `protocol` offers, or `None` when it offers none.
#[must_use]
pub(crate) fn capability(protocol: &str) -> Option<Capability> {
    let (kind, wire_kind, local) = match protocol {
        "opcua_client" => (BrowseKind::Nodes, "nodes", false),
        "ethercat" => (BrowseKind::Channels, "channels", false),
        "ads" => (BrowseKind::AdsTags, "symbols", false),
        "opcua" | "ads_server" => (BrowseKind::Expose, "symbols", true),
        _ => return None,
    };
    Some(Capability {
        kind,
        wire_kind,
        local,
    })
}

/// The kind that a request's word stands for: the way back from [`Capability::wire_kind`].
#[must_use]
pub(crate) fn kind_of_request(word: &str) -> BrowseKind {
    match word {
        "nodes" => BrowseKind::Nodes,
        "channels" => BrowseKind::Channels,
        _ => BrowseKind::Expose,
    }
}

/// Opens the choice of what the program uses of the connection `id`.
#[must_use]
pub(crate) fn of_connection(id: &ItemId, name: &str, capability: Capability) -> Pane {
    Pane::Browse {
        request: json!({
            "source": { "connection": id, "connection_name": name },
            "kind": capability.wire_kind,
        }),
    }
}

/// A device that a search found, or that answered at an address that the user typed.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Found<'a> {
    /// Its identity.
    pub(crate) id: &'a str,
    /// Its name.
    pub(crate) name: &'a str,
    /// The protocol of the connection that it would become.
    pub(crate) protocol: &'a str,
    /// How it is reached.
    pub(crate) target: &'a Value,
    /// The runtime whose program would use it.
    pub(crate) runtime: Option<&'a str>,
}

impl Found<'_> {
    /// Opens the choice of its variables, with `port` of a controller first.
    #[must_use]
    pub(crate) fn choose(&self, port: Option<u16>) -> Pane {
        let mut request = json!({
            "source": {
                "found": self.id,
                "connection_name": self.name,
                "protocol": self.protocol,
                "target": self.target,
            },
            "kind": capability(self.protocol).map_or("symbols", |choice| choice.wire_kind),
        });
        if let Some(runtime) = self.runtime {
            request["source"]["runtime"] = json!(runtime);
        }
        if let Some(port) = port {
            request["port"] = json!(port);
        }
        Pane::Browse { request }
    }
}

/// What one pane is drawn from.
#[derive(Clone, Copy)]
pub(crate) struct Browse<'a> {
    /// The device.
    pub(crate) resolved: &'a Resolved,
    /// The request that opened the pane.
    pub(crate) request: &'a BrowseRequest,
    /// What each port of the device answered; a device without ports has one answer.
    pub(crate) answers: &'a [(u16, Answer)],
}

/// The pane, as far as the device has answered.
#[must_use]
pub(crate) fn view(data: &Browse<'_>) -> BrowseView {
    let Resolved {
        kind,
        protocol,
        name,
        ..
    } = data.resolved;
    let kind = *kind;
    let used = used::of(data.resolved);
    let parts: Vec<BrowsePart> = data
        .answers
        .iter()
        .map(|(port, answer)| part(data, &used, *port, answer))
        .collect();
    let entries: Vec<&TreeNode> = parts.iter().flat_map(|part| entries(&part.nodes)).collect();
    let can_choose = entries.iter().any(|entry| entry.selectable);
    let can_change = match kind {
        BrowseKind::Nodes | BrowseKind::AdsTags => entries
            .iter()
            .any(|entry| entry.selectable && entry.access.is_none()),
        BrowseKind::Expose => protocol == "ads_server",
        BrowseKind::Channels => false,
    };
    let loading = data
        .answers
        .iter()
        .any(|(_, answer)| answer.as_ref().is_none_or(is_being_read));
    BrowseView {
        id: PANE.to_owned(),
        title: texts::title(kind).to_owned(),
        subtitle: card_name(name, protocol, None),
        kind,
        loading,
        close_label: texts::CLOSE.to_owned(),
        hint: can_choose.then(|| texts::hint(kind).to_owned()),
        search: (entries.len() > EASY_TO_SEE).then(|| SearchBox {
            placeholder: texts::find(kind).to_owned(),
            no_match: if parts.iter().any(|part| waits(&part.nodes)) {
                texts::NOTHING_FOUND_YET
            } else {
                texts::NOTHING_FOUND
            }
            .to_owned(),
            most: MOST_MATCHES,
            more: texts::MORE_MATCHES.to_owned(),
        }),
        port: (kind == BrowseKind::AdsTags).then(|| port_input(data)),
        error: None,
        again: (!loading).then(|| {
            read_again(
                data,
                data.resolved.port,
                "read_again",
                texts::READ_AGAIN,
                false,
            )
        }),
        write: (can_choose && can_change).then(|| Toggle {
            label: texts::writable(kind).to_owned(),
            help: texts::writable_help(kind).to_owned(),
        }),
        save: can_choose.then(|| save(data)),
        parts,
    }
}

/// The pane of a choice that names no device that can be asked.
#[must_use]
pub(crate) fn failure(request: &BrowseRequest, kind: BrowseKind, error: ErrorBox) -> BrowseView {
    BrowseView {
        id: PANE.to_owned(),
        title: texts::title(kind).to_owned(),
        subtitle: request
            .source
            .connection_name()
            .unwrap_or_default()
            .to_owned(),
        kind,
        loading: false,
        close_label: texts::CLOSE.to_owned(),
        hint: None,
        search: None,
        parts: Vec::new(),
        port: None,
        error: Some(error),
        again: None,
        write: None,
        save: None,
    }
}

/// Whether a group that the user opened is still being read.
fn is_being_read(answer: &Result<Browsed, String>) -> bool {
    fn reading(nodes: &[BrowsedNode]) -> bool {
        nodes
            .iter()
            .any(|node| node.below == Below::Reading || reading(&node.children))
    }
    answer.as_ref().is_ok_and(|browsed| reading(&browsed.tree))
}

/// The entries of `nodes`, without the groups that hold them.
fn entries(nodes: &[TreeNode]) -> Vec<&TreeNode> {
    nodes
        .iter()
        .flat_map(|node| {
            if node.is_group() {
                entries(&node.children)
            } else {
                vec![node]
            }
        })
        .collect()
}

/// Whether the node `id` says something about the server instead of its machine: it is one of the
/// nodes that OPC UA gives every server.
fn is_about_the_server(id: Option<&str>) -> bool {
    id.is_some_and(|id| !id.starts_with("ns="))
}

/// Whether a group of the machine itself waits to be opened. What a server says about itself always
/// does.
fn waits(nodes: &[TreeNode]) -> bool {
    nodes.iter().any(|node| {
        (node.open.is_some() && !is_about_the_server(node.open.as_deref())) || waits(&node.children)
    })
}

/// How many variables a group may open with when nobody asked for them.
const MOST_AT_ONCE: usize = 40;

/// Opens the way to the first variables, so that the user sees at once what there is to tick: the
/// pane never starts with closed groups alone, unless each of them is a long list. Answers whether
/// variables are to be seen in `nodes`.
fn show_first(nodes: &mut [TreeNode]) -> bool {
    if nodes.iter().any(|node| !node.is_group()) {
        return nodes.len() <= MOST_AT_ONCE;
    }
    let seen = |node: &mut TreeNode| node.unfolded && show_first(&mut node.children);
    if nodes.iter_mut().any(seen) {
        return true;
    }
    for node in nodes {
        if !node.children.is_empty() && node.open.is_none() && show_first(&mut node.children) {
            node.unfolded = true;
            return true;
        }
    }
    false
}

/// Opens the groups that lead to what the project uses, and one that is the machine's only group.
/// Answers whether the project uses anything in `nodes`.
fn unfold(nodes: &mut [TreeNode]) -> bool {
    let alone = nodes
        .iter()
        .filter(|node| !is_about_the_server(node.open.as_deref()))
        .count()
        == 1;
    let mut any_used = false;
    for node in nodes {
        let used = node.used || unfold(&mut node.children);
        node.unfolded = !node.children.is_empty() && node.open.is_none() && (used || alone);
        any_used |= used;
    }
    any_used
}

/// What one port of the device answered, or the whole device when it has no ports.
fn part(data: &Browse<'_>, used: &[Used], port: u16, answer: &Answer) -> BrowsePart {
    let Resolved { kind, name, .. } = data.resolved;
    let kind = *kind;
    let tags = kind == BrowseKind::AdsTags;
    let mut shown = BrowsePart {
        id: port.to_string(),
        title: tags.then(|| texts::port_title(port)),
        note: None,
        nodes: Vec::new(),
        empty_text: None,
        hint: None,
        route: None,
        error: None,
    };
    let browsed = match answer {
        None => {
            shown.empty_text = Some(if tags {
                texts::READING.to_owned()
            } else {
                texts::reading(kind, name)
            });
            return shown;
        }
        Some(Err(message)) => {
            shown.error = Some(help::failed(data, port, message));
            return shown;
        }
        Some(Ok(browsed)) => browsed,
    };
    if let Some(route) = browsed.route.as_ref().filter(|route| route.missing) {
        shown.route = Some(help::route(data, port, route.plan.as_ref()));
        return shown;
    }
    if let Some(error) = &browsed.error {
        shown.error = Some(help::problem(data, port, error));
        return shown;
    }
    shown.nodes = Entries { data, used, port }.of(browsed);
    let count = entries(&shown.nodes).len();
    shown.note = tags.then(|| texts::count(count));
    shown.empty_text = shown
        .nodes
        .is_empty()
        .then(|| texts::nothing_offered(kind).to_owned());
    let more = waits(&shown.nodes).then(|| texts::READ_WHEN_OPENED.to_owned());
    let hints: Vec<String> = browsed.warnings.iter().cloned().chain(more).collect();
    shown.hint = (!hints.is_empty()).then(|| hints.join(" "));
    shown
}

/// What turns the device's answer into the entries of one part.
struct Entries<'a> {
    data: &'a Browse<'a>,
    used: &'a [Used],
    port: u16,
}

impl Entries<'_> {
    fn kind(&self) -> BrowseKind {
        self.data.resolved.kind
    }

    /// The entries in the device's order, what an OPC UA server says about itself after its machine,
    /// and last the ones that the project uses and the device does not show.
    fn of(&self, browsed: &Browsed) -> Vec<TreeNode> {
        let mut shown = HashSet::new();
        let (about, own): (Vec<&BrowsedNode>, Vec<&BrowsedNode>) =
            browsed.tree.iter().partition(|node| {
                self.kind() == BrowseKind::Nodes && is_about_the_server(node.node_id.as_deref())
            });
        let mut nodes = self.nodes(own.into_iter().chain(about), &mut shown);
        if let ([all], BrowseKind::Expose) = (nodes.as_mut_slice(), self.kind()) {
            // One group that holds every variable of the program says nothing.
            nodes = std::mem::take(&mut all.children);
        }
        let gone: Vec<TreeNode> = self
            .used
            .iter()
            .filter(|used| self.is_of_port(&used.key) && !shown.contains(&used.key))
            .map(gone)
            .collect();
        if !gone.is_empty() {
            let heading = if waits(&nodes) {
                texts::USED_ELSEWHERE
            } else {
                texts::gone(self.kind())
            };
            nodes.push(TreeNode {
                children: gone,
                ..group("gone", heading, "")
            });
        }
        if !unfold(&mut nodes) {
            show_first(&mut nodes);
        }
        nodes
    }

    fn is_of_port(&self, key: &str) -> bool {
        self.kind() != BrowseKind::AdsTags
            || used::tag_of(key).is_some_and(|(port, _)| port == self.port)
    }

    fn nodes<'n>(
        &self,
        nodes: impl IntoIterator<Item = &'n BrowsedNode>,
        shown: &mut HashSet<String>,
    ) -> Vec<TreeNode> {
        let mut projected: Vec<TreeNode> = nodes
            .into_iter()
            .filter_map(|node| {
                let entry = node
                    .is_entry(self.kind())
                    .then(|| self.entry(node, shown))
                    .flatten();
                let children = self.nodes(&node.children, shown);
                let (open, note) = match &node.below {
                    Below::Read => (None, None),
                    Below::Unread => (node.node_id.clone(), None),
                    Below::Reading => (None, Some(texts::READING.to_owned())),
                    Below::Refused(reason) => (None, Some(reason.clone())),
                };
                if children.is_empty() && open.is_none() && note.is_none() {
                    return entry;
                }
                // A variable that holds others is the first in its own group.
                Some(TreeNode {
                    children: entry.into_iter().chain(children).collect(),
                    open,
                    note,
                    ..group(&node.path, &self.heading(node), &node.path)
                })
            })
            .collect();
        // A controller lists its symbols in the order of its memory.
        if self.kind() == BrowseKind::AdsTags {
            projected.sort_by(|left, right| left.name.cmp(&right.name));
        }
        projected
    }

    fn entry(&self, node: &BrowsedNode, shown: &mut HashSet<String>) -> Option<TreeNode> {
        let key = used::key(self.kind(), self.port, node)?;
        shown.insert(key.clone());
        let used = self.used.iter().find(|used| used.key == key);
        let rule = (self.kind() == BrowseKind::Expose && used.is_none())
            .then(|| used::rule_of(self.data.resolved, &key))
            .flatten();
        let type_label = if self.kind() == BrowseKind::Nodes {
            data_type(node).map(str::to_owned)
        } else {
            node.data_type.clone().or_else(|| node.type_label.clone())
        };
        let unreadable = self.kind() == BrowseKind::Nodes && type_label.is_none();
        let reason = if unreadable {
            Some(texts::TYPE_NOT_READABLE.to_owned())
        } else {
            rule.as_deref().map(texts::published_by)
        };
        let path = match self.kind() {
            BrowseKind::Expose => used::global_name(&node.path),
            _ => &node.path,
        };
        Some(TreeNode {
            name: node.name.clone(),
            path: path.to_owned(),
            type_label,
            access: self.access(node, &key),
            // What is used can always be given up.
            selectable: used.is_some() || reason.is_none(),
            select_label: Some(texts::use_this(&self.called(path))),
            used: used.is_some() || rule.is_some(),
            // The program can have a variable of its own for a channel that nobody has ticked.
            variable: used
                .and_then(|used| used.variable.clone())
                .or_else(|| self.data.resolved.names.get(path).cloned()),
            reason,
            children: Vec::new(),
            unfolded: false,
            open: None,
            note: None,
            key,
        })
    }

    /// What the entry at `path` is called where it stands alone.
    fn called(&self, path: &str) -> String {
        let bus = self.data.resolved.connections.first();
        match bus.filter(|_| self.kind() == BrowseKind::Channels) {
            Some(bus) => used::channel(&bus.params, path),
            None => path.to_owned(),
        }
    }

    /// The name of the group `node`: a terminal with its place on the bus, which tells two of one kind apart.
    fn heading(&self, node: &BrowsedNode) -> String {
        match used::place(&node.path).filter(|_| self.kind() == BrowseKind::Channels) {
            Some(place) => terminal(without_place(&node.name, Some(place)), place, None),
            None => node.name.clone(),
        }
    }

    fn access(&self, node: &BrowsedNode, key: &str) -> Option<String> {
        let resolved = self.data.resolved;
        let access = match self.kind() {
            BrowseKind::Nodes | BrowseKind::AdsTags => {
                (node.writable == Some(false)).then_some(texts::READ_ONLY)
            }
            BrowseKind::Expose if resolved.protocol == "ads_server" => resolved
                .connections
                .iter()
                .flat_map(|connection| used::texts(&connection.params, "writable"))
                .any(|name| used::global_name(&name) == key)
                .then_some(texts::CAN_BE_CHANGED),
            BrowseKind::Channels | BrowseKind::Expose => None,
        };
        access.map(str::to_owned)
    }
}

fn group(key: &str, name: &str, path: &str) -> TreeNode {
    TreeNode {
        key: format!("group:{key}"),
        name: name.to_owned(),
        path: path.to_owned(),
        type_label: None,
        access: None,
        selectable: false,
        select_label: None,
        used: false,
        variable: None,
        reason: None,
        children: Vec::new(),
        unfolded: false,
        open: None,
        note: None,
    }
}

fn gone(used: &Used) -> TreeNode {
    TreeNode {
        key: used.key.clone(),
        selectable: true,
        select_label: Some(texts::use_this(&used.source)),
        used: true,
        variable: used.variable.clone(),
        ..group("", &used.source, &used.source)
    }
}

fn save(data: &Browse<'_>) -> SaveButton {
    let Resolved { kind, refusal, .. } = data.resolved;
    SaveButton {
        action: Action {
            id: "save".to_owned(),
            label: texts::SAVE.to_owned(),
            enabled: refusal.is_none(),
            reason: refusal.clone(),
            emphasis: Emphasis::Primary,
            confirm: None,
            op: Op::Rust {
                action: "browse.save".to_owned(),
                payload: payload(data),
            },
        },
        unchanged: texts::NOTHING_CHANGED.to_owned(),
        add: texts::add(*kind),
        remove: texts::remove(*kind),
        both: texts::both(*kind).to_owned(),
        note: (*kind == BrowseKind::Channels).then(|| texts::EVERY_CHANNEL.to_owned()),
    }
}

fn port_input(data: &Browse<'_>) -> PortInput {
    PortInput {
        title: texts::ANOTHER_PORT.to_owned(),
        label: texts::PORT.to_owned(),
        help: texts::PORT_HELP.to_owned(),
        suggestions: texts::PORTS
            .iter()
            .filter(|(port, _)| !data.answers.iter().any(|(shown, _)| shown == port))
            .map(|(port, name)| FieldOption {
                value: port.to_string(),
                label: (*name).to_owned(),
            })
            .collect(),
        read: Action {
            id: "read_port".to_owned(),
            label: texts::READ.to_owned(),
            enabled: true,
            reason: None,
            emphasis: Emphasis::Secondary,
            confirm: None,
            op: Op::Rust {
                action: "browse.port".to_owned(),
                payload: payload(data),
            },
        },
    }
}

/// What every action of the pane says of the choice that it belongs to.
fn payload(data: &Browse<'_>) -> Value {
    json!({
        "pane": PANE,
        "runtime": data.resolved.runtime,
        "request": request(data, false, data.request.port),
    })
}

/// The request that opens this choice again.
fn request(data: &Browse<'_>, trust: bool, port: Option<u16>) -> Value {
    let mut request = json!({
        "session": data.request.session,
        "seq": data.request.seq,
        "source": source(data),
        "kind": data.request.kind,
        "open": data.request.open,
        "trust_server_certificate": trust,
    });
    if let Some(port) = port {
        request["port"] = json!(port);
    }
    request
}

/// The device that the choice belongs to: the connection of the project, or what a search found.
fn source(data: &Browse<'_>) -> Value {
    let asked = &data.request.source;
    if let Some(connection) = asked.connection() {
        return json!({ "connection": connection, "connection_name": data.resolved.name });
    }
    let target = asked.target().cloned().unwrap_or_else(Map::new);
    let mut source = json!({
        "found": asked.found(),
        "connection_name": data.resolved.name,
        "protocol": data.resolved.protocol,
        "target": target,
    });
    if let Some(runtime) = &asked.runtime {
        source["runtime"] = json!(runtime);
    }
    source
}

/// The action that opens this choice again and asks the device anew.
fn read_again(data: &Browse<'_>, port: u16, id: &str, label: &str, trust: bool) -> Action {
    let port = (data.resolved.kind == BrowseKind::AdsTags).then_some(port);
    Action {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op: Op::Ui {
            ui: UiOp::Open {
                pane: Pane::Browse {
                    request: request(data, trust, port),
                },
            },
        },
    }
}
