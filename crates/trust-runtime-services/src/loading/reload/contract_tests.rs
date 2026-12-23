//! The `bytecode.reload` rules with today's exact refusal and reply texts (specification 11 section
//! 6.7.1). Each expected text is written out here, not taken from the code under test.

use alloc::string::String;
use alloc::vec;
use core::cell::{Cell, RefCell};

use serde_json::json;
use trust_runtime_core::scheduler::ResourceState;

use super::*;
use crate::ports::{BrokenBinding, ProgramIdentity, RecordsPort};
use crate::tests::fake_host::FakeHost;
use crate::transfer::TransferSession;

const HUNG: &str = "resource scan thread did not return; the runtime process must be restarted";
const BAD_SYMBOL: &str = "invalid bytecode: Invalid symbol 33, offset 0.";

/// Asserts a refusal with its text and its stable code, which is `None` when it has none.
fn assert_refusal(response: &ControlResponse, error: &str, code: Option<&str>) {
    assert!(!response.ok, "a refusal is not ok: {response:?}");
    assert_eq!(response.error.as_deref(), Some(error));
    assert_eq!(response.error_code.as_deref(), code);
}

#[test]
fn each_reload_refusal_keeps_its_text() {
    let running = FakeHost::running();

    // Wrong behaviour: a request without params is queued, or it gets another text.
    let missing = admit(1, None, &running).expect_err("a request without params is refused");
    assert_refusal(&missing, "missing params", None);

    // Wrong behaviour: params without `bytes` are accepted and the reload is queued with no bytes.
    let no_bytes =
        admit(2, Some(json!({})), &running).expect_err("params without bytes are refused");
    assert_refusal(&no_bytes, "invalid params: missing field `bytes`", None);

    // Wrong behaviour: text that is not base64 is passed on to the scan thread. `!` is byte 33 at
    // offset 0, as the base64 decoder names it.
    let not_base64 = admit(3, Some(json!({"bytes": "!!!"})), &running)
        .expect_err("text that is not base64 is refused");
    assert_refusal(&not_base64, BAD_SYMBOL, None);

    // Wrong behaviour: a hung resource is asked to take the reload and never answers.
    let mut hung = FakeHost::running();
    hung.hung = true;
    let hung_reply =
        admit(4, Some(json!({"bytes": "eA=="})), &hung).expect_err("a hung resource is refused");
    assert_refusal(&hung_reply, HUNG, Some("resource_not_running"));

    // Wrong behaviour: a stopped resource is queued, and its caller waits for a reply that cannot come.
    let stopped = FakeHost::running();
    stopped.state.set(ResourceState::Stopped);
    let stopped_reply = admit(5, Some(json!({"bytes": "eA=="})), &stopped)
        .expect_err("a stopped resource is refused");
    assert_refusal(
        &stopped_reply,
        "resource is stopped",
        Some("resource_not_running"),
    );

    // Wrong behaviour: the resource is checked before the params, so bad bytes on a stopped resource
    // get the state text instead of the decoder's text.
    let params_first =
        admit(6, Some(json!({"bytes": "!!!"})), &stopped).expect_err("the params are read first");
    assert_refusal(&params_first, BAD_SYMBOL, None);

    // Wrong behaviour: a stopped resource that is also hung is named as stopped, so the hung text
    // would be lost.
    let mut hung_and_stopped = FakeHost::running();
    hung_and_stopped.hung = true;
    hung_and_stopped.state.set(ResourceState::Stopped);
    let hung_first = admit(7, Some(json!({"bytes": "eA=="})), &hung_and_stopped)
        .expect_err("a hung resource is refused before its state is read");
    assert_refusal(&hung_first, HUNG, Some("resource_not_running"));
}

/// Specification 34 §11.2, "The deployment hold", and §11.3: an online change changes the program
/// that runs, and a computer installs it, so while a client holds the runtime another client's
/// change is refused with `deployment_held`, before the resource is checked, and the holder's
/// change, which names the hold, is admitted with it; a `hold` that is not a string is refused as
/// the other requests refuse it. Catches an online change that slips into the middle of another
/// client's deployment, and a holder that cannot change its own program.
#[test]
fn another_clients_deployment_hold_refuses_an_online_change() {
    let host = FakeHost::running();
    let given = crate::loading::deployment_hold::hold(1, &host);
    assert_eq!(given.result, Some(json!({ "hold": "1" })));

    let refused = admit(2, Some(json!({"bytes": "eA=="})), &host)
        .expect_err("another client's change is refused");
    assert_refusal(
        &refused,
        "another client is deploying to this runtime: try again when its deployment has ended",
        Some("deployment_held"),
    );
    let stopped = FakeHost::running();
    let _ = crate::loading::deployment_hold::hold(1, &stopped);
    stopped.state.set(ResourceState::Stopped);
    let hold_first = admit(3, Some(json!({"bytes": "eA=="})), &stopped)
        .expect_err("the hold is checked before the resource");
    assert_eq!(hold_first.error_code.as_deref(), Some("deployment_held"));

    let holders = admit(4, Some(json!({"bytes": "eA==", "hold": "1"})), &host)
        .expect("the holder's change is admitted");
    assert_eq!(holders.hold.as_deref(), Some("1"));
    let not_text = admit(5, Some(json!({"bytes": "eA==", "hold": 1})), &host)
        .expect_err("a hold that is not a string is refused");
    assert_refusal(&not_text, "invalid params: hold must be a string", None);
}

#[test]
fn admitted_reload_queues_the_decoded_bytes_and_a_faulted_resource_takes_it() {
    let running = FakeHost::running();
    // "eA==" is one byte, 0x78 (`x`): `e` is 30 and `A` is 0, so the bits 011110 000000 give 01111000.
    // Wrong behaviour: the base64 text is queued instead of the bytes it encodes.
    let change = admit(1, Some(json!({"bytes": "eA=="})), &running)
        .expect("a running resource takes the reload");
    assert_eq!(change.program.bytes, vec![0x78]);
    assert_eq!(
        change.program.prehash, None,
        "bytes in the request are not an upload's parts"
    );
    assert_eq!(
        change.broken,
        vec![],
        "a runtime that serves no HMI breaks no binding"
    );

    // Wrong behaviour: an extra field refuses the request. The params never denied unknown fields.
    let extra = admit(2, Some(json!({"bytes": "eA==", "note": 1})), &running)
        .expect("an extra field is ignored");
    assert_eq!(extra.program.bytes, vec![0x78]);

    // Wrong behaviour: a faulted resource refuses the reload. Its scan thread waits alive in the
    // faulted wait and takes the reload, so only a stopped or a hung resource is refused.
    let faulted = FakeHost::running();
    faulted.state.set(ResourceState::Faulted);
    let taken = admit(3, Some(json!({"bytes": "eA=="})), &faulted)
        .expect("a faulted resource takes the reload");
    assert_eq!(taken.program.bytes, vec![0x78]);
}

#[test]
fn each_reload_outcome_gives_its_reply() {
    // Wrong behaviour: an applied reload is not published, or it is published after its reply.
    let published = Cell::new(None);
    let applied = reply(1, ReloadOutcome::Applied(7_u32), &[], |metadata| {
        published.set(Some(metadata));
        Ok(Kept::InMemory)
    });
    assert_eq!(published.get(), Some(7), "the metadata is published once");
    assert!(applied.ok, "an applied reload is ok: {applied:?}");
    assert_eq!(applied.result, Some(json!({"status": "reloaded"})));
    assert_eq!(applied.error_code, None);

    // Wrong behaviour: a refresh that fails after the reload is still reported as `reloaded`.
    let refresh = reply(2, ReloadOutcome::Applied(7_u32), &[], |_| {
        Err(String::from("ads refresh failed"))
    });
    assert_refusal(&refresh, "ads refresh failed", None);

    // Wrong behaviour: a reload the scan thread refused is published, or its text is lost.
    let failed_published = Cell::new(false);
    let failed = reply(
        3,
        ReloadOutcome::<u32>::Failed(String::from("program is not valid").into()),
        &[],
        |_| {
            failed_published.set(true);
            Ok(Kept::InMemory)
        },
    );
    assert_refusal(&failed, "program is not valid", None);
    assert!(
        !failed_published.get(),
        "a refused reload publishes nothing"
    );

    // Wrong behaviour: a withdrawn reload is reported as applied, or with another text.
    let withdrawn_published = Cell::new(false);
    let withdrawn = reply(4, ReloadOutcome::<u32>::Withdrawn, &[], |_| {
        withdrawn_published.set(true);
        Ok(Kept::InMemory)
    });
    assert_refusal(&withdrawn, "reload timeout", None);
    assert!(
        !withdrawn_published.get(),
        "a withdrawn reload publishes nothing"
    );

    // Wrong behaviour: a reload whose scan thread stopped loses the stable code `resource_not_running`.
    let in_memory = |_: u32| Ok(Kept::InMemory);
    let stopped = reply(5, ReloadOutcome::<u32>::Stopped, &[], in_memory);
    assert_refusal(
        &stopped,
        "resource stopped before the reload was applied",
        Some("resource_not_running"),
    );

    // Wrong behaviour: a commit with no result is reported as withdrawn, so a caller retries a
    // reload that may already be applied.
    let unknown = reply(6, ReloadOutcome::<u32>::Unknown, &[], in_memory);
    assert_refusal(&unknown, "reload commit outcome is unknown", None);
}

/// Specification 34 §11.3: a change that commits on a runtime with a program store becomes the
/// installed program, and the reply names the identity the store gave it, as `program.install`'s
/// reply names one; a store that refuses it leaves the change running and says why; a runtime that
/// holds it in memory adds neither. Catches an installed change reported without the identity that
/// `program.active` then reports, a refused store write reported as a failed change (the change
/// runs), and a change held in memory reported as installed.
#[test]
fn an_applied_change_says_what_became_of_its_program() {
    let installed = Kept::Installed(ProgramIdentity {
        sequence: 12,
        program_sha256: [0xab; 32],
        bytes: 4_096,
    });
    let reply_installed = reply(1, ReloadOutcome::Applied(()), &[], |()| Ok(installed));
    assert!(reply_installed.ok, "{reply_installed:?}");
    let identity = json!({"sequence": 12, "program_sha256": "ab".repeat(32), "bytes": 4_096});
    let expected = json!({"status": "reloaded", "installed": identity});
    assert_eq!(reply_installed.result, Some(expected));
    let full = String::from("write program.image: disk full");
    let refused = reply(2, ReloadOutcome::Applied(()), &[], |()| {
        Ok(Kept::NotInstalled(full))
    });
    assert!(refused.ok, "the change runs: {refused:?}");
    let expected = json!({"status": "reloaded", "install_error": "write program.image: disk full"});
    assert_eq!(refused.result, Some(expected));
    assert_eq!(
        reloaded(3, &[], &Kept::InMemory).result,
        Some(json!({ "status": "reloaded" }))
    );
}

/// The first transfer id of the session of these tests: boot 7, then sequence 1 (specification 34,
/// PORT-05).
const FIRST_ID: &str = "0000000700000001";

/// The SHA-256 of `hello`, the five bytes these tests upload, as its 32 bytes:
/// `2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824`.
const HELLO_DIGEST: [u8; 32] = [
    0x2c, 0xf2, 0x4d, 0xba, 0x5f, 0xb0, 0xa3, 0x0e, 0x26, 0xe8, 0x3b, 0x2a, 0xc5, 0xb9, 0xe2, 0x9e,
    0x1b, 0x16, 0x1e, 0x5c, 0x1f, 0xa7, 0x42, 0x5e, 0x73, 0x04, 0x33, 0x62, 0x93, 0x8b, 0x98, 0x24,
];

#[test]
fn bytecode_reload_applies_only_a_complete_transfer() {
    // Specification 34 PORT-05 and design S4 section 2.3: `bytecode.reload {transfer}` takes the bytes
    // of a complete transfer and of no other. An upload with no bytes is refused with the session's
    // own text and stays open; once its last part is in, the same request gives its five bytes, and
    // the transfer is then ended. Wrong behaviour: a partial container is queued and runs, or a refused
    // request ends the upload.
    let mut host = FakeHost::running();
    host.transfers = Some(RefCell::new(TransferSession::new(7, 1024, 1024)));
    let id = host
        .with_transfers(|session| session.begin(5, HELLO_DIGEST))
        .expect("the platform gives out its session")
        .expect("the upload begins");
    let partial = admit(1, Some(json!({"transfer": FIRST_ID})), &host)
        .expect_err("an upload with no bytes is not applied");
    assert_refusal(
        &partial,
        "transfer is receiving: next offset 0 of 5 bytes",
        None,
    );
    // `hello` is one part at offset 0, with the CRC-32 of its bytes, 0x3610a686.
    host.with_transfers(|session| session.part(id, 0, "aGVsbG8=", 0x3610_a686))
        .expect("the platform gives out its session")
        .expect("the part is stored");
    let applied = admit(2, Some(json!({"transfer": FIRST_ID})), &host)
        .expect("a complete transfer is applied");
    assert_eq!(applied.program.bytes, b"hello".to_vec());
    assert_eq!(
        applied.program.prehash, None,
        "an upload that is no image keeps no prehash"
    );
    let taken = admit(3, Some(json!({"transfer": FIRST_ID})), &host)
        .expect_err("a transfer that the reload took is unknown");
    assert_refusal(&taken, "unknown transfer", None);
}

#[test]
fn invalid_params_text_is_the_same_with_and_without_arbitrary_precision() {
    // Specification 11 `invalid params`, and the S4-2b follow-up: a fractional number in `bytes` is
    // refused with one text on every runtime. serde_json reads `1.50` differently when its
    // arbitrary_precision feature is on (the computer's build, through opcua) and off (a chip's), so
    // serde's own message would differ between the two. Wrong behaviour: the chip's serde text, or the
    // computer's, is given.
    let running = FakeHost::running();
    let refusal = admit(1, Some(json!({"bytes": 1.50})), &running)
        .expect_err("a fractional number is refused");
    assert_refusal(&refusal, "invalid params: bytes must be a string", None);
    // The same holds when the whole params are one fractional number.
    let whole = admit(2, Some(json!(1.50)), &running).expect_err("a fractional params is refused");
    assert_refusal(&whole, "invalid params: parameters must be an object", None);
}

/// A binding of the served HMI that the program of these tests breaks, as the platform reports it:
/// the overview's value of `Main.Level`, on line 11.
fn broken_level() -> BrokenBinding {
    BrokenBinding {
        file: "hmi/pages/overview.toml".into(),
        line: 11,
        message: "\"Main.Level\" is not a variable of the program".into(),
    }
}

/// `broken_level` as the replies list it.
fn broken_level_listed() -> serde_json::Value {
    json!([{
        "file": "hmi/pages/overview.toml",
        "line": 11,
        "message": "\"Main.Level\" is not a variable of the program",
    }])
}

/// The refusal of an online change that breaks `broken_level`, written out from specification 39
/// §16.4 item 6: the binding named by file, line and message, then what to do.
const BREAKS_THE_LEVEL: &str = "the online change would break bindings of the active HMI: hmi/pages/overview.toml:11: \"Main.Level\" is not a variable of the program; accept the broken bindings to change the program, then deploy the HMI updated for it";

#[test]
fn an_online_change_that_would_break_hmi_bindings_is_refused_with_them() {
    // Specification 39 §16.4 item 6 and 34 §11.3: an online change is checked against the bindings
    // of the HMI that the runtime serves before it is queued, as an installation is. A program that
    // breaks one is refused with `hmi_bindings_broken`; the error names each binding by file, line
    // and message, the result lists them, and the check reads the program that the request
    // carries. Wrong behaviour: the change is queued and the HMI shows the binding as "not in
    // running program" only afterwards (until 6 December 2026, checklist G408), the refusal does
    // not say which binding breaks, or the check reads another program.
    let mut host = FakeHost::running();
    host.hmi_bindings = Ok(vec![broken_level()]);
    let refused = admit(1, Some(json!({"bytes": "eA=="})), &host)
        .expect_err("a change that breaks a binding is refused");
    assert_refusal(&refused, BREAKS_THE_LEVEL, Some("hmi_bindings_broken"));
    assert_eq!(
        refused.result,
        Some(json!({ "broken": broken_level_listed() }))
    );
    assert_eq!(
        *host.binding_checks.borrow(),
        vec![vec![0x78]],
        "the check reads the program that the request carries"
    );
}

#[test]
fn an_online_change_that_accepts_broken_bindings_is_queued_and_its_reply_lists_them() {
    // Specification 39 §16.4 item 6 and 34 §11.3: `accept_broken_bindings: false` is no
    // acceptance; with `true` the change is queued with the bindings it breaks, and the reply to
    // the applied change lists them beside `reloaded`. A change that breaks none lists none, and a
    // change that the scan refused is answered with the scan's error alone. Wrong behaviour:
    // `false` queues the change, `true` is ignored and the change refused, or the reply hides what
    // broke.
    let mut host = FakeHost::running();
    host.hmi_bindings = Ok(vec![broken_level()]);
    let refused = admit(
        1,
        Some(json!({"bytes": "eA==", "accept_broken_bindings": false})),
        &host,
    )
    .expect_err("false is no acceptance");
    assert_refusal(&refused, BREAKS_THE_LEVEL, Some("hmi_bindings_broken"));

    let change = admit(
        2,
        Some(json!({"bytes": "eA==", "accept_broken_bindings": true})),
        &host,
    )
    .expect("an accepted change is queued");
    assert_eq!(change.program.bytes, vec![0x78]);
    assert_eq!(change.broken, vec![broken_level()]);

    let applied = reply(3, ReloadOutcome::Applied(()), &change.broken, |()| {
        Ok(Kept::InMemory)
    });
    assert!(applied.ok, "{applied:?}");
    assert_eq!(
        applied.result,
        Some(json!({ "status": "reloaded", "broken": broken_level_listed() }))
    );
    assert_eq!(
        reloaded(4, &change.broken, &Kept::InMemory).result,
        applied.result,
        "the reply a chip holds is the computer's"
    );
    assert_eq!(
        reloaded(5, &[], &Kept::InMemory).result,
        Some(json!({ "status": "reloaded" })),
        "a change that breaks nothing lists nothing"
    );
    let failed = reply(
        6,
        ReloadOutcome::<()>::Failed(String::from("program is not valid").into()),
        &change.broken,
        |()| Ok(Kept::InMemory),
    );
    assert_refusal(&failed, "program is not valid", None);
    assert_eq!(
        failed.result, None,
        "a change that did not run broke nothing"
    );
}

#[test]
fn the_hmi_bindings_of_an_online_change_are_judged_after_the_requests_other_checks() {
    // Specification 34 §11.3: the binding check runs once the request's own checks have passed,
    // so a request that is refused for another reason is refused for that reason, even when its
    // program also breaks a binding; a transfer is taken first, and one still receiving stays open.
    // A binding check that cannot run refuses the change with its reason. Wrong behaviour: the
    // binding refusal is the reply, so the client accepts the broken bindings only to meet the
    // real refusal on its next try, or a check that cannot run lets the change in unchecked.
    let mut stopped = FakeHost::running();
    stopped.hmi_bindings = Ok(vec![broken_level()]);
    stopped.state.set(ResourceState::Stopped);
    let refused = admit(1, Some(json!({"bytes": "eA=="})), &stopped)
        .expect_err("a stopped resource is refused");
    assert_refusal(
        &refused,
        "resource is stopped",
        Some("resource_not_running"),
    );

    let mut hung = FakeHost::running();
    hung.hmi_bindings = Ok(vec![broken_level()]);
    hung.hung = true;
    let refused =
        admit(2, Some(json!({"bytes": "eA=="})), &hung).expect_err("a hung resource is refused");
    assert_refusal(&refused, HUNG, Some("resource_not_running"));

    let mut decoded = FakeHost::running();
    decoded.hmi_bindings = Ok(vec![broken_level()]);
    let refused = admit(3, Some(json!({"bytes": "!!!"})), &decoded)
        .expect_err("text that is not base64 is refused");
    assert_refusal(&refused, BAD_SYMBOL, None);
    for host in [&stopped, &hung, &decoded] {
        assert!(
            host.binding_checks.borrow().is_empty(),
            "a request refused before the check is not checked"
        );
    }

    let mut receiving = FakeHost::running();
    receiving.hmi_bindings = Ok(vec![broken_level()]);
    receiving.transfers = Some(RefCell::new(TransferSession::new(7, 1024, 1024)));
    let id = receiving
        .with_transfers(|session| session.begin(5, HELLO_DIGEST))
        .expect("the platform gives out its session")
        .expect("the upload begins");
    let refused = admit(4, Some(json!({"transfer": FIRST_ID})), &receiving)
        .expect_err("an upload with no bytes is not applied");
    assert_refusal(
        &refused,
        "transfer is receiving: next offset 0 of 5 bytes",
        None,
    );
    receiving
        .with_transfers(|session| session.part(id, 0, "aGVsbG8=", 0x3610_a686))
        .expect("the platform gives out its session")
        .expect("the part is stored");
    let refused = admit(5, Some(json!({"transfer": FIRST_ID})), &receiving)
        .expect_err("the complete upload breaks the binding");
    assert_refusal(&refused, BREAKS_THE_LEVEL, Some("hmi_bindings_broken"));
    assert_eq!(*receiving.binding_checks.borrow(), vec![b"hello".to_vec()]);

    let mut failing = FakeHost::running();
    failing.hmi_bindings = Err("the active HMI bundle cannot be read");
    let refused = admit(6, Some(json!({"bytes": "eA=="})), &failing)
        .expect_err("a check that cannot run refuses the change");
    assert_refusal(
        &refused,
        "the HMI binding check could not run: the active HMI bundle cannot be read",
        None,
    );
}

#[test]
fn an_accept_broken_bindings_that_is_not_true_or_false_is_refused_with_the_params() {
    // Specification 34 §11.3: `accept_broken_bindings` is read with the params, after `bytes` or
    // `transfer`, so a value that is not true or false is refused with the params' text before the
    // resource is looked at, and a transfer stays open. Wrong behaviour: `"yes"` is read as
    // acceptance, or as none, and the change goes on.
    let running = FakeHost::running();
    let refused = admit(
        1,
        Some(json!({"bytes": "eA==", "accept_broken_bindings": "yes"})),
        &running,
    )
    .expect_err("yes is not true or false");
    assert_refusal(
        &refused,
        "invalid params: accept_broken_bindings must be true or false",
        None,
    );
    let refused = admit(
        2,
        Some(json!({"bytes": "!!!", "accept_broken_bindings": "yes"})),
        &running,
    )
    .expect_err("the bytes are read first");
    assert_refusal(&refused, BAD_SYMBOL, None);

    let mut host = FakeHost::running();
    host.transfers = Some(RefCell::new(TransferSession::new(7, 1024, 1024)));
    let id = host
        .with_transfers(|session| session.begin(5, HELLO_DIGEST))
        .expect("the platform gives out its session")
        .expect("the upload begins");
    host.with_transfers(|session| session.part(id, 0, "aGVsbG8=", 0x3610_a686))
        .expect("the platform gives out its session")
        .expect("the part is stored");
    let refused = admit(
        3,
        Some(json!({"transfer": FIRST_ID, "accept_broken_bindings": 1})),
        &host,
    )
    .expect_err("1 is not true or false");
    assert_refusal(
        &refused,
        "invalid params: accept_broken_bindings must be true or false",
        None,
    );
    let change =
        admit(4, Some(json!({"transfer": FIRST_ID})), &host).expect("the upload is still open");
    assert_eq!(change.program.bytes, b"hello".to_vec());
}
