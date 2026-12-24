//! Reading what a device offers (specification 25 §5.4 and §11.2). This module holds the I/O: it
//! finds the runtime and the device that the request names in what the session last showed, asks
//! from where the program will reach the device, and returns typed facts. The labels and the
//! decisions are in `panes::browse`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Map, Value};
use trust_runtime::bundle_builder::io_variables::channels_in_the_program;
use trust_runtime::control::offline_comm_browse_symbols_project_json;
use trust_runtime::io::params_toml;

use super::{server, twincat};
use crate::actions::write::{self, Asker};
use crate::panes::browse::{self, Capability};
use crate::request::{BrowseRequest, BrowseSource, Token};
use crate::session::{KnownConnection, KnownRuntime, Session};
use crate::texts::browse as texts;
use crate::texts::settings::project_elsewhere;
use crate::view::types::{BrowseKind, ErrorBox, ItemId};

/// How long a runtime may take to read a whole server for the panel.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// Why an origin's answer did not decode.
const ANSWER_DID_NOT_DECODE: &str = "The origin's browse answer did not decode.";

/// The typed answer of one `comm.browse_symbols` (specification 11, "Symbol browsing").
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Browsed {
    /// The nodes, in browse order.
    pub(crate) tree: Vec<BrowsedNode>,
    /// The protocol error the origin classified, when it classified one.
    pub(crate) error: Option<BrowsedError>,
    /// The route status the origin reported, when it reported one (specification 11, "Symbol
    /// browsing"): a missing route with its credential-free plan, or the accepted route.
    pub(crate) route: Option<BrowsedRoute>,
    /// The tags of a `TwinCAT` controller as an import takes them, so that the project gets what
    /// the runtime read and nobody has to read it again.
    pub(crate) snapshot: Option<Value>,
    /// What the user should know about the answer, such as a group that is too long to show.
    pub(crate) warnings: Vec<String>,
}

/// The route status of one browse answer (specification 11, "Symbol browsing").
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BrowsedRoute {
    /// Whether the origin reported the route missing.
    pub(crate) missing: bool,
    /// The credential-free route plan, when the origin sent one.
    pub(crate) plan: Option<Value>,
}

/// One node of the origin's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BrowsedNode {
    /// Its origin-side identity.
    pub(crate) id: String,
    /// Its name.
    pub(crate) name: String,
    /// Its path.
    pub(crate) path: String,
    /// Its raw protocol type, such as the OPC UA `NodeId` of its data type.
    pub(crate) type_label: Option<String>,
    /// Its raw protocol identity, which round-trips into `comm.apply` (specification 25 §11.2).
    pub(crate) node_id: Option<String>,
    /// Its apply-ready data type.
    pub(crate) data_type: Option<String>,
    /// Whether the origin reported it writable.
    pub(crate) writable: Option<bool>,
    /// Its children.
    pub(crate) children: Vec<BrowsedNode>,
    /// Whether they were read.
    pub(crate) below: Below,
}

/// What is known about the children of a node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Below {
    /// They were read.
    Read,
    /// The device has more than one answer holds: they are read when the user opens the node.
    Unread,
    /// They are being read.
    Reading,
    /// They could not be read, with the reason.
    Refused(String),
}

impl BrowsedNode {
    /// Gives the node, which was read from its parent on, the parent's place in the whole tree.
    pub(crate) fn move_below(&mut self, parent: &str) {
        self.path = format!("{parent}/{}", self.path);
        for child in &mut self.children {
            child.move_below(parent);
        }
    }

    /// Whether this is something that a project can use, and not only a group of others. An OPC UA
    /// variable can hold variables itself, and an object without any is no variable.
    pub(crate) fn is_entry(&self, kind: BrowseKind) -> bool {
        if kind == BrowseKind::Nodes {
            self.data_type
                .as_deref()
                .is_some_and(|kind| kind != "object")
        } else {
            self.children.is_empty()
        }
    }
}

/// The protocol error of an origin's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BrowsedError {
    /// Its stable code, such as `endpoint_unreachable`.
    pub(crate) code: String,
    /// Its human message.
    pub(crate) message: String,
    /// The certificate of truST that the server does not accept, when that is the reason.
    pub(crate) own_certificate: Option<OwnCertificate>,
    /// The SHA-256 fingerprint of the server's certificate, when nobody trusted that one yet.
    pub(crate) server_certificate: Option<String>,
}

/// The certificate with which truST asks a server.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct OwnCertificate {
    /// Its name in the server's list.
    pub(crate) name: String,
    /// Its thumbprint there, in hexadecimal digits.
    pub(crate) thumbprint: String,
    /// Its bytes in base64.
    pub(crate) der: String,
}

impl Browsed {
    /// Reads one `comm.browse_symbols` answer.
    ///
    /// # Errors
    /// The answer is not an object.
    pub(crate) fn of(answer: &Value) -> Result<Self, String> {
        let Some(object) = answer.as_object() else {
            return Err(ANSWER_DID_NOT_DECODE.to_owned());
        };
        Ok(Self {
            tree: nodes(object.get("tree")),
            error: object.get("error").and_then(error_of),
            route: object.get("route").and_then(route_of),
            snapshot: object
                .get("ads_import")
                .and_then(|import| import.get("snapshot"))
                .filter(|snapshot| snapshot.is_object())
                .cloned(),
            warnings: object
                .get("warnings")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|warning| Some(warning.as_str()?.to_owned()))
                .collect(),
        })
    }

    /// Whether the server keeps truST out, whatever truST asks: nobody is there, or it does not
    /// accept truST's certificate.
    fn keeps_out(&self) -> bool {
        self.error.as_ref().is_some_and(|error| {
            matches!(
                error.code.as_str(),
                "client_cert_refused" | "endpoint_unreachable"
            )
        })
    }
}

/// The route status of an answer's `route`, when it carries one.
fn route_of(value: &Value) -> Option<BrowsedRoute> {
    let object = value.as_object()?;
    Some(BrowsedRoute {
        missing: object.get("status").and_then(Value::as_str) == Some("missing"),
        plan: object
            .get("route_plan")
            .filter(|plan| plan.is_object())
            .cloned(),
    })
}

/// The nodes of an answer's `tree`.
fn nodes(value: Option<&Value>) -> Vec<BrowsedNode> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(node)
        .collect()
}

/// One node of an answer's `tree` with its fields.
fn node(value: &Value) -> BrowsedNode {
    let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
    BrowsedNode {
        id: text("id").unwrap_or_default(),
        name: text("name").unwrap_or_default(),
        path: text("path").unwrap_or_default(),
        type_label: text("type"),
        node_id: text("node_id"),
        data_type: text("data_type"),
        writable: value.get("writable").and_then(Value::as_bool),
        children: nodes(value.get("children")),
        below: if value.get("unread").and_then(Value::as_bool) == Some(true) {
            Below::Unread
        } else {
            Below::Read
        },
    }
}

/// The protocol error of an answer's `error`, when it carries one.
fn error_of(value: &Value) -> Option<BrowsedError> {
    let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
    Some(BrowsedError {
        code: text("code")?,
        message: text("message").unwrap_or_default(),
        own_certificate: value
            .get("client_certificate")
            .and_then(|certificate| OwnCertificate::deserialize(certificate).ok()),
        server_certificate: text("server_certificate_sha256"),
    })
}

/// The device whose entries the pane shows.
#[derive(Debug, Clone)]
pub(crate) struct Resolved {
    /// The runtime whose program uses them.
    pub(crate) runtime: Option<ItemId>,
    /// That runtime's name.
    pub(crate) runtime_name: String,
    /// The connections that its project already has to this device: one, or one for each port of a
    /// `TwinCAT` controller.
    pub(crate) connections: Vec<KnownConnection>,
    /// The device's protocol.
    pub(crate) protocol: String,
    /// What the pane shows.
    pub(crate) kind: BrowseKind,
    /// The device's name.
    pub(crate) name: String,
    /// How the device is reached: the connection's settings, or what the search found.
    pub(crate) params: Map<String, Value>,
    /// What the program calls the channels of a bus that it has a variable for, by their paths.
    pub(crate) names: BTreeMap<String, String>,
    /// The ADS port that this browse reads; `0` for a device without ports.
    pub(crate) port: u16,
    /// The device in the session's cache.
    pub(crate) device: String,
    /// Whether the user gave a login for this server.
    pub(crate) signed_in: bool,
    /// Why a choice could not be saved.
    pub(crate) refusal: Option<String>,
}

/// Why a browse could not be opened, with the pane kind the request named, so that the failure
/// pane still shows the browse that was asked for.
#[derive(Debug)]
pub(crate) struct Unresolved {
    /// The failure.
    pub(crate) error: Box<ErrorBox>,
    /// What the pane browses.
    pub(crate) kind: BrowseKind,
}

/// What one browse needs, owned for the background run.
#[derive(Debug, Clone)]
pub(crate) struct Run {
    /// Who asks the device.
    at: Asker,
    /// The request that records the certificate of the OPC UA server that the user just trusted. It
    /// signs in to nothing, so no login goes to a server that is not trusted yet.
    record: Option<Value>,
    /// The `comm.browse_symbols` request.
    params: Value,
    /// The token the extension stored for the endpoint, when there is one.
    token: Option<Token>,
}

/// The connections of `runtime` to the controller that `params` reach: one for each of its ports.
fn to_controller(
    runtime: &KnownRuntime,
    protocol: &str,
    params: &Map<String, Value>,
) -> Vec<KnownConnection> {
    runtime
        .connections
        .iter()
        .filter(|other| other.protocol == protocol && twincat::same_device(&other.params, params))
        .cloned()
        .collect()
}

/// The device that a request names, as the session last showed it.
struct Asked<'a> {
    /// The runtime that it belongs to.
    runtime: Option<&'a KnownRuntime>,
    protocol: String,
    /// The connection that it is; `None` for a found one that no project has.
    named: Option<&'a KnownConnection>,
    params: Map<String, Value>,
}

impl<'a> Asked<'a> {
    fn of(session: &'a Session, source: &BrowseSource) -> Result<Self, String> {
        if let Some(id) = source.connection() {
            let (runtime, connection) = session
                .runtimes()
                .iter()
                .find_map(|runtime| Some((runtime, runtime.connection(id)?)))
                .ok_or_else(|| texts::connection_not_shown(id))?;
            return Ok(Self {
                runtime: Some(runtime),
                protocol: connection.protocol.clone(),
                named: Some(connection),
                params: connection.params.clone(),
            });
        }
        let (Some(_), Some(protocol)) = (source.found(), source.protocol()) else {
            return Err(texts::NO_SOURCE.to_owned());
        };
        let runtime = match &source.runtime {
            Some(id) => Some(
                session
                    .runtime(id)
                    .ok_or_else(|| crate::texts::forms::RUNTIME_NOT_SHOWN.to_owned())?,
            ),
            None => session
                .runtimes()
                .iter()
                .find(|runtime| runtime.folder.is_some()),
        };
        // A device that the project already has is the one of the project, whichever way it was
        // found: its own settings reach it.
        let target = source.target().cloned().unwrap_or_default();
        let named = runtime.and_then(|runtime| known(runtime, protocol, &target));
        let params = named.map_or(target, |named| named.params.clone());
        Ok(Self {
            runtime,
            protocol: protocol.to_owned(),
            named,
            params,
        })
    }
}

/// Finds the device that `request` names in what the session last showed, and what one browse of it
/// needs.
///
/// # Errors
/// The request names no device, the session has not shown it, its protocol offers no browse, or
/// nobody can reach it now.
pub(crate) fn resolve(
    session: &Session,
    request: &BrowseRequest,
) -> Result<(Resolved, Run), Unresolved> {
    let source = &request.source;
    let kind = browse::kind_of_request(&request.kind);
    let refuse = |detail: String| unresolved(kind, detail);
    let Asked {
        runtime,
        protocol,
        named,
        mut params,
    } = Asked::of(session, source).map_err(refuse)?;
    let capability =
        browse::capability(&protocol).ok_or_else(|| refuse(texts::not_browsable(&protocol)))?;
    let refuse = |detail: String| unresolved(capability.kind, detail);
    let tags = capability.kind == BrowseKind::AdsTags;
    let port = match request.port {
        Some(0) if tags => return Err(refuse(texts::ADS_PORT_RANGE.to_owned())),
        Some(port) => port,
        None if tags => twincat::port(&params),
        None => 0,
    };
    let at = run_at(session, runtime, capability).map_err(refuse)?;
    let token = match &at {
        Asker::Runtime(endpoint) => request.host.token(endpoint).cloned(),
        Asker::Here(_) => None,
    };
    let device = device_of(source.connection().or(source.found()), runtime, capability);
    let connections = match runtime {
        Some(runtime) if tags => to_controller(runtime, &protocol, &params),
        _ => named.cloned().into_iter().collect(),
    };
    let of_program = matches!(capability.kind, BrowseKind::Nodes | BrowseKind::AdsTags);
    let refusal = runtime
        .filter(|runtime| of_program && runtime.folder.is_none())
        .map(|runtime| project_elsewhere(&runtime.name));
    let signed_in = capability.kind == BrowseKind::Nodes
        && named.is_none()
        && server::signed_in(session, &mut params);
    let resolved = Resolved {
        runtime: runtime.map(|runtime| runtime.id.clone()),
        runtime_name: runtime.map_or_else(String::new, |runtime| runtime.name.clone()),
        connections,
        name: named
            .map(|connection| connection.name.as_str())
            .or(source.connection_name())
            .unwrap_or_default()
            .to_owned(),
        params: without_login(params.clone()),
        names: runtime
            .and_then(|runtime| runtime.folder.as_deref())
            .filter(|_| capability.kind == BrowseKind::Channels)
            .zip(params_toml(&Value::Object(params.clone())))
            .map(|(folder, bus)| channels_in_the_program(folder, &bus))
            .unwrap_or_default(),
        kind: capability.kind,
        protocol,
        port,
        device,
        signed_in,
        refusal,
    };
    let instance_id = named.and_then(|connection| connection.instance_id.clone());
    if named.is_none() && server::needs_login(&params) {
        server::without_login(&mut params);
    }
    let wire = |target: &Map<String, Value>| {
        wire_params(
            &resolved.protocol,
            capability,
            target,
            instance_id.as_deref(),
            port,
        )
    };
    let record = (request.trust_server_certificate && capability.kind == BrowseKind::Nodes)
        .then(|| wire(&trusting(&params)));
    let run = Run {
        at,
        record,
        params: wire(&params),
        token,
    };
    Ok((resolved, run))
}

/// `params` as the pane may see them.
fn without_login(mut params: Map<String, Value>) -> Map<String, Value> {
    params.remove("password");
    params
}

/// The connection that the project of `runtime` already has to the device `target`.
fn known<'a>(
    runtime: &'a KnownRuntime,
    protocol: &str,
    target: &Map<String, Value>,
) -> Option<&'a KnownConnection> {
    let is_target = |params: &Map<String, Value>| match protocol {
        "ads" => twincat::same_device(params, target),
        "opcua_client" => {
            let endpoint = |params| twincat::text(params, &["endpoint_url"]);
            endpoint(params).is_some() && endpoint(params) == endpoint(target)
        }
        _ => false,
    };
    runtime
        .connections
        .iter()
        .find(|connection| connection.protocol == protocol && is_target(&connection.params))
}

/// A device found under the same ID can be asked by different runtimes.
fn device_of(
    device: Option<&str>,
    runtime: Option<&KnownRuntime>,
    capability: Capability,
) -> String {
    let asker = runtime.map(|runtime| (&runtime.id.0, &runtime.control_endpoint));
    json!([asker, device, capability.wire_kind]).to_string()
}

impl Run {
    /// The same reading, from `node` of an OPC UA server on.
    pub(crate) fn below(&self, node: &str) -> Self {
        let mut below = self.clone();
        below.record = None;
        below.params["target"]["start_node_id"] = json!(node);
        below
    }
}

/// Reads what the device offers.
///
/// # Errors
/// The runtime refused or did not answer, the project's files could not be read, or the answer did
/// not decode.
pub(crate) fn execute(run: &Run) -> Result<Browsed, String> {
    let ask = |params: &Value| match &run.at {
        Asker::Runtime(endpoint) => send(endpoint, params, run.token.as_ref()),
        Asker::Here(project) => offline(project, params),
    };
    if let Some(record) = &run.record {
        // The server may refuse to be read without a login; its certificate is recorded all the
        // same, and the browse itself says what is wrong. A server that lets nobody in is not asked
        // again: each refusal can take it ten seconds.
        if let Ok(answer) = ask(record).and_then(|answer| Browsed::of(&answer))
            && answer.keeps_out()
        {
            return Ok(answer);
        }
    }
    Browsed::of(&ask(&run.params)?)
}

/// The target that an anonymous request reaches to record the certificate of its server.
fn trusting(params: &Map<String, Value>) -> Map<String, Value> {
    let mut target = params.clone();
    server::without_login(&mut target);
    target.insert("trust_server_certificate".to_owned(), Value::Bool(true));
    target
}

/// Sends one `comm.browse_symbols` to `endpoint`, with the token the extension stored for it. A
/// login that the request would carry over plain TCP to another computer is never sent.
fn send(endpoint: &str, params: &Value, token: Option<&Token>) -> Result<Value, String> {
    let carried = json!({ "params": params });
    if write::secret_refusal(endpoint, "comm.browse_symbols", &carried).is_some() {
        return Err(crate::texts::forms::SECRET_NOT_SENT.to_owned());
    }
    write::send_with_token(
        endpoint,
        token.map(Token::secret),
        "comm.browse_symbols",
        params,
        REQUEST_TIMEOUT,
    )
}

/// Reads one `comm.browse_symbols` in this process, for the project in the folder.
fn offline(project: &Path, params: &Value) -> Result<Value, String> {
    offline_comm_browse_symbols_project_json(project, params.clone())
}

/// Who reads the device: whoever reaches it for the program (specification 25 §5.13). The
/// program's own variables are the ones of the project, where the user writes them.
fn run_at(
    session: &Session,
    runtime: Option<&KnownRuntime>,
    capability: Capability,
) -> Result<Asker, String> {
    let Some(runtime) = runtime else {
        return session
            .project_folder()
            .map(|path| Asker::Here(path.to_path_buf()))
            .ok_or_else(|| texts::NO_PROJECT.to_owned());
    };
    let sources: Option<&PathBuf> = runtime.folder.as_ref().filter(|_| capability.local);
    sources
        .map(|folder| Asker::Here(folder.clone()))
        .or_else(|| write::asker(runtime))
        .ok_or_else(|| texts::runtime_did_not_answer(&runtime.name))
}

/// One browse failure that never reached the device, with its human text and no recovery.
fn unresolved(kind: BrowseKind, detail: String) -> Unresolved {
    Unresolved {
        error: Box::new(ErrorBox::new(texts::BROWSE_FAILED, detail)),
        kind,
    }
}

/// One `comm.browse_symbols` request: the protocol, the kind, how the device is reached, and the
/// connection's `instance_id`, which lets the runtime use its stored login. Only what the reader
/// knows is sent, so a device's other settings never reach it.
fn wire_params(
    protocol: &str,
    capability: Capability,
    params: &Map<String, Value>,
    instance_id: Option<&str>,
    port: u16,
) -> Value {
    let mut wire = json!({ "protocol": protocol, "kind": capability.wire_kind });
    match capability.kind {
        BrowseKind::Expose => wire["target"] = json!({ "local": true }),
        BrowseKind::Nodes => wire["target"] = Value::Object(opcua_target(params)),
        BrowseKind::AdsTags => wire["target"] = Value::Object(twincat::server(params, port)),
        BrowseKind::Channels => {}
    }
    if let Some(instance_id) = instance_id.filter(|value| !value.trim().is_empty()) {
        wire["instance_id"] = json!(instance_id);
    }
    wire
}

/// How an OPC UA server is reached.
fn opcua_target(params: &Map<String, Value>) -> Map<String, Value> {
    [
        "endpoint_url",
        "security_policy",
        "security_mode",
        "auth",
        "username",
        "password",
        "name",
        "trust_server_certificate",
    ]
    .into_iter()
    .filter_map(|key| Some((key.to_owned(), params.get(key)?.clone())))
    .collect()
}
