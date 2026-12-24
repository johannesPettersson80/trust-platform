//! The tests of the configuration that a program brings to a computer (specification 34 §11.2, "A
//! computer takes the project's configuration"). Every expected value is worked out by hand from
//! the specification and from the text of the fixtures below, never from what the code returns.

use std::path::PathBuf;

use smol_str::SmolStr;
use trust_runtime_core::deployment::{ControlMode, LogLevel};
use trust_runtime_core::value::Duration;

use super::*;
use crate::computer_install::files as installed_files;

/// A control token of 32 characters, as `trust-runtime computer install` gives a runtime.
const TOKEN: &str = "0123456789abcdef0123456789abcdef";

/// The `runtime.toml` of a computer that has been running for a while: the first file of an SSH
/// install with the three tables that the runtime requires, a web table and the owner's comments.
/// Its control endpoint and token, its `[runtime.tls]`, web and discovery tables, its retain file
/// and its comments are the computer's own.
const COMPUTER_RUNTIME: &str = r#"# The first project of the runtime plc, written by `trust-runtime computer install`
[bundle]
version = 1

[resource]
name = "plc"
cycle_interval_ms = 10

[runtime.control]
mode = "production"
endpoint = "tls://0.0.0.0:9000"
# The token of this computer
auth_token = "computer-token"

[runtime.tls]
mode = "self-managed"
cert_path = "/var/opt/trust/plc/.trust-runtime/tls/cert.pem"
key_path = "/var/opt/trust/plc/.trust-runtime/tls/key.pem"

[runtime.web]
enabled = true
listen = "127.0.0.1:8080"
auth = "local"
tls = false

[runtime.discovery]
enabled = true
advertise = true

# How much the computer writes to its log.
[runtime.log]
level = "info"

[runtime.retain]
mode = "file"
path = "retain.bin"
save_interval_ms = 1000

[runtime.watchdog]
enabled = false
timeout_ms = 5000
action = "halt"

[runtime.fault]
policy = "halt"
"#;

/// The computer's own `io.toml`: one loopback driver.
const COMPUTER_IO: &str = "[io]\ndriver = \"loopback\"\n\n[io.params]\n";

/// The `runtime.toml` of the project that a program was built in. Every key that section 7 carries
/// has a value other than the computer's, so that each must be written.
const PROJECT_RUNTIME: &str = r#"[bundle]
version = 1

[resource]
name = "Line1"
cycle_interval_ms = 20

[[resource.tasks]]
name = "fast"
interval_ms = 5
priority = 1
programs = ["Main"]

[[resource.tasks]]
name = "slow"
interval_ms = 100
priority = 7
single = "Tick"
programs = ["Logger", "Stats"]

[runtime.control]
mode = "debug"
debug_enabled = true
start_paused = true

[runtime.log]
level = "warn"

[runtime.events]
capacity = 500

[runtime.retain]
mode = "none"
save_interval_ms = 2000

[runtime.watchdog]
enabled = true
timeout_ms = 250
action = "safe_halt"
hang_action = "abort"

[runtime.fault]
policy = "restart"

[runtime.trace]
flight_recorder = 8
"#;

/// The project's `io.toml`: a simulated driver with parameters of every kind that TOML holds, a
/// disabled Modbus driver, and a safe state of a bit and a word. `0x03E8` is 3 * 256 + 232 = 1000.
const PROJECT_IO: &str = r#"[[io.drivers]]
name = "simulated"

[io.drivers.params]
channels = 8
scale = 0.5
curve = "ramp"
taps = [1, 2]

[[io.drivers]]
name = "modbus-tcp"
enabled = false

[io.drivers.params]
address = "127.0.0.1:502"
unit_id = 1

[[io.safe_state]]
address = "%QX0.1"
value = "TRUE"

[[io.safe_state]]
address = "%QW2"
value = "0x03E8"
"#;

/// What the computer's `runtime.toml` holds once it has taken the project's configuration: the
/// project's value at every key of section 7 and the computer's own everywhere else.
const RUNTIME_AFTER: &str = r#"[bundle]
version = 1

[resource]
name = "Line1"
cycle_interval_ms = 20

[[resource.tasks]]
name = "fast"
interval_ms = 5
priority = 1
programs = ["Main"]

[[resource.tasks]]
name = "slow"
interval_ms = 100
priority = 7
single = "Tick"
programs = ["Logger", "Stats"]

[runtime.control]
mode = "debug"
endpoint = "tls://0.0.0.0:9000"
auth_token = "computer-token"
debug_enabled = true
start_paused = true

[runtime.tls]
mode = "self-managed"
cert_path = "/var/opt/trust/plc/.trust-runtime/tls/cert.pem"
key_path = "/var/opt/trust/plc/.trust-runtime/tls/key.pem"

[runtime.web]
enabled = true
listen = "127.0.0.1:8080"
auth = "local"
tls = false

[runtime.discovery]
enabled = true
advertise = true

[runtime.log]
level = "warn"

[runtime.events]
capacity = 500

[runtime.retain]
mode = "none"
path = "retain.bin"
save_interval_ms = 2000

[runtime.watchdog]
enabled = true
timeout_ms = 250
action = "safe_halt"
hang_action = "abort"

[runtime.fault]
policy = "restart"

[runtime.trace]
flight_recorder = 8
"#;

/// What the computer's `io.toml` holds once it has taken the project's: the two drivers in their
/// order, the disabled one marked, and the safe state with the word in decimal.
const IO_AFTER: &str = r#"[[io.drivers]]
name = "simulated"

[io.drivers.params]
channels = 8
scale = 0.5
curve = "ramp"
taps = [1, 2]

[[io.drivers]]
name = "modbus-tcp"
enabled = false

[io.drivers.params]
address = "127.0.0.1:502"
unit_id = 1

[[io.safe_state]]
address = "%QX0.1"
value = "TRUE"

[[io.safe_state]]
address = "%QW2"
value = "1000"
"#;

/// A folder with `runtime` as its `runtime.toml` and, when given, `io` as its `io.toml`.
fn folder(name: &str, runtime: &str, io: Option<&str>) -> PathBuf {
    let path = trust_test_support::unique_temp_path(&format!("trust-configuration-apply-{name}"));
    fs::create_dir_all(&path).expect("create the test folder");
    fs::write(path.join("runtime.toml"), runtime).expect("write runtime.toml");
    if let Some(io) = io {
        fs::write(path.join("io.toml"), io).expect("write io.toml");
    }
    path
}

/// The text of the file `name` among `files`.
fn text_of<'a>(files: &'a [PayloadFile], name: &str) -> &'a str {
    let file = files
        .iter()
        .find(|file| file.path == name)
        .unwrap_or_else(|| panic!("no {name} among the files {:?}", names(files)));
    std::str::from_utf8(&file.bytes).expect("a text file")
}

/// The paths of `files`, in order.
fn names(files: &[PayloadFile]) -> Vec<&str> {
    files.iter().map(|file| file.path.as_str()).collect()
}

/// `text` as TOML.
fn parsed(text: &str) -> toml::Value {
    toml::from_str(text).unwrap_or_else(|error| panic!("not TOML: {error}\n{text}"))
}

/// `value` without its empty tables: a table that holds no key sets nothing, and the loaders read
/// it as absent.
fn without_empty_tables(value: toml::Value) -> toml::Value {
    match value {
        toml::Value::Table(table) => toml::Value::Table(
            table
                .into_iter()
                .map(|(key, item)| (key, without_empty_tables(item)))
                .filter(|(_, item)| item.as_table().is_none_or(|table| !table.is_empty()))
                .collect(),
        ),
        toml::Value::Array(items) => {
            toml::Value::Array(items.into_iter().map(without_empty_tables).collect())
        }
        other => other,
    }
}

/// A copy of `computer` that holds `files` in place of its own, as the folder is once the install
/// has written them, and the settings that the loaders read from it.
fn installed(computer: &Path, files: &[PayloadFile]) -> Configuration {
    let copy = trust_test_support::unique_temp_path("trust-configuration-apply-installed");
    fs::create_dir_all(&copy).expect("create the installed folder");
    for name in ["runtime.toml", "io.toml"] {
        let source = computer.join(name);
        if source.is_file() {
            fs::copy(&source, copy.join(name)).expect("copy the computer's file");
        }
    }
    for file in files {
        fs::write(copy.join(&file.path), &file.bytes).expect("write the installed file");
    }
    let read = from_project(&copy).expect("the installed files read with the runtime's loaders");
    let _ = fs::remove_dir_all(copy);
    read
}

/// What the first `runtime.toml` of an SSH install holds once it has taken the project's
/// configuration: the project's value at every key of section 7 and the install's own everywhere
/// else (its endpoint and token, its TLS and discovery tables, its retain path).
fn ssh_computer_runtime_after() -> String {
    format!(
        r#"[bundle]
version = 1

[resource]
name = "Line1"
cycle_interval_ms = 20

[[resource.tasks]]
name = "fast"
interval_ms = 5
priority = 1
programs = ["Main"]

[[resource.tasks]]
name = "slow"
interval_ms = 100
priority = 7
single = "Tick"
programs = ["Logger", "Stats"]

[runtime.control]
mode = "debug"
endpoint = "tls://0.0.0.0:9901"
auth_token = "{TOKEN}"
debug_enabled = true
start_paused = true

[runtime.tls]
mode = "self-managed"
cert_path = "/var/opt/trust/plc/.trust-runtime/tls/cert.pem"
key_path = "/var/opt/trust/plc/.trust-runtime/tls/key.pem"

[runtime.web]
listen = "0.0.0.0:8080"

[runtime.discovery]
enabled = true
advertise = true

[runtime.log]
level = "warn"

[runtime.events]
capacity = 500

[runtime.retain]
mode = "none"
path = "retain.bin"
save_interval_ms = 2000

[runtime.watchdog]
enabled = true
timeout_ms = 250
action = "safe_halt"
hang_action = "abort"

[runtime.fault]
policy = "restart"

[runtime.trace]
flight_recorder = 8
"#
    )
}

/// Specification 34 §11.2: an installed program brings the resource, its cycle and tasks, the control mode, the
/// log level, the event store, the retain, watchdog and fault settings and the flight recorder, its clients
/// and the addresses that it may reach; "every other setting stays as the computer has it". Catches a tool
/// that promises a computer's web page or token with the next download.
#[test]
fn a_download_brings_what_the_program_needs_and_nothing_of_the_computer() {
    let brought = |path: &str| brought_by_a_download(&path.split('.').collect::<Vec<_>>());
    for path in [
        "resource.name",
        "resource.cycle_interval_ms",
        "resource.tasks.0.interval_ms",
        "runtime.control.mode",
        "runtime.control.debug_enabled",
        "runtime.watchdog.timeout_ms",
        "runtime.retain.mode",
        "runtime.fault.policy",
        "runtime.s7.enabled",
        "runtime.sockets.connect.0",
    ] {
        assert!(brought(path), "{path}");
    }
    for path in [
        "resource.max_statements_per_scan",
        "runtime.control.endpoint",
        "runtime.control.auth_token",
        "runtime.retain.path",
        "runtime.identify.output",
        "runtime.web.listen",
        "runtime.opcua.enabled",
        "runtime.mesh.publish.0",
    ] {
        assert!(!brought(path), "{path}");
    }
}

/// Spec 34 §11.2: a download brings the project's value at every key of section 7 (`runtime.toml`
/// and `io.toml` both) and keeps the computer's everything else. The computer is the first project
/// that `trust-runtime computer install` writes (`plc`, port 9901). The project's values, by hand:
/// resource `Line1` with a 20 ms cycle and two tasks, debug mode with the debug surface on and the
/// start paused, log level `warn`, 500 events, no retained values with a 2000 ms interval, watchdog
/// on at 250 ms with `safe_halt` and `abort`, fault policy `restart`, a flight recorder of 8 cycles;
/// two drivers and a safe state of a bit and the word 0x03E8, which is 1000. The computer's
/// endpoint, token, certificate paths, web address, discovery settings, retain path and first
/// comment line keep their literal values. Catches an install that keeps the computer's resource name, cycle or
/// drivers (the program then runs with the computer's, or is refused for its RESOURCE), one that
/// rewrites the file and loses the computer's token or TLS, and one that takes the project's retain
/// path.
#[test]
fn a_download_brings_the_projects_settings_and_keeps_the_computers() {
    let project = folder("project", PROJECT_RUNTIME, Some(PROJECT_IO));
    let computer = folder(
        "ssh-computer",
        &installed_files::runtime_toml(
            "plc",
            TOKEN,
            installed_files::every_address(Some(std::net::IpAddr::from([192, 168, 7, 2]))),
            9901,
            8080,
        ),
        Some(&installed_files::io_toml()),
    );
    let record = from_project(&project).expect("the project's files read");
    // The record is what the project's files say, by hand.
    assert_eq!(record.resource_name, "Line1");
    assert_eq!(record.cycle_interval_nanos, 20_000_000);
    assert_eq!(record.event_capacity, 500);
    assert_eq!(record.io_drivers.len(), 2);

    let written = files_for(&computer, &record).expect("the project's configuration applies");

    assert_eq!(names(&written), ["runtime.toml", "io.toml"]);
    let runtime = text_of(&written, "runtime.toml");
    assert_eq!(
        parsed(runtime),
        parsed(&ssh_computer_runtime_after()),
        "{runtime}"
    );
    assert_eq!(
        parsed(text_of(&written, "io.toml")),
        parsed(IO_AFTER),
        "{}",
        text_of(&written, "io.toml")
    );
    for kept in [
        "# The first project of the runtime plc, written by `trust-runtime computer install`\n"
            .to_string(),
        format!("endpoint = \"tls://0.0.0.0:9901\"\nauth_token = \"{TOKEN}\"\n"),
        "cert_path = \"/var/opt/trust/plc/.trust-runtime/tls/cert.pem\"\nkey_path = \
         \"/var/opt/trust/plc/.trust-runtime/tls/key.pem\"\n"
            .to_string(),
        "[runtime.discovery]\nenabled = true\nadvertise = true\n".to_string(),
        "path = \"retain.bin\"\n".to_string(),
    ] {
        assert!(
            runtime.contains(&kept),
            "`{kept}` is missing from\n{runtime}"
        );
    }
    // The folder then holds exactly the project's configuration.
    assert_eq!(installed(&computer, &written), record);

    let _ = fs::remove_dir_all(project);
    let _ = fs::remove_dir_all(computer);
}

/// Spec 34 §11.2: "every other setting stays as the computer has it ... The edit keeps the comments
/// and the order of the computer's `runtime.toml`." A computer that has been running for a while
/// has its owner's comments, a web table and the tables in its own order. After a download its file
/// holds the project's values and, line for line, the computer's own: the comment above the token
/// and above the log table, the TLS, web and discovery tables, and the order of the tables. Catches
/// an install that writes the file from the record alone, or through a parser that drops comments
/// or sorts the tables.
#[test]
fn the_computers_other_settings_comments_and_order_are_kept() {
    let project = folder("project-order", PROJECT_RUNTIME, Some(PROJECT_IO));
    let computer = folder("computer-order", COMPUTER_RUNTIME, Some(COMPUTER_IO));
    let record = from_project(&project).expect("the project's files read");

    let written = files_for(&computer, &record).expect("the project's configuration applies");

    assert_eq!(names(&written), ["runtime.toml", "io.toml"]);
    let runtime = text_of(&written, "runtime.toml");
    assert_eq!(parsed(runtime), parsed(RUNTIME_AFTER), "{runtime}");
    for kept in [
        "# The first project of the runtime plc, written by `trust-runtime computer install`\n[bundle]\n",
        "endpoint = \"tls://0.0.0.0:9000\"\n# The token of this computer\nauth_token = \"computer-token\"\n",
        "[runtime.tls]\nmode = \"self-managed\"\ncert_path = \"/var/opt/trust/plc/.trust-runtime/tls/cert.pem\"\nkey_path = \"/var/opt/trust/plc/.trust-runtime/tls/key.pem\"\n",
        "[runtime.web]\nenabled = true\nlisten = \"127.0.0.1:8080\"\nauth = \"local\"\ntls = false\n",
        "[runtime.discovery]\nenabled = true\nadvertise = true\n",
        "# How much the computer writes to its log.\n[runtime.log]\nlevel = \"warn\"\n",
        "path = \"retain.bin\"\n",
    ] {
        assert!(runtime.contains(kept), "`{kept}` is missing from\n{runtime}");
    }
    let headers = [
        "[bundle]",
        "[resource]",
        "[runtime.control]",
        "[runtime.tls]",
        "[runtime.web]",
        "[runtime.discovery]",
        "[runtime.log]",
        "[runtime.retain]",
        "[runtime.watchdog]",
        "[runtime.fault]",
    ];
    let positions: Vec<usize> = headers
        .iter()
        .map(|header| {
            runtime
                .find(header)
                .unwrap_or_else(|| panic!("{header} is missing from\n{runtime}"))
        })
        .collect();
    assert!(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "the computer's tables are in another order:\n{runtime}"
    );
    assert_eq!(installed(&computer, &written), record);

    let _ = fs::remove_dir_all(project);
    let _ = fs::remove_dir_all(computer);
}

/// Spec 34 §11.2: a file whose settings already have the record's values is not written, so a
/// runtime that runs from the folder in which the program was built keeps that folder's files as
/// they are; a key whose value differs is written alone, and `io.toml` is written only when a
/// driver or the safe state differs. The project's own configuration, applied to the project's
/// folder, returns no file. The computer's own configuration with the log level `warn` returns
/// `runtime.toml` alone, byte for byte as the computer wrote it except for that value. Catches an
/// install that rewrites unchanged files (it reformats the computer's comments and order, and
/// changes the configuration identity of a project that did not change), and one that writes
/// `io.toml` with every `runtime.toml` edit.
#[test]
fn a_file_that_already_holds_the_records_settings_is_not_written() {
    let project = folder("own", PROJECT_RUNTIME, Some(PROJECT_IO));
    let own = from_project(&project).expect("the project's files read");
    let written = files_for(&project, &own).expect("the folder's own configuration applies");
    assert_eq!(
        written,
        Vec::new(),
        "nothing differs, so nothing is written"
    );

    let computer = folder("same", COMPUTER_RUNTIME, Some(COMPUTER_IO));
    let record = from_project(&computer).expect("the computer's files read");
    assert_eq!(record.log_level, LogLevel::Info);
    let mut louder = record.clone();
    louder.log_level = LogLevel::Warn;

    let written = files_for(&computer, &louder).expect("one value differs");

    assert_eq!(names(&written), ["runtime.toml"]);
    assert_eq!(
        text_of(&written, "runtime.toml"),
        COMPUTER_RUNTIME.replace("level = \"info\"", "level = \"warn\""),
        "only the value of runtime.log.level changes"
    );

    let _ = fs::remove_dir_all(project);
    let _ = fs::remove_dir_all(computer);
}

/// Spec 34 §11.2: a value that section 7 holds as none, a record without task overrides, an event
/// capacity of 0 or a flight recorder of 0, removes its key, so that the default applies as it does
/// on a chip. The computer here has one task, 100 events and a flight recorder of 4 cycles; the
/// record has none. Catches an install that leaves the computer's task, capacity and recorder in
/// place (the program then runs with settings its project does not have), and one that writes
/// `capacity = 0`, which the loader refuses.
#[test]
fn settings_the_record_holds_as_none_remove_their_keys() {
    let computer_text = format!(
        "{COMPUTER_RUNTIME}\n[runtime.events]\ncapacity = 100\n\n[runtime.trace]\nflight_recorder = \
         4\n\n[[resource.tasks]]\nname = \"fast\"\ninterval_ms = 5\npriority = 1\nprograms = \
         [\"Main\"]\n"
    );
    let computer = folder("none", &computer_text, Some(COMPUTER_IO));
    let mut record = from_project(&computer).expect("the computer's files read");
    assert_eq!(record.event_capacity, 100);
    assert_eq!(record.flight_recorder, 4);
    assert_eq!(record.task_overrides.as_ref().map(Vec::len), Some(1));
    record.task_overrides = None;
    record.event_capacity = 0;
    record.flight_recorder = 0;

    let files = files_for(&computer, &record).expect("the configuration applies");

    assert_eq!(names(&files), ["runtime.toml"]);
    let runtime = text_of(&files, "runtime.toml");
    let after = parsed(runtime);
    assert!(after["resource"].get("tasks").is_none(), "{runtime}");
    assert!(
        after["runtime"]
            .get("events")
            .and_then(|events| events.get("capacity"))
            .is_none(),
        "{runtime}"
    );
    assert!(
        after["runtime"]
            .get("trace")
            .and_then(|trace| trace.get("flight_recorder"))
            .is_none(),
        "{runtime}"
    );
    // Everything else is the computer's, comments included.
    assert_eq!(
        without_empty_tables(after),
        without_empty_tables(parsed(COMPUTER_RUNTIME))
    );
    assert!(
        runtime.contains("# The token of this computer\n"),
        "{runtime}"
    );
    assert_eq!(installed(&computer, &files), record);

    let _ = fs::remove_dir_all(computer);
}

/// Spec 34 §11.2: a record whose section 7 was not filled, whose `resource.name` is empty, changes
/// neither file. The default configuration is that record (cycle 0, no name); a record with a
/// driver but no name is as unfilled. Catches an install that writes the empty defaults over the
/// computer's settings: an empty resource name and a cycle of 0, which no runtime starts from.
#[test]
fn an_unfilled_record_changes_no_file() {
    let computer = folder("unfilled", COMPUTER_RUNTIME, Some(COMPUTER_IO));

    let files = files_for(&computer, &Configuration::default()).expect("an unfilled record");
    assert_eq!(files, Vec::new());

    let with_a_driver = Configuration {
        cycle_interval_nanos: 5_000_000,
        io_drivers: vec![IoDriver {
            name: SmolStr::new("simulated"),
            enabled: true,
            inputs: Vec::new(),
            outputs: Vec::new(),
            params: Some(String::from("{}")),
        }],
        ..Configuration::default()
    };
    let files = files_for(&computer, &with_a_driver).expect("a record without a resource name");
    assert_eq!(files, Vec::new());

    let _ = fs::remove_dir_all(computer);
}

/// Spec 34 §11.2: a value that `runtime.toml` cannot hold, such as a cycle interval that is not a
/// whole millisecond, refuses the install with the key and the reason, and changes nothing. 1,500,000
/// ns is 1.5 ms. Catches an install that truncates it to 1 ms or rounds it to 2 ms (the program
/// then scans at another cycle than its project's), and one that refuses without naming the key.
#[test]
fn a_cycle_that_is_not_a_whole_millisecond_is_refused() {
    let computer = folder("fraction", COMPUTER_RUNTIME, Some(COMPUTER_IO));
    let record = Configuration {
        resource_name: SmolStr::new("Line1"),
        cycle_interval_nanos: 1_500_000,
        ..Configuration::default()
    };

    let refusal = files_for(&computer, &record).expect_err("1.5 ms is not a whole millisecond");

    assert!(matches!(refusal, StoreError::Refused(_)), "{refusal:?}");
    let message = refusal.to_string();
    assert!(
        message.contains("resource.cycle_interval_ms"),
        "the refusal names the key: {message}"
    );
    assert!(
        message.contains("1500000 ns is not a whole number of milliseconds"),
        "the refusal gives the value and the reason: {message}"
    );
    assert_eq!(
        fs::read_to_string(computer.join("runtime.toml")).expect("runtime.toml"),
        COMPUTER_RUNTIME,
        "a refusal changes nothing"
    );

    let _ = fs::remove_dir_all(computer);
}

/// Spec 34 §11.2: `io.toml` holds each driver of the record with its parameters, which only section
/// 8 carries; a record of version 1 or 2 has none, and a driver without parameters cannot be
/// written as the project had it. The install is refused with the driver's name. Catches an install
/// that writes the driver with empty parameters (it then runs with its defaults, not the project's
/// settings) or one that panics on the missing text.
#[test]
fn a_driver_without_parameters_is_refused() {
    let computer = folder("no-parameters", COMPUTER_RUNTIME, Some(COMPUTER_IO));
    let mut record = from_project(&computer).expect("the computer's files read");
    record.io_drivers = vec![IoDriver {
        name: SmolStr::new("simulated"),
        enabled: true,
        inputs: Vec::new(),
        outputs: Vec::new(),
        params: None,
    }];

    let refusal = files_for(&computer, &record).expect_err("a driver without parameters");

    assert!(matches!(refusal, StoreError::Refused(_)), "{refusal:?}");
    assert!(
        refusal
            .to_string()
            .contains("the simulated driver has no parameters"),
        "the refusal names the driver: {refusal}"
    );

    let _ = fs::remove_dir_all(computer);
}

/// Spec 34 §11.2: a project in `debug` mode whose debug surface is off carries
/// `debug_enabled = false`, which differs from the loader's default for that mode, `true`. A mode
/// that is written takes the flag with it, so the computer ends with the project's value. The
/// computer here is `production` with no flag, which reads `false`; the record is `debug` with
/// `false`. Catches an install that sees the flag equal (`false` and `false`), writes the mode
/// alone, and so turns on a debug surface that the project turned off.
#[test]
fn a_mode_that_is_written_takes_the_debug_flag_with_it() {
    let computer = folder("mode", COMPUTER_RUNTIME, Some(COMPUTER_IO));
    let mut record = from_project(&computer).expect("the computer's files read");
    assert!(!record.control_debug_enabled);
    record.control_mode = ControlMode::Debug;

    let files = files_for(&computer, &record).expect("the mode and the flag apply");

    assert_eq!(names(&files), ["runtime.toml"]);
    let after = parsed(text_of(&files, "runtime.toml"));
    assert_eq!(after["runtime"]["control"]["mode"].as_str(), Some("debug"));
    assert_eq!(
        after["runtime"]["control"]["debug_enabled"].as_bool(),
        Some(false)
    );
    assert_eq!(installed(&computer, &files), record);

    let _ = fs::remove_dir_all(computer);
}

/// Spec 34 §11.2: the files are read with the runtime's own loaders, and a configuration that they
/// refuse refuses the install with the key and the reason. A task without a program is something
/// the loader refuses (`resource.tasks[].programs must not be empty`), and a record that carries
/// one is not a project's. Catches an install that writes a file the runtime then cannot start from.
#[test]
fn a_configuration_the_loaders_refuse_is_refused_with_their_reason() {
    let computer = folder("refused", COMPUTER_RUNTIME, Some(COMPUTER_IO));
    let mut record = from_project(&computer).expect("the computer's files read");
    record.task_overrides = Some(vec![TaskOverride {
        name: SmolStr::new("idle"),
        interval: Duration::from_millis(5),
        priority: 1,
        single: None,
        programs: Vec::new(),
    }]);

    let refusal = files_for(&computer, &record).expect_err("a task without a program");

    assert!(
        refusal.to_string().contains("programs must not be empty"),
        "the refusal gives the loader's reason: {refusal}"
    );

    let _ = fs::remove_dir_all(computer);
}
