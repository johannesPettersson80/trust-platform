//! Why a runtime does not take a program, in the words of the canvas, and what helps (specification 25
//! §6.1): an older truST, a part that the runtime does not have, and the devices whose variables a
//! changed program does not have any more.

use std::path::Path;

use trust_runtime::deployment::refusal::{Link, Refusal, UnfitPoint};

use super::download::{called, place_of};
use crate::texts::connections::protocol_name;
use crate::texts::controller as texts;
use crate::topology;

/// What `refusal` of the project in `project` by the runtime `runtime` says to the user.
#[must_use]
pub fn reason(runtime: &str, project: &Path, refusal: &Refusal) -> String {
    match refusal {
        Refusal::EarlierRelease => texts::older_there(runtime),
        Refusal::Component { name, earlier } => texts::part_missing(name, *earlier),
        Refusal::Links(points) => texts::devices_unfit(&by_device(project, points)),
    }
}

/// The devices of `points`, each once with its variables, in the order in which the runtime lists them.
fn by_device(project: &Path, points: &[UnfitPoint]) -> Vec<(String, Vec<String>)> {
    let devices = topology::devices_of(project);
    let mut named: Vec<(String, Vec<String>)> = Vec::new();
    for point in points {
        let name = match &point.link {
            Link::Connection(name) => name.clone(),
            Link::Driver(place) => devices
                .iter()
                .filter(|device| device.protocol.trim() == point.protocol)
                .find(|device| place_of(device) == Some(*place))
                .map_or_else(|| protocol_name(&point.protocol), called),
        };
        match named.iter_mut().find(|(known, _)| *known == name) {
            Some((_, variables)) => variables.push(point.variable.clone()),
            None => named.push((name, vec![point.variable.clone()])),
        }
    }
    named
}

#[cfg(test)]
#[path = "refused_tests.rs"]
mod tests;
