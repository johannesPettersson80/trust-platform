//! Passive runtime announcements (§§5.2, 5.6). Add them after lifecycle ownership and
//! session selection. An advertised address is display evidence, never a control endpoint.

use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;

use serde_json::Value;

use super::{Answer, CanvasTopologyRequest, RuntimeOrigin, Topology};
use crate::actions::runtimes::normalize_endpoint;
use crate::canvas::computer_choices::{current, Device};
use crate::canvas::computer_hosts::frame;
use crate::canvas::computers::{destination, Computer};
use crate::canvas::device_search::{runtime_endpoint, text};
use crate::canvas::FleetHostView;
use crate::topology::{encode, HostOrigin, Runtime};
use crate::view::address;

struct Announcement {
    stable: String,
    name: String,
    endpoint: Option<String>,
    addresses: BTreeSet<String>,
    seen: Option<u64>,
}

fn remote(address: &str) -> Option<String> {
    let address = address.trim_matches(['[', ']']);
    (!address::is_loopback(address)).then(|| address.to_ascii_lowercase())
}

fn read(device: &Device, find: &Value) -> Option<Announcement> {
    if find["protocol"] != "trust_runtime"
        || !matches!(find.get("simulated"), None | Some(Value::Bool(false)))
    {
        return None;
    }
    let identity = &find["identity"];
    let stable = text(&identity["id"])?;
    let endpoint = runtime_endpoint(find);
    // The CLI's host fallback is the program name. Only an IP address is evidence there.
    let mut addresses: BTreeSet<_> = device.record["addresses"]
        .as_array()
        .into_iter()
        .flatten()
        .chain([&find["params"]["host"]])
        .filter_map(text)
        .filter_map(|host| host.parse::<IpAddr>().ok())
        .filter_map(|ip| remote(&ip.to_string()))
        .collect();
    if let Some(host) = endpoint.as_deref().and_then(address::endpoint_host)
        && let Some(host) = remote(&host)
    {
        addresses.insert(host);
    }
    // A single CLI device can include both a USB network adapter and multiple runtimes.
    for other in device.finds() {
        if other["protocol"] == "computer"
            && other["simulated"] != true
            && let Some(ssh) = text(&other["params"]["ssh"]).and_then(destination)
            && let Some((host, _)) = ssh.rsplit_once(':')
            && let Some(host) = remote(host)
        {
            addresses.insert(host);
        }
    }
    Some(Announcement {
        stable: stable.to_owned(),
        name: text(&identity["name"])
            .or_else(|| text(&find["params"]["name"]))
            .unwrap_or("Runtime")
            .to_owned(),
        endpoint,
        addresses,
        seen: find["last_seen_ms"]
            .as_u64()
            .or_else(|| device.record["last_seen_ms"].as_u64()),
    })
}

fn answered<'a>(
    request: &'a CanvasTopologyRequest,
    topology: &Topology,
) -> BTreeMap<&'a str, &'a str> {
    request
        .primary
        .iter()
        .chain(&request.peers)
        .filter_map(|target| {
            let Some(Answer::Ok(status)) = &target.control_status else {
                return None;
            };
            let endpoint = target.endpoint.trim();
            let present = topology.runtimes().any(|runtime| match runtime.origin {
                RuntimeOrigin::Answered => runtime.control_endpoint.as_deref() == Some(endpoint),
                RuntimeOrigin::Simulator => request.simulator_endpoint.as_deref() == Some(endpoint),
                _ => false,
            });
            if !present || target.status.trim() != "online_reachable" {
                return None;
            }
            Some((endpoint, text(&status["runtime_id"])?))
        })
        .collect()
}

fn owner(topology: &mut Topology, announcement: &Announcement, computers: &[Computer]) -> usize {
    let hosts = &mut topology.hosts;
    if let Some(endpoint) = &announcement.endpoint {
        let mut bound = computers
            .iter()
            .filter(|saved| saved.endpoints.contains(endpoint));
        if let Some(saved) = bound.next()
            && bound.next().is_none()
            && let Some(index) = hosts.iter().position(|host| host.id == saved.id())
        {
            return index;
        }
    }
    let mut matches = hosts.iter().enumerate().filter(|(_, host)| {
        let saved = computers.iter().find(|saved| saved.id() == host.id);
        saved.is_some_and(|saved| announcement.addresses.contains(saved.host()))
            || host
                .ips
                .iter()
                .any(|ip| announcement.addresses.contains(ip))
            || host
                .all_runtimes()
                .filter(|runtime| runtime.origin == RuntimeOrigin::Answered)
                .filter_map(|runtime| runtime.control_endpoint.as_deref())
                .filter_map(address::endpoint_host)
                .any(|host| announcement.addresses.contains(&host.to_ascii_lowercase()))
    });
    if let Some((index, _)) = matches.next()
        && matches.next().is_none()
    {
        return index;
    }
    let id = match announcement.addresses.first() {
        Some(key) => encode(&[Some("announced-host"), Some(key)]),
        None => encode(&[Some("announced-program"), Some(&announcement.stable)]),
    };
    if let Some(index) = hosts.iter().position(|host| host.id == id) {
        return index;
    }
    let mut host = frame(id, "Discovered computer".to_owned(), HostOrigin::Reported);
    host.ips.extend(announcement.addresses.iter().cloned());
    host.source = Some("discovery".to_owned());
    host.last_seen_ms = announcement.seen;
    hosts.push(host);
    hosts.len() - 1
}

fn observe(topology: &mut Topology, announcement: &Announcement, computers: &[Computer]) -> String {
    let stable = &announcement.stable;
    let sibling_id = format!("host:discovery:{stable}");
    // A sibling may have already drawn this program and its observed links. Preserve
    // their IDs and endpoints, moving the intact runtime rather than creating a twin.
    let sibling = topology
        .hosts
        .iter()
        .position(|host| {
            host.id == sibling_id
                && host.source.as_deref() == Some("discovery")
                && host.containers.is_empty()
                && host.runtimes.len() == 1
                && host.runtimes[0].origin == RuntimeOrigin::Discovered
        })
        .map(|index| topology.hosts.remove(index).runtimes.remove(0));
    let index = owner(topology, announcement, computers);
    let host = &mut topology.hosts[index];
    if host
        .all_runtimes()
        .all(|runtime| runtime.origin == RuntimeOrigin::Discovered)
        && topology.this_computer.as_ref() != Some(&host.id)
    {
        host.source = Some("discovery".to_owned());
    }
    let key = encode(&[Some("announcement"), Some(stable)]);
    let mut runtime = sibling.unwrap_or_else(|| Runtime {
        id: encode(&[Some("runtime"), Some(&host.id), None, Some(&key)]),
        name: announcement.name.clone(),
        origin: RuntimeOrigin::Discovered,
        mode: "unknown".to_owned(),
        health: "unknown".to_owned(),
        detail: String::new(),
        source: None,
        last_seen_ms: announcement.seen,
        control_endpoint: None,
        web_listen: None,
        load: None,
        cycle_ms: 0,
        managed: None,
        instance: None,
        attached: false,
        run_target: false,
        endpoints: Vec::new(),
    });
    runtime.control_endpoint = None;
    runtime.source = Some("announcement".to_owned());
    runtime.detail = announcement
        .endpoint
        .as_deref()
        .and_then(address::host_and_port)
        .map_or_else(
            || "No control address advertised. Status not verified.".to_owned(),
            |address| format!("Advertised at {address}. Status not verified."),
        );
    let id = runtime.id.clone();
    host.runtimes.push(runtime);
    id
}

pub(super) fn include(
    topology: &mut Topology,
    request: &CanvasTopologyRequest,
    computers: &[Computer],
) -> BTreeMap<String, String> {
    let stream = current(&request.runtime_inventory);
    let mut unique = BTreeMap::new();
    for device in &stream.devices {
        for item in device.finds().iter().filter_map(|find| read(device, find)) {
            unique.insert(item.stable.clone(), item);
        }
    }
    let mut addresses = BTreeMap::new();
    if unique.is_empty() {
        return addresses;
    }
    let direct = answered(request, topology);
    let mut replacements = BTreeMap::new();
    for item in unique.values() {
        if direct.values().any(|id| *id == item.stable) {
            continue;
        }
        if let Some(endpoint) = &item.endpoint
            && !direct.contains_key(endpoint.as_str())
            && unique
                .values()
                .filter(|other| other.endpoint.as_ref() == Some(endpoint))
                .count()
                == 1
            && topology
                .runtimes()
                .filter(|runtime| runtime.origin != RuntimeOrigin::Discovered)
                .filter_map(|runtime| normalize_endpoint(runtime.control_endpoint.as_deref()?))
                .filter(|known| known == endpoint)
                .count()
                == 1
        {
            continue;
        }
        let id = observe(topology, item, computers);
        if let Some(address) = item.endpoint.as_deref().and_then(address::host_and_port) {
            addresses.insert(id.clone(), address);
        }
        replacements.insert(item.stable.as_str(), Some(id));
    }
    super::siblings::reconcile_hosts(topology, &replacements);
    addresses
}

pub(super) fn describe(hosts: &mut [FleetHostView], addresses: &BTreeMap<String, String>) {
    for runtime in hosts.iter_mut().flat_map(|host| &mut host.runtimes) {
        if let Some(address) = addresses.get(&runtime.id) {
            runtime.control_address = Some(address.clone());
        }
    }
}
