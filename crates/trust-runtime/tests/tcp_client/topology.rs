//! A `Comm.TcpClient` in the running runtime's fleet topology (specification 11 §6.8.1a, "Program
//! socket blocks"): the real `trust-runtime` lists the block as a link of its runtime, with its
//! link's state, its `Detail` and its latest error with its cause and what to check (specification
//! 49 §7), and once the program stops, as stopped.

use std::time::Duration;

use serde_json::{json, Value};

use super::runtime_process::ExampleRuntime;

const WAIT: Duration = Duration::from_secs(30);

/// The name of the program's client's link: its kind and its instance path.
const LINK: &str = "tcp:P1.c";

/// What to check after a refusal (specification 49 §7's table, `Refused`).
const REFUSED_CHECK: &str =
    "nothing listens on that port of the host: whether the device's server \
     for that protocol is switched on, and whether the port is right";

/// The ID of the runtime and the client's endpoint in a `fleet.topology` answer, when the answer
/// lists the client.
pub(super) fn client_endpoint(response: &Value) -> Option<(String, Value)> {
    response["result"]["hosts"]
        .as_array()?
        .iter()
        .filter_map(|host| host["runtimes"].as_array())
        .flatten()
        .find_map(|runtime| {
            let endpoint = runtime["endpoints"]
                .as_array()?
                .iter()
                .find(|endpoint| endpoint["params"]["link"] == LINK)?;
            Some((
                runtime["runtime_id"].as_str()?.to_string(),
                endpoint.clone(),
            ))
        })
}

/// Catches a runtime that does not list its socket blocks, lists one under another ID, kind or
/// address, shows a refused one otherwise than in error with its attempts, its `LastError`, its
/// cause `Refused` and what to check, counts its attempts otherwise than as failures (§8 item 7),
/// and one that drops the block when the program stops, keeps its last health or loses its error
/// or its counters: the client is switched on to a port nothing listens on, then the program
/// stops.
#[test]
fn the_runtime_lists_a_refused_client_and_after_a_stop_lists_it_stopped() {
    let refused = trust_test_support::refused_loopback_port();
    let port = refused.port();
    let runtime = ExampleRuntime::written("tcp-client-topology", super::events::project(port))
        .library("libraries/alarm")
        .library("libraries/comm")
        .start();
    let topology = || runtime.control_request(json!({"id": 1, "type": "fleet.topology"}));
    let mut failed = None;
    runtime.wait_until(WAIT, "the refused client in error in the topology", || {
        failed = client_endpoint(&topology()).filter(|(_, endpoint)| endpoint["health"] == "error");
        failed.is_some()
    });
    let (runtime_id, endpoint) = failed.expect("the refused client");
    let address = format!("127.0.0.1:{port}");
    assert_eq!(endpoint["id"], format!("endpoint:{runtime_id}:{LINK}"));
    assert_eq!(
        [
            &endpoint["kind"],
            &endpoint["protocol"],
            &endpoint["role"],
            &endpoint["name"],
            &endpoint["address"],
        ],
        [
            &json!("client"),
            &json!("tcp"),
            &json!("client"),
            &json!("P1.c"),
            &json!(address),
        ]
    );
    let detail = endpoint["detail"].as_str().expect("a detail");
    assert!(
        detail.starts_with(&format!("{address}, attempt ")),
        "the Detail counts the attempts: {endpoint}"
    );
    let last_error = endpoint["live"]["last_error"]
        .as_str()
        .expect("the LastError")
        .to_string();
    assert!(
        last_error.starts_with(&format!("connection refused by {address}")),
        "{endpoint}"
    );
    assert_eq!(
        [&endpoint["live"]["cause"], &endpoint["live"]["check"]],
        [&json!("Refused"), &json!(REFUSED_CHECK)],
        "{endpoint}"
    );
    assert_eq!(
        [&endpoint["owned"], &endpoint["supports_test"]],
        [&json!(false), &json!(false)]
    );
    // The link's counters (specification 49 §8 item 7): a client that never connected has no
    // connection and no bytes, so no time of a last piece, and each attempt that failed is a
    // failure, as many as the attempts its Detail counts at the same scan.
    let attempts: u64 = detail
        .split_once(", attempt ")
        .and_then(|(_, rest)| rest.split(',').next())
        .and_then(|count| count.parse().ok())
        .unwrap_or_else(|| panic!("the attempts in the Detail: {endpoint}"));
    assert_eq!(
        endpoint["live"].as_object().map(|live| {
            let mut members: Vec<String> = live.keys().cloned().collect();
            members.sort();
            members
        }),
        Some(
            [
                "bytes_in",
                "bytes_out",
                "cause",
                "check",
                "connections",
                "failures",
                "last_error"
            ]
            .map(String::from)
            .to_vec()
        ),
        "no time before bytes went: {endpoint}"
    );
    assert_eq!(
        [
            &endpoint["live"]["connections"],
            &endpoint["live"]["failures"],
            &endpoint["live"]["bytes_in"],
            &endpoint["live"]["bytes_out"],
        ],
        [&json!(0), &json!(attempts), &json!(0), &json!(0)],
        "{endpoint}"
    );

    runtime.ctl_ok(&["shutdown"]);
    runtime.wait_until(WAIT, "the stop of the program", || {
        runtime.ctl_ok(&["status"]).contains("state=stopped")
    });
    let (_, stopped) = client_endpoint(&topology()).expect("the client is still listed");
    assert_eq!(
        [
            &stopped["health"],
            &stopped["detail"],
            &stopped["address"],
            &stopped["live"]["last_error"],
            &stopped["live"]["cause"],
            &stopped["live"]["check"],
        ],
        [
            &json!("stopped"),
            &json!("the program stopped"),
            &json!(address),
            &json!(last_error),
            &json!("Refused"),
            &json!(REFUSED_CHECK),
        ]
    );
    // The stop keeps the counters of the last scan, which came after the scan read above: the
    // attempts that failed meanwhile add to its failures.
    let failures = stopped["live"]["failures"].as_u64().unwrap_or_default();
    assert!(
        failures >= attempts
            && [
                &stopped["live"]["connections"],
                &stopped["live"]["bytes_in"]
            ] == [&json!(0), &json!(0)],
        "the stop keeps the counters: {stopped}"
    );
}
