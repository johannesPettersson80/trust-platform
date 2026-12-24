//! What `program.install` brings of its project beside the program (specification 34 §11.2, "A computer
//! takes the project's clients"). Each expected text and value is written out here, from the
//! specification and from the requests below, not taken from the code under test.

use alloc::format;
use alloc::string::ToString as _;
use alloc::vec;

use serde_json::json;

use super::*;
use crate::loading::program_install::contract_tests::{
    assert_refusal, install_of, store_host, upload,
};
use crate::loading::program_install::request;
use crate::loading::tests::transfer_of;
use crate::tests::program_store::program;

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
