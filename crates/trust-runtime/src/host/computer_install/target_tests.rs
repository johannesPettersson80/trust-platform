//! Specification 34 TARGET-11, "Command line" and "The service": `--ssh <user>@<computer>[:<port>]`
//! and a runtime's name.

use super::*;

#[test]
fn ssh_takes_a_user_a_computer_and_a_port() {
    // `--ssh <user>@<computer>[:<port>]`, the port 22 when none is given; an IPv6 address in
    // brackets. Catches an IPv6 address split at its first colon.
    let target = SshTarget::parse("debian@192.168.7.2").unwrap();
    assert_eq!(
        target,
        SshTarget {
            user: String::from("debian"),
            computer: String::from("192.168.7.2"),
            port: 22,
        }
    );
    assert_eq!(target.host_pattern(), "192.168.7.2");
    assert_eq!(target.address(), Some("192.168.7.2".parse().unwrap()));
    let named = SshTarget::parse("pi@plc-line-2.local:2222").unwrap();
    assert_eq!(named.computer, "plc-line-2.local");
    assert_eq!(named.port, 2222);
    assert_eq!(named.host_pattern(), "[plc-line-2.local]:2222");
    assert_eq!(named.address(), None);
    let ipv6 = SshTarget::parse("root@[fe80::1]:22").unwrap();
    assert_eq!(ipv6.computer, "fe80::1");
    assert_eq!(ipv6.port, 22);
    assert_eq!(SshTarget::parse("root@[fe80::1]").unwrap().port, 22);
}

#[test]
fn ssh_refuses_what_ssh_cannot_carry() {
    // A user or a computer with a space, a quote or a semicolon would reach a message or a
    // script; a port of 0 or above 65535 reaches no server.
    for refused in [
        "192.168.7.2",
        "@192.168.7.2",
        "de bian@192.168.7.2",
        "-oProxyCommand@host",
        "debian@",
        "debian@host;reboot",
        "debian@host:0",
        "debian@host:65536",
        "debian@host:ssh",
        "debian@[fe80::1",
        "debian@[not-an-address]",
        "debian@-host",
    ] {
        assert!(SshTarget::parse(refused).is_err(), "{refused}");
    }
}

#[test]
fn a_runtimes_name_is_letters_digits_and_underscores_beginning_with_a_letter() {
    // TARGET-11, "The service": 1 to 32 ASCII letters, digits and underscores beginning with a
    // letter; `plc` when none is given. It names a systemd instance, a folder and the resource.
    assert_eq!(DEFAULT_RUNTIME, "plc");
    for accepted in ["plc", "Line_2", "a", "a234567890123456789012345678901b"] {
        assert_eq!(check_runtime_name(accepted), Ok(()), "{accepted}");
    }
    for refused in [
        "",
        "2plc",
        "_plc",
        "line-2",
        "line 2",
        "a2345678901234567890123456789012x",
        "../etc",
        "plc;reboot",
        "plcé",
    ] {
        assert!(check_runtime_name(refused).is_err(), "{refused}");
    }
    assert_eq!(
        check_runtime_name("line-2"),
        Err(String::from(
            "A runtime's name has 1 to 32 letters, digits and underscores, and starts with a \
             letter. `line-2` does not fit."
        ))
    );
}

#[test]
fn a_release_version_is_a_safe_folder_name() {
    // A version names a folder in a root script: digits first, then letters, digits, `.`, `+`
    // and `-` only.
    for accepted in ["0.46.0", "0.47.0-rc.1", "1.0.0+build.5"] {
        assert!(is_release_version(accepted), "{accepted}");
    }
    for refused in [
        "",
        "runtime",
        "runtime-0.44.0",
        "0.46.0;reboot",
        "0.46.0 x",
        "../0.46.0",
    ] {
        assert!(!is_release_version(refused), "{refused}");
    }
    assert_eq!(CONTROL_PORT, 9901);
    assert_eq!(SSH_PORT, 22);
}
