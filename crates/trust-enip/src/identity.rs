//! The Identity object's attributes (CIP Networks Library, Volume 1, chapter 5), which a
//! `ListIdentity` reply's identity item and `Get_Attribute_All` of instance 1 carry; the diagnosis
//! names the device and the controller with them (specification 50 §2 items 2 and 8, §8 item 4).

use crate::encap::{self, command, item};
use crate::wire::{Reader, Writer};
use crate::Error;

/// Who a device is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity<'a> {
    /// The vendor's number; Rockwell Automation's is 1.
    pub vendor: u16,
    /// The device type; a programmable controller's is 14.
    pub device_type: u16,
    /// The product code.
    pub product_code: u16,
    /// The major and the minor revision.
    pub revision: (u8, u8),
    /// The status word.
    pub status: u16,
    /// The serial number.
    pub serial: u32,
    /// The product name.
    pub product_name: &'a [u8],
}

impl<'a> Identity<'a> {
    /// The attributes in `bytes`, in the order `Get_Attribute_All` gives them: vendor, device
    /// type, product code, revision, status, serial number and product name (a `SHORT_STRING`).
    ///
    /// # Errors
    ///
    /// [`Error::Truncated`] when the bytes end early.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        let mut r = Reader::new(bytes);
        Self::read(&mut r)
    }

    fn read(r: &mut Reader<'a>) -> Result<Self, Error> {
        let vendor = r.u16("the vendor")?;
        let device_type = r.u16("the device type")?;
        let product_code = r.u16("the product code")?;
        let major = r.u8("the major revision")?;
        let minor = r.u8("the minor revision")?;
        let status = r.u16("the status")?;
        let serial = r.u32("the serial number")?;
        let len = r.u8("the product name's length")?;
        let product_name = r.take(usize::from(len), "the product name")?;
        Ok(Self {
            vendor,
            device_type,
            product_code,
            revision: (major, minor),
            status,
            serial,
            product_name,
        })
    }

    /// Writes the attributes in the order of [`Self::parse`].
    ///
    /// # Errors
    ///
    /// [`Error::BufferTooSmall`] when they do not fit, and [`Error::TooLarge`] for a name above
    /// 255 bytes.
    pub fn write(&self, w: &mut Writer<'_>) -> Result<(), Error> {
        w.u16(self.vendor)?;
        w.u16(self.device_type)?;
        w.u16(self.product_code)?;
        w.u8(self.revision.0)?;
        w.u8(self.revision.1)?;
        w.u16(self.status)?;
        w.u32(self.serial)?;
        let len = u8::try_from(self.product_name.len()).map_err(|_| Error::TooLarge {
            what: "the product name",
            size: self.product_name.len(),
            max: 255,
        })?;
        w.u8(len)?;
        w.bytes(self.product_name)
    }
}

/// The identity a `ListIdentity` reply `frame` gives: its first identity item's.
///
/// # Errors
///
/// The errors of [`encap::parse`]; [`Error::Command`] and [`Error::Encapsulation`] for another
/// reply or a refusal; [`Error::Malformed`] without an identity item.
pub fn listed(frame: &[u8]) -> Result<Identity<'_>, Error> {
    let (header, data) = encap::parse(frame)?;
    if header.command != command::LIST_IDENTITY {
        return Err(Error::Command {
            expected: command::LIST_IDENTITY,
            actual: header.command,
        });
    }
    if header.status != encap::status::SUCCESS {
        return Err(Error::Encapsulation {
            status: header.status,
        });
    }
    let mut r = Reader::new(data);
    let count = r.u16("the item count")?;
    for _ in 0..count {
        let kind = r.u16("an item's type")?;
        let length = r.u16("an item's length")?;
        let bytes = r.take(usize::from(length), "an item's data")?;
        if kind == item::IDENTITY {
            let mut r = Reader::new(bytes);
            r.u16("the encapsulation version")?;
            r.take(16, "the socket address")?;
            return Identity::read(&mut r);
        }
    }
    Err(Error::Malformed {
        what: "the reply, which holds no identity item,",
    })
}

/// Writes a `ListIdentity` reply to a request with `context`: one identity item with protocol
/// version 1, the socket address `address`:`port` (big-endian, as a socket address is), the
/// identity, and the state 0.
///
/// # Errors
///
/// [`Error::BufferTooSmall`] when it does not fit.
pub fn write_listed(
    buf: &mut [u8],
    context: [u8; 8],
    address: [u8; 4],
    port: u16,
    identity: &Identity<'_>,
) -> Result<usize, Error> {
    encap::message(buf, command::LIST_IDENTITY, 0, 0, context, |w| {
        w.u16(1)?;
        w.u16(item::IDENTITY)?;
        w.counted_u16("the identity item", |w| {
            w.u16(encap::PROTOCOL_VERSION)?;
            w.bytes(&2u16.to_be_bytes())?;
            w.bytes(&port.to_be_bytes())?;
            w.bytes(&address)?;
            w.bytes(&[0; 8])?;
            identity.write(w)?;
            w.u8(0)
        })
        .map(|_| ())
    })
}
