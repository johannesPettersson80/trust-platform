//! What the fleet topology reports of an S7 or EtherNet/IP client (specification 11 §6.8.1a): its
//! link, the settings that the runtime uses of the connection, and its variables with their values.

use serde_json::Value as Json;

use super::link_subsystem::LinkReading;
use crate::connectors::report::{reported_points, PointReport};

/// One link of a client: a connection of `s7.toml` or `enip.toml`, or a message block.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ClientLink {
    /// Where it goes; `None` for a message block before its first message.
    pub(crate) address: Option<String>,
    /// The state of the link, with its latest error.
    pub(crate) reading: LinkReading,
    /// The cause of the latest error, by its name, and what to check then, as the tables of
    /// specifications 50 §7 and 51 §7 give them.
    pub(crate) cause: Option<(&'static str, &'static str)>,
    /// The connection's settings with the defaults filled in; `None` for a message block, which
    /// the program sets itself.
    pub(crate) settings: Option<Json>,
    /// The connection's variables. The value of one whose problem is none is the program's.
    pub(crate) points: Vec<PointReport>,
}

/// The points of a connection that its report carries, from the variable of each, whether its value
/// is current, and why the device refused it. `value` reads a variable of the program.
pub(super) fn points(
    points: Vec<(String, bool, Option<String>)>,
    value: &dyn Fn(&str) -> Option<String>,
) -> Vec<PointReport> {
    reported_points(points, |(_, _, problem)| problem.is_some())
        .into_iter()
        .map(|(name, current, problem)| PointReport {
            value: if current { value(&name) } else { None },
            name,
            problem,
        })
        .collect()
}

impl ClientLink {
    /// The link of a message block.
    pub(crate) fn of_block(
        address: Option<String>,
        reading: LinkReading,
        cause: Option<(&'static str, &'static str)>,
    ) -> Self {
        Self {
            address,
            reading,
            cause,
            settings: None,
            points: Vec::new(),
        }
    }
}
