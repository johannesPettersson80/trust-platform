//! Running values (specification 14 §7.1.3). The selected controller determines which link may
//! read a visible source. The program and its scan state come from one `variables.read`.
//! A held frame has its own inline provider. No credentials leave the language server in an answer.

use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use text_size::{TextRange, TextSize};
use tower_lsp::lsp_types::{Range, Url};
use trust_ide::running_values::{running_targets, RunningTarget, Shown};
use trust_runtime::runtime_core::value::st_literal;
use trust_runtime::value as iec;

use super::live_io::window_link;
use super::run_targets::connect::failure_json;
use super::run_targets::decode;
use super::run_targets::request::{send, Outcome};
use crate::handlers::lsp_utils::{offset_to_position, position_to_offset};
use crate::state::ServerState;

/// How long one read waits for the runtime, as a read of Live Values waits.
const TIMEOUT: Duration = Duration::from_secs(2);
/// The most reads of one request: a read that the runtime refuses for a path that the running
/// program does not hold is read again without that path.
const MOST_READS: usize = 8;
/// The most paths that one `variables.read` takes (specification 11 §6.8.1).
const MOST_PATHS: usize = 256;
/// What a read that got no answer says.
const CONNECTION_LOST: &str = "The running values lost the connection to the runtime.";

/// The arguments of `runningValues`: the source's visible lines and the target as the runtime
/// settings name it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Args {
    uri: Url,
    range: Range,
    #[serde(default)]
    runtime_mode: Option<String>,
    #[serde(default)]
    endpoint: Option<String>,
    #[serde(default)]
    project_endpoint: Option<String>,
    controller: Option<Controller>,
}

/// The controller bar's selected target and its last observation (§25.6.1), plus the debug
/// session currently driving the editor. A launch never supplies its own token to this command.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Controller {
    owner: String,
    endpoint: Option<String>,
    process: Option<String>,
    auth_token: Option<String>,
    expected: Value,
    simulator_session_id: Option<String>,
    session: Option<Session>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Session {
    id: String,
    request: String,
    endpoint: Option<String>,
    control_endpoint: Option<String>,
}

/// Include the connection generation: a disconnect and a new connection to the same endpoint
/// while the read was outstanding must invalidate its answer.
#[derive(PartialEq, Eq)]
struct Link {
    endpoint: String,
    token: Option<String>,
    connection: Option<u64>,
}

fn link(state: &ServerState, args: &Args) -> Option<Link> {
    let endpoint = args
        .endpoint
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| args.project_endpoint.as_deref().map(str::trim));
    if let Some(target) = &args.controller {
        let expected = &target.expected;
        if expected["state"] != "running" || expected["held"] != false {
            return None;
        }
        let selected = target.endpoint.as_deref().map(str::trim);
        if target.owner == "simulator" {
            let session = target.session.as_ref()?;
            if target.process.as_deref() != Some("running")
                || session.id.is_empty()
                || target.simulator_session_id.as_ref() != Some(&session.id)
                || session.request != "launch"
            {
                return None;
            }
            let source = args.uri.to_file_path().ok()?;
            let control = state.simulator_controls().for_document(&source)?;
            if session.control_endpoint.as_ref() != Some(&control.endpoint)
                || selected.is_some_and(|name| name != control.endpoint)
                || endpoint.is_some_and(|name| !name.is_empty() && name != control.endpoint)
            {
                return None;
            }
            return Some(Link {
                endpoint: control.endpoint,
                token: Some(control.auth_token),
                connection: None,
            });
        }
        let name = selected.filter(|name| !name.is_empty())?;
        if endpoint != Some(name)
            || target.session.as_ref().is_some_and(|session| {
                session.request != "attach"
                    || session.endpoint.as_deref().map(str::trim) != Some(name)
            })
        {
            return None;
        }
        if target.owner == "managed" && target.process.as_deref() == Some("running") {
            let token = target.auth_token.as_deref()?.trim();
            return (!token.is_empty()).then(|| Link {
                endpoint: name.to_owned(),
                token: Some(token.to_owned()),
                connection: None,
            });
        }
        if target.owner != "session" || expected["connected"] != true {
            return None;
        }
    }
    // A window connection is the only link available to an older editor that supplied no
    // controller. A bare online endpoint is never sufficient.
    let kept = window_link(
        state,
        args.runtime_mode.as_deref(),
        args.endpoint.as_deref(),
        args.project_endpoint.as_deref(),
    )?;
    if args.controller.as_ref().is_some_and(|target| {
        target.expected["runtimeId"].as_str() != Some(kept.runtime_id.as_str())
    }) {
        return None;
    }
    Some(Link {
        endpoint: kept.endpoint,
        token: kept.auth_token,
        connection: Some(kept.id),
    })
}

/// `runningValues`: the running values of the variables that `range` of the source `uri` names.
pub(super) fn read(state: &ServerState, argument: Value) -> Result<Value, String> {
    let args: Args = decode(argument)?;
    let Some(selected) = link(state, &args) else {
        return Ok(json!({ "ok": true, "connected": false }));
    };
    let document = state
        .get_document(&args.uri)
        .ok_or_else(|| format!("{} is not open.", args.uri))?;
    let start = position_to_offset(&document.content, args.range.start);
    let end = position_to_offset(&document.content, args.range.end);
    let targets = match (start, end) {
        (Some(start), Some(end)) if start <= end => state.with_database(|db| {
            let range = TextRange::new(TextSize::from(start), TextSize::from(end));
            running_targets(db, document.file_id, range)
        }),
        _ => Vec::new(),
    };
    let result = read_values(&selected.endpoint, selected.token.as_deref(), &targets);
    if link(state, &args).as_ref() != Some(&selected) {
        return Ok(json!({ "ok": true, "connected": false }));
    }
    Ok(match result {
        Ok(shown) => {
            let values: Vec<Value> = shown
                .into_iter()
                .map(|(target, text)| {
                    let start = offset_to_position(&document.content, target.range.start().into());
                    let end = offset_to_position(&document.content, target.range.end().into());
                    json!({ "range": Range { start, end }, "text": text })
                })
                .collect();
            json!({ "ok": true, "connected": true, "values": values })
        }
        Err(failure) => json!({ "ok": true, "connected": true, "failure": failure }),
    })
}

/// Each of `targets` whose value the running program at `endpoint` holds, with the text that shows
/// it, read with `token`; or the failure of a read that got no answer or was refused for another
/// reason than a path that the running program does not hold.
fn read_values<'t>(
    endpoint: &str,
    token: Option<&str>,
    targets: &'t [RunningTarget],
) -> Result<Vec<(&'t RunningTarget, String)>, Value> {
    let mut paths: Vec<&str> = Vec::new();
    for target in targets {
        if paths.len() < MOST_PATHS
            && !paths
                .iter()
                .any(|path| path.eq_ignore_ascii_case(&target.path))
        {
            paths.push(&target.path);
        }
    }
    for _ in 0..MOST_READS {
        if paths.is_empty() {
            return Ok(Vec::new());
        }
        let params = json!({ "paths": paths });
        let error = match send(endpoint, token, "variables.read", Some(params), TIMEOUT) {
            Outcome::Result(answer) => {
                if answer["state"] != "running" || answer["quality"] != "good" {
                    return Ok(Vec::new());
                }
                return Ok(shown(targets, &paths, &answer));
            }
            Outcome::Transport(detail) => {
                return Err(failure_json(
                    "connection_lost",
                    CONNECTION_LOST,
                    Some(&detail),
                    None,
                ));
            }
            Outcome::Refused { error, .. } | Outcome::Malformed(error) => error,
        };
        let Some(path) = not_held(&error) else {
            return Err(refused(&error));
        };
        let before = paths.len();
        paths.retain(|held| !held.eq_ignore_ascii_case(path));
        if paths.len() == before {
            return Err(refused(&error));
        }
    }
    Ok(Vec::new())
}

/// The failure of a read that the runtime refused, with its words.
fn refused(error: &str) -> Value {
    let message = format!("Running values request failed: {}", error.trim());
    failure_json("request_failed", &message, Some(error), None)
}

/// The path that the refusal `error` names as one that the running program does not hold as an
/// elementary variable, in the stable words of specification 11 §6.8.1.
fn not_held(error: &str) -> Option<&str> {
    let error = error.trim();
    error
        .strip_prefix("unknown variable: ")
        .or_else(|| error.strip_prefix("not an elementary variable: "))
        .filter(|path| !path.is_empty())
}

/// The text of each target whose path `answer` reads, `paths` being the paths read in order.
fn shown<'t>(
    targets: &'t [RunningTarget],
    paths: &[&str],
    answer: &Value,
) -> Vec<(&'t RunningTarget, String)> {
    let values = answer["values"].as_array().map_or(&[][..], Vec::as_slice);
    targets
        .iter()
        .filter_map(|target| {
            let at = paths
                .iter()
                .position(|path| path.eq_ignore_ascii_case(&target.path))?;
            let literal = literal(target.shown, &values.get(at)?["value"])?;
            Some((target, format!(" = {literal}")))
        })
        .collect()
}

/// The IEC 61131-3 literal of `value`, the JSON form of a value of `variables.read`
/// (specification 11 §6.8.1), as `shown` shows it (specification 14 §7.1.3); none for a value whose
/// form does not fit, as when the running program declares the variable otherwise.
pub(super) fn literal(shown: Shown, value: &Value) -> Option<String> {
    let whole = || value.as_i64();
    let iec = match (shown, value) {
        (Shown::Bool, Value::Bool(value)) => iec::Value::Bool(*value),
        (Shown::Number, Value::Number(number)) => {
            return match (number.as_i64(), number.as_u64()) {
                (Some(signed), _) => Some(signed.to_string()),
                (None, Some(unsigned)) => Some(unsigned.to_string()),
                (None, None) => st_literal(&iec::Value::LReal(number.as_f64()?)),
            };
        }
        (Shown::Number, Value::String(text))
            if matches!(text.as_str(), "NaN" | "Infinity" | "-Infinity") =>
        {
            return Some(text.clone());
        }
        (Shown::Duration { long }, Value::Number(_)) => {
            let duration = iec::Duration::from_nanos(whole()?);
            if long {
                iec::Value::LTime(duration)
            } else {
                iec::Value::Time(duration)
            }
        }
        (Shown::Date { long: false }, Value::Number(_)) => {
            iec::Value::Date(iec::DateValue::new(whole()?))
        }
        (Shown::Date { long: true }, Value::Number(_)) => {
            iec::Value::LDate(iec::LDateValue::new(whole()?))
        }
        (Shown::TimeOfDay { long: false }, Value::Number(_)) => {
            iec::Value::Tod(iec::TimeOfDayValue::new(whole()?))
        }
        (Shown::TimeOfDay { long: true }, Value::Number(_)) => {
            iec::Value::LTod(iec::LTimeOfDayValue::new(whole()?))
        }
        (Shown::DateAndTime { long: false }, Value::Number(_)) => {
            iec::Value::Dt(iec::DateTimeValue::new(whole()?))
        }
        (Shown::DateAndTime { long: true }, Value::Number(_)) => {
            iec::Value::Ldt(iec::LDateTimeValue::new(whole()?))
        }
        (Shown::Text { wide: false }, Value::String(text)) => iec::Value::String(text.into()),
        (Shown::Text { wide: true }, Value::String(text)) => iec::Value::WString(text.clone()),
        (Shown::Enumerator, Value::String(name)) => return Some(name.clone()),
        _ => return None,
    };
    Some(st_literal(&iec).unwrap_or_else(|| iec::format_user_value(&iec)))
}

#[cfg(test)]
#[path = "running_values_tests.rs"]
mod tests;
