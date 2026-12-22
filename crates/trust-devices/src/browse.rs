//! The choice of what the program uses of a device (specification 25 §5.4 and §11.2): the variables
//! of an OPC UA server or a `TwinCAT` controller, the channels of an `EtherCAT` bus, and the
//! program's own variables that a server publishes.
//!
//! - [`run`]: finds the device that a request names and reads it, from where the program reaches it.
//! - [`cache`]: what the devices answered, so that the pane opens at once.
//! - [`used`]: what the project uses already, which starts ticked.
//! - [`save`]: what the user ticked and unticked becomes one change of the project.
//! - [`server`] and [`route`]: a server by its address, its login, and the route to a controller.
//!
//! The pane itself is [`panes::browse`](crate::panes::browse).

mod cache;
pub(crate) mod port;
pub(crate) mod route;
mod run;
mod save;
pub(crate) mod server;
pub(crate) mod twincat;
pub(crate) mod used;

pub(crate) use cache::{Answer, BrowseCache};
pub(crate) use run::{Below, Browsed, BrowsedError, BrowsedNode, Resolved};
pub(crate) use save::{data_type, save};

use std::collections::BTreeSet;

use crate::panes::browse;
use crate::request::BrowseRequest;
use crate::session::Session;
use crate::view::types::{BrowseKind, BrowseView};

/// The pane that `request` names: at once with what the device has answered so far, while the rest
/// is read in the background. A request with a new number reads the device again.
#[must_use]
pub fn open(session: &Session, request: &BrowseRequest) -> BrowseView {
    let resolved = match read(session, request) {
        Ok(resolved) => resolved,
        Err(unresolved) => return browse::failure(request, unresolved.kind, *unresolved.error),
    };
    if resolved.kind == BrowseKind::AdsTags {
        // The other ports of the controller that are known: the ones of the project, the ones that
        // answered the search and the ones that the user typed.
        let known: BTreeSet<u16> = resolved
            .connections
            .iter()
            .map(|connection| twincat::port(&connection.params))
            .chain(twincat::responding_ports(&resolved.params))
            .chain(session.browse().ports(&resolved))
            .filter(|port| *port != resolved.port)
            .collect();
        for port in known {
            let mut other = request.clone();
            other.port = Some(port);
            // The first port was resolved, so another one is too.
            let _ = read(session, &other);
        }
    }
    browse::view(&browse::Browse {
        resolved: &resolved,
        request,
        answers: &session.browse().answers(&resolved),
    })
}

/// Starts to read what `request` names, and the groups that the user opened in it, unless that was
/// read for this number already.
fn read(session: &Session, request: &BrowseRequest) -> Result<Resolved, run::Unresolved> {
    let (resolved, work) = run::resolve(session, request)?;
    let cache = session.browse();
    for node in &request.open {
        let below = work.below(node);
        cache.open_group(&resolved, node, request.seq, move || run::execute(&below));
    }
    cache.open(&resolved, request.seq, move || run::execute(&work));
    Ok(resolved)
}

#[cfg(test)]
mod tests;
