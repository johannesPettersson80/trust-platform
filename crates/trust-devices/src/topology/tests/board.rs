//! The project's configuration over its runtime on a board or another computer (specification
//! 25 §5.6; checklist G557).

use std::collections::BTreeMap;

use serde_json::{json, Value};
use trust_runtime_client::TargetProbe;

use super::fixtures::{answered, runtime, unanswered};
use super::merge::{configuration, endpoint_of, one_runtime, simulator_round, RESTART_TO_APPLY};
use crate::topology::{
    self, HostOrigin, ManagedRuntime, ManagedState, RuntimeOrigin, Topology, TopologyInputs,
};

/// The host that the project's configuration is read on here: another ID than the one that the
/// canvas draws for this computer while nothing gives one, so that only the rule of §5.5 gives it.
const THIS_COMPUTER: &str = "host:pi";
/// The control endpoint at which the board answers as the project's run target.
const BOARD: &str = "tcp://10.0.0.5:9901";

/// The project's configuration of the runtime `Line` with `endpoints`, read on [`THIS_COMPUTER`].
fn configured(endpoints: Value) -> Value {
    let mut configured = configuration("Line", endpoints);
    configured["hosts"][0]["host_id"] = json!(THIS_COMPUTER);
    configured
}

/// The connection of `runtime` at the place `suffix` (`{protocol}` or `{protocol}:{index}`), with
/// `params`.
fn connection(runtime: &str, suffix: &str, health: &str, params: Value) -> Value {
    let mut endpoint = endpoint_of(runtime, "modbus_tcp", health, "", Some("self"));
    endpoint["id"] = json!(format!("endpoint:{runtime}:{suffix}"));
    endpoint["protocol"] = json!(suffix.split(':').next());
    endpoint["params"] = params;
    endpoint
}

/// The report of a board, host `plc-01`, whose runtime `runtime_id` runs `endpoints`.
fn board(runtime_id: &str, endpoints: Value) -> Value {
    let mut report = one_runtime(
        4,
        json!({
            "runtime_id": runtime_id, "name": runtime_id, "mode": "online", "cycle_ms": 20,
            "health": "connected", "detail": "Running.", "source": "self",
        }),
    );
    report["hosts"][0]["runtimes"][0]["endpoints"] = endpoints;
    report["hosts"][0]["host_id"] = json!("host:plc-01");
    report["hosts"][0]["hostname"] = json!("plc-01");
    report["hosts"][0]["ips"] = json!(["10.0.0.5"]);
    report
}

/// Each host of `topology`, by ID, with the names of its runtimes.
fn hosts(topology: &Topology) -> Vec<(String, Vec<String>)> {
    let mut hosts: Vec<(String, Vec<String>)> = topology
        .hosts
        .iter()
        .map(|host| {
            let names = host.all_runtimes().map(|runtime| runtime.name.clone());
            (host.id.clone(), names.collect())
        })
        .collect();
    hosts.sort();
    hosts
}

fn host(id: &str, runtimes: &[&str]) -> (String, Vec<String>) {
    let names = runtimes.iter().map(|name| (*name).to_owned()).collect();
    (id.to_owned(), names)
}

/// The project's runtime on a board (specification 25 §5.6; checklist G557): it works there exactly
/// as on this computer (specification 34), so the project's configuration, read on this computer,
/// folds into it on the board's host. The board answers at the project's control endpoint under
/// the configured runtime ID `Line`, runs the Modbus TCP connection with unit 7 while the files hold
/// unit 1, and does not run the MQTT connection yet. The round draws one runtime, the board's, on
/// its host and with its live state: its Modbus TCP connection keeps the board's parameters and has
/// the files' as the project's, its MQTT connection waits for a restart, and this computer stays
/// the host that the configuration was read on. A board that answers under another runtime ID runs
/// another project, so the configuration stays on this computer. Wrong behaviour caught: a stopped
/// twin of the board's runtime on this computer, a board's connection without the files'
/// parameters, the board's host taken for this computer, and a fold into another project's runtime.
#[test]
fn the_projects_configuration_folds_into_its_runtime_on_a_board() {
    let running = json!({ "address": "10.0.0.1:502", "unit_id": 7 });
    let in_files = json!({ "address": "10.0.0.1:502", "unit_id": 1 });
    let broker = json!({ "broker": "10.0.0.3:1883" });
    let project = configured(json!([
        connection("Line", "modbus_tcp", "configured_policy", in_files.clone()),
        connection("Line", "mqtt:1", "configured_policy", broker.clone()),
    ]));
    let round = |runtime_id: &str| TopologyInputs {
        project: Some(project.clone()),
        primary: Some(answered(
            BOARD,
            board(
                runtime_id,
                json!([connection(
                    runtime_id,
                    "modbus_tcp",
                    "connected",
                    running.clone()
                )]),
            ),
        )),
        ..TopologyInputs::default()
    };

    let merged = topology::merge(&round("Line"));
    assert_eq!(hosts(&merged), [host("host:plc-01", &["Line"])]);
    let line = runtime(&merged, "Line");
    assert_eq!(
        (line.origin, line.health.as_str()),
        (RuntimeOrigin::Answered, "connected")
    );
    let endpoints: Vec<(&str, &str, Option<&Value>, Option<&Value>)> = line
        .endpoints
        .iter()
        .map(|endpoint| {
            (
                endpoint.protocol.as_str(),
                endpoint.detail.as_str(),
                endpoint.params.as_ref(),
                endpoint.project_params.as_ref(),
            )
        })
        .collect();
    assert_eq!(
        endpoints,
        [
            ("modbus_tcp", "", Some(&running), Some(&in_files)),
            ("mqtt", RESTART_TO_APPLY, Some(&broker), Some(&broker)),
        ]
    );
    assert_eq!(merged.this_computer.as_deref(), Some(THIS_COMPUTER));

    let other = topology::merge(&round("Press"));
    assert_eq!(
        hosts(&other),
        [
            host(THIS_COMPUTER, &["Line"]),
            host("host:plc-01", &["Press"])
        ]
    );
    assert_eq!(runtime(&other, "Line").origin, RuntimeOrigin::Configured);
}

/// The project's runtime in a container on a board (specification 25 §5.6; checklist G557): the
/// configuration joins it in its container, so that the round draws it once, there, with the
/// files' parameters beside the live ones. Wrong behaviour caught: the configuration put on the
/// board's host beside the container, a stopped twin of the runtime that runs in it.
#[test]
fn the_projects_configuration_joins_its_runtime_in_a_container() {
    let in_files = json!({ "address": "10.0.0.1:502", "unit_id": 1 });
    let running = json!({ "address": "10.0.0.1:502", "unit_id": 7 });
    let mut report = board(
        "Line",
        json!([connection("Line", "modbus_tcp", "connected", running)]),
    );
    let own = report["hosts"][0]["runtimes"]
        .as_array_mut()
        .expect("the board's runtimes")
        .remove(0);
    report["hosts"][0]["containers"] = json!([{
        "container_id": "trust", "name": "trust", "image": "trust-runtime", "status": "running",
        "runtimes": [own],
    }]);
    let project = configured(json!([connection(
        "Line",
        "modbus_tcp",
        "configured_policy",
        in_files.clone(),
    )]));

    let merged = topology::merge(&TopologyInputs {
        project: Some(project),
        primary: Some(answered(BOARD, report)),
        ..TopologyInputs::default()
    });

    assert_eq!(merged.hosts.len(), 1, "{:?}", merged.hosts);
    let host = &merged.hosts[0];
    assert_eq!(
        (host.id.as_str(), host.runtimes.len(), host.containers.len()),
        ("host:plc-01", 0, 1)
    );
    let runtimes = &host.containers[0].runtimes;
    assert_eq!(runtimes.len(), 1, "{runtimes:?}");
    assert_eq!(runtimes[0].origin, RuntimeOrigin::Answered);
    let project_params: Vec<Option<&Value>> = runtimes[0]
        .endpoints
        .iter()
        .map(|endpoint| endpoint.project_params.as_ref())
        .collect();
    assert_eq!(project_params, [Some(&in_files)]);
}

/// The simulator that runs the project, whatever host it reports (specification 25 §5.6; checklist
/// G557): the configuration describes it under any resource name and joins it where it runs, here
/// on the host that the simulator's own environment names, `host:pi-2`, so that the round draws one
/// runtime with the files' parameters. Wrong behaviour caught: a join for a runtime that answered
/// at the project's control endpoint only, which leaves a stopped twin beside the simulator.
#[test]
fn the_projects_configuration_joins_the_simulator_whatever_host_it_reports() {
    let in_files = json!({ "address": "10.0.0.1:502", "unit_id": 1 });
    let mut live = one_runtime(
        4,
        json!({
            "runtime_id": "RESOURCE", "name": "RESOURCE", "mode": "simulate", "cycle_ms": 20,
            "health": "simulate", "detail": "Online", "source": "self",
        }),
    );
    live["hosts"][0]["host_id"] = json!("host:pi-2");
    live["hosts"][0]["runtimes"][0]["endpoints"] = json!([connection(
        "RESOURCE",
        "modbus_tcp",
        "connected",
        json!({ "address": "10.0.0.1:502", "unit_id": 7 }),
    )]);
    let project = configured(json!([connection(
        "Line",
        "modbus_tcp",
        "configured_policy",
        in_files.clone(),
    )]));

    let merged = topology::merge(&simulator_round(live, project));

    assert_eq!(hosts(&merged), [host("host:pi-2", &["RESOURCE"])]);
    let simulator = runtime(&merged, "RESOURCE");
    let project_params: Vec<Option<&Value>> = simulator
        .endpoints
        .iter()
        .map(|endpoint| endpoint.project_params.as_ref())
        .collect();
    assert_eq!(project_params, [Some(&in_files)]);
}

/// The runtimes that this computer manages while the project runs on a board (specification 25
/// §5.6; checklist G557): they share this computer's host, which keeps its ID whether or not the
/// board answers. The configuration joins the board, so the host is drawn for them with the ID of
/// the host that the configuration was read on. Wrong behaviour caught: a host of another ID drawn
/// for them, so that the canvas's `This computer` changes identity each time the board starts or
/// stops answering; and a silent board that stands on this computer.
#[test]
fn managed_runtimes_keep_this_computers_host_whether_or_not_the_board_answers() {
    let project = configured(json!([connection(
        "Line",
        "modbus_tcp",
        "configured_policy",
        json!({ "address": "10.0.0.1:502", "unit_id": 1 }),
    )]));
    let round = |primary| TopologyInputs {
        project: Some(project.clone()),
        primary: Some(primary),
        with_the_project: BTreeMap::from([(BOARD.to_owned(), Vec::new())]),
        managed: vec![ManagedRuntime {
            name: "cell3".to_owned(),
            control_endpoint: Some("tcp://127.0.0.1:9904".to_owned()),
            state: ManagedState::Stopped,
            ports: None,
            retains: true,
            project: None,
        }],
        ..TopologyInputs::default()
    };

    let answering = topology::merge(&round(answered(BOARD, board("Line", json!([])))));
    assert_eq!(
        hosts(&answering),
        [
            host(THIS_COMPUTER, &["cell3"]),
            host("host:plc-01", &["Line"])
        ]
    );
    let this_computer = answering
        .hosts
        .iter()
        .find(|host| host.id == THIS_COMPUTER)
        .expect("this computer's host");
    assert_eq!(this_computer.origin, HostOrigin::ThisComputer);

    let silent = topology::merge(&round(unanswered(
        BOARD,
        "PLC 01",
        TargetProbe::Unreachable,
    )));
    assert_eq!(
        hosts(&silent),
        [
            host("fleet:tcp://10.0.0.5:9901", &["PLC 01"]),
            host(THIS_COMPUTER, &["cell3"])
        ]
    );
}
