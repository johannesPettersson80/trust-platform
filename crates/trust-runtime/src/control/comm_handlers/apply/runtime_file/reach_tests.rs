//! Specification 51 §3 and specification 11, "Communication apply mutation and security": what a
//! project may reach follows its S7 PLCs, and one address is allowed on request.

use super::{allow_address, for_client};
use crate::control::with_declarations;

const PLCS: &str = "[[connections]]\nname = \"press\"\nhost = \"192.0.2.20\"\nslot = 1\n\n\
    [[connections]]\nname = \"oven\"\nhost = \"oven.plant.local\"\nport = 1102\nslot = 2\n";

fn runtime(sockets: &str) -> String {
    format!("[runtime.s7]\nenabled = true\n{sockets}")
}

/// Catches a PLC that is saved, started and refused by the runtime that saved it.
#[test]
fn a_new_plc_joins_the_list() {
    let first = for_client("s7", &runtime(""), None, Some(PLCS)).expect("a list");
    let parsed: toml::Table = first.parse().expect("runtime.toml");
    let connect = parsed["runtime"]["sockets"]["connect"]
        .as_array()
        .expect("a list");
    let entries: Vec<_> = connect.iter().filter_map(toml::Value::as_str).collect();
    assert_eq!(entries, ["192.0.2.20:102", "oven.plant.local:1102"]);

    let written = "\n# What the scale and the PLCs need.\n[runtime.sockets]\nconnect = [\n    \
                   \"10.0.0.5:4001\", # the scale\n    \"192.0.2.0/24:102\",\n]\nlisten = [2000]\n";
    let second = for_client("s7", &runtime(written), None, Some(PLCS)).expect("one more");
    assert_eq!(
        second,
        runtime(&written.replace(
            "/24:102\",\n",
            "/24:102\",\n    \"oven.plant.local:1102\",\n"
        )),
        "the network allows the press already"
    );
    assert_eq!(
        for_client("s7", &second, None, Some(PLCS)),
        None,
        "nothing is listed twice"
    );
}

/// Catches a list that keeps an address nobody uses any more, and one that loses an address that
/// is still used or that the user wrote for more than this PLC.
#[test]
fn an_address_leaves_the_list_with_its_last_plc() {
    let sockets = "[runtime.sockets]\nconnect = [\"192.0.2.20:102\", \"192.0.2.0/24:102\", \
                   \"10.0.0.5:4001\"]\n";
    let moved = PLCS
        .replace("192.0.2.20", "198.51.100.7")
        .replace("oven.plant.local", "192.0.2.21");
    assert_eq!(
        for_client("s7", &runtime(sockets), Some(PLCS), Some(&moved)).expect("another list"),
        runtime(
            "[runtime.sockets]\nconnect = [\"192.0.2.0/24:102\", \"10.0.0.5:4001\", \
             \"198.51.100.7:102\", \"192.0.2.21:1102\"]\n"
        )
    );
    let twins =
        format!("{PLCS}\n[[connections]]\nname = \"door\"\nhost = \"192.0.2.20\"\nslot = 3\n");
    assert_eq!(
        for_client("s7", &runtime(sockets), Some(&twins), Some(PLCS)),
        None
    );
    let none = for_client("s7", &runtime(sockets), Some(PLCS), None).expect("a shorter list");
    assert!(
        !none.contains("192.0.2.20") && none.contains("192.0.2.0/24:102"),
        "{none}"
    );

    // Each comment belongs to the address on its line, and goes with it.
    let noted = "[runtime.sockets]\nconnect = [\n    \"10.0.0.5:4001\", # the scale\n    \
                 \"192.0.2.20:102\", # the press\n    \"10.0.0.6:4001\", # the label printer\n]\n";
    assert_eq!(
        for_client("s7", &runtime(noted), Some(PLCS), None).expect("a shorter list"),
        runtime(&noted.replace("    \"192.0.2.20:102\", # the press\n", ""))
    );
}

/// Catches a list that grows with a client which needs no entry (specification 50 §4).
#[test]
fn only_s7_needs_the_list() {
    assert_eq!(for_client("enip", &runtime(""), None, Some(PLCS)), None);
    assert_eq!(for_client("s7", &runtime(""), Some(PLCS), Some(PLCS)), None);
}

/// Catches settings that save another address for a PLC which the runtime then refuses.
#[test]
fn a_settings_save_brings_the_address_along() {
    let project = trust_test_support::unique_temp_path("plc-reach");
    std::fs::create_dir_all(&project).expect("a project");
    let sockets = "[runtime.sockets]\nconnect = [\"192.0.2.20:102\"]\n";
    std::fs::write(project.join("runtime.toml"), runtime(sockets)).expect("runtime.toml");
    std::fs::write(
        project.join("s7.toml"),
        PLCS.split("\n\n").next().expect("the press"),
    )
    .expect("s7.toml");
    let moved = "[[connections]]\nname = \"press\"\nhost = \"192.0.2.99\"\nslot = 1\n";
    let files = with_declarations(
        &project,
        vec![(project.join("s7.toml"), Some(moved.to_owned()))],
    );
    let written = files
        .iter()
        .find(|(path, _)| path.ends_with("runtime.toml"))
        .and_then(|(_, text)| text.as_deref());
    assert_eq!(
        written,
        Some(runtime(&sockets.replace("192.0.2.20", "192.0.2.99")).as_str())
    );
    let _ = std::fs::remove_dir_all(&project);
}

/// Specification 49 §3 items 1, 3 and 4. Catches a list that takes a mistyped address, or the same
/// one twice.
#[test]
fn one_address_is_allowed_on_request() {
    let project = trust_test_support::unique_temp_path("allow-address");
    std::fs::create_dir_all(&project).expect("a project");
    let template = crate::bundle_template::render_runtime_toml(&"line".into(), 10);
    std::fs::write(project.join("runtime.toml"), &template).expect("runtime.toml");
    let allow = |list, address| allow_address(&project, list, address);
    assert_eq!(
        allow("connect", "10.0.0.5:4001").expect("allowed"),
        serde_json::json!(["10.0.0.5:4001"])
    );
    assert_eq!(
        allow("connect", "10.0.0.5:4001").expect("allowed already"),
        serde_json::json!(["10.0.0.5:4001"])
    );
    assert_eq!(
        allow("listen", "2000").expect("a port"),
        serde_json::json!([2000])
    );
    assert_eq!(
        allow("listen", "192.0.2.4:2222").expect("a port of one address"),
        serde_json::json!([2000, "192.0.2.4:2222"])
    );
    let before = std::fs::read_to_string(project.join("runtime.toml")).expect("runtime.toml");
    let refused = allow("connect", "10.0.0.256:4001").expect_err("no address");
    assert!(refused.starts_with("10.0.0.256:4001: "), "{refused}");
    let after = std::fs::read_to_string(project.join("runtime.toml")).expect("runtime.toml");
    assert_eq!(after, before);
    let _ = std::fs::remove_dir_all(&project);
}

/// Catches a PLC whose host was written in other letters and that lost its permission: the runtime then
/// refused the connection that it had allowed.
#[test]
fn a_host_is_the_same_in_other_letters() {
    let list =
        runtime("\n[runtime.sockets]\nconnect = [\"192.0.2.20:102\", \"oven.plant.local:1102\"]\n");
    let renamed = PLCS.replace("oven.plant.local", "Oven.Plant.Local");
    assert_eq!(for_client("s7", &list, Some(PLCS), Some(&renamed)), None);
}
