//! What a form says when its values are refused (specification 25 §5.14): a sentence about each field by
//! its name or, where only the user's word is missing, that question with the button that goes on.

use serde_json::{Map, Value};

use super::{notice_line, reply};
use crate::panes::forms::{coerce_change, CatalogProtocol};
use crate::request::ActRequest;
use crate::texts::forms as texts;
use crate::view::types::{ActReply, Action, Emphasis, FieldError, Notice, Op, Refresh, Tone};
use crate::words;

/// The setting by which the user allows an MQTT broker on another computer without encryption
/// (specification 11 §6.5).
const UNENCRYPTED: &str = "allow_insecure_remote";
/// The same in the payload of the button that says yes to it.
const ALLOWED: &str = "unencrypted";

/// What the form's fields save, with what the user has just allowed in the question about it.
///
/// # Errors
/// The fields whose values do not fit.
pub(super) fn submitted(
    schema: &CatalogProtocol,
    request: &ActRequest,
) -> Result<Map<String, Value>, Vec<FieldError>> {
    let none = Map::new();
    let stored = request.op.payload["expected_params"].as_object();
    let mut params = coerce_change(schema, &request.values, stored.unwrap_or(&none))?;
    if is_allowed(request, ALLOWED) && schema.field(UNENCRYPTED).is_some() {
        params.insert(UNENCRYPTED.to_owned(), Value::Bool(true));
    }
    Ok(params)
}

/// The reply when the runtime's own rules refused the fields: nothing was applied.
pub(super) fn by_the_runtime(
    request: &ActRequest,
    pane: &str,
    schema: Option<&CatalogProtocol>,
    errors: Vec<FieldError>,
) -> ActReply {
    let (asked, wrong): (Vec<_>, Vec<_>) = errors
        .into_iter()
        .partition(|error| error.field == UNENCRYPTED && !request.values.is_empty());
    // What is wrong is corrected first.
    if wrong.is_empty()
        && !asked.is_empty()
        && let Some(question) = without_encryption(request, pane, texts::WHO_CAN_READ_IT)
    {
        return question;
    }
    let label = |field: &str| schema?.label(field);
    of_fields(
        pane,
        wrong
            .into_iter()
            .map(|error| FieldError {
                message: match label(&error.field) {
                    Some(label) => words::reason_at(&error.message, &dotted(&error.field), label),
                    None => words::reason(&error.message),
                },
                field: error.field,
            })
            .collect(),
    )
}

/// The path `points[0].address` with dots, as the settings call it.
fn dotted(path: &str) -> String {
    path.replace('[', ".").replace(']', "")
}

/// A reply whose fields were refused, shown beside those fields, with nothing applied.
pub(super) fn of_fields(pane: &str, errors: Vec<FieldError>) -> ActReply {
    let text = errors
        .first()
        .map_or_else(String::new, |error| error.message.clone());
    let mut notice = super::notice(Tone::Error, pane, text);
    notice.field_errors = errors;
    reply(false, Some(notice), Vec::new(), false, Refresh::None)
}

/// A device is on another computer and nothing is encrypted: `detail` says what that means, the user
/// decides, and one button goes on with the same request. `None` once the user has said yes.
pub(crate) fn without_encryption(
    request: &ActRequest,
    pane: &str,
    detail: &str,
) -> Option<ActReply> {
    (!is_allowed(request, ALLOWED)).then(|| {
        question(
            request,
            pane,
            ALLOWED,
            texts::CONTINUE_WITHOUT_ENCRYPTION,
            texts::NOT_ENCRYPTED,
            Some(detail.to_owned()),
        )
    })
}

/// Whether the user has said yes to the question `what`.
pub(super) fn is_allowed(request: &ActRequest, what: &str) -> bool {
    request.op.payload.get(what) == Some(&Value::Bool(true))
}

/// The question `text`, which only the user can answer: its one button, `label`, goes on with the same
/// request, which then says that `what` is allowed. Nothing was applied.
pub(super) fn question(
    request: &ActRequest,
    pane: &str,
    what: &str,
    label: &str,
    text: &str,
    detail: Option<String>,
) -> ActReply {
    let mut payload = request.op.payload.clone();
    payload[what] = Value::Bool(true);
    let question = Notice {
        actions: vec![Action {
            id: what.to_owned(),
            label: label.to_owned(),
            enabled: true,
            reason: None,
            emphasis: Emphasis::Primary,
            confirm: None,
            op: Op::Rust {
                action: request.op.action.clone(),
                payload,
            },
        }],
        ..notice_line(Tone::Warning, pane, text, detail)
    };
    reply(false, Some(question), Vec::new(), false, Refresh::None)
}
