//! A tag's name as the segments of its path, and a path's segments as a controller reads them
//! (CIP Networks Library, Volume 1, Appendix C, §C-1.4; specification 50 §2 items 4 and 5, §4
//! item 1).

use core::fmt;

use crate::wire::Writer;
use crate::Error;

/// The ANSI extended symbol segment, which carries a name (§C-1.4.5).
pub const SYMBOL: u8 = 0x91;
/// The most indices after one name.
pub const MAX_INDICES: usize = 3;

/// Why a text is not a tag's name (specification 50 §4 item 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagError {
    /// The text is empty.
    Empty,
    /// A name, before a dot, after one or before an index, is empty.
    EmptyName,
    /// A name starts with a digit or a colon.
    BadStart,
    /// A character that no name takes.
    BadCharacter(char),
    /// A name is longer than 255 characters.
    NameTooLong,
    /// An index is not a number from 0 to 4,294,967,295, or its bracket is not closed.
    BadIndex,
    /// More than three indices after one name.
    TooManyIndices,
}

impl TagError {
    /// The reason in words.
    #[must_use]
    pub fn why(self) -> &'static str {
        match self {
            Self::Empty => "the name is empty",
            Self::EmptyName => "a name before or after a dot is empty",
            Self::BadStart => "a name starts with a digit or a colon",
            Self::BadCharacter(_) => "a character is no letter, digit, underscore or colon",
            Self::NameTooLong => "a name is longer than 255 characters",
            Self::BadIndex => "an index is not a whole number in closed brackets",
            Self::TooManyIndices => "a name has more than three indices",
        }
    }
}

impl fmt::Display for TagError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadCharacter(character) => {
                write!(f, "'{character}' is no letter, digit, underscore or colon")
            }
            other => f.write_str(other.why()),
        }
    }
}

/// Checks `tag` and writes its path: a symbol segment for each name and a member segment for each
/// index (§C-1.4.2, §C-1.4.5).
///
/// # Errors
///
/// [`Error::Tag`] when `tag` breaks the rules, and [`Error::BufferTooSmall`] when its path does
/// not fit.
pub fn write_tag(w: &mut Writer<'_>, tag: &str) -> Result<(), Error> {
    if tag.is_empty() {
        return Err(TagError::Empty.into());
    }
    for part in tag.split('.') {
        let (name, indices) = match part.find('[') {
            Some(at) => (&part[..at], Some(&part[at..])),
            None => (part, None),
        };
        check_name(name)?;
        w.u8(SYMBOL)?;
        w.u8(u8::try_from(name.len()).map_err(|_| TagError::NameTooLong)?)?;
        w.bytes(name.as_bytes())?;
        if name.len() % 2 == 1 {
            w.u8(0)?;
        }
        if let Some(indices) = indices {
            write_indices(w, indices)?;
        }
    }
    Ok(())
}

/// Checks a name: letters, digits, underscores and colons, starting with a letter or an
/// underscore, at most 255 characters.
fn check_name(name: &str) -> Result<(), TagError> {
    let first = name.chars().next().ok_or(TagError::EmptyName)?;
    if !(first.is_ascii_alphabetic() || first == '_') {
        return Err(TagError::BadStart);
    }
    if let Some(bad) = name
        .chars()
        .find(|c| !(c.is_ascii_alphanumeric() || *c == '_' || *c == ':'))
    {
        return Err(TagError::BadCharacter(bad));
    }
    if name.len() > 255 {
        return Err(TagError::NameTooLong);
    }
    Ok(())
}

/// Writes the indices `text`, `[3]` or `[1,2]`, as member segments.
fn write_indices(w: &mut Writer<'_>, text: &str) -> Result<(), Error> {
    let inner = text
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .ok_or(TagError::BadIndex)?;
    let mut count = 0;
    for index in inner.split(',') {
        count += 1;
        if count > MAX_INDICES {
            return Err(TagError::TooManyIndices.into());
        }
        let index = index.trim();
        if index.is_empty() || !index.bytes().all(|b| b.is_ascii_digit()) {
            return Err(TagError::BadIndex.into());
        }
        let value: u32 = index.parse().map_err(|_| TagError::BadIndex)?;
        write_member(w, value)?;
    }
    Ok(())
}

/// Writes a member segment of `value` in the smallest of its three sizes (§C-1.4.2).
///
/// # Errors
///
/// [`Error::BufferTooSmall`] when it does not fit.
pub fn write_member(w: &mut Writer<'_>, value: u32) -> Result<(), Error> {
    if let Ok(byte) = u8::try_from(value) {
        w.u8(0x28)?;
        w.u8(byte)
    } else if let Ok(word) = u16::try_from(value) {
        w.u8(0x29)?;
        w.u8(0)?;
        w.u16(word)
    } else {
        w.u8(0x2A)?;
        w.u8(0)?;
        w.u32(value)
    }
}

/// A segment of a path, as a controller reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Segment<'a> {
    /// A port segment: the port and the link address (§C-1.4.1).
    Port {
        /// The port, 1 for the backplane.
        port: u8,
        /// The link address: a slot, or an address as text.
        link: &'a [u8],
    },
    /// A class (§C-1.4.2).
    Class(u32),
    /// An instance.
    Instance(u32),
    /// A member: an element's index, in a tag's path.
    Member(u32),
    /// An attribute.
    Attribute(u32),
    /// A symbol: a name of a tag's path (§C-1.4.5).
    Symbol(&'a [u8]),
}

/// The segments of `path`, in order.
#[must_use]
pub fn segments(path: &[u8]) -> Segments<'_> {
    Segments { rest: path }
}

/// The segments of a path, each as it reads; the first that does not read ends them with an
/// error.
#[derive(Debug, Clone)]
pub struct Segments<'a> {
    rest: &'a [u8],
}

impl<'a> Iterator for Segments<'a> {
    type Item = Result<Segment<'a>, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            return None;
        }
        let read = read_segment(self.rest);
        match read {
            Ok((segment, used)) => {
                self.rest = &self.rest[used..];
                Some(Ok(segment))
            }
            Err(error) => {
                self.rest = &[];
                Some(Err(error))
            }
        }
    }
}

/// The segment at the start of `bytes` and its length.
fn read_segment(bytes: &[u8]) -> Result<(Segment<'_>, usize), Error> {
    let malformed = Error::Malformed {
        what: "a segment of the path",
    };
    let byte = |at: usize| bytes.get(at).copied().ok_or(malformed);
    let kind = byte(0)?;
    match kind {
        SYMBOL => {
            let len = usize::from(byte(1)?);
            let name = bytes.get(2..2 + len).ok_or(malformed)?;
            Ok((Segment::Symbol(name), 2 + len + len % 2))
        }
        0x00..=0x1F => {
            let port = kind & 0x0F;
            if kind & 0x10 == 0 {
                Ok((
                    Segment::Port {
                        port,
                        link: bytes.get(1..2).ok_or(malformed)?,
                    },
                    2,
                ))
            } else {
                let len = usize::from(byte(1)?);
                let link = bytes.get(2..2 + len).ok_or(malformed)?;
                Ok((Segment::Port { port, link }, 2 + len + len % 2))
            }
        }
        0x20..=0x3F => {
            let (value, used) = match kind & 0x03 {
                0 => (u32::from(byte(1)?), 2),
                1 => (u32::from(u16::from_le_bytes([byte(2)?, byte(3)?])), 4),
                2 => (
                    u32::from_le_bytes([byte(2)?, byte(3)?, byte(4)?, byte(5)?]),
                    6,
                ),
                _ => return Err(malformed),
            };
            let segment = match (kind >> 2) & 0x07 {
                0 => Segment::Class(value),
                1 => Segment::Instance(value),
                2 => Segment::Member(value),
                4 => Segment::Attribute(value),
                _ => return Err(malformed),
            };
            Ok((segment, used))
        }
        _ => Err(malformed),
    }
}
