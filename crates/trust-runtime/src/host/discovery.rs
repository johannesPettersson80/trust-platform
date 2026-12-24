//! Local discovery (mDNS): the runtime's own announcement and browse of
//! `_trust._plc._tcp.local.`, and the browse loop that a search's listening sources share for the
//! service type they look for.

#![allow(missing_docs)]

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use indexmap::IndexMap;
use mdns_sd::{IfKind, ResolvedService, ServiceDaemon, ServiceEvent, ServiceInfo};
use smol_str::SmolStr;

use crate::config::DiscoveryConfig;
use crate::control::fleet_handlers::host::host_name;
use crate::control::ControlEndpoint;
use crate::error::RuntimeError;
use crate::runtime_id::platform;

const SERVICE_TYPE: &str = "_trust._plc._tcp.local.";
/// How often a browse looks whether it should stop.
const BROWSE_STEP: Duration = Duration::from_millis(100);

#[derive(Debug, Clone)]
pub struct DiscoveryEntry {
    pub id: SmolStr,
    pub name: SmolStr,
    pub addresses: Vec<IpAddr>,
    pub web_port: Option<u16>,
    pub web_tls: bool,
    pub mesh_port: Option<u16>,
    pub control: Option<SmolStr>,
    pub host_group: Option<SmolStr>,
    /// The Runtime Cloud site the runtime announced, `None` for the default site (specification
    /// 11, "Runtime Cloud sites").
    pub site: Option<SmolStr>,
    pub last_seen_ns: u64,
}

impl DiscoveryEntry {
    /// The runtime's site: the one it announced, or the default site (specification 11, "Runtime
    /// Cloud sites").
    #[must_use]
    pub fn site_or_default(&self) -> &str {
        crate::runtime_cloud::sites::runtime_cloud_site_or_default(self.site.as_deref())
    }

    /// The ID by which a runtime of the site `own_site` names this runtime: its name in that site,
    /// and `<site>/<name>` in another (specification 11, "Runtime Cloud sites").
    #[must_use]
    pub fn cloud_id(&self, own_site: &str) -> String {
        crate::runtime_cloud::sites::runtime_cloud_id(
            own_site,
            self.site_or_default(),
            self.name.as_str(),
        )
    }

    /// What the runtime cloud's presence reads of this announcement (specification 11, "Runtime
    /// cloud presence").
    #[must_use]
    pub fn presence_sighting(&self) -> crate::runtime_cloud::projection::DiscoverySighting {
        crate::runtime_cloud::projection::DiscoverySighting {
            has_address: !self.addresses.is_empty(),
            mesh_port: self.mesh_port.is_some(),
            web_port: self.web_port.is_some(),
            last_seen_ns: self.last_seen_ns,
        }
    }

    /// The host and port of this runtime's web server, `host:port` with an IPv6 address in
    /// brackets: its preferred announced address, by the runtime cloud's choice, and its announced
    /// web port. `None` when it announces no web port or no usable address (specification 11,
    /// runtime discovery).
    #[must_use]
    pub fn web_authority(&self) -> Option<String> {
        let port = self.web_port?;
        let host =
            match crate::runtime_cloud::projection::select_preferred_peer_address(&self.addresses)?
            {
                IpAddr::V4(v4) => v4.to_string(),
                IpAddr::V6(v6) => format!("[{v6}]"),
            };
        Some(format!("{host}:{port}"))
    }

    /// The URL of this runtime's web server: `https` when it announces TLS, `http` otherwise, and
    /// its [`web_authority`](Self::web_authority).
    #[must_use]
    pub fn web_url(&self) -> Option<String> {
        let scheme = if self.web_tls { "https" } else { "http" };
        self.web_authority()
            .map(|authority| format!("{scheme}://{authority}"))
    }
}

#[derive(Debug, Default)]
pub struct DiscoveryState {
    entries: Arc<Mutex<IndexMap<SmolStr, DiscoveryEntry>>>,
}

impl DiscoveryState {
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: Arc::new(Mutex::new(IndexMap::new())),
        }
    }

    pub fn snapshot(&self) -> Vec<DiscoveryEntry> {
        self.entries
            .lock()
            .map(|guard| guard.values().cloned().collect())
            .unwrap_or_default()
    }

    pub fn replace_entries(&self, entries: Vec<DiscoveryEntry>) {
        if let Ok(mut guard) = self.entries.lock() {
            guard.clear();
            let now = now_ns();
            for mut entry in entries {
                if entry.last_seen_ns == 0 {
                    entry.last_seen_ns = now;
                }
                guard.insert(entry.id.clone(), entry);
            }
        }
    }
}

pub struct DiscoveryHandle {
    // Owned daemon keeps mDNS browse/advertise resources alive for handle lifetime.
    #[allow(dead_code)]
    daemon: ServiceDaemon,
    state: Arc<DiscoveryState>,
}

impl DiscoveryHandle {
    #[must_use]
    pub fn state(&self) -> Arc<DiscoveryState> {
        self.state.clone()
    }
}

/// The operating system's host name, which an announcement's mDNS host name is built from
/// (specification 11: "The host name is the operating system's host name").
#[must_use]
pub fn mdns_host_name() -> String {
    host_name()
}

pub fn start_discovery(
    config: &DiscoveryConfig,
    runtime_name: &SmolStr,
    runtime_id: &str,
    control_endpoint: Option<&ControlEndpoint>,
    web_listen: Option<&str>,
    web_tls: bool,
    mesh_listen: Option<&str>,
) -> Result<DiscoveryHandle, RuntimeError> {
    start_discovery_with_state(
        config,
        runtime_name,
        runtime_id,
        control_endpoint,
        web_listen,
        web_tls,
        mesh_listen,
        Arc::new(DiscoveryState::new()),
    )
}

#[allow(
    clippy::too_many_arguments,
    reason = "the announcement's identity, endpoints and shared discovery state are one start, as the product's run_runtime has them"
)]
pub fn start_discovery_with_state(
    config: &DiscoveryConfig,
    runtime_name: &SmolStr,
    runtime_id: &str,
    control_endpoint: Option<&ControlEndpoint>,
    web_listen: Option<&str>,
    web_tls: bool,
    mesh_listen: Option<&str>,
    state: Arc<DiscoveryState>,
) -> Result<DiscoveryHandle, RuntimeError> {
    if !config.enabled {
        return Ok(DiscoveryHandle {
            daemon: ServiceDaemon::new().map_err(|err| {
                RuntimeError::ControlError(format!("discovery disabled: {err}").into())
            })?,
            state,
        });
    }

    let daemon = ServiceDaemon::new()
        .map_err(|err| RuntimeError::ControlError(format!("mdns start: {err}").into()))?;
    apply_interface_selection(&daemon, &interface_selection(config.interfaces.as_slice()))?;

    let instance_name = format!("{}-{}", config.service_name, runtime_name);
    let host = format!("{}.local.", host_name());
    let port = parse_port(web_listen).unwrap_or(8080);
    let props = announcement_properties(&Announcement {
        runtime_name: runtime_name.as_str(),
        runtime_id,
        version: env!("CARGO_PKG_VERSION"),
        platform: platform(),
        control_endpoint,
        web_listen,
        web_tls,
        mesh_listen,
        host_group: config.host_group.as_deref(),
        site: config.site.as_deref(),
    });

    let info = build_service_info(&instance_name, &host, port, props)?;
    if config.advertise {
        daemon
            .register(info)
            .map_err(|err| RuntimeError::ControlError(format!("mdns register: {err}").into()))?;
    }

    let receiver = daemon
        .browse(SERVICE_TYPE)
        .map_err(|err| RuntimeError::ControlError(format!("mdns browse: {err}").into()))?;
    let state_clone = state.clone();
    thread::spawn(move || {
        for event in receiver {
            match event {
                ServiceEvent::ServiceResolved(info) => {
                    let entry = resolved_to_entry(info.as_ref());
                    if let Ok(mut guard) = state_clone.entries.lock() {
                        guard.insert(entry.id.clone(), entry);
                    }
                }
                ServiceEvent::ServiceRemoved(_, fullname) => {
                    if let Ok(mut guard) = state_clone.entries.lock() {
                        guard.retain(|_, entry| {
                            !service_removed_matches_entry(fullname.as_str(), entry)
                        });
                    }
                }
                _ => {}
            }
        }
    });

    Ok(DiscoveryHandle { daemon, state })
}

/// Browses `_trust._plc._tcp.local.` until `stop` answers true, and hands each runtime to `found`
/// as it resolves. The one search's truST runtimes source listens this way until the search ends
/// (specification 11, "One search, device identity, and presence").
pub(crate) fn browse_runtimes(
    stop: &dyn Fn() -> bool,
    found: &mut dyn FnMut(DiscoveryEntry),
) -> Result<(), String> {
    browse_services(SERVICE_TYPE, stop, &mut |service| {
        found(resolved_to_entry(service));
    })
}

/// Browses one announced service type until `stop` answers true, and hands every service that
/// resolves to `found` as it arrives. A listening source of the one search browses its own
/// announced service type this way until the search ends (specification 11, "Sources").
pub(crate) fn browse_services(
    service_type: &str,
    stop: &dyn Fn() -> bool,
    found: &mut dyn FnMut(&ResolvedService),
) -> Result<(), String> {
    let daemon = ServiceDaemon::new().map_err(|err| format!("mDNS could not start: {err}"))?;
    let browsed = match daemon.browse(service_type) {
        Ok(receiver) => {
            while !stop() {
                match receiver.recv_timeout(BROWSE_STEP) {
                    Ok(ServiceEvent::ServiceResolved(info)) => found(info.as_ref()),
                    Ok(_) => {}
                    Err(_) if receiver.is_disconnected() => break,
                    Err(_) => {}
                }
            }
            Ok(())
        }
        Err(err) => Err(format!("mDNS could not browse: {err}")),
    };
    // The daemon's thread runs until it is told to stop.
    let _ = daemon.shutdown();
    browsed
}

fn resolved_to_entry(info: &ResolvedService) -> DiscoveryEntry {
    let id = info
        .get_property_val_str("id")
        .map(str::to_string)
        .unwrap_or_else(|| info.get_fullname().to_string());
    let name = info
        .get_property_val_str("name")
        .map(str::to_string)
        .unwrap_or_else(|| info.get_fullname().to_string());
    let web_port = info
        .get_property_val_str("web_port")
        .and_then(|value| value.parse::<u16>().ok());
    let web_tls = info
        .get_property_val_str("web_tls")
        .map(|value| value.to_ascii_lowercase())
        .map(|value| matches!(value.as_str(), "1" | "true" | "yes"))
        .unwrap_or(false);
    let mesh_port = info
        .get_property_val_str("mesh_port")
        .and_then(|value| value.parse::<u16>().ok());
    let host_group = info
        .get_property_val_str("host_group")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let site = announced_site(info.get_property_val_str("site"));
    let addresses = info
        .get_addresses()
        .iter()
        .map(|value| value.to_ip_addr())
        .collect::<Vec<_>>();
    let control = announced_control(|key| info.get_property_val_str(key), &addresses);
    DiscoveryEntry {
        id: SmolStr::new(id),
        name: SmolStr::new(name),
        addresses,
        web_port,
        web_tls,
        mesh_port,
        control,
        host_group: host_group.map(SmolStr::new),
        site,
        last_seen_ns: now_ns(),
    }
}

fn service_removed_matches_entry(fullname: &str, entry: &DiscoveryEntry) -> bool {
    let instance = service_instance_name(fullname);
    let runtime_name = entry.name.as_str();
    let runtime_name_suffix = format!("-{runtime_name}");
    fullname == entry.id.as_str()
        || fullname == runtime_name
        || instance == entry.id.as_str()
        || instance == runtime_name
        || instance.ends_with(runtime_name_suffix.as_str())
}

fn service_instance_name(fullname: &str) -> &str {
    fullname.split("._").next().unwrap_or(fullname)
}

#[cfg(test)]
fn info_to_entry(info: &ServiceInfo) -> DiscoveryEntry {
    let props = info.get_properties();
    let id = props
        .get("id")
        .map(|value| value.val_str().to_string())
        .unwrap_or_else(|| info.get_fullname().to_string());
    let name = props
        .get("name")
        .map(|value| value.val_str().to_string())
        .unwrap_or_else(|| info.get_fullname().to_string());
    let web_port = props
        .get("web_port")
        .and_then(|value| value.val_str().parse::<u16>().ok());
    let web_tls = props
        .get("web_tls")
        .map(|value| value.val_str().to_ascii_lowercase())
        .map(|value| matches!(value.as_str(), "1" | "true" | "yes"))
        .unwrap_or(false);
    let mesh_port = props
        .get("mesh_port")
        .and_then(|value| value.val_str().parse::<u16>().ok());
    let host_group = props
        .get("host_group")
        .map(|value| value.val_str().trim().to_string())
        .filter(|value| !value.is_empty());
    let site = announced_site(props.get("site").map(|value| value.val_str()));
    let addresses = info.get_addresses().iter().copied().collect::<Vec<_>>();
    let control = announced_control(|key| info.get_property_val_str(key), &addresses);
    DiscoveryEntry {
        id: SmolStr::new(id),
        name: SmolStr::new(name),
        addresses,
        web_port,
        web_tls,
        mesh_port,
        control,
        host_group: host_group.map(SmolStr::new),
        site,
        last_seen_ns: now_ns(),
    }
}

fn parse_port(listen: Option<&str>) -> Option<u16> {
    let listen = listen?;
    listen
        .rsplit(':')
        .next()
        .and_then(|value| value.parse::<u16>().ok())
}

/// The network interfaces an announcement and its browse use (specification 11, runtime discovery).
#[derive(Debug, Clone, PartialEq, Eq)]
enum InterfaceSelection {
    /// Only the interfaces the configuration names, in the order it names them.
    Named(Vec<String>),
    /// Every interface except the loopback ones.
    AllNonLoopback,
}

/// The interfaces `config_interfaces` names, or every non-loopback interface when it names none
/// (specification 11: "`interfaces` limits announcing and browsing to the named network
/// interfaces; an empty list uses every interface").
fn interface_selection(config_interfaces: &[SmolStr]) -> InterfaceSelection {
    if config_interfaces.is_empty() {
        InterfaceSelection::AllNonLoopback
    } else {
        InterfaceSelection::Named(config_interfaces.iter().map(ToString::to_string).collect())
    }
}

/// Limits `daemon` to `selection`: only the named interfaces, or every interface but the loopback
/// ones.
fn apply_interface_selection(
    daemon: &ServiceDaemon,
    selection: &InterfaceSelection,
) -> Result<(), RuntimeError> {
    match selection {
        InterfaceSelection::Named(names) => {
            mdns_result(daemon.disable_interface(IfKind::All), "disable interfaces")?;
            for name in names {
                mdns_result(
                    daemon.enable_interface(IfKind::Name(name.clone())),
                    "enable interface",
                )?;
            }
        }
        InterfaceSelection::AllNonLoopback => {
            mdns_result(
                daemon.disable_interface(IfKind::LoopbackV4),
                "disable loopback",
            )?;
            mdns_result(
                daemon.disable_interface(IfKind::LoopbackV6),
                "disable loopback",
            )?;
        }
    }
    Ok(())
}

fn mdns_result(result: mdns_sd::Result<()>, what: &str) -> Result<(), RuntimeError> {
    result.map_err(|err| RuntimeError::ControlError(format!("mdns {what}: {err}").into()))
}

/// The addresses of every network interface of this computer, which the host IP projection uses
/// in place of an unspecified wildcard listen address (specification 11, "Configured host IP
/// projection"). The projection itself drops the loopback and unspecified addresses. An interface
/// listing that fails yields an empty list, which leaves the projection's `127.0.0.1` fallback.
#[must_use]
pub fn interface_addresses() -> Vec<IpAddr> {
    if_addrs::get_if_addrs()
        .map(|interfaces| {
            interfaces
                .into_iter()
                .map(|interface| interface.ip())
                .collect()
        })
        .unwrap_or_default()
}

/// The identity and endpoints one announcement carries, as its TXT properties.
struct Announcement<'a> {
    runtime_name: &'a str,
    runtime_id: &'a str,
    version: &'a str,
    platform: &'a str,
    /// The control endpoint to announce; `None` when the process runs no control server, as
    /// `trust-runtime ide serve` and setup mode do.
    control_endpoint: Option<&'a ControlEndpoint>,
    /// The web listen address while the web server is enabled, `None` while it is disabled.
    web_listen: Option<&'a str>,
    web_tls: bool,
    mesh_listen: Option<&'a str>,
    host_group: Option<&'a str>,
    /// The runtime's site, `None` for the default site, which is not announced.
    site: Option<&'a str>,
}

/// The TXT properties of one announcement (specification 11, runtime discovery): the stable
/// runtime `id` and `name`, the `version`, `platform` and `auth` fields, the optional web port and
/// TLS flag, mesh port, host group and Runtime Cloud `site`, and a `control` endpoint only while
/// another computer can use it.
fn announcement_properties(announcement: &Announcement<'_>) -> HashMap<String, String> {
    let mut props = HashMap::new();
    props.insert("id".to_string(), announcement.runtime_id.to_string());
    props.insert("name".to_string(), announcement.runtime_name.to_string());
    props.insert("version".to_string(), announcement.version.to_string());
    props.insert("platform".to_string(), announcement.platform.to_string());
    props.insert(
        "auth".to_string(),
        announcement
            .control_endpoint
            .map_or("none", auth_property)
            .to_string(),
    );
    if let Some(port) = parse_port(announcement.web_listen) {
        props.insert("web_port".to_string(), port.to_string());
        props.insert("web_tls".to_string(), announcement.web_tls.to_string());
    }
    if let Some(mesh_port) = parse_port(announcement.mesh_listen) {
        props.insert("mesh_port".to_string(), mesh_port.to_string());
    }
    if let Some(control) = announcement.control_endpoint.and_then(control_property) {
        props.insert("control".to_string(), control);
    } else if let Some(port) = announcement
        .control_endpoint
        .and_then(port_on_every_address)
    {
        props.insert("control_port".to_string(), port.to_string());
    }
    if let Some(host_group) = announcement.host_group {
        let host_group = host_group.trim();
        if !host_group.is_empty() {
            props.insert("host_group".to_string(), host_group.to_string());
        }
    }
    if let Some(site) = announcement.site {
        props.insert("site".to_string(), site.to_string());
    }
    props
}

/// The site a `site` TXT property names: `None` for the default site, and for a value that is no
/// site, which an announcement of another program may carry.
pub(crate) fn announced_site(value: Option<&str>) -> Option<SmolStr> {
    value.and_then(|value| {
        crate::runtime_cloud::sites::parse_runtime_cloud_site(value.trim())
            .ok()
            .flatten()
    })
}

/// The `control` endpoint another computer can use: a `tcp://` or `tls://` endpoint on an address
/// that is neither loopback nor unspecified (specification 11, runtime discovery and section
/// 6.8.0a). A Unix socket path or a loopback port is of no use to a peer, and a socket path would
/// reveal the user and project names on the network, so neither is announced; nor is a listener on
/// every address, `0.0.0.0` or `[::]`, which names no address that a peer can reach.
fn control_property(endpoint: &ControlEndpoint) -> Option<String> {
    let reachable = |address: &std::net::SocketAddr| {
        !address.ip().is_loopback() && !address.ip().is_unspecified()
    };
    match endpoint {
        ControlEndpoint::Tcp(address) if reachable(address) => Some(format!("tcp://{address}")),
        ControlEndpoint::Tls(address) if reachable(address) => Some(format!("tls://{address}")),
        _ => None,
    }
}

/// The port of a control endpoint that listens on every address, which only an encrypted one does.
fn port_on_every_address(endpoint: &ControlEndpoint) -> Option<u16> {
    match endpoint {
        ControlEndpoint::Tls(address) if address.ip().is_unspecified() => Some(address.port()),
        _ => None,
    }
}

/// The control endpoint of a runtime that announces the TXT properties `property` and `addresses`: the
/// one that it names, else the port that it announces at its preferred address (specification 11,
/// runtime discovery).
pub(crate) fn announced_control<'a>(
    property: impl Fn(&str) -> Option<&'a str>,
    addresses: &[IpAddr],
) -> Option<SmolStr> {
    if let Some(control) = property("control") {
        return Some(SmolStr::new(control));
    }
    let port = property("control_port")?.parse().ok()?;
    let address = crate::runtime_cloud::projection::select_preferred_peer_address(addresses)?;
    let place = std::net::SocketAddr::new(address, port);
    Some(SmolStr::new(format!("tls://{place}")))
}

/// The `auth` field: `token` while the control endpoint needs a token (a TCP or TLS endpoint does), and
/// `none` otherwise (specification 11, runtime discovery).
fn auth_property(endpoint: &ControlEndpoint) -> &'static str {
    match endpoint {
        ControlEndpoint::Tcp(_) | ControlEndpoint::Tls(_) => "token",
        #[cfg(unix)]
        ControlEndpoint::Unix(_) => "none",
    }
}

fn build_service_info(
    instance_name: &str,
    host: &str,
    port: u16,
    props: HashMap<String, String>,
) -> Result<ServiceInfo, RuntimeError> {
    ServiceInfo::new(SERVICE_TYPE, instance_name, host, (), port, props)
        .map(|info| info.enable_addr_auto())
        .map_err(|err| RuntimeError::ControlError(format!("mdns info: {err}").into()))
}

fn now_ns() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn announced(addresses: Vec<IpAddr>, web_port: Option<u16>, web_tls: bool) -> DiscoveryEntry {
        DiscoveryEntry {
            id: SmolStr::new("plc-b"),
            name: SmolStr::new("PlcB"),
            addresses,
            web_port,
            web_tls,
            mesh_port: None,
            control: None,
            host_group: None,
            site: None,
            last_seen_ns: 1,
        }
    }

    /// The web URL is the announced scheme, the preferred address and the announced web port:
    /// the IPv4 loopback before another IPv4 address and before IPv6, an IPv6 address in brackets,
    /// `https` for an announcement of TLS. No web port, or only an unspecified address, gives no
    /// URL. Catches a URL from the first address listed, an IPv6 host without brackets, a scheme
    /// that ignores TLS, and a port made up when none was announced (the browser IDE used 18080).
    #[test]
    fn the_web_url_is_the_announced_scheme_preferred_address_and_web_port() {
        use std::net::{Ipv4Addr, Ipv6Addr};
        let documentation = IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 5));
        let lan = IpAddr::V4(Ipv4Addr::new(192, 168, 77, 11));
        let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);
        assert_eq!(
            announced(vec![documentation, lan, loopback], Some(8080), false).web_url(),
            Some("http://127.0.0.1:8080".to_string())
        );
        assert_eq!(
            announced(vec![documentation, lan], Some(8443), true).web_url(),
            Some("https://192.168.77.11:8443".to_string())
        );
        assert_eq!(
            announced(vec![documentation], Some(8081), false).web_authority(),
            Some("[2001:db8::5]:8081".to_string())
        );
        assert_eq!(announced(vec![lan], None, false).web_url(), None);
        assert_eq!(
            announced(vec![IpAddr::V4(Ipv4Addr::UNSPECIFIED)], Some(8080), false).web_url(),
            None
        );
        assert_eq!(announced(Vec::new(), Some(8080), false).web_url(), None);
    }

    #[test]
    fn discovery_entry_maps_properties() {
        let mut props = std::collections::HashMap::new();
        props.insert("id".to_string(), "id-1".to_string());
        props.insert("name".to_string(), "runtime-a".to_string());
        props.insert("web_port".to_string(), "8080".to_string());
        props.insert("web_tls".to_string(), "true".to_string());
        props.insert("mesh_port".to_string(), "5200".to_string());
        props.insert("control".to_string(), "unix:///tmp/test.sock".to_string());
        props.insert("host_group".to_string(), "hq-vm-cluster".to_string());
        let info = ServiceInfo::new(
            SERVICE_TYPE,
            "trust-runtime-a",
            "host.local.",
            (),
            8080,
            props,
        )
        .unwrap();
        let entry = info_to_entry(&info);
        assert_eq!(entry.id.as_str(), "id-1");
        assert_eq!(entry.name.as_str(), "runtime-a");
        assert_eq!(entry.web_port, Some(8080));
        assert!(entry.web_tls);
        assert_eq!(entry.mesh_port, Some(5200));
        assert_eq!(entry.control.as_deref(), Some("unix:///tmp/test.sock"));
        assert_eq!(entry.host_group.as_deref(), Some("hq-vm-cluster"));
        assert!(entry.last_seen_ns > 0);
    }

    #[test]
    fn only_a_control_endpoint_another_computer_can_use_is_advertised() {
        let tcp = |text: &str| ControlEndpoint::Tcp(text.parse().expect("socket address"));

        assert_eq!(
            control_property(&tcp("192.0.2.10:9900")).as_deref(),
            Some("tcp://192.0.2.10:9900")
        );
        assert_eq!(control_property(&tcp("127.0.0.1:9900")), None);
        assert_eq!(control_property(&tcp("[::1]:9900")), None);
        assert_eq!(control_property(&tcp("0.0.0.0:9900")), None);
        #[cfg(unix)]
        assert_eq!(
            control_property(&ControlEndpoint::Unix(std::path::PathBuf::from(
                "/home/user/plant/.trust-runtime/control.sock"
            ))),
            None
        );
    }

    /// A runtime that another computer reaches over TLS announces its endpoint when it listens on
    /// one of the computer's addresses, an IPv6 one in brackets, and none when it listens on every
    /// address or on loopback (specification 11 §6.12, `control`). Catches a TLS endpoint left out
    /// of the announcement, after which Discover warned that the runtime had no control endpoint
    /// (review of #1247), and a wildcard or loopback endpoint that a peer cannot use.
    #[test]
    fn a_tls_endpoint_on_an_address_of_the_computer_is_advertised() {
        let tls = |text: &str| ControlEndpoint::Tls(text.parse().expect("socket address"));

        assert_eq!(
            control_property(&tls("192.0.2.10:9901")).as_deref(),
            Some("tls://192.0.2.10:9901")
        );
        assert_eq!(
            control_property(&tls("[2001:db8::5]:9901")).as_deref(),
            Some("tls://[2001:db8::5]:9901")
        );
        for unusable in ["0.0.0.0:9901", "[::]:9901", "127.0.0.1:9901", "[::1]:9901"] {
            assert_eq!(control_property(&tls(unusable)), None, "{unusable}");
        }
        assert_eq!(auth_property(&tls("192.0.2.10:9901")), "token");
    }

    /// Specification 11 §6.12 gives peers a usable control endpoint in the mDNS TXT record.
    /// Catches an announcement that omits the TLS `control` property or publishes a wildcard.
    #[test]
    fn the_announcement_includes_tls_control_only_on_a_concrete_address() {
        for (endpoint, control) in [
            ("tls://192.0.2.10:9901", Some("tls://192.0.2.10:9901")),
            ("tls://0.0.0.0:9901", None),
        ] {
            let tls = ControlEndpoint::parse(endpoint).expect("TLS endpoint");
            let props = announcement_properties(&Announcement {
                runtime_name: "plc",
                runtime_id: "id-1234",
                version: "1.2.3",
                platform: "linux-x86_64",
                control_endpoint: Some(&tls),
                web_listen: None,
                web_tls: false,
                mesh_listen: None,
                host_group: None,
                site: None,
            });
            assert_eq!(
                props.get("control").map(String::as_str),
                control,
                "{endpoint}"
            );
        }
    }

    #[test]
    fn discovery_service_info_enables_auto_addresses() {
        let info = build_service_info(
            "trust-runtime-a",
            "host.local.",
            8080,
            std::collections::HashMap::new(),
        )
        .expect("service info");
        assert!(info.is_addr_auto());
    }

    #[test]
    fn service_removed_match_accepts_instance_suffix_runtime_name() {
        let entry = DiscoveryEntry {
            id: SmolStr::new("runtime-a-1234"),
            name: SmolStr::new("runtime-a"),
            addresses: Vec::new(),
            web_port: Some(18081),
            web_tls: false,
            mesh_port: Some(5201),
            control: Some(SmolStr::new("unix:///tmp/trust-runtime-a.sock")),
            host_group: None,
            site: None,
            last_seen_ns: 1,
        };
        assert!(service_removed_matches_entry(
            "runtime-a-runtime-a._trust._plc._tcp.local.",
            &entry
        ));
    }
}

#[cfg(test)]
#[path = "discovery/announcement_tests.rs"]
mod announcement_tests;
