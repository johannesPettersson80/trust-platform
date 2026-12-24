//! Each request reaches a runtime with the token with which the panel reads it (specification 25
//! §5.11 and §6.4), whoever knows it: VS Code, or the project's own files.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{json, Map};

use super::tests::{answering_card, online, project_view};
use super::DevicesEngine;
use crate::fake_runtime::{FakeRuntime, Reply, Script};
use crate::request::{
    ActOp, ActRequest, DebugSessionFacts, DebugSessionKind, GatherMode, HostFacts, SimulatorFacts,
    Token,
};
use crate::test_project::{runtime_toml, TempFolder};
use crate::traffic::TrafficRequest;
use crate::view::tests::fixtures as fx;
use crate::view::types::Op;

/// A running runtime whose program has the TCP block `Main.Scale`.
fn weighing() -> FakeRuntime {
    let mut block = fx::endpoint("Weighing", "tcp", "Main.Scale", "connected");
    block["kind"] = json!("client");
    block["role"] = json!("client");
    block["owned"] = json!(false);
    block["params"] = json!({ "link": "tcp:Main.Scale" });
    let runtime = fx::runtime("Weighing", "Weighing", "connected", vec![block]);
    let topology = fx::report("host:pi", "pi", &["192.168.1.30"], vec![runtime]);
    FakeRuntime::start(
        Script::running()
            .answer("fleet.topology", Reply::Result(topology))
            .answer(
                "comm.traffic",
                Reply::Result(json!({ "pieces": [], "next": 0 })),
            )
            .answer("comm.diagnose", Reply::Result(json!({ "steps": [] }))),
    )
}

/// The token of the first request for the traffic of `Main.Scale` and for its diagnosis, once the
/// panel of `project` shows the block of `runtime`.
fn sent(
    runtime: &FakeRuntime,
    folder: &Path,
    project: &Path,
    host: &HostFacts,
) -> [Option<String>; 2] {
    let engine = DevicesEngine::new();
    let mut seq = 0;
    answering_card(&engine, folder, project, host, &mut seq);
    let view = engine
        .view(project_view(
            seq + 1,
            GatherMode::Cached,
            folder,
            project,
            host,
        ))
        .view
        .expect("the panel");
    let block = view
        .computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .flat_map(|runtime| &runtime.connections)
        .find(|connection| connection.protocol == "tcp")
        .expect("the TCP block");
    let read = engine.traffic(&TrafficRequest {
        session: "dc-test".to_owned(),
        item: block.id.as_str().to_owned(),
        after: None,
        file: None,
        host: host.clone(),
    });
    assert!(read.is_ok(), "{read:?}");
    let inspector = &block.inspector;
    let diagnose = inspector
        .primary
        .iter()
        .chain(&inspector.secondary)
        .find(|action| action.id == "diagnose")
        .expect("its diagnosis");
    let Op::Rust { action, payload } = diagnose.op.clone() else {
        panic!("{:?}", diagnose.op);
    };
    let _ = engine.act(&ActRequest {
        wait: true,
        session: "dc-test".to_owned(),
        op: ActOp { action, payload },
        values: Map::new(),
        project: Some(project.to_path_buf()),
        host: host.clone(),
    });
    ["comm.traffic", "comm.diagnose"].map(|kind| {
        let requests = runtime.requests();
        let asked = requests.iter().find(|request| request["type"] == kind);
        let asked = asked.unwrap_or_else(|| panic!("{kind} was asked"));
        asked["auth"].as_str().map(str::to_owned)
    })
}

/// Catches a runtime of the project whose card is live and whose every action is refused with
/// `missing auth token`, because only its `runtime.toml` names the token.
#[test]
fn the_token_of_the_projects_file_goes_with_every_request() {
    let runtime = weighing();
    let folder = TempFolder::new("token-of-the-file");
    folder.write(
        "cell/runtime.toml",
        &runtime_toml("cell", &runtime.endpoint, Some("token-of-the-file")),
    );
    let host = online(&runtime.endpoint);
    assert_eq!(
        sent(&runtime, &folder.path, &folder.join("cell"), &host),
        [
            Some("token-of-the-file".to_owned()),
            Some("token-of-the-file".to_owned())
        ]
    );
}

/// The extension makes a new token for each simulator that it starts. Catches the traffic of a block
/// that is refused with `missing auth token` (22 December 2026), and an old token that VS Code still
/// keeps for the same port, which the simulator refuses.
#[test]
fn the_simulators_own_token_goes_with_every_request() {
    let runtime = weighing();
    let folder = TempFolder::new("token-of-the-simulator");
    folder.write(
        "cell/runtime.toml",
        &runtime_toml("cell", "tcp://127.0.0.1:1", None),
    );
    let host = HostFacts {
        tokens: BTreeMap::from([(runtime.endpoint.clone(), Token::new("of-an-old-start"))]),
        simulator: Some(SimulatorFacts {
            endpoint: runtime.endpoint.clone(),
            token: Some(Token::new("of-this-start")),
            program: None,
        }),
        debug_session: Some(DebugSessionFacts {
            kind: DebugSessionKind::Launch,
            endpoint: Some(runtime.endpoint.clone()),
            label: None,
            starting: false,
            failure: None,
        }),
        ..HostFacts::default()
    };
    assert_eq!(
        sent(&runtime, &folder.path, &folder.join("cell"), &host),
        [
            Some("of-this-start".to_owned()),
            Some("of-this-start".to_owned())
        ]
    );
}
