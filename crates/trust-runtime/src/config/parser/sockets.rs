//! `[runtime.sockets]` of `runtime.toml`: what the program's socket blocks may reach (specification
//! 49 §3), read into the allow-list that the runtime checks each block against.

use schemars::JsonSchema;
use serde::Deserialize;
use trust_runtime_core::sockets::{ConnectEntry, EntryError, ListenEntry, SocketAllowList};

use crate::error::RuntimeError;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SocketsSection {
    /// The hosts and ports that the program's TCP clients may connect to and its UDP sockets may
    /// send to, each written `"<host>:<port>"`. The host is an IPv4 address; a network written
    /// with its first address and its prefix length, such as `10.0.1.0/24`, or `0.0.0.0/0` for
    /// every address; or a host name, in any case. A broadcast address is reached only through an
    /// entry that names it, and a multicast address never. Absent: none.
    connect: Option<Vec<String>>,
    /// The local ports that the program's TCP servers may listen on and its UDP sockets may
    /// receive on: a port alone allows it on every interface, and `"<IPv4 address>:<port>"` only
    /// on the interface with that address. Absent: none.
    listen: Option<Vec<ListenSetting>>,
}

/// A `listen` entry: a port, or the text `"<IPv4 address>:<port>"`. A value of another kind is
/// kept, so that its refusal names the list and says what to write, as a malformed entry's does
/// (specification 49 §3 item 4).
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(untagged)]
enum ListenSetting {
    Port(i64),
    Interface(String),
    #[schemars(skip)]
    Other(toml::Value),
}

/// The lists of `section`. An absent section, like an absent or empty list, allows nothing. Each
/// entry is trimmed, as in the file's other lists, and a malformed one is refused, naming its list
/// and itself (specification 49 §3 item 4).
pub(super) fn allow_list(section: Option<SocketsSection>) -> Result<SocketAllowList, RuntimeError> {
    let Some(SocketsSection { connect, listen }) = section else {
        return Ok(SocketAllowList::default());
    };
    let connect = connect
        .unwrap_or_default()
        .iter()
        .map(|entry| {
            entry
                .trim()
                .parse::<ConnectEntry>()
                .map_err(|error| refused("connect", &format!("'{entry}'"), &error))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let listen = listen
        .unwrap_or_default()
        .iter()
        .map(|entry| match entry {
            ListenSetting::Port(port) => ListenEntry::every_interface(*port)
                .map_err(|error| refused("listen", &port.to_string(), &error)),
            ListenSetting::Interface(text) => text
                .trim()
                .parse::<ListenEntry>()
                .map_err(|error| refused("listen", &format!("'{text}'"), &error)),
            ListenSetting::Other(value) => Err(refused(
                "listen",
                &value.to_string(),
                &EntryError::BadListen,
            )),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SocketAllowList::new(connect, listen))
}

fn refused(list: &str, entry: &str, error: &EntryError) -> RuntimeError {
    RuntimeError::InvalidConfig(format!("runtime.sockets.{list} entry {entry}: {error}").into())
}

#[cfg(test)]
mod tests;
