//! The encapsulation (CIP Networks Library, Volume 2, chapter 2; specification 50 §2 items 1 and
//! 2): the 24-byte header of every message, and the commands the driver sends.

use crate::wire::{u16_of, Reader, Writer};
use crate::Error;

/// The TCP port of EtherNet/IP's explicit messages.
pub const PORT: u16 = 44818;
/// The length of the header.
pub const HEADER_LEN: usize = 24;
/// The protocol version `RegisterSession` asks for (Volume 2, §2-4.4).
pub const PROTOCOL_VERSION: u16 = 1;

/// The commands (Volume 2, §2-4).
pub mod command {
    /// `ListIdentity`: who the device is, without a session.
    pub const LIST_IDENTITY: u16 = 0x0063;
    /// `RegisterSession`: opens a session.
    pub const REGISTER_SESSION: u16 = 0x0065;
    /// `UnRegisterSession`: ends it; it has no reply.
    pub const UNREGISTER_SESSION: u16 = 0x0066;
    /// `SendRRData`: a CIP request and its reply, unconnected.
    pub const SEND_RR_DATA: u16 = 0x006F;
}

/// The items of the common packet format (Volume 2, §2-6).
pub mod item {
    /// The null address item, which an unconnected message carries.
    pub const NULL_ADDRESS: u16 = 0x0000;
    /// The CIP identity item of a `ListIdentity` reply.
    pub const IDENTITY: u16 = 0x000C;
    /// The unconnected data item, which holds the CIP request or reply.
    pub const UNCONNECTED_DATA: u16 = 0x00B2;
}

/// The statuses of the header (Volume 2, §2-3), which [`crate::status::encapsulation`] names.
pub mod status {
    /// The command succeeded.
    pub const SUCCESS: u32 = 0x0000;
    /// The command is invalid or not supported.
    pub const INVALID_COMMAND: u32 = 0x0001;
    /// The receiver has no memory for the command.
    pub const INSUFFICIENT_MEMORY: u32 = 0x0002;
    /// The data are poorly formed or incorrect.
    pub const INCORRECT_DATA: u32 = 0x0003;
    /// The session handle is not one the receiver gave.
    pub const INVALID_SESSION: u32 = 0x0064;
    /// The length is not the command's.
    pub const INVALID_LENGTH: u32 = 0x0065;
    /// The protocol version is not one the receiver supports.
    pub const UNSUPPORTED_PROTOCOL: u32 = 0x0069;
}

/// The header of a message (Volume 2, §2-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// The command.
    pub command: u16,
    /// The bytes of data after the header.
    pub length: u16,
    /// The session handle, 0 without a session.
    pub session: u32,
    /// The status, 0 in a request.
    pub status: u32,
    /// The sender's context, which a reply echoes.
    pub context: [u8; 8],
    /// The options, always 0.
    pub options: u32,
}

impl Header {
    fn write(&self, w: &mut Writer<'_>) -> Result<(), Error> {
        w.u16(self.command)?;
        w.u16(self.length)?;
        w.u32(self.session)?;
        w.u32(self.status)?;
        w.bytes(&self.context)?;
        w.u32(self.options)
    }

    fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        let command = r.u16("the command")?;
        let length = r.u16("the length")?;
        let session = r.u32("the session handle")?;
        let status = r.u32("the status")?;
        let mut context = [0u8; 8];
        context.copy_from_slice(r.take(8, "the sender context")?);
        let options = r.u32("the options")?;
        Ok(Self {
            command,
            length,
            session,
            status,
            context,
            options,
        })
    }
}

/// Writes a message of `command` into `buf`: its header, and then what `data` writes, whose length
/// the header takes. The number of bytes written.
///
/// # Errors
///
/// [`Error::BufferTooSmall`] when the message does not fit, and what `data` refuses.
pub fn message(
    buf: &mut [u8],
    command: u16,
    session: u32,
    status: u32,
    context: [u8; 8],
    data: impl FnOnce(&mut Writer<'_>) -> Result<(), Error>,
) -> Result<usize, Error> {
    let mut w = Writer::new(buf);
    Header {
        command,
        length: 0,
        session,
        status,
        context,
        options: 0,
    }
    .write(&mut w)?;
    data(&mut w)?;
    let length = u16_of("the message's data", w.len() - HEADER_LEN)?;
    w.patch_u16(2, length);
    Ok(w.len())
}

/// `RegisterSession` (Volume 2, §2-4.4): protocol version 1 and options 0.
///
/// # Errors
///
/// [`Error::BufferTooSmall`] when `buf` is shorter than 28 bytes.
pub fn register_session(buf: &mut [u8], context: [u8; 8]) -> Result<usize, Error> {
    message(buf, command::REGISTER_SESSION, 0, 0, context, |w| {
        w.u16(PROTOCOL_VERSION)?;
        w.u16(0)
    })
}

/// `UnRegisterSession` (Volume 2, §2-4.5), which has no data and no reply.
///
/// # Errors
///
/// [`Error::BufferTooSmall`] when `buf` is shorter than 24 bytes.
pub fn unregister_session(buf: &mut [u8], session: u32, context: [u8; 8]) -> Result<usize, Error> {
    message(
        buf,
        command::UNREGISTER_SESSION,
        session,
        0,
        context,
        |_| Ok(()),
    )
}

/// `ListIdentity` (Volume 2, §2-4.2), which needs no session.
///
/// # Errors
///
/// [`Error::BufferTooSmall`] when `buf` is shorter than 24 bytes.
pub fn list_identity(buf: &mut [u8], context: [u8; 8]) -> Result<usize, Error> {
    message(buf, command::LIST_IDENTITY, 0, 0, context, |_| Ok(()))
}

/// `SendRRData` (Volume 2, §2-4.7) of the CIP request that `cip` writes: interface handle 0,
/// timeout 0, and the null address item and the unconnected data item (§2-6).
///
/// # Errors
///
/// [`Error::BufferTooSmall`] when the message does not fit, and what `cip` refuses.
pub fn send_rr_data(
    buf: &mut [u8],
    session: u32,
    context: [u8; 8],
    cip: impl FnOnce(&mut Writer<'_>) -> Result<(), Error>,
) -> Result<usize, Error> {
    message(buf, command::SEND_RR_DATA, session, 0, context, |w| {
        rr_items(w, cip)
    })
}

/// The data of a `SendRRData` message: interface handle 0, timeout 0, and two items, the null
/// address and the unconnected data that `cip` writes.
///
/// # Errors
///
/// What the writer and `cip` refuse.
pub fn rr_items(
    w: &mut Writer<'_>,
    cip: impl FnOnce(&mut Writer<'_>) -> Result<(), Error>,
) -> Result<(), Error> {
    w.u32(0)?;
    w.u16(0)?;
    w.u16(2)?;
    w.u16(item::NULL_ADDRESS)?;
    w.u16(0)?;
    w.u16(item::UNCONNECTED_DATA)?;
    w.counted_u16("the CIP message", cip).map(|_| ())
}

/// The length of the frame at the start of `bytes`, once its header has come: what a reader of
/// the stream waits for.
#[must_use]
pub fn frame_len(bytes: &[u8]) -> Option<usize> {
    let length = bytes.get(2..4)?;
    Some(HEADER_LEN + usize::from(u16::from_le_bytes([length[0], length[1]])))
}

/// The header and the data of the frame `frame`.
///
/// # Errors
///
/// [`Error::Truncated`] for a frame shorter than its header, and [`Error::Length`] when the header
/// gives another length than the bytes after it.
pub fn parse(frame: &[u8]) -> Result<(Header, &[u8]), Error> {
    let mut r = Reader::new(frame);
    let header = Header::read(&mut r)?;
    let data = r.rest();
    if usize::from(header.length) != data.len() {
        return Err(Error::Length {
            declared: usize::from(header.length),
            actual: data.len(),
        });
    }
    Ok((header, data))
}

/// The header and data of `frame`, a reply to `command`, checked: its command, and a status of 0.
fn reply(frame: &[u8], command: u16) -> Result<(Header, &[u8]), Error> {
    let (header, data) = parse(frame)?;
    if header.command != command {
        return Err(Error::Command {
            expected: command,
            actual: header.command,
        });
    }
    if header.status != status::SUCCESS {
        return Err(Error::Encapsulation {
            status: header.status,
        });
    }
    Ok((header, data))
}

/// The session handle that the reply `frame` to `RegisterSession` gives.
///
/// # Errors
///
/// The errors of [`parse`]; [`Error::Command`] and [`Error::Encapsulation`] for another reply or a
/// refusal; [`Error::Session`] for a handle of 0, which names no session.
pub fn registered(frame: &[u8]) -> Result<u32, Error> {
    let (header, _) = reply(frame, command::REGISTER_SESSION)?;
    if header.session == 0 {
        return Err(Error::Session {
            expected: 0,
            actual: 0,
        });
    }
    Ok(header.session)
}

/// The CIP reply that the reply `frame` to `SendRRData` in session `session` carries.
///
/// # Errors
///
/// The errors of [`parse`]; [`Error::Command`], [`Error::Encapsulation`] and [`Error::Session`]
/// for another reply, a refusal or another session; and those of [`unconnected_data`].
pub fn rr_data(frame: &[u8], session: u32) -> Result<&[u8], Error> {
    let (header, data) = reply(frame, command::SEND_RR_DATA)?;
    if header.session != session {
        return Err(Error::Session {
            expected: session,
            actual: header.session,
        });
    }
    unconnected_data(data)
}

/// The unconnected data item of the data of a `SendRRData` message, a request's or a reply's.
///
/// # Errors
///
/// [`Error::Truncated`] for data that end early, and [`Error::Malformed`] for items without the
/// unconnected data item.
pub fn unconnected_data(data: &[u8]) -> Result<&[u8], Error> {
    let mut r = Reader::new(data);
    r.u32("the interface handle")?;
    r.u16("the timeout")?;
    let count = r.u16("the item count")?;
    for _ in 0..count {
        let kind = r.u16("an item's type")?;
        let length = r.u16("an item's length")?;
        let bytes = r.take(usize::from(length), "an item's data")?;
        if kind == item::UNCONNECTED_DATA {
            return Ok(bytes);
        }
    }
    Err(Error::Malformed {
        what: "the items, which hold no unconnected data item,",
    })
}
