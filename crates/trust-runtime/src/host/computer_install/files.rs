//! The files that an install writes on a computer (specification 34 TARGET-11, "The service" and
//! "Reaching the runtime").

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::TryRng;

use crate::bundle_template::{render_io_toml, IoConfigTemplate, IoDriverTemplate};

/// Where the runtimes' projects lie, one folder for each: `/var/opt/trust/<runtime>`.
pub const PROJECTS: &str = "/var/opt/trust";

/// The unit of the runtimes' services, each runtime one instance: `trust-runtime@<runtime>`.
pub const UNIT_FILE: &str = "/etc/systemd/system/trust-runtime@.service";

/// The unit `trust-runtime@.service`. It runs `trust-runtime run --project
/// /var/opt/trust/<runtime> --restart warm` as the user `trust`, starts at boot, is started
/// again when it stops, and grants the capabilities of truST's I/O drivers and no more:
/// real-time priority and locked memory, raw Ethernet for EtherCAT and server ports below 1024.
/// The runtime's files are readable by the group `trust`.
pub const UNIT: &str = "\
[Unit]
Description=truST runtime %i
Documentation=https://github.com/johannesPettersson80/trust-platform
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=trust
Group=trust
WorkingDirectory=/var/opt/trust/%i
ExecStart=/usr/local/bin/trust-runtime run --project /var/opt/trust/%i --restart warm
Restart=always
RestartSec=2
UMask=0027
AmbientCapabilities=CAP_SYS_NICE CAP_IPC_LOCK CAP_NET_RAW CAP_NET_BIND_SERVICE
CapabilityBoundingSet=CAP_SYS_NICE CAP_IPC_LOCK CAP_NET_RAW CAP_NET_BIND_SERVICE
NoNewPrivileges=yes

[Install]
WantedBy=multi-user.target
";

/// The project folder of `runtime`.
#[must_use]
pub fn project_folder(runtime: &str) -> String {
    format!("{PROJECTS}/{runtime}")
}

/// The address that stands for every address of the computer in the family that the tools reach it
/// in, `computer` being the address that names it: every IPv6 address, `[::]`, for a computer named
/// by an IPv6 address, otherwise every IPv4 address, `0.0.0.0` (specification 34 TARGET-11,
/// "Reaching the runtime").
#[must_use]
pub fn every_address(computer: Option<IpAddr>) -> IpAddr {
    match computer {
        Some(IpAddr::V6(_)) => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        _ => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
    }
}

/// The control endpoint that a runtime listens on: `port` on `every` address of the computer
/// ([`every_address`]), such as `tls://0.0.0.0:9901` or `tls://[::]:9901`.
#[must_use]
pub fn listen_endpoint(every: IpAddr, port: u16) -> String {
    format!("tls://{}", SocketAddr::new(every, port))
}

/// The runtime's first `runtime.toml`: its name; the control endpoint on the network at `port`, with the
/// certificate that `trust-runtime tls generate` writes into the project's `.trust-runtime/tls/`
/// (specification 11 §6.8.0b); the control token; the web interface at `web_port`, both on `every`
/// address of the computer ([`every_address`]); discovery announced; and the settings that every
/// `runtime.toml` holds, as `trust-runtime new` writes them: the log at `info`, retained values kept
/// in a file, so that the service's warm restart keeps them, the watchdog off and the fault policy
/// `halt`.
#[must_use]
pub fn runtime_toml(runtime: &str, token: &str, every: IpAddr, port: u16, web_port: u16) -> String {
    let project = project_folder(runtime);
    let endpoint = listen_endpoint(every, port);
    let web = SocketAddr::new(every, web_port);
    format!(
        "# The first project of the runtime {runtime}, written by `trust-runtime computer install`\n\
         # (specification 34 TARGET-11). The tools deploy the program and its settings.\n\
         \n\
         [bundle]\n\
         version = 1\n\
         \n\
         [resource]\n\
         name = \"{runtime}\"\n\
         cycle_interval_ms = 10\n\
         \n\
         [runtime.control]\n\
         mode = \"production\"\n\
         endpoint = \"{endpoint}\"\n\
         auth_token = \"{token}\"\n\
         \n\
         [runtime.tls]\n\
         mode = \"self-managed\"\n\
         cert_path = \"{project}/.trust-runtime/tls/cert.pem\"\n\
         key_path = \"{project}/.trust-runtime/tls/key.pem\"\n\
         \n\
         [runtime.web]\n\
         listen = \"{web}\"\n\
         \n\
         [runtime.discovery]\n\
         enabled = true\n\
         advertise = true\n\
         \n\
         [runtime.log]\n\
         level = \"info\"\n\
         \n\
         [runtime.retain]\n\
         mode = \"file\"\n\
         path = \"retain.bin\"\n\
         save_interval_ms = 1000\n\
         \n\
         [runtime.watchdog]\n\
         enabled = false\n\
         timeout_ms = 5000\n\
         action = \"halt\"\n\
         \n\
         [runtime.fault]\n\
         policy = \"halt\"\n"
    )
}

/// The runtime's first `io.toml`, with the `loopback` driver, as `trust-runtime new` writes it on
/// a computer without known I/O.
#[must_use]
pub fn io_toml() -> String {
    render_io_toml(&IoConfigTemplate {
        drivers: vec![IoDriverTemplate {
            name: String::from("loopback"),
            params: toml::Value::Table(toml::map::Map::new()),
        }],
        safe_state: Vec::new(),
    })
}

/// The line of `~/.ssh/authorized_keys` that admits truST's key: the public key as OpenSSH writes
/// it, `ssh-ed25519 <base64>`, and the comment `truST <name of this computer>`. Characters that
/// would end the line or the comment are left out of the name.
#[must_use]
pub fn authorized_keys_line(public_key: &str, this_computer: &str) -> String {
    let name: String = this_computer
        .chars()
        .filter(|character| !character.is_control() && !character.is_whitespace())
        .collect();
    let name = if name.is_empty() {
        String::from("computer")
    } else {
        name
    };
    format!("{} truST {name}", public_key.trim())
}

/// A control token made from the operating system's secure random source as a pairing token is:
/// 32 bytes in unpadded URL-safe base64, 43 characters (specification 11 §6.9.6).
///
/// # Errors
///
/// The random source failed; no predictable token is made in its place.
pub fn make_token() -> Result<String, String> {
    make_token_with(&mut rand::rngs::SysRng)
}

fn make_token_with<R: TryRng>(rng: &mut R) -> Result<String, String> {
    let mut bytes = [0_u8; 32];
    rng.try_fill_bytes(&mut bytes)
        .map_err(|error| format!("the operating system's secure random source failed: {error}"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
