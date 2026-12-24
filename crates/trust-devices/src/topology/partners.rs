//! Another runtime of the canvas at the end of a connection (specification 25 §5.7). A runtime reports the
//! address that it talks to. Where another runtime of the canvas serves there, the line goes between the
//! two cards, and no second card stands for that runtime.

use std::collections::BTreeSet;

use serde_json::Value;
use trust_runtime::fleet_topology::FleetLink;

use super::{computers, Endpoint, Host, Topology};
use crate::address;

/// The server that a connection of `protocol` talks to.
fn served_by(protocol: &str) -> Option<&'static str> {
    Some(match protocol {
        "opcua_client" => "opcua",
        "ads" => "ads_server",
        "mesh" => "mesh",
        "tcp" => "tcp_server",
        _ => return None,
    })
}

/// An endpoint of a runtime, with where the runtime is.
struct Place<'a> {
    host: &'a Host,
    /// The computer, or the container, which has a network of its own.
    network: &'a str,
    runtime: &'a str,
    endpoint: &'a Endpoint,
}

/// Leads every connection to another runtime of `topology` to the server that it talks to there.
pub(super) fn join(topology: &mut Topology) {
    let places: Vec<Place<'_>> = topology.hosts.iter().flat_map(places_on).collect();
    // The number of the line in the report, where there is one, and where it leads.
    let mut known: Vec<(usize, String)> = Vec::new();
    let mut added: Vec<FleetLink> = Vec::new();
    for near in &places {
        let lines = topology
            .links
            .iter()
            .enumerate()
            .filter(|(_, link)| link.from == near.endpoint.id);
        let mut drawn = false;
        for (index, link) in lines {
            drawn = true;
            // A mesh has a line for each of its partners, which are known by their addresses only.
            let partner = topology
                .external
                .iter()
                .find(|external| external.id == link.to);
            let partner = partner
                .filter(|_| near.endpoint.protocol == "mesh")
                .map(|partner| partner.name.as_str());
            let at = partner.or(near.endpoint.address.as_deref());
            if let Some(far) = server_at(&places, near, at) {
                known.push((index, far.endpoint.id.clone()));
            }
        }
        // The program's own TCP connections are reported without a line.
        let own = near.endpoint.protocol == "tcp" && !drawn;
        let far = own.then(|| server_at(&places, near, near.endpoint.address.as_deref()));
        if let Some(far) = far.flatten() {
            added.push(FleetLink {
                id: Some(format!("link:{}:{}", near.endpoint.id, far.endpoint.id)),
                from: near.endpoint.id.clone(),
                to: far.endpoint.id.clone(),
                protocol: near.endpoint.protocol.clone(),
                role: Some("client".to_owned()),
                direction: "outbound".to_owned(),
                same_host: near.host.id == far.host.id,
                status: near.endpoint.health.clone(),
                secure: false,
                detail: near.endpoint.address.clone(),
            });
        }
    }
    let mut left = BTreeSet::new();
    for (index, far) in known {
        left.insert(std::mem::replace(&mut topology.links[index].to, far));
    }
    topology.links.extend(added);
    let links = &topology.links;
    let external = &mut topology.external;
    external.retain(|external| {
        !left.contains(&external.id) || links.iter().any(|link| link.to == external.id)
    });
}

fn places_on(host: &Host) -> Vec<Place<'_>> {
    let contained = host.containers.iter().flat_map(|container| {
        let runtimes = container.runtimes.iter();
        runtimes.map(|runtime| (container.id.as_str(), runtime))
    });
    let own = host
        .runtimes
        .iter()
        .map(|runtime| (host.id.as_str(), runtime));
    own.chain(contained)
        .flat_map(|(network, runtime)| {
            runtime.endpoints.iter().map(move |endpoint| Place {
                host,
                network,
                runtime: &runtime.id,
                endpoint,
            })
        })
        .collect()
}

/// The one server of another runtime that the connection `near` reaches at `address`.
fn server_at<'p, 'a>(
    places: &'p [Place<'a>],
    near: &Place<'_>,
    address: Option<&str>,
) -> Option<&'p Place<'a>> {
    let protocol = served_by(&near.endpoint.protocol)?;
    let mut servers = places.iter().filter(|far| {
        far.endpoint.protocol == protocol
            && far.runtime != near.runtime
            && if protocol == "ads_server" {
                same_net_id(near.endpoint, far.endpoint)
            } else {
                address.is_some_and(|address| serves_at(far, near, address))
            }
    });
    // Two that would serve at one place: nobody knows which of them answers.
    servers.next().filter(|_| servers.next().is_none())
}

fn same_net_id(client: &Endpoint, server: &Endpoint) -> bool {
    let net_id = |endpoint: &Endpoint, key: &str| {
        let params = endpoint.params.as_ref()?;
        params.get(key).and_then(Value::as_str).map(str::to_owned)
    };
    net_id(client, "target_net_id")
        .is_some_and(|wanted| net_id(server, "ams_net_id") == Some(wanted))
}

/// Whether the server `far` answers at `address`, as the connection `near` understands it.
fn serves_at(far: &Place<'_>, near: &Place<'_>, address: &str) -> bool {
    let Some((host, port)) = host_and_port(address) else {
        return false;
    };
    let listens = far.endpoint.address.as_deref().and_then(host_and_port);
    let here = if address::is_loopback(&host) {
        far.network == near.network
    } else {
        computers::stands_at(far.host, &host) || has_name(&far.host.hostname, &host)
    };
    here && listens.is_some_and(|(_, own)| own == port)
}

/// The host and the port of an address such as `opc.tcp://10.0.0.5:4840/plc`, `tcp/10.0.0.5:5200` or
/// `10.0.0.5:9100`.
fn host_and_port(address: &str) -> Option<(String, u16)> {
    let place = address::of_locator(address).split('/').next()?;
    let port = place.rsplit_once(':')?.1.parse().ok()?;
    Some((address::endpoint_host(place)?, port))
}

/// Whether a computer called `hostname` is meant by `name`, which can have the local network's ending.
fn has_name(hostname: &str, name: &str) -> bool {
    let plain = |name: &str| name.trim().trim_end_matches(".local").to_lowercase();
    !hostname.trim().is_empty() && plain(hostname) == plain(name)
}
