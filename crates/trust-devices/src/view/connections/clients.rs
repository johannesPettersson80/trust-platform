//! A device that the program reads variables of (specification 25 §5.13): an OPC UA server, a
//! `TwinCAT` or S7 controller, or an EtherNet/IP device. Its panel says how the program gets there
//! and which variables it uses, each with its value while the program runs.

use serde_json::Value;
use trust_runtime::opcua::{classify_opcua_client_error_message, OpcUaClientErrorCode};

use super::fields::scalar;
use super::live::Live;
use super::{row, Evidence};
use crate::browse::{server, twincat};
use crate::texts::browse::{asked_for_security, port_title, ANOTHER_SECURITY};
use crate::texts::connections as texts;
use crate::topology::Endpoint;
use crate::view::types::{Row, Section, Tone};

/// The most variables that the panel lists; the choice of the variables shows them all.
const MOST_SHOWN: usize = 12;

/// Why an OPC UA server that answers is not connected, and what helps: one of the two does not know the
/// other's certificate, or the login or the security of the settings is not the server's.
pub(super) fn turned_away(endpoint: &Endpoint) -> Option<Evidence> {
    if endpoint.protocol.trim() != "opcua_client"
        || !endpoint.health.trim().eq_ignore_ascii_case("error")
    {
        return None;
    }
    let security = || {
        let params = endpoint.settings().and_then(Value::as_object);
        params.and_then(server::security)
    };
    // The choice of the variables shows either certificate, and saves truST's as a file.
    let (reason, check, fix): (_, _, &[_]) =
        match classify_opcua_client_error_message(&endpoint.detail) {
            OpcUaClientErrorCode::ClientCertRefused => (
                texts::TRUST_REFUSED,
                texts::LET_TRUST_IN.to_owned(),
                &["browse"],
            ),
            OpcUaClientErrorCode::CertUntrusted => (
                texts::SERVER_NOT_TRUSTED,
                texts::TRUST_THE_SERVER.to_owned(),
                &["browse"],
            ),
            OpcUaClientErrorCode::AuthRequired => (
                texts::LOGIN_NOT_TAKEN,
                texts::CHECK_THE_LOGIN.to_owned(),
                &["settings"],
            ),
            OpcUaClientErrorCode::UnsupportedSecurityProfile => (
                texts::SECURITY_NOT_OFFERED,
                security()
                    .map_or_else(|| ANOTHER_SECURITY.to_owned(), |it| asked_for_security(&it)),
                &["settings"],
            ),
            OpcUaClientErrorCode::EndpointUnreachable | OpcUaClientErrorCode::BrowseDenied => {
                return None;
            }
        };
    Some(Evidence {
        reason: reason.to_owned(),
        check: Some(check),
        fix,
    })
}

/// Whether `endpoint` is a device whose variables the project lists.
pub(super) fn reads_variables(endpoint: &Endpoint) -> bool {
    matches!(
        endpoint.protocol.trim(),
        "opcua_client" | "ads" | "s7" | "enip"
    )
}

/// Whether the project uses no variable of the device yet, so that nothing is read from it. Of a device that
/// its runtime refuses the report has the reason and no variables: there every reader asks for at least one
/// point, and any other reason is told as it is.
pub(super) fn none_chosen(endpoint: &Endpoint) -> bool {
    if !reads_variables(endpoint) {
        return false;
    }
    if let Some(reason) = &endpoint.refusal {
        return reason.contains("at least one") && reason.contains("point");
    }
    let chosen = |params: &Value| {
        params["points"]
            .as_array()
            .is_some_and(|points| !points.is_empty())
    };
    endpoint.settings().is_some_and(|params| !chosen(params))
}

/// Every variable that a device fills with its place on the device, for the search: the panel lists
/// only the first ones.
pub(crate) fn signals(params: Option<&Value>) -> impl Iterator<Item = (&str, Option<&str>)> {
    params
        .and_then(|params| params["points"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|point| {
            let source = ["node_id", "symbol", "address", "tag"]
                .into_iter()
                .find_map(|key| point[key].as_str());
            Some((point["var"].as_str()?, source))
        })
}

/// How the program gets there, and the variables that it uses.
pub(super) fn sections(endpoint: &Endpoint, live: &Live) -> Vec<Section> {
    let Some(params) = endpoint.settings() else {
        return Vec::new();
    };
    let way = match endpoint.protocol.trim() {
        "opcua_client" => vec![
            row(texts::ROW_SECURITY, security(params)),
            row(texts::ROW_LOGIN, login(params)),
        ],
        "ads" => controller(params),
        _ => plc(params),
    };
    let points: Vec<&Value> = params["points"].as_array().into_iter().flatten().collect();
    // A reason that all of them share is the device's own, which its panel gives already.
    let lost = live.device_lost();
    let mut variables: Vec<Row> = points
        .iter()
        .map(|point| variable(point, live, lost))
        .collect();
    // What needs attention stands first.
    variables.sort_by_key(|row| row.tone.is_none());
    variables.truncate(MOST_SHOWN);
    if points.len() > MOST_SHOWN {
        variables.push(row(
            texts::MORE,
            texts::variables(points.len() - MOST_SHOWN),
        ));
    }
    vec![
        Section {
            heading: None,
            rows: way,
        },
        Section {
            heading: Some(texts::ROW_VARIABLES.to_owned()),
            rows: variables,
        },
    ]
}

/// A variable with its value while the program runs, else its type, or why it has no value. None has
/// one while the device is `lost`.
fn variable(point: &Value, live: &Live, lost: bool) -> Row {
    let name = scalar(point.get("var"));
    let name = name.strip_prefix("global.").unwrap_or(&name);
    if lost {
        return row(name, texts::NO_VALUE);
    }
    if let Some(problem) = live.problem(name) {
        return Row {
            tone: Some(Tone::Warning),
            wide: true,
            ..row(name, problem)
        };
    }
    let value = live.value(name).map_or_else(
        || scalar(point.get("type")).to_ascii_uppercase(),
        str::to_owned,
    );
    row(name, value)
}

fn security(params: &Value) -> &'static str {
    match params["security_mode"].as_str() {
        Some("sign_and_encrypt") => texts::ENCRYPTED,
        Some("sign") => texts::SIGNED,
        _ => texts::NOT_ENCRYPTED,
    }
}

/// How the program signs in. A report never names the user, only that there is one.
fn login(params: &Value) -> &'static str {
    match params["auth"].as_str() {
        Some("username") => texts::WITH_LOGIN,
        _ => texts::NO_LOGIN,
    }
}

/// Where a Siemens or Rockwell PLC stands behind its address, and how often it is asked.
fn plc(params: &Value) -> Vec<Row> {
    let mut rows = Vec::new();
    if let Some(slot) = params["slot"].as_u64() {
        rows.push(row(texts::ROW_SLOT, slot.to_string()));
    } else if let (Some(local), Some(remote)) = (
        params["local_tsap"].as_u64(),
        params["remote_tsap"].as_u64(),
    ) {
        // As the tools of Siemens write them: two bytes, such as `10.02`.
        let tsap = |tsap: u64| format!("{:02X}.{:02X}", tsap >> 8 & 0xFF, tsap & 0xFF);
        rows.push(row(
            texts::ROW_TSAPS,
            format!("{}, {}", tsap(local), tsap(remote)),
        ));
    }
    if let Some(cycle) = params["cycle_ms"].as_u64() {
        rows.push(row(texts::ROW_READS_EVERY, format!("{cycle} ms")));
    }
    rows
}

fn controller(params: &Value) -> Vec<Row> {
    let Some(params) = params.as_object() else {
        return Vec::new();
    };
    let security = if twincat::text(params, &["transport"]) == Some("plain") {
        texts::NOT_ENCRYPTED
    } else {
        texts::ENCRYPTED
    };
    let mut rows = vec![row(texts::ROW_ADS_PORT, port_title(twincat::port(params)))];
    if let Some(net_id) = twincat::text(params, &["target_net_id"]) {
        rows.push(row(texts::ROW_AMS_NET_ID, net_id));
    }
    rows.push(row(texts::ROW_SECURITY, security));
    rows
}
