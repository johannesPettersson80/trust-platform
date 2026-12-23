//! The `program.install` rules (specification 34 §11.2; decisions Q11 and G13). Each expected text and
//! value is written out here, from the specification and from the requests below, not taken from the
//! code under test.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use core::cell::RefCell;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde_json::json;
use trust_runtime_core::crc32;
use trust_runtime_core::deployment::{sha256, DeploymentRecord, IoDriver};
use trust_runtime_core::scheduler::ResourceState;

use super::*;
use crate::access::AccessRole;
use crate::dispatch::dispatch_value;
use crate::loading::project_clients::SocketLists;
use crate::loading::reload;
use crate::loading::tests::{program, record_of, transfer_of};
use crate::ports::{BrokenBinding, RecordsPort};
use crate::tests::fake_host::FakeHost;
use crate::transfer::{TransferSession, PART_BYTES};

const HUNG: &str = "resource scan thread did not return; the runtime process must be restarted";

/// Asserts a refusal with its text and its stable code, which is `None` when it has none.
fn assert_refusal(response: &ControlResponse, error: &str, code: Option<&str>) {
    assert!(!response.ok, "a refusal is not ok: {response:?}");
    assert_eq!(response.error.as_deref(), Some(error));
    assert_eq!(response.error_code.as_deref(), code);
}

/// A stopped platform with a program store that commits what the checks admit. Its commit gives the
/// program sequence 3, the SHA-256 of 32 bytes of `0x11` and the fixture's 6,412 bytes.
fn store_host() -> FakeHost {
    let mut host = FakeHost::running();
    host.state.set(ResourceState::Stopped);
    host.has_program_store = true;
    host.transfers = Some(RefCell::new(TransferSession::new(7, 65_536, 65_536)));
    host.commit_identity = Some(ProgramIdentity {
        sequence: 3,
        program_sha256: [0x11; 32],
        bytes: 6412,
    });
    host
}

/// Uploads `container` as one complete transfer of `host` in parts of at most a part's length, and
/// returns its id as the request names it.
fn upload(host: &FakeHost, container: &[u8]) -> String {
    let id = host
        .with_transfers(|session| session.begin(container.len() as u64, sha256(container)))
        .expect("the platform gives out its session")
        .expect("the upload begins");
    for (index, part) in container.chunks(PART_BYTES).enumerate() {
        let offset = (index * PART_BYTES) as u64;
        let crc = crc32::checksum(part);
        host.with_transfers(|session| session.part(id, offset, &STANDARD.encode(part), crc))
            .expect("the platform gives out its session")
            .expect("the part is stored");
    }
    id.to_string()
}

/// `program.install {transfer}` through the shared rule, for the upload `transfer`.
fn install_of(host: &FakeHost, id: u64, transfer: &str) -> ControlResponse {
    request(id, Some(&json!({ "transfer": transfer })), host)
}

/// The binding that the HMI check of these tests reports as broken: a page bound to a variable that
/// the new program does not declare (specification 39 §16.4 item 6).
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

#[test]
fn program_install_requires_admin() {
    // Specification 11 §6.8.1 and 34 §11.2: `program.install` is an Admin operation. An Operator's
    // request is refused by the role check before anything else, and nothing is stored. Wrong
    // behaviour: an Operator's install reaches the store.
    let mut host = store_host();
    host.control_token = Some("secret");
    host.requires_auth = true;
    host.pairing = Some(("paired", AccessRole::Operator));
    let id = upload(&host, &transfer_of(program()));
    let refused = dispatch_value(
        json!({"id": 1, "type": "program.install", "auth": "paired", "params": {"transfer": id}}),
        &host,
        None,
    );
    assert_refusal(
        &refused,
        "forbidden: requires role admin",
        Some("insufficient_role"),
    );
    assert!(
        host.commits.borrow().is_empty(),
        "an Operator's install stores nothing"
    );
}

#[test]
fn program_install_while_running_replies_resource_not_running() {
    // Specification 34 §11.2 (decision Q11): a program is installed only while the resource is Stopped.
    // A running resource refuses it with `resource_not_running` and its state, and nothing is stored.
    // Wrong behaviour: the container is committed while the program runs.
    let host = store_host();
    host.state.set(ResourceState::Running);
    let id = upload(&host, &transfer_of(program()));
    let refused = install_of(&host, 1, &id);
    assert_refusal(
        &refused,
        "resource is running and its scheduler does not accept commands",
        Some("resource_not_running"),
    );
    assert!(
        host.commits.borrow().is_empty(),
        "a running resource stores nothing"
    );
}

#[test]
fn a_refused_state_leaves_the_transfer_open() {
    // Specification 34 §11.2: the transfer is taken only once the state and store checks have passed,
    // so a refusal for the state leaves the complete upload open, and it installs once the resource is
    // Stopped. Wrong behaviour: a refused install uses up its upload, and the client must upload again.
    let host = store_host();
    host.state.set(ResourceState::Running);
    let id = upload(&host, &transfer_of(program()));
    let refused = install_of(&host, 1, &id);
    assert!(!refused.ok, "a running resource refuses the install");
    host.state.set(ResourceState::Stopped);
    let installed = install_of(&host, 2, &id);
    assert!(
        installed.ok,
        "the complete upload installs once stopped: {installed:?}"
    );
}

#[test]
fn a_platform_without_a_program_store_answers_unsupported_request_and_takes_nothing() {
    // Specification 34 §11.2: a platform without a program store answers `unsupported request` once its
    // state check has passed, and takes nothing: the complete upload is still there afterwards. Wrong
    // behaviour: the upload is taken and lost, or the request is answered as if it were stored.
    let mut host = store_host();
    host.has_program_store = false;
    let id = upload(&host, &transfer_of(program()));
    let refused = install_of(&host, 1, &id);
    assert_refusal(&refused, "unsupported request", None);
    assert!(host.commits.borrow().is_empty(), "nothing is stored");
    host.has_program_store = true;
    let installed = install_of(&host, 2, &id);
    assert!(
        installed.ok,
        "the upload was not taken by the refusal: {installed:?}"
    );
}

#[test]
fn an_install_that_cannot_restore_its_retained_values_is_refused_before_any_write() {
    // Specification 11 §6.7.1 and 34 §11.2 (decision G13): the retained-value check runs before the
    // commit, and its refusal is the reply, with nothing written. The text is the warm start's own
    // error: the subrange refusal of spec 11 §6.7.1 for the retained INT(0..10) value 100. Wrong
    // behaviour: the commit runs before the check, or the refusal is dropped and the install commits.
    let mut host = store_host();
    host.retained_refusal =
        Some("invalid retained value for 'r': value 100 outside declared subrange 0..10");
    let id = upload(&host, &transfer_of(program()));
    let refused = install_of(&host, 1, &id);
    assert_refusal(
        &refused,
        "the retained values cannot be restored: retain migration error 'invalid retained value for 'r': value 100 outside declared subrange 0..10'",
        None,
    );
    assert!(
        host.commits.borrow().is_empty(),
        "a refused check writes nothing"
    );
}

#[test]
fn a_hosted_install_names_the_missing_component_of_the_configuration_it_takes() {
    // Specification 11 §6.7.1 requires the component data before a store can turn the error into text.
    let mut host = store_host();
    host.device_descriptor.components = &[trust_runtime_core::components::Component::Engine];
    let image = program();
    let mut record = record_of(image);
    record.configuration.resource_name = "Line".into();
    record.configuration.cycle_interval_nanos = 10_000_000;
    record.configuration.io_drivers.push(IoDriver {
        name: "pwm".into(),
        enabled: true,
        inputs: Vec::new(),
        outputs: Vec::new(),
        params: Some("{}".into()),
    });
    let upload_record = |record: &DeploymentRecord| {
        let bytes = record.encode().expect("the record");
        let container = crate::installation::encode_image(0, image, &bytes).expect("the container");
        upload(&host, &container)
    };
    let refused = install_of(&host, 1, &upload_record(&record));
    assert_refusal(
        &refused,
        "deployment refused: the program needs pwm, which the device does not implement",
        Some("component_missing"),
    );
    assert_eq!(
        refused.result,
        Some(json!({"component": "pwm", "version": 1, "implemented": null}))
    );
    assert!(host.commits.borrow().is_empty());

    // A record without a resource leaves the computer's own configuration in place.
    record.configuration.resource_name = "".into();
    let installed = install_of(&host, 2, &upload_record(&record));
    assert!(installed.ok, "{installed:?}");
}

#[test]
fn program_install_commits_the_checked_container_and_replies_its_identity() {
    // Specification 34 §11.2: an install that passes its checks commits the complete container and
    // replies `installed` with the identity the store gives the program. Wrong behaviour: a container
    // other than the uploaded one is committed, or the reply drops the sequence or writes the SHA-256
    // in another form.
    let host = store_host();
    let container = transfer_of(program());
    let id = upload(&host, &container);
    let installed = install_of(&host, 1, &id);
    assert!(installed.ok, "a checked install commits: {installed:?}");
    assert_eq!(
        installed.result,
        Some(json!({
            "status": "installed",
            "sequence": 3,
            "program_sha256": "11".repeat(32),
            "bytes": 6412,
        }))
    );
    assert_eq!(*host.commits.borrow(), vec![container]);
}

/// The request of an install that brings two clients and what the program may reach.
fn with_clients(transfer: &str) -> Value {
    json!({
        "transfer": transfer,
        "clients": { "opcua_client": "# Press line\n", "s7": "# Oven\n" },
        "sockets": { "connect": ["10.0.0.5:102"], "listen": [2000, "192.168.10.5:2222"] },
    })
}

#[test]
fn an_install_brings_the_projects_clients_and_the_reply_lists_those_that_were_taken() {
    // Specification 34 §11.2, "A computer takes the project's clients": the commit gets the text of
    // each client's file and both lists as the request writes them, and the reply lists the clients
    // that the runtime took. Wrong behaviour: the program is stored and the clients are dropped
    // without a word, or a port of `listen` arrives as a text, which `runtime.toml` then refuses.
    let mut host = store_host();
    host.takes_clients = true;
    let id = upload(&host, &transfer_of(program()));
    let installed = request(1, Some(&with_clients(&id)), &host);
    let result = installed.result.as_ref().expect("the install's result");
    assert_eq!(result["status"], "installed", "{installed:?}");
    assert_eq!(result["clients"], json!(["s7", "opcua_client"]));
    let brought = ProjectClients {
        files: Some(vec![
            (ProjectClient::S7, "# Oven\n".to_string()),
            (ProjectClient::OpcUaClient, "# Press line\n".to_string()),
        ]),
        sockets: Some(SocketLists {
            connect: vec![json!("10.0.0.5:102")],
            listen: vec![json!(2000), json!("192.168.10.5:2222")],
        }),
    };
    assert_eq!(*host.committed_projects.borrow(), vec![brought]);
}

#[test]
fn a_platform_without_such_clients_answers_with_an_empty_list() {
    // Specification 34 §11.2: "A chip has none of these clients … one that sends them gets an empty
    // list", so that the tool can tell the user what the program runs without. A project without a
    // client sends the member with nothing in it, and a request without it is answered as before.
    // Wrong behaviour: the reply repeats the request's clients, or leaves the list out, which means
    // an older runtime that dropped them.
    let host = store_host();
    let container = transfer_of(program());
    let id = upload(&host, &container);
    let installed = request(1, Some(&with_clients(&id)), &host);
    assert_eq!(installed.result.expect("a result")["clients"], json!([]));

    let id = upload(&host, &container);
    let none = json!({ "transfer": id, "clients": {} });
    let installed = request(2, Some(&none), &host);
    assert_eq!(installed.result.expect("a result")["clients"], json!([]));

    let id = upload(&host, &container);
    let installed = install_of(&host, 3, &id);
    assert_eq!(installed.result.expect("a result").get("clients"), None);
    let untouched = ProjectClients::default();
    assert_eq!(host.committed_projects.borrow()[2], untouched);
}

#[test]
fn clients_or_lists_that_are_not_as_specified_refuse_the_install_and_take_nothing() {
    // Specification 34 §11.2: the parameters are read first, so a request that cannot be read
    // leaves the upload open and changes nothing. Wrong behaviour: a client under another name is
    // dropped without a word, and the user believes that it was installed.
    let host = store_host();
    let id = upload(&host, &transfer_of(program()));
    for (member, value, refusal) in [
        ("clients", json!([]), "clients must be an object"),
        (
            "clients",
            json!({ "modbus": "" }),
            "clients.modbus is not s7, enip, ads or opcua_client",
        ),
        (
            "clients",
            json!({ "s7": { "connections": [] } }),
            "clients.s7 must be a string",
        ),
        (
            "sockets",
            json!("10.0.0.5:102"),
            "sockets must be an object",
        ),
        (
            "sockets",
            json!({ "connect": "10.0.0.5:102" }),
            "sockets.connect must be a list",
        ),
        (
            "sockets",
            json!({ "allow": [] }),
            "sockets.allow is not connect or listen",
        ),
    ] {
        let mut params = json!({ "transfer": id });
        params[member] = value;
        let refused = request(1, Some(&params), &host);
        assert_refusal(&refused, &format!("invalid params: {refusal}"), None);
    }
    assert!(host.commits.borrow().is_empty(), "nothing is stored");
    assert!(install_of(&host, 2, &id).ok, "the upload is still open");
}

#[test]
fn a_tool_writes_the_members_that_the_runtime_reads() {
    // Specification 34 §11.2: the tool and the runtime share the members. Wrong behaviour: the tool
    // sends the S7 client under a name that no runtime takes.
    let sent = ProjectClients::of_request(1, &with_clients("0000000700000001")).expect("members");
    let mut params = json!({ "transfer": "0000000700000001" });
    sent.write_to(params.as_object_mut().expect("an object"));
    assert_eq!(params, with_clients("0000000700000001"));
}

#[test]
fn program_install_names_its_params_and_a_hung_resource_refusal() {
    // Specification 34 PORT-05 and 11 §6.8.1: an install without params, or without `transfer`, is
    // refused with the params' text, and a hung resource is refused as `bytecode.reload` refuses it.
    // Wrong behaviour: the request reaches the store with no transfer, or a hung scan is asked to stop.
    let host = store_host();
    let missing = request(1, None, &host);
    assert_refusal(&missing, "missing params", None);
    let no_transfer = request(2, Some(&json!({})), &host);
    assert_refusal(
        &no_transfer,
        "invalid params: missing field `transfer`",
        None,
    );

    let mut hung = store_host();
    hung.hung = true;
    let refused = install_of(&hung, 3, "0000000700000001");
    assert_refusal(&refused, HUNG, Some("resource_not_running"));
}

#[test]
fn bytecode_reload_while_running_is_still_allowed() {
    // Specification 34 §11.2 and 11 §6.7.1: online change stays allowed while the resource runs, and the
    // Stopped rule of `program.install` does not reach it. The request is admitted and its bytes are
    // queued. Wrong behaviour: a running program refuses its online change.
    let running = FakeHost::running();
    let change = reload::admit(1, Some(json!({"bytes": "eA=="})), &running)
        .expect("a running resource takes an online change");
    assert_eq!(change.program.bytes, b"x".to_vec());
    assert_eq!(change.program.prehash, None);
}

#[test]
fn an_install_that_would_break_hmi_bindings_is_refused_with_them_and_writes_nothing() {
    // Specification 39 §16.4 item 6 and 34 §11.2: the bindings of the HMI that the runtime serves are
    // checked against the program image that the container holds, and a program that breaks one is
    // refused with `hmi_bindings_broken`. The error names each binding by file, line and message, the
    // result lists them as `POST /api/deploy` does, and nothing is written. Wrong behaviour: the
    // program is committed and the HMI shows the binding as "not in running program" only afterwards,
    // the refusal does not say which binding breaks, or the check reads something other than the
    // program image.
    let mut host = store_host();
    host.hmi_bindings = Ok(vec![broken_level()]);
    let id = upload(&host, &transfer_of(program()));
    let refused = install_of(&host, 1, &id);
    assert_refusal(
        &refused,
        "the program would break bindings of the active HMI: hmi/pages/overview.toml:11: \"Main.Level\" is not a variable of the program; deploy it with an updated HMI bundle, or accept the broken bindings",
        Some("hmi_bindings_broken"),
    );
    assert_eq!(
        refused.result,
        Some(json!({ "broken": broken_level_listed() }))
    );
    assert!(
        host.commits.borrow().is_empty(),
        "a refused install writes nothing"
    );
    assert_eq!(
        *host.binding_checks.borrow(),
        vec![program().to_vec()],
        "the check reads the program image that the container holds"
    );
}

#[test]
fn an_install_that_accepts_broken_bindings_installs_and_lists_them() {
    // Specification 39 §16.4 item 6 and 34 §11.2: `accept_broken_bindings: false` is no acceptance,
    // and with `true` the program is installed and the reply lists the bindings it breaks beside the
    // program's identity. Wrong behaviour: `false` installs, `true` is ignored and the install is
    // refused, or the reply hides what broke.
    let mut host = store_host();
    host.hmi_bindings = Ok(vec![broken_level()]);
    let container = transfer_of(program());
    let id = upload(&host, &container);
    let refused = request(
        1,
        Some(&json!({ "transfer": id, "accept_broken_bindings": false })),
        &host,
    );
    assert_eq!(
        refused.error_code.as_deref(),
        Some("hmi_bindings_broken"),
        "{refused:?}"
    );
    let id = upload(&host, &container);
    let installed = request(
        2,
        Some(&json!({ "transfer": id, "accept_broken_bindings": true })),
        &host,
    );
    assert!(installed.ok, "an accepted install commits: {installed:?}");
    assert_eq!(
        installed.result,
        Some(json!({
            "status": "installed",
            "sequence": 3,
            "program_sha256": "11".repeat(32),
            "bytes": 6412,
            "broken": broken_level_listed(),
        }))
    );
    assert_eq!(*host.commits.borrow(), vec![container]);
}

#[test]
fn the_hmi_bindings_are_judged_after_every_other_check() {
    // Specification 34 §11.2: the binding check is the last check, so a program that is refused for
    // another reason is refused for that reason, even when it also breaks a binding: here its retained
    // values, and its memory, which a device with 1 byte for programs cannot hold. The retained values
    // come after the image's own checks (44 §10.2, step 7), so the second program, which breaks all
    // three, is refused for its memory. A binding check that cannot run refuses the install with its
    // reason. Wrong behaviour: the binding refusal is the reply, so the client accepts the broken
    // bindings only to meet the real refusal on its next try; a program that this device cannot run at
    // all is refused for a retained value; or a check that cannot run lets the program in unchecked.
    let mut retained = store_host();
    retained.retained_refusal =
        Some("invalid retained value for 'r': value 100 outside declared subrange 0..10");
    retained.hmi_bindings = Ok(vec![broken_level()]);
    let id = upload(&retained, &transfer_of(program()));
    let refused = install_of(&retained, 1, &id);
    assert_refusal(
        &refused,
        "the retained values cannot be restored: retain migration error 'invalid retained value for 'r': value 100 outside declared subrange 0..10'",
        None,
    );

    let mut small = store_host();
    small.device_descriptor.program_memory_bytes = Some(1);
    small.retained_refusal = retained.retained_refusal;
    small.hmi_bindings = Ok(vec![broken_level()]);
    let id = upload(&small, &transfer_of(program()));
    let refused = install_of(&small, 2, &id);
    assert!(!refused.ok, "a program the device cannot hold is refused");
    assert_eq!(refused.error_code, None, "{refused:?}");
    assert!(
        refused
            .error
            .as_deref()
            .is_some_and(|error| error.contains("insufficient memory: the program needs")),
        "{refused:?}"
    );
    assert!(small.commits.borrow().is_empty(), "nothing is written");

    let mut failing = store_host();
    failing.hmi_bindings = Err("the active HMI bundle cannot be read");
    let id = upload(&failing, &transfer_of(program()));
    let refused = install_of(&failing, 3, &id);
    assert_refusal(
        &refused,
        "the HMI binding check could not run: the active HMI bundle cannot be read",
        None,
    );
    assert!(failing.commits.borrow().is_empty(), "nothing is written");
}

#[test]
fn an_accept_broken_bindings_that_is_not_true_or_false_is_refused_and_leaves_the_transfer_open() {
    // Specification 34 §11.2: the params are checked before the transfer is taken, so a request whose
    // `accept_broken_bindings` is not true or false is refused with the params' text and its upload
    // stays open. Wrong behaviour: `"yes"` is read as acceptance, or as none, and the install goes on.
    let host = store_host();
    let id = upload(&host, &transfer_of(program()));
    let refused = request(
        1,
        Some(&json!({ "transfer": id, "accept_broken_bindings": "yes" })),
        &host,
    );
    assert_refusal(
        &refused,
        "invalid params: accept_broken_bindings must be true or false",
        None,
    );
    let installed = install_of(&host, 2, &id);
    assert!(installed.ok, "the upload is still open: {installed:?}");
}

/// `program.install {transfer, accept_broken_bindings}` of `container` through the request
/// pipeline, which writes the request's audit record.
fn dispatched_install(host: &FakeHost, id: u64, container: &[u8], accept: bool) -> ControlResponse {
    let transfer = upload(host, container);
    dispatch_value(
        json!({ "id": id, "type": "program.install", "params": { "transfer": transfer, "accept_broken_bindings": accept } }),
        host,
        None,
    )
}

#[test]
fn the_record_of_an_install_lists_the_broken_bindings_that_it_accepted() {
    // Specification 11, "Runtime control audit and debug projection", and 39 §16.4 item 6: the audit
    // record of an install that accepted bindings of the HMI as broken lists them, each with file,
    // line and message, as its reply does. A refused install names them in its error, and an install
    // that breaks none lists none. Wrong behaviour: the bindings that an install accepted leave no
    // durable record (checklist G409), or a record lists bindings that its install did not accept.
    let mut host = store_host();
    host.hmi_bindings = Ok(vec![broken_level()]);
    let container = transfer_of(program());
    assert!(!dispatched_install(&host, 1, &container, false).ok);
    assert!(dispatched_install(&host, 2, &container, true).ok);
    host.hmi_bindings = Ok(vec![]);
    assert!(dispatched_install(&host, 3, &container, false).ok);
    let records: Vec<_> = host
        .audits()
        .into_iter()
        .filter(|record| record.request_type == "program.install")
        .map(|record| (record.request_id, record.ok, record.error, record.details))
        .collect();
    let refusal = "the program would break bindings of the active HMI: hmi/pages/overview.toml:11: \"Main.Level\" is not a variable of the program; deploy it with an updated HMI bundle, or accept the broken bindings";
    assert_eq!(
        records,
        vec![
            (1, false, Some(refusal.to_string()), None),
            (
                2,
                true,
                None,
                Some(json!({ "accepted_broken_bindings": broken_level_listed() }))
            ),
            (3, true, None, None),
        ]
    );
}
