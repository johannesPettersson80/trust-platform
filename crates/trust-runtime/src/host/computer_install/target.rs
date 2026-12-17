//! The computer and the runtime that an install names (specification 34 TARGET-11, "Command line"
//! and "The service").

use std::net::{IpAddr, Ipv6Addr};

/// The SSH port when `--ssh` names none.
pub const SSH_PORT: u16 = 22;

/// The runtime's name when `--name` gives none.
pub const DEFAULT_RUNTIME: &str = "plc";

/// The port of the runtime's control endpoint on the network, the port of a chip's control
/// connection on the network (TARGET-02).
pub const CONTROL_PORT: u16 = 9901;

/// The port of the first runtime's web interface, the default of `[runtime.web] listen`
/// (specification 11).
pub const WEB_PORT: u16 = 8080;

/// Who signs in where: `<user>@<computer>[:<port>]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SshTarget {
    /// The user who signs in.
    pub user: String,
    /// The computer: a host name, an IPv4 address or an IPv6 address, without brackets.
    pub computer: String,
    /// The SSH server's port.
    pub port: u16,
}

impl SshTarget {
    /// Parses `<user>@<computer>[:<port>]`. An IPv6 address is written in brackets,
    /// `debian@[fe80::1]:22`; the port is 22 when none is given.
    ///
    /// # Errors
    ///
    /// A text of another shape, a user name or a host name that SSH cannot carry, or a port that
    /// is not 1 to 65535, with the reason in words.
    pub fn parse(text: &str) -> Result<Self, String> {
        let shape = || format!("--ssh takes <user>@<computer>[:<port>], not `{text}`");
        let (user, rest) = text.split_once('@').ok_or_else(shape)?;
        if !is_user_name(user) {
            return Err(format!(
                "`{user}` is no user name: a user name is 1 to 32 letters, digits, dots, \
                 underscores and hyphens, not beginning with a hyphen"
            ));
        }
        let (computer, port) = if let Some(bracketed) = rest.strip_prefix('[') {
            let (address, after) = bracketed.split_once(']').ok_or_else(shape)?;
            let address: Ipv6Addr = address.parse().map_err(|_| shape())?;
            let port = match after {
                "" => SSH_PORT,
                _ => parse_port(after.strip_prefix(':').ok_or_else(shape)?)?,
            };
            (address.to_string(), port)
        } else {
            match rest.split_once(':') {
                Some((computer, port)) => (computer.to_string(), parse_port(port)?),
                None => (rest.to_string(), SSH_PORT),
            }
        };
        if !is_computer(&computer) {
            return Err(format!(
                "`{computer}` is no computer: name it by its host name, its IPv4 address or its \
                 IPv6 address in brackets"
            ));
        }
        Ok(Self {
            user: user.to_string(),
            computer,
            port,
        })
    }

    /// The computer's address, when it is named by one.
    #[must_use]
    pub fn address(&self) -> Option<IpAddr> {
        self.computer.parse().ok()
    }

    /// How the known-hosts file and the messages name the computer: `<computer>` on port 22,
    /// otherwise `[<computer>]:<port>`, as OpenSSH writes it.
    #[must_use]
    pub fn host_pattern(&self) -> String {
        if self.port == SSH_PORT {
            self.computer.clone()
        } else {
            format!("[{}]:{}", self.computer, self.port)
        }
    }
}

fn parse_port(text: &str) -> Result<u16, String> {
    text.parse::<u16>()
        .ok()
        .filter(|port| *port != 0)
        .ok_or_else(|| format!("`{text}` is no SSH port: a port is 1 to 65535"))
}

/// A user name that SSH carries and that the messages may show: 1 to 32 ASCII letters, digits,
/// dots, underscores and hyphens, not beginning with a hyphen.
fn is_user_name(text: &str) -> bool {
    (1..=32).contains(&text.len())
        && !text.starts_with('-')
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

/// An IP address or a host name of labels of 1 to 63 ASCII letters, digits and hyphens, neither
/// first nor last a hyphen, 253 characters at most.
fn is_computer(text: &str) -> bool {
    if text.parse::<IpAddr>().is_ok() {
        return true;
    }
    (1..=253).contains(&text.len())
        && text.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

/// Checks a runtime's name: 1 to 32 ASCII letters, digits and underscores beginning with a letter.
/// It names the service's instance, the project folder and the resource.
///
/// # Errors
///
/// Any other name, with the rule in words.
pub fn check_runtime_name(name: &str) -> Result<(), String> {
    let mut bytes = name.bytes();
    let first_is_letter = bytes.next().is_some_and(|byte| byte.is_ascii_alphabetic());
    if first_is_letter
        && name.len() <= 32
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        Ok(())
    } else {
        Err(format!(
            "a runtime's name is 1 to 32 ASCII letters, digits and underscores beginning with a \
             letter, not `{name}`"
        ))
    }
}

/// A release version as the scripts may name it in a folder: ASCII letters, digits, dots, plus
/// signs and hyphens, as `0.46.0` or `0.47.0-rc.1`.
#[must_use]
pub fn is_release_version(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'+' | b'-'))
        && text
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
#[path = "target_tests.rs"]
mod tests;
