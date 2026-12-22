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
    ActReply, Action, BrowseView, DevicesView, Op, Pane, Runtime, TreeNode, UiOp,
};

const SESSION: &str = "dc-test";

pub(super) struct Bench {
    pub(super) project: TempFolder,
    pub(super) runtime: FakeRuntime,
    panel: Sessions,
    view: DevicesView,
}

impl Bench {
    /// The project with `files` beside a program and its settings, where `more` stands at the end
    /// of `runtime.toml`.
    pub(super) fn new(label: &str, more: &str, files: &[(&str, &str)], script: Script) -> Self {
        let project = TempFolder::new(label);
        let settings = runtime_toml("line", "unix:///tmp/trust-line.sock", None);
        project.write("runtime.toml", &format!("{settings}{more}"));
        project.write("io.toml", "[io]\ndriver = \"simulated\"\n");
        project.write("src/main.st", "PROGRAM Main\nVAR\n    ready : BOOL;\nEND_VAR\nready := TRUE;\nEND_PROGRAM\n");
        for (name, text) in files {
            project.write(name, text);
        }
        let topology = offline_fleet_topology_json(&project.path).expect("the project's topology");
        let runtime = FakeRuntime::start(
            script.answer("fleet.topology", Reply::Result(topology.clone())),
        );
        let target = fx::answered(
            TargetOrigin::Project,
            &runtime.endpoint,
            None,
            fx::status("running", "admin"),
            topology.clone(),
        );
        let inputs = ProjectInputs {
            projects: Vec::new(),
            chosen: Some(project.path.clone()),
            topology: Some(Ok(topology)),
            managed: Ok(Vec::new()),
            managed_topologies: std::collections::BTreeMap::new(),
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
        let mut panel = Sessions::default();
        panel
            .session(SESSION, Instant::now())
            .remember(&gathered, &view);
        Self {
            project,
            runtime,
            panel,
            view,
        }
    }

    /// The choice of what the program uses of the saved connection with `protocol`.
    pub(super) fn of_connection(&self, protocol: &str) -> Value {
        let connection = self
            .run_target()
            .connections
            .iter()
            .find(|connection| connection.protocol == protocol)
            .unwrap_or_else(|| panic!("a {protocol} connection in {:?}", self.view.computers));
        json!({
            "source": { "connection": connection.id, "connection_name": connection.name },
        })
    }

    fn run_target(&self) -> &Runtime {
        self.view
            .computers
            .iter()
            .flat_map(|computer| &computer.runtimes)
            .find(|runtime| runtime.control_endpoint.as_ref() == Some(&self.runtime.endpoint))
            .expect("the run target")
    }

    /// `request` as the panel sends it for the first time, or again with the same `seq`. A found
    /// device is chosen for the run target.
    pub(super) fn ask(&mut self, request: &Value, seq: u64) -> BrowseView {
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
    pub(super) fn settle(&mut self) {
        let until = Instant::now() + Duration::from_secs(10);
        while self.panel.session(SESSION, Instant::now()).browse_asking() {
            assert!(Instant::now() < until, "the device answers");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// The pane once the device has answered.
    pub(super) fn choose(&mut self, request: &Value) -> BrowseView {
        self.ask(request, 1);
        self.settle();
        self.ask(request, 1)
    }

    /// The user presses `action` with `values` in its fields.
    pub(super) fn press(&mut self, action: &Action, values: Value) -> ActReply {
        assert!(action.enabled, "{action:?}");
        let first = match &action.op {
            Op::Followed { first, .. } => first.as_ref(),
            op => op,
        };
        let Op::Rust { action, payload } = first else {
            panic!("an action of the engine, not {first:?}");
        };
        let host: HostFacts = serde_json::from_value(json!({
            "tokens": [{ "endpoint": self.runtime.endpoint, "authToken": "token-1" }],
        }))
        .expect("host facts");
        let request = ActRequest {
            wait: false,
            session: SESSION.to_owned(),
            op: ActOp {
                action: action.clone(),
                payload: payload.clone(),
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
    pub(super) fn save(&mut self, view: &BrowseView, values: Value) -> ActReply {
        let save = view.save.as_ref().expect("a choice that can be saved");
        self.press(&save.action, values)
    }

    /// The text of the project's file `name`.
    pub(super) fn file(&self, name: &str) -> String {
        fs::read_to_string(self.project.join(name))
            .unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    /// The `comm.browse_symbols` questions that arrived at the runtime.
    pub(super) fn questions(&self) -> Vec<Value> {
        self.asked("comm.browse_symbols")
    }

    pub(super) fn asked(&self, kind: &str) -> Vec<Value> {
        self.runtime
            .requests()
            .into_iter()
            .filter(|request| request["type"] == kind)
            .map(|request| request["params"].clone())
            .collect()
    }
}

/// The request that `action` sends to read the device again, when it does.
pub(super) fn then(action: &Action) -> &Value {
    let last = match &action.op {
        Op::Followed { then, .. } => then.as_ref(),
        op => op,
    };
    match last {
        Op::Ui {
            ui:
                UiOp::Open {
                    pane: Pane::Browse { request },
                },
        } => request,
        op => panic!("an action that reads the device again, not {op:?}"),
    }
}

/// The entry or group at `path`, by the names on the way.
pub(super) fn node<'a>(nodes: &'a [TreeNode], path: &str) -> &'a TreeNode {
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

/// A runtime that answers every browse with `answer`.
pub(super) fn answering(answer: Value) -> Script {
    Script::running().answer("comm.browse_symbols", Reply::Result(answer))
}

/// A runtime that answers the browses with `answers` in turn.
pub(super) fn answering_in_turn(answers: Vec<Value>) -> Script {
    let replies = answers.into_iter().map(Reply::Result).collect();
    Script::running().answer_in_turn("comm.browse_symbols", replies)
}
