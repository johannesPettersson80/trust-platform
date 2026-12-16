//! The EtherNet/IP example as its README runs it (specification 50 §5, §6, §8 item 2 and §9): the
//! line station reads the speed of its controller with a quality, writes its setpoint when the
//! program or an engineer changes it, asks for the batch count with a message, and its links
//! record their sessions. Without its `connect` entry, the message block is refused and the
//! cyclic points still work. The simulated controller is the one of the runtime's tests.

use std::time::{Duration, Instant};

use trust_enip::logix::{code, DataType};

use super::*;

#[path = "../../src/host/enip/fake.rs"]
mod fake;

/// The example's project under `examples`.
const EXAMPLE: &str = "communication/ethernet_ip";

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// The bytes of `values` as the controller holds them: each 32 bits, the least significant first.
fn dints(values: &[i32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

/// A controller holding the example's three tags: the speed 1234, the setpoint 100 and 42 batches.
fn controller() -> fake::Controller {
    let controller = fake::Controller::start(0);
    let dint = DataType::Atomic(code::DINT);
    controller.add("Line1_Speed", dint, 4, dints(&[1234]), false);
    controller.add("Line1_Setpoint", dint, 4, dints(&[100]), true);
    controller.add("Batch_Count", dint, 4, dints(&[42]), false);
    controller
}

/// The example with the controller's port `port` in place of 44818: in `enip.toml`, in
/// `runtime.toml`'s `connect` entry (left out when `connect` is false) and in the program.
fn start(port: u16, connect: bool) -> runtime_process::Runtime {
    let address = leak(format!("127.0.0.1:{port}"));
    let port_line = leak(format!("port = {port}"));
    let port_input = leak(format!("Port := {port}"));
    let example = ExampleRuntime::new(EXAMPLE);
    // The address is in the `connect` entry only: without the entry there is nothing to change.
    let example = if connect {
        example.edit_source("runtime.toml", "127.0.0.1:44818", address)
    } else {
        example.edit_source(
            "runtime.toml",
            "connect = [\"127.0.0.1:44818\"]",
            "connect = []",
        )
    };
    example
        .edit_source("enip.toml", "port = 44818", port_line)
        .edit_source("src/main.st", "Port := 44818", port_input)
        .start()
}

/// The values that `ctl read` prints for `paths`, each as the JSON the line ends with.
fn read(runtime: &runtime_process::Runtime, paths: &[&str]) -> Vec<Value> {
    let args: Vec<&str> = std::iter::once("read")
        .chain(paths.iter().copied())
        .collect();
    let text = runtime.ctl_ok(&args);
    paths
        .iter()
        .map(|path| {
            let line = text
                .lines()
                .find(|line| line.starts_with(&format!("{path} : ")))
                .unwrap_or_else(|| panic!("{path} in the read:\n{text}"));
            let (_, value) = line.split_once(" = ").expect("a value after ' = '");
            serde_json::from_str(value).unwrap_or_else(|err| panic!("{line}: {err}"))
        })
        .collect()
}

/// Waits until each of `paths` reads the value that goes with it in `expected`, failing with what
/// it read last and the runtime's logs.
fn wait_for_values(
    runtime: &runtime_process::Runtime,
    paths: &[&str],
    expected: &[Value],
    what: &str,
) {
    // A read before the runtime's first completed scan answers `no completed scan`.
    runtime.wait_until(WAIT, "the first completed scan", || {
        runtime.snapshot().is_some()
    });
    let deadline = Instant::now() + WAIT;
    loop {
        let now = read(runtime, paths);
        if now == expected {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out after {WAIT:?} waiting for {what}: {paths:?} read {now:?}, not {expected:?}\n{}",
            runtime.diagnostics()
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// The events of the link `link` among all that the event store holds, the oldest first.
fn events_of(runtime: &runtime_process::Runtime, link: &str) -> Vec<Value> {
    let result = runtime.ctl_result(&["events", "--limit", "1000"]);
    let mut events: Vec<Value> = result["events"]
        .as_array()
        .expect("the events")
        .iter()
        .filter(|event| event["link"] == link)
        .cloned()
        .collect();
    events.reverse();
    events
}

/// An example stands on its own (its README, "What you need"), so it brings its libraries with it:
/// `Comm`, and `Alarm`, which `Comm.Link` uses. Each copy equals the shipped library, so the
/// example runs the blocks the library ships. Catches a copy left behind when the library changes,
/// and a manifest that takes a library from outside the example.
#[test]
fn the_ethernet_ip_example_carries_the_libraries_it_uses_unchanged() {
    let repo = runtime_process::repo_root();
    let example = repo.join("examples").join(EXAMPLE);
    let manifest = std::fs::read_to_string(example.join("trust-lsp.toml")).expect("the manifest");
    for library in ["comm", "alarm"] {
        assert!(
            manifest.contains(&format!("path = \"libraries/{library}\"")),
            "{library} from the example's own folder: {manifest}"
        );
        let file = format!("{library}.st");
        let shipped = std::fs::read(repo.join("libraries").join(library).join("src").join(&file))
            .expect("the shipped library");
        let copied = std::fs::read(
            example
                .join("libraries")
                .join(library)
                .join("src")
                .join(&file),
        )
        .unwrap_or_default();
        assert!(
            copied == shipped,
            "examples/{EXAMPLE}/libraries/{library}/src/{file} equals libraries/{library}/src/{file}"
        );
    }
}

/// The README's steps 7 to 9. Each expected value is the README's, which specification 50 gives:
/// the speed 1234 that the controller holds reaches `line1_speed` with the quality `Good` (§5
/// items 4 and 5), and `Station.Speed`, which shows it while the quality is `Good`; the batch count
/// 42 that the message reads, four bytes with the least significant first (§6 item 3); the
/// setpoint 0, the program's value, which a `write` point gives the controller after it connects
/// in place of the 100 it held, and 750 after the engineer's change (§5 item 4); and the
/// `connected` events of the
/// connection and of the block (§8 item 2), with the controller's address and slot. Catches a point
/// that is not exchanged, a quality that does not follow the value, a write point that gives the
/// controller no start value or no change, a message that does not read, and a link that records
/// nothing.
#[test]
fn the_ethernet_ip_example_reads_sets_and_asks_as_its_readme_says() {
    let controller = controller();
    let runtime = start(controller.port(), true);

    wait_for_values(
        &runtime,
        &[
            "line1_speed",
            "line1_speed_quality",
            "Station.Speed",
            "Station.Batches",
        ],
        &[
            Value::from(1234),
            Value::from("Good"),
            Value::from(1234),
            Value::from(42),
        ],
        "the speed, its quality and the batch count",
    );
    runtime.wait_until(
        WAIT,
        "the program's setpoint to reach the controller",
        || controller.bytes("Line1_Setpoint") == Some(dints(&[0])),
    );

    runtime.ctl_ok(&["io-write", "%IW0", "750"]);
    runtime.wait_until(WAIT, "the changed setpoint to reach the controller", || {
        controller.bytes("Line1_Setpoint") == Some(dints(&[750]))
    });

    controller.set_bytes("Line1_Speed", dints(&[1300]));
    wait_for_values(
        &runtime,
        &["line1_speed", "Station.Speed"],
        &[Value::from(1300), Value::from(1300)],
        "the controller's new speed",
    );

    let peer = format!("127.0.0.1:{}", controller.port());
    for link in ["enip:line1", "enip_msg:Station.Ask"] {
        let events = events_of(&runtime, link);
        let connected = events
            .iter()
            .find(|event| event["event"] == "connected")
            .unwrap_or_else(|| panic!("a connected event of {link}: {events:?}"));
        assert_eq!(connected["type"], "enip", "{link}");
        assert_eq!(connected["peer"], peer.as_str(), "{link}");
        assert_eq!(connected["slot"], 0, "{link}");
    }
}

/// The README's first "Try it yourself": with `connect = []` the message block is refused with
/// `NotAllowed` and its text names the entry to add (§3 item 2, §7), while the cyclic points still
/// work, since `enip.toml` is their list (§3 item 1). Catches an allow list that also stops the
/// points, and a block that reaches a host the list leaves out.
#[test]
fn without_its_connect_entry_the_message_is_refused_and_the_points_still_work() {
    let controller = controller();
    let runtime = start(controller.port(), false);

    wait_for_values(
        &runtime,
        &["line1_speed", "Station.Ask.ErrorID"],
        &[Value::from(1234), Value::from("NotAllowed")],
        "the points to work and the message to be refused",
    );
    let text = read(&runtime, &["Station.Ask.LastError"]).remove(0);
    assert!(
        text.as_str()
            .is_some_and(|text| text.contains("[runtime.sockets] connect")),
        "the text names the list: {text}"
    );
}
