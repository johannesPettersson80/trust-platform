//! Workspace computers are SSH destinations. Adding one does not create a runtime target
//! (specification 25 §5.2). Resolve each install against the current list, never a display name.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use trust_runtime::computer_install::target::SshTarget;

use super::{CanvasManaged, CanvasReply};
use crate::topology;

#[derive(Debug, Deserialize)]
pub(super) struct Add {
    #[serde(default)]
    computers: Vec<Value>,
    ssh: String,
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct Selection {
    computers: Vec<Value>,
    id: String,
    #[serde(default)]
    endpoint: String,
    #[serde(default)]
    managed: Vec<CanvasManaged>,
    simulator_endpoint: Option<String>,
}

/// Whitelist the fields that can be saved. In particular a computer never holds a credential
/// or a copy of the discovery payload. The identity is derived anew from the checked address.
#[derive(Debug, Deserialize, Serialize)]
pub(super) struct Computer {
    pub(super) ssh: String,
    #[serde(default)]
    pub(super) name: String,
    #[serde(default)]
    pub(super) endpoints: Vec<String>,
}

impl Computer {
    pub(super) fn id(&self) -> String {
        topology::encode(&[Some("computer"), Some(&self.ssh)])
    }

    pub(super) fn address(&self) -> &str {
        self.ssh.strip_suffix(":22").unwrap_or(&self.ssh)
    }

    pub(super) fn host(&self) -> &str {
        self.ssh
            .rsplit_once(':')
            .map_or(self.ssh.as_str(), |(host, _)| host)
            .trim_matches(['[', ']'])
    }
}

/// Use the installer's own grammar, including bracketed IPv6 and the default SSH port.
/// No user has been chosen at this point.
pub(super) fn destination(text: &str) -> Option<String> {
    let target = SshTarget::parse(&format!("user@{}", text.trim())).ok()?;
    let host = target.computer.to_ascii_lowercase();
    let port = target.port;
    Some(if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    })
}

fn valid_binding(endpoint: &str) -> bool {
    endpoint
        .strip_prefix("tls://")
        .or_else(|| endpoint.strip_prefix("tcp://"))
        .is_some_and(|address| {
            address.rsplit_once(':').is_some_and(|(_, port)| {
                port.parse::<u16>().is_ok_and(|port| port > 0) && destination(address).is_some()
            })
        })
}

pub(super) fn read(rows: &[Value]) -> Vec<Computer> {
    let mut list = Vec::<Computer>::new();
    for row in rows {
        let Ok(mut computer) = serde_json::from_value::<Computer>(row.clone()) else {
            continue;
        };
        let Some(ssh) = destination(&computer.ssh) else {
            continue;
        };
        if !list.iter().any(|known| known.ssh == ssh) {
            computer.ssh = ssh;
            computer
                .endpoints
                .retain(|endpoint| valid_binding(endpoint));
            list.push(computer);
        }
    }
    list
}

pub(super) fn add(args: &Add) -> CanvasReply {
    let Some(ssh) = destination(&args.ssh) else {
        return CanvasReply::warning(
            "Enter a host name, IPv4 address or bracketed IPv6 address, optionally followed by :port.",
        );
    };
    let mut computers = read(&args.computers);
    let computer = Computer {
        ssh,
        name: args.name.trim().to_owned(),
        endpoints: Vec::new(),
    };
    let id = computer.id();
    let added = !computers.iter().any(|known| known.ssh == computer.ssh);
    if added {
        computers.push(computer);
    }
    CanvasReply {
        applied: added,
        refresh: true,
        result: Some(json!({ "computers": computers, "id": id })),
        ..CanvasReply::nothing()
    }
}

const STALE: &str = "This host is no longer on the canvas. Search for hosts to add it again.";

pub(super) fn install_target(args: &Selection) -> CanvasReply {
    let computers = read(&args.computers);
    let Some(computer) = computers.iter().find(|saved| saved.id() == args.id) else {
        return CanvasReply::warning(STALE);
    };
    CanvasReply {
        result: Some(json!({ "ssh": computer.ssh })),
        ..CanvasReply::nothing()
    }
}

/// A successful install or explicit connection binds the reached endpoint, even for an alias.
/// A second host cannot take over an existing binding by sharing the same display name.
pub(super) fn bind(args: Selection) -> CanvasReply {
    let mut computers = read(&args.computers);
    if !valid_binding(&args.endpoint)
        || args.simulator_endpoint.as_ref() == Some(&args.endpoint)
        || args
            .managed
            .iter()
            .any(|runtime| runtime.control_endpoint == args.endpoint)
        || computers
            .iter()
            .any(|host| host.id() != args.id && host.endpoints.contains(&args.endpoint))
    {
        return CanvasReply::warning("The installed endpoint cannot be assigned to this host.");
    }
    let Some(computer) = computers.iter_mut().find(|saved| saved.id() == args.id) else {
        return CanvasReply::warning(STALE);
    };
    let added = !computer.endpoints.contains(&args.endpoint);
    if added {
        computer.endpoints.push(args.endpoint);
    }
    CanvasReply {
        applied: added,
        refresh: true,
        result: Some(json!({ "computers": computers })),
        ..CanvasReply::nothing()
    }
}
