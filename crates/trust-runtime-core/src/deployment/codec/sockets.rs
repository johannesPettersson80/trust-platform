//! The bytes of the record's sockets section (specification 34 §5.1.1, section 11): the `connect`
//! and `listen` lists of `[runtime.sockets]`, which a chip's TCP and UDP blocks may reach
//! (specification 49 §3), since a chip never reads `runtime.toml`.

use super::Reader;
use crate::deployment::DeploymentRecordError as Error;
use crate::sockets::{ConnectEntry, ConnectHost, ListenEntry, SocketAllowList};
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::net::Ipv4Addr;

/// One `listen` entry's bytes: its port and its address.
const LISTEN_ENTRY_BYTES: usize = 2 + 4;
/// The fewest bytes one `connect` entry takes: its port and a host of one byte.
const CONNECT_ENTRY_MIN_BYTES: usize = 2 + 1 + 1;

/// The host of a `connect` entry as `config.get` gives it (specification 49 §3 item 5).
fn host_text(entry: &ConnectEntry) -> String {
    match &entry.host {
        ConnectHost::Address(address) => address.to_string(),
        ConnectHost::Network { first, prefix } => alloc::format!("{first}/{prefix}"),
        ConnectHost::Name(name) => name.clone(),
    }
}

/// The length of section 11's payload in bytes, exactly what [`encode`] writes.
pub(super) fn encoded_len(lists: &SocketAllowList) -> usize {
    let connect = lists.connect().iter().fold(2usize, |bytes, entry| {
        bytes.saturating_add(2 + 1 + host_text(entry).len())
    });
    connect.saturating_add(2 + lists.listen().len().saturating_mul(LISTEN_ENTRY_BYTES))
}

/// Writes section 11's payload.
///
/// # Errors
///
/// More than 65,535 entries in a list, or a host longer than 255 bytes.
pub(super) fn encode(lists: &SocketAllowList, out: &mut Vec<u8>) -> Result<(), Error> {
    let connect =
        u16::try_from(lists.connect().len()).map_err(|_| Error::Field("the connect count"))?;
    let listen =
        u16::try_from(lists.listen().len()).map_err(|_| Error::Field("the listen count"))?;
    out.extend_from_slice(&connect.to_le_bytes());
    for entry in lists.connect() {
        let host = host_text(entry);
        let length = u8::try_from(host.len()).map_err(|_| Error::Field("a socket entry's host"))?;
        out.extend_from_slice(&entry.port.to_le_bytes());
        out.push(length);
        out.extend_from_slice(host.as_bytes());
    }
    out.extend_from_slice(&listen.to_le_bytes());
    for entry in lists.listen() {
        out.extend_from_slice(&entry.port.to_le_bytes());
        out.extend_from_slice(&entry.address.unwrap_or(Ipv4Addr::UNSPECIFIED).octets());
    }
    Ok(())
}

/// Reads section 11's payload.
///
/// # Errors
///
/// A count the payload does not hold, a port of 0, a host or an address that `runtime.toml`
/// refuses in its list (specification 49 §3 items 1, 3 and 4), or a host not written as
/// `config.get` gives it, such as one in capitals or with a final dot.
pub(super) fn read(reader: &mut Reader<'_>) -> Result<SocketAllowList, Error> {
    let count = usize::from(reader.u16()?);
    let mut connect = reserve(reader, count, CONNECT_ENTRY_MIN_BYTES)?;
    for _ in 0..count {
        let port = reader.u16()?;
        let length = usize::from(reader.u8()?);
        let host = core::str::from_utf8(reader.take(length)?)
            .map_err(|_| Error::Field("a socket entry's host"))?;
        let entry: ConnectEntry = alloc::format!("{host}:{port}")
            .parse()
            .map_err(|_| Error::Field("a connect entry"))?;
        // Only the form `config.get` gives reads back as itself: no capitals, no final dot, a
        // network by its first address.
        if host_text(&entry) != host {
            return Err(Error::Field("a connect entry"));
        }
        connect.push(entry);
    }
    let count = usize::from(reader.u16()?);
    let mut listen = reserve(reader, count, LISTEN_ENTRY_BYTES)?;
    for _ in 0..count {
        let port = reader.u16()?;
        let address = Ipv4Addr::from(reader.array::<4>()?);
        let entry = if address.is_unspecified() {
            ListenEntry::every_interface(i64::from(port))
        } else {
            alloc::format!("{address}:{port}").parse()
        };
        listen.push(entry.map_err(|_| Error::Field("a listen entry"))?);
    }
    Ok(SocketAllowList::new(connect, listen))
}

/// An empty list for `count` entries of at least `bytes` each, refused when the payload left
/// cannot hold them, so that a damaged count reserves nothing.
fn reserve<T>(reader: &Reader<'_>, count: usize, bytes: usize) -> Result<Vec<T>, Error> {
    if count.saturating_mul(bytes) > reader.remaining() {
        return Err(Error::Truncated);
    }
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(count)
        .map_err(|_| Error::Memory)?;
    Ok(entries)
}
