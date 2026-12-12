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
            connect_entry(entry).map_err(|(shown, error)| refused("connect", &shown, &error))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let listen = listen
        .unwrap_or_default()
        .iter()
        .map(|entry| {
            listen_entry(match entry {
                ListenSetting::Port(port) => ListenValue::Port(*port),
                ListenSetting::Interface(text) => ListenValue::Text(text),
                ListenSetting::Other(value) => ListenValue::Other(value.to_string()),
            })
            .map_err(|(shown, error)| refused("listen", &shown, &error))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SocketAllowList::new(connect, listen))
}

/// A `listen` entry as a reader of the lists finds it, in `runtime.toml` or in a `config.set`.
pub(crate) enum ListenValue<'a> {
    /// A port, which allows it on every interface.
    Port(i64),
    /// A text, `<IPv4 address>:<port>`.
    Text(&'a str),
    /// A value of another kind, shown as it is written.
    Other(String),
}

/// A refused entry: the entry as its refusal shows it, and why.
pub(crate) type Refusal = (String, EntryError);

/// A `connect` entry, `<host>:<port>`, trimmed as in the file's other lists and checked
/// (specification 49 §3 items 1 and 4).
pub(crate) fn connect_entry(text: &str) -> Result<ConnectEntry, Refusal> {
    text.trim()
        .parse()
        .map_err(|error| (format!("'{text}'"), error))
}

/// A `listen` entry: a port on every interface, or `<IPv4 address>:<port>` trimmed and checked
/// (specification 49 §3 items 3 and 4).
pub(crate) fn listen_entry(value: ListenValue<'_>) -> Result<ListenEntry, Refusal> {
    match value {
        ListenValue::Port(port) => {
            ListenEntry::every_interface(port).map_err(|error| (port.to_string(), error))
        }
        ListenValue::Text(text) => text
            .trim()
            .parse()
            .map_err(|error| (format!("'{text}'"), error)),
        ListenValue::Other(shown) => Err((shown, EntryError::BadListen)),
    }
}

fn refused(list: &str, entry: &str, error: &EntryError) -> RuntimeError {
    RuntimeError::InvalidConfig(format!("runtime.sockets.{list} entry {entry}: {error}").into())
}

#[cfg(test)]
mod tests;
