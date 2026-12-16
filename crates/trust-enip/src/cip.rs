//! The Message Router's requests and replies (CIP Networks Library, Volume 1, chapter 2),
//! `Unconnected_Send` through the backplane to a slot (chapter 3) and `Multiple_Service_Packet`
//! (Appendix A); specification 50 §2 items 3, 4 and 7.

use crate::path::{self, Segment};
use crate::wire::{u16_of, Reader, Writer};
use crate::Error;

/// The services the driver sends.
pub mod service {
    /// `Get_Attribute_All` (Appendix A).
    pub const GET_ATTRIBUTE_ALL: u8 = 0x01;
    /// `Multiple_Service_Packet` (Appendix A).
    pub const MULTIPLE_SERVICE_PACKET: u8 = 0x0A;
    /// Logix `Read Tag` (1756-PM020).
    pub const READ_TAG: u8 = 0x4C;
    /// Logix `Write Tag`.
    pub const WRITE_TAG: u8 = 0x4D;
    /// Logix `Read Tag Fragmented`; the Connection Manager's `Unconnected_Send` has the same code.
    pub const READ_TAG_FRAGMENTED: u8 = 0x52;
    /// Logix `Write Tag Fragmented`.
    pub const WRITE_TAG_FRAGMENTED: u8 = 0x53;
    /// The Connection Manager's `Unconnected_Send` (chapter 3).
    pub const UNCONNECTED_SEND: u8 = 0x52;
    /// The bit a reply sets in its request's service.
    pub const REPLY: u8 = 0x80;
}

/// The Connection Manager's path: class 6, instance 1.
pub const CONNECTION_MANAGER: [u8; 4] = [0x20, 0x06, 0x24, 0x01];
/// The Message Router's path: class 2, instance 1.
pub const MESSAGE_ROUTER: [u8; 4] = [0x20, 0x02, 0x24, 0x01];
/// The Identity object's first instance: class 1, instance 1.
pub const IDENTITY: [u8; 4] = [0x20, 0x01, 0x24, 0x01];
/// `Unconnected_Send`'s priority and tick time: normal priority, 1,024 ms a tick.
pub const PRIORITY_TICK: u8 = 0x0A;
/// `Unconnected_Send`'s time-out in ticks: about 5 s.
pub const TIMEOUT_TICKS: u8 = 0x05;

/// Writes a request: `service`, the size in words of the path that `path` writes, the path, and
/// then what `data` writes.
///
/// # Errors
///
/// [`Error::BufferTooSmall`] when it does not fit, [`Error::TooLarge`] for a path above 255 words,
/// and what `path` and `data` refuse.
pub fn request(
    w: &mut Writer<'_>,
    service: u8,
    path: impl FnOnce(&mut Writer<'_>) -> Result<(), Error>,
    data: impl FnOnce(&mut Writer<'_>) -> Result<(), Error>,
) -> Result<(), Error> {
    w.u8(service)?;
    let at = w.len();
    w.u8(0)?;
    path(w)?;
    let bytes = w.len() - at - 1;
    let words = u8::try_from(bytes / 2).map_err(|_| Error::TooLarge {
        what: "the path",
        size: bytes,
        max: 510,
    })?;
    w.patch_u8(at, words);
    data(w)
}

/// A reply of the Message Router.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reply<'a> {
    /// The service it answers, with bit 7 set.
    pub service: u8,
    /// The general status (Appendix B).
    pub status: u8,
    /// The extended status, its words low byte first.
    pub ext: &'a [u8],
    /// The reply's data.
    pub data: &'a [u8],
}

impl<'a> Reply<'a> {
    /// The reply in `bytes`.
    ///
    /// # Errors
    ///
    /// [`Error::Truncated`] for bytes shorter than the reply's fields, and [`Error::Malformed`]
    /// for a service without bit 7.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        let mut r = Reader::new(bytes);
        let service = r.u8("the reply's service")?;
        if service & service::REPLY == 0 {
            return Err(Error::Malformed {
                what: "the reply's service",
            });
        }
        r.u8("the reserved byte")?;
        let status = r.u8("the general status")?;
        let words = r.u8("the size of the extended status")?;
        let ext = r.take(usize::from(words) * 2, "the extended status")?;
        Ok(Self {
            service,
            status,
            ext,
            data: r.rest(),
        })
    }

    /// The reply in `bytes`, checked to answer `request`.
    ///
    /// # Errors
    ///
    /// Those of [`Self::parse`], and [`Error::Service`] for a reply to another service.
    pub fn answering(bytes: &'a [u8], request: u8) -> Result<Self, Error> {
        let reply = Self::parse(bytes)?;
        let expected = request | service::REPLY;
        if reply.service != expected {
            return Err(Error::Service {
                expected,
                actual: reply.service,
            });
        }
        Ok(reply)
    }

    /// The first word of the extended status, 0 without one.
    #[must_use]
    pub fn ext_status(&self) -> u16 {
        match self.ext {
            [low, high, ..] => u16::from_le_bytes([*low, *high]),
            _ => 0,
        }
    }
}

/// Writes a reply to `request`: its service with bit 7 set, the general status `status`, the
/// extended status `ext`, and then what `data` writes.
///
/// # Errors
///
/// [`Error::BufferTooSmall`] when it does not fit, and what `data` refuses.
pub fn write_reply(
    w: &mut Writer<'_>,
    request: u8,
    status: u8,
    ext: &[u16],
    data: impl FnOnce(&mut Writer<'_>) -> Result<(), Error>,
) -> Result<(), Error> {
    w.u8(request | service::REPLY)?;
    w.u8(0)?;
    w.u8(status)?;
    w.u8(u8::try_from(ext.len()).map_err(|_| Error::TooLarge {
        what: "the extended status",
        size: ext.len() * 2,
        max: 510,
    })?)?;
    for word in ext {
        w.u16(*word)?;
    }
    data(w)
}

/// A request to the Message Router, as a controller reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request<'a> {
    /// The service.
    pub service: u8,
    /// The path.
    pub path: &'a [u8],
    /// The request's data.
    pub data: &'a [u8],
}

impl<'a> Request<'a> {
    /// The request in `bytes`.
    ///
    /// # Errors
    ///
    /// [`Error::Truncated`] for bytes shorter than its fields.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        let mut r = Reader::new(bytes);
        let service = r.u8("the service")?;
        let words = r.u8("the path's size")?;
        let path = r.take(usize::from(words) * 2, "the path")?;
        Ok(Self {
            service,
            path,
            data: r.rest(),
        })
    }
}

/// Writes `Unconnected_Send` to the Connection Manager, which carries the request that `embedded`
/// writes through the backplane, port 1, to `slot` (chapter 3; §C-1.4.1).
///
/// # Errors
///
/// [`Error::BufferTooSmall`] when it does not fit, and what `embedded` refuses.
pub fn unconnected_send(
    w: &mut Writer<'_>,
    slot: u8,
    embedded: impl FnOnce(&mut Writer<'_>) -> Result<(), Error>,
) -> Result<(), Error> {
    request(
        w,
        service::UNCONNECTED_SEND,
        |w| w.bytes(&CONNECTION_MANAGER),
        |w| {
            w.u8(PRIORITY_TICK)?;
            w.u8(TIMEOUT_TICKS)?;
            let size = w.counted_u16("the embedded request", embedded)?;
            if size % 2 == 1 {
                w.u8(0)?;
            }
            w.u8(1)?;
            w.u8(0)?;
            w.u8(1)?;
            w.u8(slot)
        },
    )
}

/// An `Unconnected_Send` as the module that routes it reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Routed<'a> {
    /// The embedded request.
    pub embedded: &'a [u8],
    /// The route path.
    pub route: &'a [u8],
}

impl<'a> Routed<'a> {
    /// The embedded request and the route of `request`, an `Unconnected_Send` to the Connection
    /// Manager.
    ///
    /// # Errors
    ///
    /// [`Error::Service`] and [`Error::Malformed`] for another request, and [`Error::Truncated`]
    /// for data shorter than its fields.
    pub fn parse(request: &Request<'a>) -> Result<Self, Error> {
        if request.service != service::UNCONNECTED_SEND {
            return Err(Error::Service {
                expected: service::UNCONNECTED_SEND,
                actual: request.service,
            });
        }
        if request.path != CONNECTION_MANAGER {
            return Err(Error::Malformed {
                what: "the Connection Manager's path",
            });
        }
        let mut r = Reader::new(request.data);
        r.u8("the priority and tick time")?;
        r.u8("the time-out ticks")?;
        let size = usize::from(r.u16("the embedded request's size")?);
        let embedded = r.take(size, "the embedded request")?;
        if size % 2 == 1 {
            r.u8("the pad byte")?;
        }
        let words = r.u8("the route's size")?;
        r.u8("the reserved byte")?;
        let route = r.take(usize::from(words) * 2, "the route")?;
        Ok(Self { embedded, route })
    }

    /// The slot that the route names on the backplane, port 1; none for another route.
    #[must_use]
    pub fn slot(&self) -> Option<u8> {
        let mut segments = path::segments(self.route);
        match (segments.next(), segments.next()) {
            (
                Some(Ok(Segment::Port {
                    port: 1,
                    link: [slot],
                })),
                None,
            ) => Some(*slot),
            _ => None,
        }
    }
}

/// Writes `Multiple_Service_Packet` to the Message Router (Appendix A) of `count` requests, each
/// written by `each` with its index: the count, each request's offset from the count, and the
/// requests.
///
/// # Errors
///
/// [`Error::BufferTooSmall`] when it does not fit, and what `each` refuses.
pub fn multiple_service(
    w: &mut Writer<'_>,
    count: u16,
    mut each: impl FnMut(usize, &mut Writer<'_>) -> Result<(), Error>,
) -> Result<(), Error> {
    request(
        w,
        service::MULTIPLE_SERVICE_PACKET,
        |w| w.bytes(&MESSAGE_ROUTER),
        |w| {
            let start = w.len();
            w.u16(count)?;
            for _ in 0..count {
                w.u16(0)?;
            }
            for index in 0..usize::from(count) {
                let offset = u16_of("a request's offset", w.len() - start)?;
                w.patch_u16(start + 2 + index * 2, offset);
                each(index, w)?;
            }
            Ok(())
        },
    )
}

/// The parts of a `Multiple_Service_Packet`'s data, a request's or a reply's: the count, the
/// offsets, and each part between its offset and the next.
#[derive(Debug, Clone, Copy)]
pub struct Parts<'a> {
    data: &'a [u8],
    count: usize,
}

impl<'a> Parts<'a> {
    /// The parts of `data`.
    ///
    /// # Errors
    ///
    /// [`Error::Truncated`] for data shorter than the count and offsets, and [`Error::Malformed`]
    /// for an offset outside the data or before the one before it.
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        let mut r = Reader::new(data);
        let count = usize::from(r.u16("the number of services")?);
        let mut previous = 2 + count * 2;
        for _ in 0..count {
            let offset = usize::from(r.u16("an offset")?);
            if offset < previous || offset > data.len() {
                return Err(Error::Malformed {
                    what: "the offsets of the services",
                });
            }
            previous = offset;
        }
        Ok(Self { data, count })
    }

    /// The number of parts.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count
    }

    /// Whether there is none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Part `index`; none past the last.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&'a [u8]> {
        if index >= self.count {
            return None;
        }
        let offset = |at: usize| {
            let bytes = &self.data[2 + at * 2..4 + at * 2];
            usize::from(u16::from_le_bytes([bytes[0], bytes[1]]))
        };
        let end = if index + 1 < self.count {
            offset(index + 1)
        } else {
            self.data.len()
        };
        self.data.get(offset(index)..end)
    }
}

/// Writes the data of a `Multiple_Service_Packet` reply of `count` replies, each written by `each`
/// with its index.
///
/// # Errors
///
/// [`Error::BufferTooSmall`] when it does not fit, and what `each` refuses.
pub fn write_replies(
    w: &mut Writer<'_>,
    count: u16,
    mut each: impl FnMut(usize, &mut Writer<'_>) -> Result<(), Error>,
) -> Result<(), Error> {
    let start = w.len();
    w.u16(count)?;
    for _ in 0..count {
        w.u16(0)?;
    }
    for index in 0..usize::from(count) {
        let offset = u16_of("a reply's offset", w.len() - start)?;
        w.patch_u16(start + 2 + index * 2, offset);
        each(index, w)?;
    }
    Ok(())
}
