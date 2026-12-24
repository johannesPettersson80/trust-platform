//! A project on this computer whose run target runs a copy of it elsewhere and answers by a script,
//! as the panel sees both.

use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};
use trust_runtime::control::{offline_comm_schema_json, offline_fleet_topology_json};

use crate::actions::act;
use crate::browse::open;
use crate::fake_runtime::{FakeRuntime, Reply, Script};
use crate::gather::ProjectInputs;
use crate::request::{ActOp, ActRequest, BrowseRequest, HostFacts, RunMode};
use crate::session::Sessions;
use crate::targets::TargetOrigin;
use crate::test_project::{runtime_toml, TempFolder};
use crate::view::tests::fixtures as fx;
use crate::view::types::{
    ActReply, Action, BrowseView, Connection, DevicesView, Form, Op, Pane, Runtime, TreeNode, UiOp,
};

const SESSION: &str = "dc-test";

pub(crate) struct Bench {
    pub(crate) project: TempFolder,
    pub(crate) runtime: FakeRuntime,
    panel: Sessions,
    view: DevicesView,
    /// What the runtime reports: the project as it was when the runtime started.
    runs: Value,
}

impl Bench {
    /// The project with `files` beside a program and its settings, where `more` stands at the end
    /// of `runtime.toml`.
    pub(crate) fn new(label: &str, more: &str, files: &[(&str, &str)], script: Script) -> Self {
        let project = TempFolder::new(label);
        let settings = runtime_toml("line", "unix:///tmp/trust-line.sock", None);
        project.write("runtime.toml", &format!("{settings}{more}"));
        project.write("io.toml", "[io]\ndriver = \"simulated\"\n");
        project.write(
            "src/main.st",
            "PROGRAM Main\nVAR\n    ready : BOOL;\nEND_VAR\nready := TRUE;\nEND_PROGRAM\n",
        );
        for (name, text) in files {
            project.write(name, text);
        }
        let runs = offline_fleet_topology_json(&project.path).expect("the project's topology");
        let runtime =
            FakeRuntime::start(script.answer("fleet.topology", Reply::Result(runs.clone())));
        let mut panel = Sessions::default();
        let view = look(&mut panel, &project, &runtime, &runs);
        Self {
            project,
            runtime,
            panel,
            view,
            runs,
        }
    }

    /// The panel refreshes: it reads the project's files again, and the runtime, which keeps running with
    /// what it started with.
    pub(crate) fn look(&mut self) {
        self.view = look(&mut self.panel, &self.project, &self.runtime, &self.runs);
    }

    /// The choice of what the program uses of the saved connection with `protocol`.
    pub(crate) fn of_connection(&self, protocol: &str) -> Value {
        let connection = self.connections(protocol)[0];
        json!({
            "source": { "connection": connection.id, "connection_name": connection.name },
        })
    }

    /// The saved connections with `protocol`, in their order; at least one.
    pub(crate) fn connections(&self, protocol: &str) -> Vec<&Connection> {
        let connections = self.run_target().connections.iter();
        let connections: Vec<_> = connections
            .filter(|connection| connection.protocol == protocol)
            .collect();
        let shown = &self.view.computers;
        assert!(
            !connections.is_empty(),
            "a {protocol} connection in {shown:?}"
        );
        connections
    }

    /// The form of a new device of `protocol`, or of the saved connection `edited`.
    pub(crate) fn form(&mut self, protocol: &str, edited: Option<&str>) -> Form {
        let mut payload = json!({ "protocol": protocol, "runtime": self.run_target().id });
        if let Some(edited) = edited {
            payload["connection"] = json!(edited);
        }
        let reply = self.act("form.open", payload, Value::Null);
        reply.form.expect("the form")
    }

    /// The user types `values` into `form` and presses its button `id`.
    pub(crate) fn submit(&mut self, form: &Form, id: &str, values: &Value) -> ActReply {
        let button = form.buttons.iter().find(|button| button.id == id);
        self.press(button.expect("the form's button"), values.clone())
    }

    /// The user says yes to what `asked` asks, with the same `values` in the form.
    pub(crate) fn agree(&mut self, asked: &ActReply, values: &Value) -> ActReply {
        let question = asked.notice.as_ref().expect("a question");
        let yes = question.actions.first().expect("a button that says yes");
        self.press(yes, values.clone())
    }

    pub(crate) fn run_target(&self) -> &Runtime {
        self.view
            .computers
            .iter()
            .flat_map(|computer| &computer.runtimes)
            .find(|runtime| runtime.control_endpoint.as_ref() == Some(&self.runtime.endpoint))
            .expect("the run target")
    }

    /// `request` as the panel sends it for the first time, or again with the same `seq`. A found
    /// device is chosen for the run target.
    pub(crate) fn ask(&mut self, request: &Value, seq: u64) -> BrowseView {
        let mut body = request.clone();
        if body["source"].get("found").is_some() {
            body["source"]["runtime"] = json!(self.run_target().id);
        }
        body["session"] = json!(SESSION);
        body["seq"] = json!(seq);
        body["host"] = json!({
            "tokens": [{ "endpoint": self.runtime.endpoint, "authToken": "token-1" }],
        });
        let request: BrowseRequest = serde_json::from_value(body).expect("a browse request");
        open(self.panel.session(SESSION, Instant::now()), &request)
    }

    /// Waits until nothing is read any more.
    pub(crate) fn settle(&mut self) {
        let until = Instant::now() + Duration::from_secs(10);
        while self.panel.session(SESSION, Instant::now()).browse_asking() {
            assert!(Instant::now() < until, "the device answers");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// The pane once the device has answered.
    pub(crate) fn choose(&mut self, request: &Value) -> BrowseView {
        self.ask(request, 1);
        self.settle();
        self.ask(request, 1)
    }

    /// The user presses `action` with `values` in its fields.
    pub(crate) fn press(&mut self, action: &Action, values: Value) -> ActReply {
        assert!(action.enabled, "{action:?}");
        let first = match &action.op {
            Op::Followed { first, .. } => first.as_ref(),
            op => op,
        };
        let Op::Rust { action, payload } = first else {
            panic!("an action of the engine, not {first:?}");
        };
        self.act(action, payload.clone(), values)
    }

    fn act(&mut self, action: &str, payload: Value, values: Value) -> ActReply {
        let host: HostFacts = serde_json::from_value(json!({
            "tokens": [{ "endpoint": self.runtime.endpoint, "authToken": "token-1" }],
        }))
        .expect("host facts");
        let request = ActRequest {
            wait: false,
            session: SESSION.to_owned(),
            op: ActOp {
                action: action.to_owned(),
                payload,
            },
            values: match values {
                Value::Object(values) => values,
                _ => Map::new(),
            },
            project: Some(self.project.path.clone()),
            host,
        };
        act(self.panel.session(SESSION, Instant::now()), request)
    }

    /// Saves the choice of `view`.
    pub(crate) fn save(&mut self, view: &BrowseView, values: Value) -> ActReply {
        let save = view.save.as_ref().expect("a choice that can be saved");
        self.press(&save.action, values)
    }

    /// The text of the project's file `name`.
    pub(crate) fn file(&self, name: &str) -> String {
        fs::read_to_string(self.project.join(name))
            .unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    /// The `comm.browse_symbols` questions that arrived at the runtime.
    pub(crate) fn questions(&self) -> Vec<Value> {
        self.asked("comm.browse_symbols")
    }

    pub(crate) fn asked(&self, kind: &str) -> Vec<Value> {
        self.runtime
            .requests()
            .into_iter()
            .filter(|request| request["type"] == kind)
            .map(|request| request["params"].clone())
            .collect()
    }
}

/// What the panel shows of `project` and of `runtime`, which runs with `runs`.
fn look(
    panel: &mut Sessions,
    project: &TempFolder,
    runtime: &FakeRuntime,
    runs: &Value,
) -> DevicesView {
    let target = fx::answered(
        TargetOrigin::Project,
        &runtime.endpoint,
        None,
        fx::status("running", "admin"),
        runs.clone(),
    );
    let topology = offline_fleet_topology_json(&project.path);
    let inputs = ProjectInputs {
        projects: Vec::new(),
        chosen: Some(project.path.clone()),
        topology: Some(Ok(topology.expect("the project's topology"))),
        managed: Ok(Vec::new()),
        managed_topologies: std::collections::BTreeMap::new(),
        managed_sources: std::collections::BTreeMap::new(),
        runtimes: Vec::new(),
        computers: Ok(Vec::new()),
        catalog: offline_comm_schema_json(None),
    };
    let gathered = fx::gathered(inputs, vec![target]);
    let view = crate::view::project(
        &gathered,
        &fx::request(fx::host(RunMode::Online, "")),
        None,
        fx::NOW_MS,
    );
    let session = panel.session(SESSION, Instant::now());
    session.remember(&gathered, &view);
    view
}

/// The request that `action` sends to read the device again, when it does.
pub(crate) fn then(action: &Action) -> &Value {
    let last = match &action.op {
        Op::Followed { then, .. } => then.as_ref(),
        op => op,
    };
    match last {
        Op::Ui {
            ui: UiOp::Open {
                pane: Pane::Browse { request },
            },
        } => request,
        op => panic!("an action that reads the device again, not {op:?}"),
    }
}

/// The entry or group at `path`, by the names on the way.
pub(crate) fn node<'a>(nodes: &'a [TreeNode], path: &str) -> &'a TreeNode {
    let (name, rest) = path.split_once('/').unwrap_or((path, ""));
    let found = nodes
        .iter()
        .find(|node| node.name == name)
        .unwrap_or_else(|| panic!("{path} in {nodes:#?}"));
    if rest.is_empty() {
        found
    } else {
        node(&found.children, rest)
    }
}

/// What a runtime answers for the channels of a bus with the `terminals`, each a model with its number of
/// channels, after the coupler at place 0. A terminal counts its channels from 1, and their paths count from 0.
pub(crate) fn channels_of(terminals: &[(&str, usize)]) -> Value {
    let terminal = |(place, (model, channels)): (usize, &(&str, usize))| {
        let place = place + 1;
        let channel = |at: usize| {
            json!({
                "id": format!("ethercat:channel:slot{place}:{at}"), "name": format!("Channel {}", at + 1),
                "path": format!("ethercat.slot{place}.channel{at}"), "type": "BOOL", "children": [],
            })
        };
        json!({
            "id": format!("ethercat:module:slot{place}"), "name": format!("{model} (slot {place})"),
            "path": format!("ethercat.slot{place}"), "type": "field_slave",
            "children": (0..*channels).map(channel).collect::<Vec<_>>(),
        })
    };
    json!({
        "schema_version": 1, "protocol": "ethercat", "kind": "channels",
        "tree": terminals.iter().enumerate().map(terminal).collect::<Vec<_>>(),
    })
}

/// A runtime that answers every browse with `answer`.
pub(crate) fn answering(answer: Value) -> Script {
    Script::running().answer("comm.browse_symbols", Reply::Result(answer))
}

/// A runtime that answers the browses with `answers` in turn.
pub(crate) fn answering_in_turn(answers: Vec<Value>) -> Script {
    let replies = answers.into_iter().map(Reply::Result).collect();
    Script::running().answer_in_turn("comm.browse_symbols", replies)
}
