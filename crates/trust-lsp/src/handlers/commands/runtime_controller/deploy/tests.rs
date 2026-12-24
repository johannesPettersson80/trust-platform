//! Download and Online Change against a runtime's control endpoint (specification 25 §6.1;
//! specification 34 §11.2, §11.3 and PORT-05). The program's base64 text and SHA-256 were worked
//! out with Python's `base64` and `hashlib`.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde_json::{json, Value};

mod devices_tests;

use super::super::super::run_targets::fake_runtime::FakeRuntime;
use super::super::{answer, connect};
use super::{build_failure, built_file, transfer, DeployArgs};
use crate::state::ServerState;

/// The program that the stand-in build makes.
const PROGRAM: &[u8] = b"a built program";
/// `PROGRAM` in base64.
const PROGRAM_BASE64: &str = "YSBidWlsdCBwcm9ncmFt";
/// The SHA-256 of `PROGRAM`.
const PROGRAM_SHA256: &str = "2a6cc7a8b38746a8bd74934d5d2fd81c970684684d5ba7a6048129874059bbc2";
/// The SHA-256 that the runtime names for the program it held before.
const EARLIER_SHA256: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
/// What the runtime calls its resource.
const NAMED: &str = "Cell";
/// Why a failed `program.active` lookup blocks a transfer (specification 25 §6.1).
const CANNOT_VERIFY: &str =
    "Cannot verify the installed program. Check the connection and try again.";
/// The transfer that the runtime opens.
const TRANSFER: &str = "0000000100000001";
/// The project's folder that the extension names: an example that reaches no other controller.
const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/retain_counter");

/// What the stand-in build was asked for: the folder, the target's triple and whether the program
/// is for an Online Change.
type Asked = Cell<Option<(PathBuf, &'static str, bool)>>;

/// What a runtime answers to an Online Change (specification 34 §11.3).
#[derive(Clone, Copy)]
enum Change {
    /// It changes its program and holds the change in memory, having no program store.
    InMemory,
    /// It changes its program and installs it as #5.
    Installed,
    /// Its store refuses the changed program, with this reason, which keeps running.
    NotInstalled(&'static str),
    /// It refuses the change with this text as `hmi_bindings_broken`.
    Refused(&'static str),
    /// Its links do not fit the changed program, which has the variable of a Siemens PLC no more.
    Unfit,
}

/// A runtime on `platform` whose program is in `state`, or running once `started` is set, as
/// another client's Start would make it. Its store holds program #3, until it installs `PROGRAM`
/// as #4; one that `keeps_program` reports #3 still. It takes an upload of `PROGRAM` in one part,
/// and answers an Online Change as `change` says.
fn runtime(
    state: &'static str,
    platform: &'static str,
    started: &Arc<AtomicBool>,
    keeps_program: bool,
    change: Change,
) -> FakeRuntime {
    with_active(
        state,
        platform,
        started,
        keeps_program,
        change,
        4,
        || json!({ "sequence": 3, "program_sha256": EARLIER_SHA256, "bytes": 9 }),
    )
}

/// As `runtime`, with the active program before our install supplied by the test.
fn with_active(
    state: &'static str,
    platform: &'static str,
    started: &Arc<AtomicBool>,
    keeps_program: bool,
    change: Change,
    install_sequence: u64,
    active: impl Fn() -> Value + Send + Sync + 'static,
) -> FakeRuntime {
    let started = Arc::clone(started);
    let installed = AtomicBool::new(false);
    FakeRuntime::start(move |request| {
        let kind = request["type"].as_str().unwrap_or_default();
        if let (Change::Refused(error), "bytecode.reload") = (change, kind) {
            let refusal = json!({
                "id": request["id"],
                "ok": false,
                "error": error,
                "error_code": "hmi_bindings_broken",
            });
            return Some(refusal.to_string());
        }
        if let (Change::Unfit, "bytecode.reload") = (change, kind) {
            let refusal = json!({
                "id": request["id"],
                "ok": false,
                "error": "reload: the changed program does not fit the runtime's links",
                "error_code": "links_unfit",
                "result": { "links": [
                    { "protocol": "s7", "name": "Press", "variable": "speed" },
                ] },
            });
            return Some(refusal.to_string());
        }
        let result = match kind {
            "status" => json!({
                "state": if started.load(Ordering::SeqCst) { "running" } else { state },
                "runtime_id": "runtime-1",
                "resource": NAMED,
                "access": { "role": "admin" },
                "program_control": "keeps_control",
                "debug_enabled": true,
                "debug_hold": null,
                "fault": null,
                "platform": platform,
                "simulation_enabled": false,
            }),
            "program.active" if installed.load(Ordering::SeqCst) && !keeps_program => json!({
                "active": {
                    "sequence": install_sequence, "program_sha256": PROGRAM_SHA256, "bytes": 15
                }
            }),
            "program.active" => json!({ "active": active() }),
            "transfer.begin" => {
                json!({ "transfer": TRANSFER, "part_bytes": 4096, "next_offset": 0 })
            }
            "transfer.part" => json!({ "next_offset": PROGRAM.len() }),
            "program.install" => {
                installed.store(true, Ordering::SeqCst);
                json!({
                    "status": "installed",
                    "sequence": install_sequence,
                    "program_sha256": PROGRAM_SHA256,
                    "bytes": PROGRAM.len(),
                })
            }
            "bytecode.reload" => match change {
                Change::Installed => json!({
                    "status": "reloaded",
                    "installed": {
                        "sequence": 5,
                        "program_sha256": PROGRAM_SHA256,
                        "bytes": PROGRAM.len(),
                    },
                }),
                Change::NotInstalled(reason) => {
                    json!({ "status": "reloaded", "install_error": reason })
                }
                Change::InMemory | Change::Refused(_) | Change::Unfit => {
                    json!({ "status": "reloaded" })
                }
            },
            _ => json!({}),
        };
        Some(json!({ "id": request["id"], "ok": true, "result": result }).to_string())
    })
}

/// A runtime on Linux x86-64 that nobody else starts and that installs what it is sent.
fn plain(state: &'static str) -> FakeRuntime {
    runtime(
        state,
        "linux-x86_64",
        &Arc::default(),
        false,
        Change::InMemory,
    )
}

/// The arguments of a `controllerDeploy` of `control` on `runtime`, connected, as the bar was
/// drawn for it.
fn args(state: &ServerState, runtime: &FakeRuntime, control: &str, confirmed: bool) -> DeployArgs {
    let reply = connect(state, json!({ "endpoint": runtime.endpoint })).expect("an answer");
    assert_eq!(reply["outcome"], "connected", "{reply}");
    let target = json!({
        "owner": "session",
        "name": "Line 3",
        "endpoint": runtime.endpoint,
        "project": "Bottling",
    });
    let shown = answer(state, target.clone()).expect("the bar");
    let mut request = target;
    request["control"] = json!(control);
    request["expected"] = shown["expected"].clone();
    request["confirmed"] = json!(confirmed);
    request["folder"] = json!(FOLDER);
    serde_json::from_value(request).expect("the arguments")
}

/// The requests of the transfer that the runtime read: the upload, the install and the change.
fn sent(runtime: &FakeRuntime) -> Vec<Value> {
    runtime
        .requests()
        .into_iter()
        .filter(|request| {
            let kind = request["type"].as_str().unwrap_or_default();
            kind.starts_with("transfer.") || kind == "program.install" || kind == "bytecode.reload"
        })
        .collect()
}

/// A stand-in build that makes `PROGRAM` and records in `asked` what it was asked for.
fn recorded(
    asked: &Asked,
) -> impl FnOnce(&Path, trust_runtime::native::Target, bool) -> Result<Vec<u8>, String> + '_ {
    move |folder, target, online| {
        asked.set(Some((
            folder.to_path_buf(),
            trust_runtime::native::triple(target),
            online,
        )));
        Ok(PROGRAM.to_vec())
    }
}

#[test]
fn download_installs_the_build_for_the_targets_platform_and_checks_it() {
    // Catches a Download built for another CPU than the runtime's, one that installs twice, and
    // one that reports success without reading the installed program and the state back.
    let state = ServerState::new();
    let runtime = plain("stopped");
    let asked = Asked::default();
    let reply = transfer(
        &state,
        &args(&state, &runtime, "download", true),
        recorded(&asked),
    )
    .expect("downloaded");
    assert_eq!(
        asked.take(),
        Some((PathBuf::from(FOLDER), "x86_64-unknown-linux-gnu", false))
    );
    assert_eq!(reply.message, "Downloaded. Start runs it.");
    let sent = sent(&runtime);
    assert_eq!(
        sent.len(),
        3,
        "one upload of one part, one install: {sent:?}"
    );
    assert_eq!(sent[0]["type"], "transfer.begin");
    assert_eq!(
        sent[0]["params"],
        json!({ "bytes": 15, "sha256": PROGRAM_SHA256 })
    );
    assert_eq!(sent[1]["params"]["data"], PROGRAM_BASE64);
    assert_eq!(sent[2]["type"], "program.install");
    // The project reaches no other controller and allows no address, and the computer takes both as
    // they are (specification 34 §11.2, "A computer takes the project's clients").
    assert_eq!(
        sent[2]["params"],
        json!({
            "transfer": TRANSFER,
            "clients": {},
            "sockets": { "connect": [], "listen": [] },
        })
    );
    let after: Vec<Value> = runtime
        .requests()
        .into_iter()
        .map(|request| request["type"].clone())
        .skip_while(|kind| kind != "program.install")
        .skip(1)
        .collect();
    assert_eq!(after, [json!("program.active"), json!("status")]);
}

#[test]
fn online_change_sends_the_image_with_bytecode_reload_and_never_installs() {
    // Catches an Online Change sent as an install, which would replace the stored program under a
    // running machine, and one built as the install container in place of the image.
    let state = ServerState::new();
    let runtime = runtime(
        "running",
        "linux-aarch64",
        &Arc::default(),
        false,
        Change::InMemory,
    );
    let asked = Asked::default();
    let reply = transfer(
        &state,
        &args(&state, &runtime, "onlineChange", true),
        recorded(&asked),
    )
    .expect("changed");
    assert_eq!(
        asked.take(),
        Some((PathBuf::from(FOLDER), "aarch64-unknown-linux-gnu", true))
    );
    assert_eq!(
        reply.message,
        "The changed program runs. After a Stop, Start runs the program from before the change."
    );
    let sent = sent(&runtime);
    let kinds: Vec<&Value> = sent.iter().map(|request| &request["type"]).collect();
    assert_eq!(
        kinds,
        [
            &json!("transfer.begin"),
            &json!("transfer.part"),
            &json!("bytecode.reload")
        ]
    );
    assert_eq!(sent[2]["params"], json!({ "transfer": TRANSFER }));
}

#[test]
fn an_online_change_says_whether_it_became_the_installed_program() {
    // Specification 34 §11.3: a runtime with a program store installs a committed change, and the
    // message names the program as a Download's does; a store that refused it says so, with the
    // change still running. Catches an installed change reported as held in memory, which tells
    // the user that a Start after a Stop loses it, and a refused store write hidden or reported as
    // a failed change.
    let state = ServerState::new();
    let installing = runtime(
        "running",
        "linux-x86_64",
        &Arc::default(),
        false,
        Change::Installed,
    );
    let asked = Asked::default();
    let reply = transfer(
        &state,
        &args(&state, &installing, "onlineChange", true),
        recorded(&asked),
    )
    .expect("changed");
    assert_eq!(
        reply.message,
        "The changed program runs, and stays after a restart."
    );

    let state = ServerState::new();
    let refusing = runtime(
        "running",
        "linux-x86_64",
        &Arc::default(),
        false,
        Change::NotInstalled("write program.image: disk full"),
    );
    let reply = transfer(
        &state,
        &args(&state, &refusing, "onlineChange", true),
        recorded(&asked),
    )
    .expect("changed");
    assert_eq!(
        reply.message,
        "The changed program runs, but the runtime could not keep it: write program.image: disk \
         full. After a Stop, Start runs the program from before the change."
    );
}

#[test]
fn a_refused_online_change_frees_its_upload_and_falls_back_to_nothing() {
    // Catches a refusal that is hidden or reworded, an upload left open on the runtime, which would
    // block the next transfer, and a fallback to Stop and Download (specification 25 §6.1).
    let state = ServerState::new();
    let runtime = runtime(
        "running",
        "linux-x86_64",
        &Arc::default(),
        false,
        Change::Refused("the program breaks the binding Main.level of page Tank"),
    );
    let asked = Asked::default();
    let refused = transfer(
        &state,
        &args(&state, &runtime, "onlineChange", true),
        recorded(&asked),
    )
    .expect_err("refused");
    assert_eq!(
        refused,
        "Online Change failed: bytecode.reload failed: the program breaks the binding Main.level \
         of page Tank (hmi_bindings_broken)"
    );
    let kinds: Vec<Value> = sent(&runtime)
        .into_iter()
        .map(|request| request["type"].clone())
        .collect();
    assert_eq!(
        kinds,
        [
            json!("transfer.begin"),
            json!("transfer.part"),
            json!("bytecode.reload"),
            json!("transfer.abort")
        ]
    );
    assert!(!runtime
        .requests()
        .iter()
        .any(|request| request["type"] == "shutdown"));
}

/// Specification 25 §6.1: an Online Change that no longer fits a device says which one, with what to do.
/// Catches a message that shows the words of the protocol, and one that leaves out the name of the device.
#[test]
fn an_online_change_that_a_device_does_not_fit_names_the_device() {
    let state = ServerState::new();
    let runtime = runtime(
        "running",
        "linux-x86_64",
        &Arc::default(),
        false,
        Change::Unfit,
    );
    let refused = transfer(
        &state,
        &args(&state, &runtime, "onlineChange", true),
        recorded(&Asked::default()),
    )
    .expect_err("refused");
    assert_eq!(
        refused,
        "Online Change failed: the changed program does not fit Press (speed) any more: this variable is \
         gone or has another type. Correct it, or stop the program and use Download, which brings the \
         devices of the project along."
    );
}

#[test]
fn an_unconfirmed_transfer_builds_and_sends_nothing() {
    // Catches a Download that starts before the user answered its question.
    let state = ServerState::new();
    let runtime = plain("stopped");
    let asked = Asked::default();
    let refused = transfer(
        &state,
        &args(&state, &runtime, "download", false),
        recorded(&asked),
    )
    .expect_err("not confirmed");
    assert_eq!(refused, "Confirm this action first.");
    assert_eq!(asked.take(), None, "nothing is built");
    assert!(sent(&runtime).is_empty());
}

#[test]
fn a_failed_build_sends_nothing() {
    // Catches a Download that falls back to a file of an earlier build.
    let state = ServerState::new();
    let runtime = plain("stopped");
    let refused = transfer(
        &state,
        &args(&state, &runtime, "download", true),
        |_, _, _| Err("The build failed: src/main.st:12: undefined variable x".to_owned()),
    )
    .expect_err("no build");
    assert_eq!(
        refused,
        "The build failed: src/main.st:12: undefined variable x"
    );
    assert!(sent(&runtime).is_empty());
}

#[test]
fn a_platform_without_a_build_target_is_refused_before_the_build() {
    // Catches a program built for this computer's CPU and sent to a runtime that cannot run it.
    let state = ServerState::new();
    let runtime = runtime(
        "stopped",
        "vax-vms",
        &Arc::default(),
        false,
        Change::InMemory,
    );
    let asked = Asked::default();
    let refused = transfer(
        &state,
        &args(&state, &runtime, "download", true),
        recorded(&asked),
    )
    .expect_err("no program for the platform");
    assert_eq!(refused, "truST builds no program for the platform vax-vms.");
    assert_eq!(asked.take(), None, "nothing is built");
}

#[test]
fn a_running_program_is_not_downloaded() {
    // Catches a Download that replaces the stored program under a running machine.
    let state = ServerState::new();
    let runtime = plain("running");
    let asked = Asked::default();
    let refused = transfer(
        &state,
        &args(&state, &runtime, "download", true),
        recorded(&asked),
    )
    .expect_err("running");
    assert_eq!(
        refused,
        "Stop the program to download, or change it with Online Change."
    );
    assert!(sent(&runtime).is_empty());
}

#[test]
fn a_target_that_changed_during_the_build_gets_nothing() {
    // Catches a Download sent to a program that another client started while the project was
    // built: the user confirmed a stopped program.
    let state = ServerState::new();
    let started = Arc::new(AtomicBool::new(false));
    let runtime = runtime("stopped", "linux-x86_64", &started, false, Change::InMemory);
    let args = args(&state, &runtime, "download", true);
    let refused = transfer(&state, &args, |_, _, _| {
        started.store(true, Ordering::SeqCst);
        Ok(PROGRAM.to_vec())
    })
    .expect_err("changed");
    assert_eq!(
        refused,
        "The target or its program changed since this was shown. Check it and try again."
    );
    assert!(sent(&runtime).is_empty());
}

/// A plain folder reports sequence zero for every program (specification 34 §11.2).
/// The replacement differs only in the last digit, beyond the part shown in a notice.
fn plain_folder(state: &'static str, replaced: Arc<AtomicBool>) -> FakeRuntime {
    with_active(
        state,
        "linux-x86_64",
        &Arc::default(),
        false,
        Change::InMemory,
        0,
        move || {
            let hash = if replaced.load(Ordering::SeqCst) {
                "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdee"
            } else {
                EARLIER_SHA256
            };
            json!({ "sequence": 0, "program_sha256": hash, "bytes": 9 })
        },
    )
}

#[test]
fn replacing_the_program_in_a_plain_folder_during_a_build_cancels_the_transfer() {
    // Specification 25 §6.1: comparing only the sequence would overwrite another client's work.
    for (phase, control) in [("stopped", "download"), ("running", "onlineChange")] {
        let state = ServerState::new();
        let replaced = Arc::new(AtomicBool::new(false));
        let runtime = plain_folder(phase, Arc::clone(&replaced));
        let args = args(&state, &runtime, control, true);
        let refused = transfer(&state, &args, |_, _, _| {
            replaced.store(true, Ordering::SeqCst);
            Ok(PROGRAM.to_vec())
        })
        .expect_err("the program changed while the runtime state stayed the same");
        assert_eq!(
            refused,
            "The target or its program changed since this was shown. Check it and try again."
        );
        assert!(sent(&runtime).is_empty());
    }
}

#[test]
fn managed_plain_folder_replacement_blocks_online_change() {
    // Catches a managed Online Change that never reads `program.active`: a plain folder reports
    // sequence zero for every program, so a replacement during the build changes only its digest.
    let state = ServerState::new();
    let replaced = Arc::new(AtomicBool::new(false));
    let runtime = plain_folder("running", Arc::clone(&replaced));
    let target = json!({
        "owner": "managed",
        "name": "Line 3",
        "endpoint": runtime.endpoint,
        "process": "running",
        "project": "Bottling",
    });
    let shown = answer(&state, target.clone()).expect("the bar");
    assert_eq!(
        shown["expected"]["installed"],
        json!({ "sequence": 0, "program_sha256": EARLIER_SHA256 })
    );
    assert_eq!(shown["bar"]["onlineChange"]["enabled"], true, "{shown}");
    let mut request = target;
    request["control"] = json!("onlineChange");
    request["expected"] = shown["expected"].clone();
    request["confirmed"] = json!(true);
    request["folder"] = json!(FOLDER);
    let args: DeployArgs = serde_json::from_value(request).expect("the arguments");
    let refused = transfer(&state, &args, |_, _, _| {
        replaced.store(true, Ordering::SeqCst);
        Ok(PROGRAM.to_vec())
    })
    .expect_err("the program changed while the runtime state stayed the same");
    assert_eq!(
        refused,
        "The target or its program changed since this was shown. Check it and try again."
    );
    assert!(sent(&runtime).is_empty(), "no request reaches the runtime");
}

#[test]
fn an_unreadable_program_blocks_download_and_online_change() {
    // Specification 25 §6.1: a failed `program.active` lookup disables Download and Online Change,
    // builds nothing and sends nothing; a successful read restores the transfer.
    for (phase, control) in [("stopped", "download"), ("running", "onlineChange")] {
        let state = ServerState::new();
        let broken = Arc::new(AtomicBool::new(true));
        let flag = Arc::clone(&broken);
        let runtime = with_active(
            phase,
            "linux-x86_64",
            &Arc::default(),
            false,
            Change::InMemory,
            4,
            move || {
                if flag.load(Ordering::SeqCst) {
                    json!({ "sequence": 3 })
                } else {
                    json!({ "sequence": 3, "program_sha256": EARLIER_SHA256, "bytes": 9 })
                }
            },
        );
        let blocked = args(&state, &runtime, control, true);
        let asked = Asked::default();
        let refused = transfer(&state, &blocked, recorded(&asked))
            .expect_err("unreadable program blocks the transfer");
        assert_eq!(refused, CANNOT_VERIFY, "{control}");
        assert_eq!(asked.take(), None, "{control}: nothing is built");
        assert!(
            sent(&runtime).is_empty(),
            "{control}: no request reaches the runtime"
        );

        broken.store(false, Ordering::SeqCst);
        let args = args(&state, &runtime, control, true);
        transfer(&state, &args, recorded(&Asked::default()))
            .expect("the transfer works once the program can be read");
        assert!(
            !sent(&runtime).is_empty(),
            "{control}: the transfer was sent"
        );
    }
}

#[test]
fn a_failed_program_read_after_the_build_sends_nothing() {
    // Specification 25 §6.1: the installed program check also applies when the action reads the
    // target again after its build.
    for (phase, control) in [("stopped", "download"), ("running", "onlineChange")] {
        let state = ServerState::new();
        let broken = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&broken);
        let runtime = with_active(
            phase,
            "linux-x86_64",
            &Arc::default(),
            false,
            Change::InMemory,
            4,
            move || {
                if flag.load(Ordering::SeqCst) {
                    json!({ "sequence": 3 })
                } else {
                    json!({ "sequence": 3, "program_sha256": EARLIER_SHA256, "bytes": 9 })
                }
            },
        );
        let args = args(&state, &runtime, control, true);
        let refused = transfer(&state, &args, move |_, _, _| {
            broken.store(true, Ordering::SeqCst);
            Ok(PROGRAM.to_vec())
        })
        .expect_err("the program changed while the build ran");
        assert_eq!(
            refused,
            "The target or its program changed since this was shown. Check it and try again.",
            "{control}"
        );
        assert!(
            sent(&runtime).is_empty(),
            "{control}: no request reaches the runtime"
        );
    }
}

#[test]
fn an_unchanged_plain_folder_allows_the_confirmed_download() {
    // Sequence zero is a valid identity with a digest, not a reason to block every transfer.
    let state = ServerState::new();
    let runtime = plain_folder("stopped", Arc::default());
    let args = args(&state, &runtime, "download", true);
    transfer(&state, &args, recorded(&Asked::default())).expect("the program stayed the same");
    assert_eq!(sent(&runtime)[2]["type"], "program.install");
}

#[test]
fn a_download_that_the_runtime_does_not_report_installed_fails() {
    // Catches a Download reported done while the runtime still names its earlier program.
    let state = ServerState::new();
    let runtime = runtime(
        "stopped",
        "linux-x86_64",
        &Arc::default(),
        true,
        Change::InMemory,
    );
    let asked = Asked::default();
    let refused = transfer(
        &state,
        &args(&state, &runtime, "download", true),
        recorded(&asked),
    )
    .expect_err("not installed");
    assert_eq!(
        refused,
        "The runtime reports another installed program than the one it accepted. Check the \
         runtime before you start the program."
    );
}

#[test]
fn a_control_that_transfers_nothing_is_refused() {
    // Catches `controllerDeploy` sending the request of another control, such as Start.
    let state = ServerState::new();
    let runtime = plain("stopped");
    let asked = Asked::default();
    let refused = transfer(
        &state,
        &args(&state, &runtime, "start", true),
        recorded(&asked),
    )
    .expect_err("not a transfer");
    assert_eq!(refused, "This control has a command of its own.");
    assert_eq!(asked.take(), None, "nothing is built");
    assert!(!runtime
        .requests()
        .iter()
        .any(|request| request["type"] == "restart"));
}

#[test]
fn the_transfer_takes_the_file_that_the_build_reports_for_it() {
    // Catches a Download that sends the program image in place of the install container, an
    // Online Change that sends the container, and another target's build taken for this one's.
    let image = trust_test_support::unique_temp_path("program.tpi");
    let install = trust_test_support::unique_temp_path("install.bin");
    std::fs::write(&image, b"abc").expect("the image");
    std::fs::write(&install, PROGRAM).expect("the container");
    let report = json!({
        "status": "ok",
        "target": "x86_64-unknown-linux-gnu",
        "image": image,
        "image_sha256": "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        "install": install,
        "install_sha256": PROGRAM_SHA256,
    });
    assert_eq!(
        built_file(&report, "x86_64-unknown-linux-gnu", false),
        Ok(PROGRAM.to_vec())
    );
    assert_eq!(
        built_file(&report, "x86_64-unknown-linux-gnu", true),
        Ok(b"abc".to_vec())
    );
    assert_eq!(
        built_file(&report, "aarch64-unknown-linux-gnu", false),
        Err("The build did not report a program for this target.".to_owned())
    );
    std::fs::remove_file(image).expect("remove the image");
    std::fs::remove_file(install).expect("remove the container");
}

#[test]
fn another_builds_file_never_starts_a_transfer() {
    // Both builds write the same path for a target, even when they take different sources.
    for (phase, control) in [("stopped", "download"), ("running", "onlineChange")] {
        let state = ServerState::new();
        let runtime = plain(phase);
        let file = trust_test_support::unique_temp_path("replaced-program");
        let report = json!({
            "target": "x86_64-unknown-linux-gnu",
            "image": file, "image_sha256": PROGRAM_SHA256,
            "install": file, "install_sha256": PROGRAM_SHA256,
        });
        std::fs::write(&file, b"a rival program").expect("the second build");
        let refused = transfer(
            &state,
            &args(&state, &runtime, control, true),
            |_, target, online| built_file(&report, trust_runtime::native::triple(target), online),
        )
        .expect_err("the file has changed");
        assert_eq!(
            refused,
            "Another build replaced the program meanwhile. Please try again."
        );
        assert!(sent(&runtime).is_empty());
        std::fs::remove_file(file).expect("remove the program");
    }
}

#[test]
fn a_build_failure_names_its_first_error_with_its_place() {
    // Catches a failure that shows a warning, or nothing, in place of the error that stopped it.
    let report = json!({
        "status": "failed",
        "issues": [
            { "severity": "warning", "message": "unused variable y", "file": "src/main.st", "line": 3 },
            { "severity": "error", "message": "undefined variable x", "file": "src/main.st", "line": 12 },
        ],
    });
    assert_eq!(
        build_failure(&report, b""),
        "The build failed: src/main.st:12: undefined variable x"
    );
    assert_eq!(
        build_failure(&Value::Null, b"  the toolchain is not installed\n"),
        "The build failed: the toolchain is not installed"
    );
    assert_eq!(build_failure(&Value::Null, b""), "The build failed.");
}
