//! The Logix tag services and data types (Rockwell Automation 1756-PM020, "Logix 5000 Controllers
//! Data Access"; specification 50 §2 item 6, §4 item 2).

use crate::cip::{self, service, Reply, Request};
use crate::path;
use crate::wire::{Reader, Writer};
use crate::Error;

/// The type codes (CIP Networks Library, Volume 1, Appendix C, §C-6.1; 1756-PM020).
pub mod code {
    /// `BOOL`.
    pub const BOOL: u16 = 0xC1;
    /// `SINT`.
    pub const SINT: u16 = 0xC2;
    /// `INT`.
    pub const INT: u16 = 0xC3;
    /// `DINT`.
    pub const DINT: u16 = 0xC4;
    /// `LINT`.
    pub const LINT: u16 = 0xC5;
    /// `USINT`.
    pub const USINT: u16 = 0xC6;
    /// `UINT`.
    pub const UINT: u16 = 0xC7;
    /// `UDINT`.
    pub const UDINT: u16 = 0xC8;
    /// `ULINT`.
    pub const ULINT: u16 = 0xC9;
    /// `REAL`.
    pub const REAL: u16 = 0xCA;
    /// `LREAL`.
    pub const LREAL: u16 = 0xCB;
    /// `BYTE`, 8 bits.
    pub const BYTE: u16 = 0xD1;
    /// `WORD`, 16 bits.
    pub const WORD: u16 = 0xD2;
    /// `DWORD`, 32 bits; a Logix `BOOL` array reads as these.
    pub const DWORD: u16 = 0xD3;
    /// `LWORD`, 64 bits.
    pub const LWORD: u16 = 0xD4;
    /// A structure, whose handle follows the code.
    pub const STRUCTURE: u16 = 0x02A0;
    /// The handle of Logix's `STRING`.
    pub const STRING_HANDLE: u16 = 0x0FCE;
}

/// The bytes of Logix's `STRING`: its length (`DINT`), 82 characters and 2 pad bytes.
pub const STRING_SIZE: usize = 88;
/// The characters Logix's `STRING` holds.
pub const STRING_CAPACITY: usize = 82;

/// A tag's type as a reply gives it and a write names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DataType {
    /// An elementary type, by its code.
    Atomic(u16),
    /// A structure, by its handle; Logix's `STRING` has the handle `0x0FCE`.
    Structure(u16),
}

impl DataType {
    /// What the block's `DataType` output shows: an elementary type's code, or a structure's
    /// handle (specification 50 §6 item 2).
    #[must_use]
    pub fn code(self) -> u16 {
        match self {
            Self::Atomic(code) | Self::Structure(code) => code,
        }
    }

    /// The bytes of one element of an elementary type; none for a structure and an unknown code.
    #[must_use]
    pub fn size(self) -> Option<usize> {
        match self {
            Self::Atomic(code::BOOL | code::SINT | code::USINT | code::BYTE) => Some(1),
            Self::Atomic(code::INT | code::UINT | code::WORD) => Some(2),
            Self::Atomic(code::DINT | code::UDINT | code::REAL | code::DWORD) => Some(4),
            Self::Atomic(code::LINT | code::ULINT | code::LREAL | code::LWORD) => Some(8),
            Self::Atomic(_) | Self::Structure(_) => None,
        }
    }

    /// The type's name as the controller's programming tool gives it: `DINT`, `STRING` for
    /// Logix's string, `structure` for another structure, `type 16#00xx` for an unknown code.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Atomic(code::BOOL) => "BOOL",
            Self::Atomic(code::SINT) => "SINT",
            Self::Atomic(code::INT) => "INT",
            Self::Atomic(code::DINT) => "DINT",
            Self::Atomic(code::LINT) => "LINT",
            Self::Atomic(code::USINT) => "USINT",
            Self::Atomic(code::UINT) => "UINT",
            Self::Atomic(code::UDINT) => "UDINT",
            Self::Atomic(code::ULINT) => "ULINT",
            Self::Atomic(code::REAL) => "REAL",
            Self::Atomic(code::LREAL) => "LREAL",
            Self::Atomic(code::BYTE) => "BYTE",
            Self::Atomic(code::WORD) => "WORD",
            Self::Atomic(code::DWORD) => "DWORD",
            Self::Atomic(code::LWORD) => "LWORD",
            Self::Structure(code::STRING_HANDLE) => "STRING",
            Self::Structure(_) => "structure",
            Self::Atomic(_) => "an unknown type",
        }
    }

    /// Writes the type as a write names it: the code, or `0x02A0` and the handle.
    ///
    /// # Errors
    ///
    /// [`Error::BufferTooSmall`] when it does not fit.
    pub fn write(self, w: &mut Writer<'_>) -> Result<(), Error> {
        match self {
            Self::Atomic(code) => w.u16(code),
            Self::Structure(handle) => {
                w.u16(code::STRUCTURE)?;
                w.u16(handle)
            }
        }
    }

    /// Reads a type as a reply or a write gives it.
    ///
    /// # Errors
    ///
    /// [`Error::Truncated`] when the bytes end early.
    pub fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        match r.u16("the data type")? {
            code::STRUCTURE => Ok(Self::Structure(r.u16("the structure's handle")?)),
            code => Ok(Self::Atomic(code)),
        }
    }
}

/// Writes `Read Tag` (`0x4C`) of `elements` elements of `tag`.
///
/// # Errors
///
/// [`Error::Tag`] for a malformed name, and [`Error::BufferTooSmall`] when it does not fit.
pub fn read_tag(w: &mut Writer<'_>, tag: &str, elements: u16) -> Result<(), Error> {
    cip::request(
        w,
        service::READ_TAG,
        |w| path::write_tag(w, tag),
        |w| w.u16(elements),
    )
}

/// Writes `Read Tag Fragmented` (`0x52`) of `elements` elements of `tag`, from byte `offset`.
///
/// # Errors
///
/// As [`read_tag`].
pub fn read_tag_fragmented(
    w: &mut Writer<'_>,
    tag: &str,
    elements: u16,
    offset: u32,
) -> Result<(), Error> {
    cip::request(
        w,
        service::READ_TAG_FRAGMENTED,
        |w| path::write_tag(w, tag),
        |w| {
            w.u16(elements)?;
            w.u32(offset)
        },
    )
}

/// Writes `Write Tag` (`0x4D`) of `elements` elements of type `ty` to `tag`, their bytes `data`.
///
/// # Errors
///
/// As [`read_tag`].
pub fn write_tag(
    w: &mut Writer<'_>,
    tag: &str,
    ty: DataType,
    elements: u16,
    data: &[u8],
) -> Result<(), Error> {
    cip::request(
        w,
        service::WRITE_TAG,
        |w| path::write_tag(w, tag),
        |w| {
            ty.write(w)?;
            w.u16(elements)?;
            w.bytes(data)
        },
    )
}

/// Writes `Write Tag Fragmented` (`0x53`): as [`write_tag`], the part `data` from byte `offset`.
///
/// # Errors
///
/// As [`read_tag`].
pub fn write_tag_fragmented(
    w: &mut Writer<'_>,
    tag: &str,
    ty: DataType,
    elements: u16,
    offset: u32,
    data: &[u8],
) -> Result<(), Error> {
    cip::request(
        w,
        service::WRITE_TAG_FRAGMENTED,
        |w| path::write_tag(w, tag),
        |w| {
            ty.write(w)?;
            w.u16(elements)?;
            w.u32(offset)?;
            w.bytes(data)
        },
    )
}

/// The type and the bytes of a read's reply whose status is 0 or `0x06` (a part).
///
/// # Errors
///
/// [`Error::Truncated`] when the reply has no type.
pub fn read_data<'a>(reply: &Reply<'a>) -> Result<(DataType, &'a [u8]), Error> {
    let mut r = Reader::new(reply.data);
    let ty = DataType::read(&mut r)?;
    Ok((ty, r.rest()))
}

/// A tag service's request as a controller reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagRequest<'a> {
    /// `Read Tag` or, with an offset, `Read Tag Fragmented`.
    Read {
        /// The tag's path.
        path: &'a [u8],
        /// The number of elements.
        elements: u16,
        /// The byte offset; 0 for `Read Tag`.
        offset: u32,
        /// Whether it is the fragmented service.
        fragmented: bool,
    },
    /// `Write Tag` or, with an offset, `Write Tag Fragmented`.
    Write {
        /// The tag's path.
        path: &'a [u8],
        /// The type the write names.
        ty: DataType,
        /// The number of elements.
        elements: u16,
        /// The byte offset; 0 for `Write Tag`.
        offset: u32,
        /// The bytes.
        data: &'a [u8],
        /// Whether it is the fragmented service.
        fragmented: bool,
    },
}

impl<'a> TagRequest<'a> {
    /// The tag service that `request` asks for; none for another service.
    ///
    /// # Errors
    ///
    /// [`Error::Truncated`] when its data end early.
    pub fn parse(request: &Request<'a>) -> Result<Option<Self>, Error> {
        let mut r = Reader::new(request.data);
        let path = request.path;
        Ok(Some(match request.service {
            service::READ_TAG | service::READ_TAG_FRAGMENTED => {
                let fragmented = request.service == service::READ_TAG_FRAGMENTED;
                let elements = r.u16("the number of elements")?;
                let offset = if fragmented { r.u32("the offset")? } else { 0 };
                Self::Read {
                    path,
                    elements,
                    offset,
                    fragmented,
                }
            }
            service::WRITE_TAG | service::WRITE_TAG_FRAGMENTED => {
                let fragmented = request.service == service::WRITE_TAG_FRAGMENTED;
                let ty = DataType::read(&mut r)?;
                let elements = r.u16("the number of elements")?;
                let offset = if fragmented { r.u32("the offset")? } else { 0 };
                Self::Write {
                    path,
                    ty,
                    elements,
                    offset,
                    data: r.rest(),
                    fragmented,
                }
            }
            _ => return Ok(None),
        }))
    }
}
