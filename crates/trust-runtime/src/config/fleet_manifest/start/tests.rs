//! A port that another program holds (specification 11 §6.8.3).

use super::*;

/// The fleet's runtime `Press` at the ports `control` and `web`, with comments in both files.
fn fleet(label: &str, control: u16, web: u16) -> (std::path::PathBuf, FleetManifestRuntime) {
    let root = trust_test_support::unique_temp_path(&format!("fleet-{label}"));
    fs::create_dir_all(root.join("Press")).expect("the runtime's folder");
    fs::write(root.join("fleet.toml"), manifest(control, web)).expect("fleet.toml");
    fs::write(root.join("Press/runtime.toml"), settings(control, web)).expect("runtime.toml");
    let manifest = load_manifest(&root.join("fleet.toml")).expect("a valid manifest");
    let press = manifest.runtime[0].clone();
    (root, press)
}

fn manifest(control: u16, web: u16) -> String {
    format!(
        "# The press shop.\n[[runtime]]\nname = \"Press\"\npath = \"Press\"\n\
         control_endpoint = \"tcp://127.0.0.1:{control}\" # this computer only\n\
         web_port = {web}\n"
    )
}

fn settings(control: u16, web: u16) -> String {
    crate::bundle_template::render_runtime_toml(&"Press".into(), 10)
        .parse::<DocumentMut>()
        .map(|mut document| {
            document["runtime"]["control"]["endpoint"] =
                toml_edit::value(format!("tcp://127.0.0.1:{control}"));
            document["runtime"]["control"]["auth_token"] = toml_edit::value("press-token");
            document["runtime"]["web"]["listen"] = toml_edit::value(format!("127.0.0.1:{web}"));
            format!("# The press.\n{document}")
        })
        .expect("a valid template")
}

/// Where the test number `test` looks for its ports: below the ports that a system gives to programs which name none, and
/// away from the other tests of this file, so that nobody takes a port between two looks at it.
fn first_port(test: u16) -> u16 {
    let run = u16::try_from(std::process::id() % 100).expect("below 100");
    20_000 + 90 * run + 30 * test
}

/// Two ports that nothing holds, for the test number `test`.
fn free_ports(test: u16) -> (u16, u16) {
    let mut used = BTreeSet::new();
    let first = free_port(first_port(test), &mut used).expect("a free port");
    (first, free_port(first, &mut used).expect("another"))
}

/// Catches a start that finds out about the port only when its process dies, a free port that the
/// fleet already gave to the runtime's own web page, and a rewritten file.
#[test]
fn a_runtime_gets_a_free_port_in_the_place_of_a_taken_one() {
    // The next port belongs to the runtime's own web page, so it is not offered.
    let (taken, web) = free_ports(0);
    let _other = TcpListener::bind(("127.0.0.1", taken)).expect("another program");
    let (root, press) = fleet("taken", taken, web);

    let clash = port_clash(&root, &press)
        .expect("both files")
        .expect("a clash");
    let control = clash.control.expect("the control endpoint's port");
    assert_eq!(control.taken, taken);
    assert!(control.free != taken && control.free != web, "{clash:?}");
    assert!(FleetStartFailure::ports(clash)
        .reason
        .starts_with(&format!("Port {taken} is in use")));

    let moved = use_free_ports(&root, "Press")
        .expect("written")
        .expect("moved");
    let control = moved.control.expect("the control endpoint's port").free;
    let web = moved.web.map_or(web, |port| port.free);
    let read = |name: &str| fs::read_to_string(root.join(name)).expect("the file");
    assert_eq!(read("fleet.toml"), manifest(control, web));
    assert_eq!(read("Press/runtime.toml"), settings(control, web));
    let press = load_manifest(&root.join("fleet.toml"))
        .expect("valid")
        .runtime[0]
        .clone();
    assert_eq!(port_clash(&root, &press).expect("both files"), None);
    fs::remove_dir_all(root).ok();
}

/// Catches a change of files that need none.
#[test]
fn a_runtime_whose_ports_are_free_keeps_them() {
    let (control, web) = free_ports(1);
    let (root, press) = fleet("free", control, web);
    assert_eq!(port_clash(&root, &press).expect("both files"), None);
    assert_eq!(use_free_ports(&root, "Press").expect("both files"), None);
    let kept = fs::read_to_string(root.join("fleet.toml")).expect("fleet.toml");
    assert_eq!(kept, manifest(control, web));
    fs::remove_dir_all(root).ok();
}

/// Specification 11 §6.8.3: a refused token is another runtime's only while the fleet commands have
/// not started this one. Catches a runtime called stopped although it may run, and one that is
/// called another although it was started from here with a token that changed since.
#[test]
fn another_runtime_at_the_endpoint_is_told_from_this_one() {
    use super::super::{lifecycle_paths, managed_status, AnotherProgram};
    use std::io::{BufRead, BufReader, Write};

    let listener = TcpListener::bind("127.0.0.1:0").expect("the other runtime");
    let port = listener.local_addr().expect("its address").port();
    let server = std::thread::spawn(move || {
        let refused: &[u8] = b"{\"id\":1,\"ok\":false,\"error\":\"invalid auth token\",\"error_code\":\"invalid_auth_token\"}\n";
        let status: &[u8] =
            b"{\"id\":1,\"ok\":true,\"result\":{\"resource\":\"oven\",\"state\":\"running\"}}\n";
        for answer in [refused, status, refused] {
            let (stream, _) = listener.accept().expect("a connection");
            let mut writer = stream.try_clone().expect("the stream");
            let mut request = String::new();
            BufReader::new(stream)
                .read_line(&mut request)
                .expect("a request");
            let _ = writer.write_all(answer);
        }
    });
    let (web, _) = free_ports(2);
    let (root, press) = fleet("another", port, web);
    let error = managed_status(&root, &press).expect_err("its state is unknown");
    assert!(error.is::<AnotherProgram>(), "{error:#}");

    // One that takes any token, or none, gives its own name.
    let error = managed_status(&root, &press).expect_err("its state is unknown");
    assert!(error.is::<AnotherProgram>(), "{error:#}");
    assert!(
        format!("{error:#}").contains("it is the runtime oven"),
        "{error:#}"
    );

    let paths = lifecycle_paths(&root, "Press");
    fs::create_dir_all(&paths.dir).expect("the lifecycle folder");
    fs::write(&paths.pid, "4242").expect("started from here");
    let error = managed_status(&root, &press).expect_err("its state is unknown");
    assert!(!error.is::<AnotherProgram>(), "{error:#}");
    server.join().expect("the other runtime");
    fs::remove_dir_all(root).ok();
}
