//! Specification 34 TARGET-11, "The service" and "Reaching the runtime": the files an install
//! writes on a computer, with the values the specification names.

use std::net::IpAddr;

use rand::TryRng;

use super::*;

/// What `every_address` gives a BeagleBone named by its USB address, `192.168.7.2`.
fn every_ipv4_address() -> IpAddr {
    every_address(Some("192.168.7.2".parse().expect("an IPv4 address")))
}

fn table(text: &str) -> toml::Table {
    text.parse::<toml::Table>().expect("valid TOML")
}

fn get<'a>(table: &'a toml::Table, path: &[&str]) -> &'a toml::Value {
    let (last, parents) = path.split_last().expect("a path");
    let mut current = table;
    for key in parents {
        current = current[*key].as_table().expect("a table");
    }
    &current[*last]
}

#[test]
fn the_first_runtime_toml_reaches_the_network_over_tls_with_the_token() {
    // TARGET-11: `tls://0.0.0.0:9901`, the port of a chip's control connection; the certificate
    // that `trust-runtime tls generate` writes into the project's `.trust-runtime/tls/`
    // (specification 11 §6.8.0b) under `mode = "self-managed"`; the token; discovery announced;
    // the runtime's name as the resource. Catches a loopback endpoint, which no other computer
    // reaches, a certificate path that `tls generate` does not write, and a missing token.
    let token = "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789-_AbCdE";
    let file = table(&runtime_toml(
        "plc",
        token,
        every_ipv4_address(),
        9901,
        8080,
    ));
    assert_eq!(get(&file, &["resource", "name"]).as_str(), Some("plc"));
    assert_eq!(
        get(&file, &["runtime", "control", "endpoint"]).as_str(),
        Some("tls://0.0.0.0:9901")
    );
    assert_eq!(
        get(&file, &["runtime", "control", "auth_token"]).as_str(),
        Some(token)
    );
    assert_eq!(
        get(&file, &["runtime", "tls", "mode"]).as_str(),
        Some("self-managed")
    );
    assert_eq!(
        get(&file, &["runtime", "tls", "cert_path"]).as_str(),
        Some("/var/opt/trust/plc/.trust-runtime/tls/cert.pem")
    );
    assert_eq!(
        get(&file, &["runtime", "tls", "key_path"]).as_str(),
        Some("/var/opt/trust/plc/.trust-runtime/tls/key.pem")
    );
    // The web interface on 8080, its default, for the first runtime (review of #1243).
    assert_eq!(
        get(&file, &["runtime", "web", "listen"]).as_str(),
        Some("0.0.0.0:8080")
    );
    assert_eq!(
        get(&file, &["runtime", "discovery", "enabled"]).as_bool(),
        Some(true)
    );
    assert_eq!(
        get(&file, &["runtime", "discovery", "advertise"]).as_bool(),
        Some(true)
    );
    // The service restarts warm (TARGET-11, "The service"), which keeps retained values only
    // when they are kept in a file.
    assert_eq!(
        get(&file, &["runtime", "retain", "mode"]).as_str(),
        Some("file")
    );
    // A further runtime of the computer listens on the port the install chose for it.
    let second = table(&runtime_toml(
        "line2",
        token,
        every_ipv4_address(),
        9902,
        8081,
    ));
    assert_eq!(
        get(&second, &["runtime", "control", "endpoint"]).as_str(),
        Some("tls://0.0.0.0:9902")
    );
    assert_eq!(
        get(&second, &["runtime", "tls", "cert_path"]).as_str(),
        Some("/var/opt/trust/line2/.trust-runtime/tls/cert.pem")
    );
    assert_eq!(
        get(&second, &["runtime", "web", "listen"]).as_str(),
        Some("0.0.0.0:8081")
    );
}

#[test]
fn the_first_project_loads_with_the_runtimes_own_loaders() {
    // TARGET-11, "Reaching the runtime": the service runs `trust-runtime run` on these two files,
    // so the runtime's loaders must take them as they are. Catches a `runtime.toml` without a
    // section that every `runtime.toml` holds (`[runtime.log]`, `[runtime.watchdog]` and
    // `[runtime.fault]` were missing on 17 December 2026, so the service could never start), and
    // a setting that loads as another value than the one written.
    let token = "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789-_AbCdE";
    let folder = trust_test_support::unique_temp_path("trust-computer-install-files");
    std::fs::create_dir_all(&folder).expect("a test folder");
    std::fs::write(
        folder.join("runtime.toml"),
        runtime_toml("plc", token, every_ipv4_address(), 9902, 8081),
    )
    .expect("runtime.toml");
    std::fs::write(folder.join("io.toml"), io_toml()).expect("io.toml");
    let runtime = crate::config::RuntimeConfig::load(folder.join("runtime.toml"));
    let io = crate::config::IoConfig::load(folder.join("io.toml"));
    let _ = std::fs::remove_dir_all(&folder);
    let runtime = runtime.expect("the runtime's loader takes the first runtime.toml");
    io.expect("the runtime's loader takes the first io.toml");
    assert_eq!(runtime.resource_name.as_str(), "plc");
    assert_eq!(
        runtime.control_endpoint.as_deref(),
        Some("tls://0.0.0.0:9902")
    );
    assert_eq!(runtime.control_auth_token.as_deref(), Some(token));
    assert_eq!(runtime.web.listen.as_str(), "0.0.0.0:8081");
    assert!(runtime.discovery.enabled && runtime.discovery.advertise);
    // As `trust-runtime new` writes them.
    assert_eq!(runtime.log_level.as_str(), "info");
    assert_eq!(runtime.retain_mode, crate::watchdog::RetainMode::File);
    assert!(!runtime.watchdog.enabled);
    assert_eq!(runtime.fault_policy, crate::watchdog::FaultPolicy::Halt);
}

#[test]
fn the_listeners_take_the_family_of_the_address_that_names_the_computer() {
    // TARGET-11, "Reaching the runtime": every IPv4 address, `0.0.0.0`, for a computer named by an
    // IPv4 address or by its host name, and every IPv6 address, `::`, for one named by an IPv6
    // address. Catches the IPv4 listener for an IPv6 computer, which the tools then cannot reach
    // (review of #1247), and an IPv6 listener for a computer named otherwise, which a computer
    // without IPv6 cannot bind.
    assert_eq!(every_ipv4_address().to_string(), "0.0.0.0");
    assert_eq!(every_address(None).to_string(), "0.0.0.0");
    let ipv6: IpAddr = "2001:db8::5".parse().expect("an IPv6 address");
    assert_eq!(every_address(Some(ipv6)).to_string(), "::");
}

#[test]
fn an_ipv6_computers_project_listens_on_every_ipv6_address_and_loads() {
    // TARGET-11, "Reaching the runtime": a computer named by an IPv6 address gets its control
    // endpoint at `tls://[::]:9901` and its web interface at `[::]:8080`, and the runtime's own
    // loaders take them as written. Catches `tls://0.0.0.0:9901` for that computer, which the
    // tools' `tls://[2001:db8::5]:9901` never reaches, and an IPv6 address without its brackets,
    // which the loader refuses.
    let token = "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789-_AbCdE";
    let every = every_address(Some("2001:db8::5".parse().expect("an IPv6 address")));
    let text = runtime_toml("plc", token, every, 9901, 8080);
    let file = table(&text);
    assert_eq!(
        get(&file, &["runtime", "control", "endpoint"]).as_str(),
        Some("tls://[::]:9901")
    );
    assert_eq!(
        get(&file, &["runtime", "web", "listen"]).as_str(),
        Some("[::]:8080")
    );
    let folder = trust_test_support::unique_temp_path("trust-computer-install-ipv6");
    std::fs::create_dir_all(&folder).expect("a test folder");
    std::fs::write(folder.join("runtime.toml"), text).expect("runtime.toml");
    let runtime = crate::config::RuntimeConfig::load(folder.join("runtime.toml"));
    let _ = std::fs::remove_dir_all(&folder);
    let runtime = runtime.expect("the runtime's loader takes the IPv6 runtime.toml");
    assert_eq!(runtime.control_endpoint.as_deref(), Some("tls://[::]:9901"));
    assert_eq!(runtime.web.listen.as_str(), "[::]:8080");
}

#[test]
fn the_first_io_toml_is_the_loopback_driver() {
    // TARGET-11: an `io.toml` with the `loopback` driver, as `trust-runtime new` writes it.
    let file = table(&io_toml());
    assert_eq!(get(&file, &["io", "driver"]).as_str(), Some("loopback"));
}

#[test]
fn the_unit_runs_each_runtime_as_trust_with_the_drivers_capabilities_only() {
    // TARGET-11, "The service": `trust-runtime run --project /var/opt/trust/<runtime> --restart
    // warm` as `trust`, started at boot and again when it stops, with CAP_SYS_NICE,
    // CAP_IPC_LOCK, CAP_NET_RAW and CAP_NET_BIND_SERVICE and no other capability, its files
    // readable by the group `trust`. Catches a unit that runs as root, grants a capability more,
    // or does not start at boot.
    let lines: Vec<&str> = UNIT.lines().collect();
    for expected in [
        "User=trust",
        "Group=trust",
        "ExecStart=/usr/local/bin/trust-runtime run --project /var/opt/trust/%i --restart warm",
        "Restart=always",
        "UMask=0027",
        "WantedBy=multi-user.target",
    ] {
        assert!(lines.contains(&expected), "the unit lacks `{expected}`");
    }
    let granted = |key: &str| -> Vec<&str> {
        let line = lines
            .iter()
            .find_map(|line| line.strip_prefix(key))
            .unwrap_or_else(|| panic!("the unit lacks {key}"));
        let mut capabilities: Vec<&str> = line.split_whitespace().collect();
        capabilities.sort_unstable();
        capabilities
    };
    let drivers = vec![
        "CAP_IPC_LOCK",
        "CAP_NET_BIND_SERVICE",
        "CAP_NET_RAW",
        "CAP_SYS_NICE",
    ];
    assert_eq!(granted("AmbientCapabilities="), drivers);
    assert_eq!(granted("CapabilityBoundingSet="), drivers);
    assert!(!UNIT.contains("User=root"));
    assert_eq!(UNIT_FILE, "/etc/systemd/system/trust-runtime@.service");
    assert_eq!(project_folder("plc"), "/var/opt/trust/plc");
}

#[test]
fn the_authorized_keys_line_names_this_computer_after_trust() {
    // TARGET-11, "Signing in": the comment `truST <name of this computer>`. A name with a space
    // or a newline would end the comment or the line, so those characters are left out.
    let key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIGtpbGxlcmtleWZvcnRydXN0dGVzdHNvbmx5MDAw";
    assert_eq!(
        authorized_keys_line(key, "engineering-pc"),
        format!("{key} truST engineering-pc")
    );
    assert_eq!(
        authorized_keys_line(&format!("{key}\n"), "two words\nx"),
        format!("{key} truST twowordsx")
    );
}

#[test]
fn a_token_is_32_secure_bytes_in_url_safe_base64() {
    // Specification 11 §6.9.6: 32 bytes in unpadded URL-safe base64 are 43 characters of
    // `A-Z a-z 0-9 - _`. Two tokens differ. Catches a padded, shortened or repeated token.
    let first = make_token().expect("a token");
    let second = make_token().expect("a token");
    assert_eq!(first.len(), 43);
    assert!(first
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'));
    assert_ne!(first, second);
}

struct FailingRng;

impl TryRng for FailingRng {
    type Error = std::io::Error;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        Err(std::io::Error::other("entropy unavailable"))
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        Err(std::io::Error::other("entropy unavailable"))
    }

    fn try_fill_bytes(&mut self, _destination: &mut [u8]) -> Result<(), Self::Error> {
        Err(std::io::Error::other("entropy unavailable"))
    }
}

#[test]
fn a_failing_random_source_makes_no_token() {
    // Specification 11 §6.9.6: a runtime whose source gives no random bytes refuses rather than
    // use predictable ones; so does the install. Catches a token of zero bytes.
    assert_eq!(
        make_token_with(&mut FailingRng),
        Err(String::from(
            "the operating system's secure random source failed: entropy unavailable"
        ))
    );
}
