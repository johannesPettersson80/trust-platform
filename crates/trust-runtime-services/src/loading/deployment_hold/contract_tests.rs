//! The deployment hold (specification 34 §11.2, "The deployment hold"), through the shared request
//! pipeline. Each expected text and value is written out here from the specification, not taken from
//! the code under test.

use alloc::string::{String, ToString};
use core::cell::RefCell;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde_json::{json, Value};
use trust_runtime_core::crc32;
use trust_runtime_core::deployment::sha256;
use trust_runtime_core::retain::RestartMode;
use trust_runtime_core::scheduler::ResourceState;

use crate::access::AccessRole;
use crate::dispatch::dispatch_value;
use crate::loading::tests::{program, transfer_of};
use crate::ports::{ProgramIdentity, RecordsPort};
use crate::protocol::ControlResponse;
use crate::tests::fake_host::FakeHost;
use crate::transfer::{TransferSession, PART_BYTES};

/// The refusal text of a request that another client's hold refuses (specification 34 §11.2).
const HELD: &str =
    "another client is deploying to this runtime: try again when its deployment has ended";

/// A stopped runtime with a program store, which starts a stopped program on `restart` (STATE-08).
/// A commit gives the program sequence 3.
fn stopped_host() -> FakeHost {
    let mut host = FakeHost::running();
    host.state.set(ResourceState::Stopped);
    host.starts_when_stopped = true;
    host.has_program_store = true;
    host.transfers = Some(RefCell::new(TransferSession::new(7, 65_536, 65_536)));
    host.commit_identity = Some(ProgramIdentity {
        sequence: 3,
        program_sha256: [0x11; 32],
        bytes: 6412,
    });
    host
}

/// Uploads the fixture's container as one complete transfer of `host` and returns its id.
fn upload(host: &FakeHost) -> String {
    let container = transfer_of(program());
    let id = host
        .with_transfers(|session| session.begin(container.len() as u64, sha256(&container)))
        .expect("the platform gives out its session")
        .expect("the upload begins");
    for (index, part) in container.chunks(PART_BYTES).enumerate() {
        let offset = (index * PART_BYTES) as u64;
        host.with_transfers(|session| {
            session.part(id, offset, &STANDARD.encode(part), crc32::checksum(part))
        })
        .expect("the platform gives out its session")
        .expect("the part is stored");
    }
    id.to_string()
}

/// The answer to `request_type` with `params` through the request pipeline, as an Admin asks.
fn ask(host: &FakeHost, request_type: &str, params: Option<Value>) -> ControlResponse {
    let mut request = json!({ "id": 1, "type": request_type });
    if let Some(params) = params {
        request["params"] = params;
    }
    dispatch_value(request, host, None)
}

/// Asserts the refusal of another client's hold: its text and its stable code.
fn assert_held(response: &ControlResponse, what: &str) {
    assert!(!response.ok, "{what} is refused: {response:?}");
    assert_eq!(response.error.as_deref(), Some(HELD), "{what}");
    assert_eq!(
        response.error_code.as_deref(),
        Some("deployment_held"),
        "{what}"
    );
}

/// Asserts a reply without an error, and returns its result.
fn assert_ok(response: &ControlResponse, what: &str) -> Value {
    assert!(response.ok, "{what} is answered: {response:?}");
    response.result.clone().unwrap_or(Value::Null)
}

/// Sets the monotonic clock of `host` to `seconds` from its origin.
fn at(host: &FakeHost, seconds: u64) {
    host.monotonic_s.set(seconds);
}

#[test]
fn while_a_client_holds_the_runtime_no_other_client_installs_or_starts_a_program() {
    // Specification 34 §11.2: the first hold since the runtime started gets the id "1"; while it
    // lasts, `program.install`, `firmware.install` and `restart` that do not name it, and a second
    // `deployment.hold`, are refused with `deployment_held` before anything is taken, so the upload
    // stays open, nothing is committed and no restart is queued. Wrong behaviour: a second client
    // installs or starts a program between the stop and the start of the first one's deployment.
    let host = stopped_host();
    let hold = assert_ok(&ask(&host, "deployment.hold", None), "the first hold");
    assert_eq!(hold, json!({ "hold": "1" }));
    let transfer = upload(&host);

    let install = ask(
        &host,
        "program.install",
        Some(json!({ "transfer": transfer })),
    );
    assert_held(&install, "an install that names no hold");
    let install = ask(
        &host,
        "program.install",
        Some(json!({ "transfer": transfer, "hold": "2" })),
    );
    assert_held(&install, "an install that names another hold");
    let firmware = ask(
        &host,
        "firmware.install",
        Some(json!({ "transfer": transfer })),
    );
    assert_held(&firmware, "a firmware install that names no hold");
    let restart = ask(&host, "restart", Some(json!({ "mode": "cold" })));
    assert_held(&restart, "a start that names no hold");
    assert_held(
        &ask(&host, "deployment.hold", None),
        "a second client's hold",
    );

    assert!(host.commits.borrow().is_empty(), "nothing is committed");
    assert_eq!(*host.pending_restart.borrow(), None, "no restart is queued");
    let installed = ask(
        &host,
        "program.install",
        Some(json!({ "transfer": transfer, "hold": "1" })),
    );
    assert!(
        installed.ok,
        "the refusals left the upload open for the holder: {installed:?}"
    );
}

#[test]
fn a_stop_and_the_other_requests_are_answered_whoever_holds_the_runtime() {
    // Specification 34 §11.2: `shutdown` is never refused for a hold, and every request other than
    // an install, a rollback or a start is answered whoever holds the runtime. Wrong behaviour: a
    // client cannot stop a program while another client deploys.
    let host = FakeHost::running();
    assert_ok(&ask(&host, "deployment.hold", None), "the hold");
    let stop = assert_ok(&ask(&host, "shutdown", None), "a stop that names no hold");
    assert_eq!(stop, json!({ "status": "stopping" }));
    assert_ok(&ask(&host, "status", None), "status");
}

#[test]
fn the_holders_install_and_start_are_accepted_and_its_start_ends_the_hold() {
    // Specification 34 §11.2: requests that name the hold are answered as before, and the hold
    // ends when a start that names it is accepted, so that another client may then start a
    // program, and the next hold gets the next id, "2". Wrong behaviour: the holder's own install
    // is refused, or the hold outlives the deployment's start.
    let host = stopped_host();
    assert_ok(&ask(&host, "deployment.hold", None), "the hold");
    let transfer = upload(&host);
    let installed = assert_ok(
        &ask(
            &host,
            "program.install",
            Some(json!({ "transfer": transfer, "hold": "1" })),
        ),
        "the holder's install",
    );
    assert_eq!(installed["status"], "installed");
    assert_eq!(installed["sequence"], 3);
    let started = assert_ok(
        &ask(
            &host,
            "restart",
            Some(json!({ "mode": "cold", "hold": "1" })),
        ),
        "the holder's start",
    );
    assert_eq!(started, json!({ "status": "restart queued" }));
    assert_eq!(*host.pending_restart.borrow(), Some(RestartMode::Cold));

    assert_ok(
        &ask(&host, "restart", Some(json!({ "mode": "warm" }))),
        "another client's start after the hold ended",
    );
    let next = assert_ok(&ask(&host, "deployment.hold", None), "the next hold");
    assert_eq!(next, json!({ "hold": "2" }));
}

#[test]
fn a_release_ends_the_hold_and_answers_false_for_one_that_has_ended() {
    // Specification 34 §11.2: `deployment.release {hold}` ends the hold it names and replies
    // `{"released": true}`, and `{"released": false}` for a hold that has already ended; absent
    // parameters are `missing params`, and a `hold` that is absent or not a string is
    // `invalid params: hold must be a string`. Wrong behaviour: a hold that its holder cannot end,
    // so that every other client waits for its lapse.
    let host = stopped_host();
    assert_ok(&ask(&host, "deployment.hold", None), "the hold");
    let released = ask(&host, "deployment.release", Some(json!({ "hold": "1" })));
    assert_eq!(
        assert_ok(&released, "the release"),
        json!({ "released": true })
    );
    let again = ask(&host, "deployment.release", Some(json!({ "hold": "1" })));
    assert_eq!(
        assert_ok(&again, "a release of an ended hold"),
        json!({ "released": false })
    );
    assert_ok(
        &ask(&host, "restart", Some(json!({ "mode": "cold" }))),
        "a start once the hold was released",
    );

    let missing = ask(&host, "deployment.release", None);
    assert_eq!(missing.error.as_deref(), Some("missing params"));
    for params in [json!({}), json!({ "hold": 1 })] {
        let refused = ask(&host, "deployment.release", Some(params.clone()));
        assert_eq!(
            refused.error.as_deref(),
            Some("invalid params: hold must be a string"),
            "{params}"
        );
    }
}

#[test]
fn a_hold_lapses_60_seconds_after_it_was_given_or_last_named() {
    // Specification 34 §11.2: the hold ends 60 seconds after the runtime gave it or last received
    // a request that named it, and a request that names a hold that has ended is answered as one
    // that names none. Hold "1" is given at 0 s, so a start without it is refused at 59 s and
    // accepted at 60 s. Hold "2" is given at 100 s and named at 150 s by a firmware install, which
    // the runtime then refuses for having no firmware slots; so it lapses at 210 s, not 160 s.
    // Wrong behaviour: a holder that crashed blocks every other client for ever, or a hold lapses
    // while its holder still uses it.
    let host = stopped_host();
    at(&host, 0);
    assert_ok(&ask(&host, "deployment.hold", None), "hold 1");
    at(&host, 59);
    assert_held(
        &ask(&host, "restart", Some(json!({ "mode": "cold" }))),
        "a start 59 s after the hold was given",
    );
    at(&host, 60);
    assert_ok(
        &ask(&host, "restart", Some(json!({ "mode": "cold" }))),
        "a start 60 s after the hold was given",
    );

    at(&host, 100);
    let second = assert_ok(&ask(&host, "deployment.hold", None), "hold 2");
    assert_eq!(second, json!({ "hold": "2" }));
    let transfer = upload(&host);
    at(&host, 150);
    let firmware = ask(
        &host,
        "firmware.install",
        Some(json!({ "transfer": transfer, "hold": "2" })),
    );
    assert_eq!(
        firmware.error.as_deref(),
        Some("unsupported request"),
        "the holder's request passes the hold and is refused for the slots it lacks"
    );
    at(&host, 209);
    assert_held(
        &ask(&host, "restart", Some(json!({ "mode": "cold" }))),
        "a start 59 s after the hold was last named",
    );
    at(&host, 210);
    assert_ok(
        &ask(
            &host,
            "restart",
            Some(json!({ "mode": "cold", "hold": "2" })),
        ),
        "a start that names the hold that lapsed at 210 s",
    );
}

#[test]
fn a_hold_member_that_is_not_a_string_is_refused_with_the_parameters() {
    // Specification 34 §11.2: a `hold` that is not a string is refused with
    // `invalid params: hold must be a string`, whether or not a hold is in force, and nothing is
    // committed or queued. Wrong behaviour: a malformed hold is read as no hold, or as the hold.
    let host = stopped_host();
    let transfer = upload(&host);
    let refusals = [
        (
            "program.install",
            json!({ "transfer": transfer, "hold": 1 }),
        ),
        (
            "firmware.install",
            json!({ "transfer": transfer, "hold": null }),
        ),
        ("restart", json!({ "mode": "cold", "hold": true })),
    ];
    for (request_type, params) in refusals {
        let refused = ask(&host, request_type, Some(params));
        assert_eq!(
            refused.error.as_deref(),
            Some("invalid params: hold must be a string"),
            "{request_type}"
        );
    }
    assert!(host.commits.borrow().is_empty(), "nothing is committed");
    assert_eq!(*host.pending_restart.borrow(), None, "no restart is queued");
}

#[test]
fn only_an_admin_takes_or_releases_the_hold() {
    // Specification 11 §6.9.5 (the role table) and 34 §11.2: `deployment.hold` and
    // `deployment.release` are Admin operations. An Operator's hold is refused by the role check
    // and gives no hold, so an Admin's next hold is the first, "1". Wrong behaviour: an Operator
    // holds the runtime and keeps every Admin from installing.
    let mut host = stopped_host();
    host.control_token = Some("secret");
    host.requires_auth = true;
    host.pairing = Some(("paired", AccessRole::Operator));
    for request_type in ["deployment.hold", "deployment.release"] {
        let refused = dispatch_value(
            json!({ "id": 1, "type": request_type, "auth": "paired", "params": { "hold": "1" } }),
            &host,
            None,
        );
        assert_eq!(
            refused.error.as_deref(),
            Some("forbidden: requires role admin"),
            "{request_type}"
        );
        assert_eq!(refused.error_code.as_deref(), Some("insufficient_role"));
    }
    let admin = dispatch_value(
        json!({ "id": 2, "type": "deployment.hold", "auth": "secret" }),
        &host,
        None,
    );
    assert_eq!(assert_ok(&admin, "an Admin's hold"), json!({ "hold": "1" }));
}

#[test]
fn an_install_that_names_no_hold_holds_the_runtime_until_it_has_been_answered() {
    // Specification 34 §11.2: an install that names no hold while no hold lasts holds the runtime
    // itself until it has been answered, so a `deployment.hold` that another client sends while the
    // install commits is refused with `deployment_held`. The install took the runtime's first hold,
    // "1", and its answer ended it, so the next hold is "2". Wrong behaviour: a client is given the
    // hold while another client's install runs, and that install then writes its program between
    // the holder's install and its start.
    let mut host = stopped_host();
    host.ask_hold_at_commit = true;
    let transfer = upload(&host);
    let installed = ask(
        &host,
        "program.install",
        Some(json!({ "transfer": transfer })),
    );
    assert!(installed.ok, "the install is answered: {installed:?}");
    {
        let asked = host.holds_asked_at_commit.borrow();
        assert_eq!(asked.len(), 1, "the commit asked for the hold once");
        assert_held(&asked[0], "a hold asked for while the install commits");
    }
    let hold = assert_ok(
        &ask(&host, "deployment.hold", None),
        "a hold once the install has been answered",
    );
    assert_eq!(hold, json!({ "hold": "2" }));
}

#[test]
fn another_clients_hold_refuses_an_install_before_the_state_of_the_resource_is_checked() {
    // Specification 34 §11.2: another client's hold refuses a request once its parameters are read,
    // before the state of the resource is checked. While the program runs, a `program.install` and
    // a `firmware.install` that do not name hold "1" get `deployment_held`, not the refusal of a
    // running resource, and a `restart` that does not name it gets `deployment_held` where a running
    // resource would queue it. Wrong behaviour: the client is told to stop the program, stops it,
    // and only then hears that another client is deploying.
    let host = stopped_host();
    let hold = assert_ok(&ask(&host, "deployment.hold", None), "the first hold");
    assert_eq!(hold, json!({ "hold": "1" }));
    let transfer = upload(&host);
    host.state.set(ResourceState::Running);
    assert_held(
        &ask(
            &host,
            "program.install",
            Some(json!({ "transfer": transfer })),
        ),
        "an install while the program runs",
    );
    assert_held(
        &ask(
            &host,
            "firmware.install",
            Some(json!({ "transfer": transfer })),
        ),
        "a firmware install while the program runs",
    );
    assert_held(
        &ask(&host, "restart", Some(json!({ "mode": "warm" }))),
        "a start while the program runs",
    );
    assert_eq!(*host.pending_restart.borrow(), None, "no restart is queued");
}
