//! `browse.port` (specification 25 §5.4): reads a port of a `TwinCAT` controller that the pane does
//! not show yet. The port joins the pane as soon as it is being read.

use serde_json::Value;

use crate::actions;
use crate::request::{ActRequest, BrowseRequest};
use crate::session::Session;
use crate::texts::browse as texts;
use crate::view::types::{ActReply, Refresh};

/// The port that the user typed.
fn typed(text: &str) -> Option<u16> {
    text.trim().parse().ok().filter(|port| *port >= 1)
}

#[must_use]
pub(crate) fn read(session: &Session, request: &ActRequest) -> ActReply {
    let pane = actions::pane(request);
    let text = request
        .values
        .get("port")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let Some(port) = typed(text) else {
        return actions::field_error(&pane, "port", texts::ADS_PORT_RANGE);
    };
    let body = request
        .op
        .payload
        .get("request")
        .cloned()
        .unwrap_or_default();
    let mut opened: BrowseRequest = match serde_json::from_value(body) {
        Ok(opened) => opened,
        Err(error) => return actions::error(&pane, &texts::did_not_decode(&error)),
    };
    opened.port = Some(port);
    // The pane's own request carries no host facts: the action's facts reach the runtime.
    opened.host = request.host.clone();
    match super::read(session, &opened) {
        Ok(_) => actions::reply(true, None, Vec::new(), false, Refresh::None),
        Err(unresolved) => actions::error(&pane, &unresolved.error.detail),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_is_a_whole_number_that_exists() {
        // Specification 25 §5.4. A `0` or a `70000` that went on to the controller would come back
        // as a device that does not answer, which sends the user looking for a cable.
        assert_eq!(typed(" 852 "), Some(852));
        assert_eq!(typed("1"), Some(1));
        assert_eq!(typed("65535"), Some(65_535));
        for wrong in ["", "0", "65536", "-1", "85.1", "PLC"] {
            assert_eq!(typed(wrong), None, "{wrong:?}");
        }
    }
}
