//! What an action does beyond the one device that it is made at, which the user is asked about first
//! (specification 25 §5.3, §5.4 and §5.14): the devices of a client are turned on together, an OPC UA server
//! of truST without a choice gives out every variable, and a device that exchanges every input or output of
//! the program gets new ones too.

use serde_json::Value;
use trust_runtime::io::params_toml;

use super::refusal::{is_allowed, question};
use crate::exchange;
use crate::request::ActRequest;
use crate::session::KnownRuntime;
use crate::texts::connections::{self as texts, protocol_name};
use crate::texts::{buttons, cards};
use crate::topology;
use crate::view::types::{ActReply, ItemId};

/// What the payload says once the user has allowed the one or the other.
const TURNS_ON_ALL: &str = "turns_on_all";
const PUBLISHES_ALL: &str = "publishes_all";
const GOES_TO_OTHERS: &str = "goes_to_others";

/// The question before an action on the devices `own` turns the client `protocol` of `runtime` on, with
/// which every other device of it is turned on. `None` when nothing else changes with it, and once the
/// user has said yes.
pub(crate) fn turns_on_others(
    request: &ActRequest,
    pane: &str,
    runtime: &KnownRuntime,
    protocol: &str,
    own: &[&ItemId],
) -> Option<ActReply> {
    if !topology::is_client(protocol) || is_allowed(request, TURNS_ON_ALL) {
        return None;
    }
    let of_client = || {
        let connections = runtime.connections.iter();
        connections.filter(|connection| connection.protocol == protocol)
    };
    if of_client().any(|connection| !connection.disabled) {
        return None;
    }
    if of_client().all(|connection| own.contains(&&connection.id)) {
        return None;
    }
    let all: Vec<&str> = of_client()
        .map(|connection| connection.name.as_str())
        .collect();
    let text = texts::turns_on_all(&protocol_name(protocol), &runtime.name, &all);
    Some(question(
        request,
        pane,
        TURNS_ON_ALL,
        buttons::TURN_ON_ALL,
        &text,
        None,
    ))
}

/// The question before the server `protocol` of truST is saved with nothing chosen, when that gives out
/// every variable of the program. `None` for any other choice, and once the user has said yes.
pub(crate) fn publishes_everything(
    request: &ActRequest,
    pane: &str,
    protocol: &str,
    chosen: usize,
) -> Option<ActReply> {
    // An ADS server without a choice gives out nothing.
    let asks = protocol == "opcua" && chosen == 0 && !is_allowed(request, PUBLISHES_ALL);
    asks.then(|| {
        question(
            request,
            pane,
            PUBLISHES_ALL,
            buttons::ALLOW_ALL_VARIABLES,
            texts::NOTHING_CHOSEN,
            None,
        )
    })
}

/// The question before the program of `runtime` gets new inputs or outputs (`gains`) while Modbus devices
/// exchange every one of them, because their files name no values: they get the new ones too. `own` is the
/// device that brings them. `None` without such a device, and once the user has said yes.
pub(crate) fn goes_to_others_too(
    request: &ActRequest,
    pane: &str,
    runtime: &KnownRuntime,
    own: Option<&str>,
    gains: [bool; 2],
) -> Option<ActReply> {
    if is_allowed(request, GOES_TO_OTHERS) {
        return None;
    }
    let others = runtime.connections.iter().filter(|connection| {
        connection.protocol == exchange::MODBUS
            && !connection.disabled
            && own != Some(connection.id.as_str())
    });
    let devices: Vec<(String, [bool; 2])> = others
        .filter_map(|connection| {
            let params = params_toml(&Value::Object(connection.params.clone()))?;
            let address = connection.params.get("address").and_then(Value::as_str);
            let name = cards::named_elsewhere(&connection.name, &connection.protocol, address);
            Some((name, exchange::exchanges_whole(&params)?))
        })
        .collect();
    let text = texts::goes_to_others_too(&devices, gains)?;
    Some(question(
        request,
        pane,
        GOES_TO_OTHERS,
        buttons::CONTINUE,
        &text,
        None,
    ))
}
