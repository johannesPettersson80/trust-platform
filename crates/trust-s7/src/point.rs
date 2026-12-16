//! The types of a point of `s7.toml` and how a value lies in the CPU's bytes (specification 51 §4
//! item 4): S7 keeps a value big-endian, its most significant byte first, as the CPU's own values
//! are.

use core::fmt;

use crate::address::Width;
use crate::text;
use crate::Error;

/// The most characters of a `STRING[n]`.
pub const MAX_STRING: u8 = 254;

/// A point's IEC type, which gives the layout of its value in the CPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointType {
    /// One bit, written to and read from the CPU as one byte, 0 or 1.
    Bool,
    /// One byte.
    Byte,
    /// A signed byte.
    SInt,
    /// An unsigned byte.
    USInt,
    /// One character, a byte.
    Char,
    /// Two bytes.
    Word,
    /// A signed 16-bit integer.
    Int,
    /// An unsigned 16-bit integer.
    UInt,
    /// Four bytes.
    DWord,
    /// A signed 32-bit integer.
    DInt,
    /// An unsigned 32-bit integer.
    UDInt,
    /// A 32-bit floating point number.
    Real,
    /// The CPU's `TIME`: a signed 32-bit count of milliseconds.
    Time,
    /// Eight bytes.
    LWord,
    /// A signed 64-bit integer.
    LInt,
    /// An unsigned 64-bit integer.
    ULInt,
    /// A 64-bit floating point number.
    LReal,
    /// S7's `STRING[n]` of this declared length, 1 to [`MAX_STRING`].
    String(u8),
}

/// Why a text is no type of a point; its words say what to write (§4 item 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeError {
    /// The name is no type of §4 item 4.
    Unknown,
    /// A `STRING` without its length `[n]`, with a length that is no number, or one not from 1 to
    /// [`MAX_STRING`].
    StringLength,
}

impl fmt::Display for TypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unknown => {
                "it is no S7 type: use BOOL, BYTE, SINT, USINT, CHAR, WORD, INT, UINT, DWORD, \
                 DINT, UDINT, REAL, TIME, LWORD, LINT, ULINT, LREAL or STRING[n]"
            }
            Self::StringLength => {
                "a STRING needs the length the CPU declares it with, STRING[n] \
                                   with n from 1 to 254"
            }
        })
    }
}

/// A point's value apart from the program's own value type: what the runtime hands over to be
/// written to the CPU, and what the CPU's bytes mean.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scalar<'a> {
    /// A `BOOL`.
    Bool(bool),
    /// A signed integer, and a `TIME` in milliseconds.
    Signed(i64),
    /// An unsigned integer, and the bits of `BYTE`, `WORD`, `DWORD`, `LWORD` and `CHAR`.
    Unsigned(u64),
    /// A `REAL`.
    Real(f32),
    /// An `LREAL`.
    LReal(f64),
    /// The characters of a `STRING`, one byte each.
    Text(&'a [u8]),
}

impl PointType {
    /// The type that `name` names, in upper or lower case: `REAL`, `STRING[40]`.
    ///
    /// # Errors
    ///
    /// [`TypeError::Unknown`] for a name that is no type of §4 item 4 and
    /// [`TypeError::StringLength`] for a `STRING` whose length is missing or out of range.
    pub fn parse(name: &str) -> Result<Self, TypeError> {
        let name = name.trim();
        for (candidate, ty) in [
            ("BOOL", Self::Bool),
            ("BYTE", Self::Byte),
            ("SINT", Self::SInt),
            ("USINT", Self::USInt),
            ("CHAR", Self::Char),
            ("WORD", Self::Word),
            ("INT", Self::Int),
            ("UINT", Self::UInt),
            ("DWORD", Self::DWord),
            ("DINT", Self::DInt),
            ("UDINT", Self::UDInt),
            ("REAL", Self::Real),
            ("TIME", Self::Time),
            ("LWORD", Self::LWord),
            ("LINT", Self::LInt),
            ("ULINT", Self::ULInt),
            ("LREAL", Self::LReal),
        ] {
            if candidate.eq_ignore_ascii_case(name) {
                return Ok(ty);
            }
        }
        let Some(start) = name
            .get(..6)
            .filter(|start| start.eq_ignore_ascii_case("STRING"))
        else {
            return Err(TypeError::Unknown);
        };
        let rest = &name[start.len()..];
        let length = rest
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
            .ok_or(TypeError::StringLength)?;
        match length.trim().parse::<u8>() {
            Ok(length @ 1..=MAX_STRING) => Ok(Self::String(length)),
            _ => Err(TypeError::StringLength),
        }
    }

    /// The bytes the value moves between the CPU and the runtime: a `BOOL` moves one, a
    /// `STRING[n]` 2 + n.
    #[must_use]
    pub const fn size(self) -> u16 {
        match self {
            Self::Bool | Self::Byte | Self::SInt | Self::USInt | Self::Char => 1,
            Self::Word | Self::Int | Self::UInt => 2,
            Self::DWord | Self::DInt | Self::UDInt | Self::Real | Self::Time => 4,
            Self::LWord | Self::LInt | Self::ULInt | Self::LReal => 8,
            Self::String(capacity) => text::string_bytes(capacity),
        }
    }

    /// The width that an address must have to hold the type (§4 item 4): a bit for a `BOOL`, a
    /// byte, a word or a double word for the types of that size, and the byte that the value
    /// starts at for an 8-byte type or a string. The bit of a `BOOL`'s width is that of the
    /// address, so this width is `Bit(0)`.
    #[must_use]
    pub const fn width(self) -> Width {
        match self {
            Self::Bool => Width::Bit(0),
            Self::Word | Self::Int | Self::UInt => Width::Word,
            Self::DWord | Self::DInt | Self::UDInt | Self::Real | Self::Time => Width::DoubleWord,
            Self::Byte
            | Self::SInt
            | Self::USInt
            | Self::Char
            | Self::LWord
            | Self::LInt
            | Self::ULInt
            | Self::LReal
            | Self::String(_) => Width::Byte,
        }
    }

    /// Whether an address of `width` can hold the type: the same kind of width, whatever bit a
    /// bit address names.
    #[must_use]
    pub const fn accepts(self, width: Width) -> bool {
        matches!(
            (self.width(), width),
            (Width::Bit(_), Width::Bit(_))
                | (Width::Byte, Width::Byte)
                | (Width::Word, Width::Word)
                | (Width::DoubleWord, Width::DoubleWord)
        )
    }

    /// The value that `bytes`, as the CPU holds it, give; none for another number of bytes than
    /// [`size`](Self::size) (§4 item 4).
    #[must_use]
    pub fn decode(self, bytes: &[u8]) -> Option<Scalar<'_>> {
        if bytes.len() != usize::from(self.size()) {
            return None;
        }
        Some(match self {
            Self::Bool => Scalar::Bool(bytes[0] != 0),
            Self::Byte | Self::USInt | Self::Char => Scalar::Unsigned(u64::from(bytes[0])),
            Self::SInt => Scalar::Signed(i64::from(i8::from_be_bytes([bytes[0]]))),
            Self::Word | Self::UInt => {
                Scalar::Unsigned(u64::from(u16::from_be_bytes(bytes.try_into().ok()?)))
            }
            Self::Int => Scalar::Signed(i64::from(i16::from_be_bytes(bytes.try_into().ok()?))),
            Self::DWord | Self::UDInt => {
                Scalar::Unsigned(u64::from(u32::from_be_bytes(bytes.try_into().ok()?)))
            }
            Self::DInt | Self::Time => {
                Scalar::Signed(i64::from(i32::from_be_bytes(bytes.try_into().ok()?)))
            }
            Self::Real => Scalar::Real(f32::from_be_bytes(bytes.try_into().ok()?)),
            Self::LWord | Self::ULInt => {
                Scalar::Unsigned(u64::from_be_bytes(bytes.try_into().ok()?))
            }
            Self::LInt => Scalar::Signed(i64::from_be_bytes(bytes.try_into().ok()?)),
            Self::LReal => Scalar::LReal(f64::from_be_bytes(bytes.try_into().ok()?)),
            Self::String(capacity) => Scalar::Text(text::decode_string(bytes, capacity)),
        })
    }

    /// Writes `value` as the CPU holds it into `out`'s first [`size`](Self::size) bytes (§4
    /// item 4). A `TIME` beyond the CPU's range of about ±24.8 days is written as its nearest
    /// limit, and a `STRING` longer than its declared length is cut to it.
    ///
    /// # Errors
    ///
    /// [`Error::BufferTooSmall`] for an `out` shorter than the value, and [`Error::BadItem`] for a
    /// value of another kind than the type's or one that does not fit it.
    pub fn encode(self, value: Scalar<'_>, out: &mut [u8]) -> Result<(), Error> {
        let needed = usize::from(self.size());
        let out = out
            .get_mut(..needed)
            .ok_or(Error::BufferTooSmall { needed })?;
        match (self, value) {
            (Self::Bool, Scalar::Bool(bit)) => out[0] = u8::from(bit),
            (Self::Byte | Self::USInt | Self::Char, Scalar::Unsigned(number)) => {
                out[0] = u8::try_from(number).map_err(|_| Error::BadItem)?;
            }
            (Self::SInt, Scalar::Signed(number)) => {
                out[0] = i8::try_from(number)
                    .map_err(|_| Error::BadItem)?
                    .to_be_bytes()[0];
            }
            (Self::Word | Self::UInt, Scalar::Unsigned(number)) => {
                out.copy_from_slice(
                    &u16::try_from(number)
                        .map_err(|_| Error::BadItem)?
                        .to_be_bytes(),
                );
            }
            (Self::Int, Scalar::Signed(number)) => out.copy_from_slice(
                &i16::try_from(number)
                    .map_err(|_| Error::BadItem)?
                    .to_be_bytes(),
            ),
            (Self::DWord | Self::UDInt, Scalar::Unsigned(number)) => out.copy_from_slice(
                &u32::try_from(number)
                    .map_err(|_| Error::BadItem)?
                    .to_be_bytes(),
            ),
            (Self::DInt, Scalar::Signed(number)) => out.copy_from_slice(
                &i32::try_from(number)
                    .map_err(|_| Error::BadItem)?
                    .to_be_bytes(),
            ),
            (Self::Time, Scalar::Signed(milliseconds)) => {
                let limit = if milliseconds < 0 { i32::MIN } else { i32::MAX };
                out.copy_from_slice(&i32::try_from(milliseconds).unwrap_or(limit).to_be_bytes());
            }
            (Self::Real, Scalar::Real(number)) => out.copy_from_slice(&number.to_be_bytes()),
            (Self::LWord | Self::ULInt, Scalar::Unsigned(number)) => {
                out.copy_from_slice(&number.to_be_bytes());
            }
            (Self::LInt, Scalar::Signed(number)) => out.copy_from_slice(&number.to_be_bytes()),
            (Self::LReal, Scalar::LReal(number)) => out.copy_from_slice(&number.to_be_bytes()),
            (Self::String(capacity), Scalar::Text(characters)) => {
                return text::encode_string(characters, capacity, out);
            }
            _ => return Err(Error::BadItem),
        }
        Ok(())
    }
}

impl fmt::Display for PointType {
    /// The type as `s7.toml` writes it: `REAL`, `STRING[40]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bool => f.write_str("BOOL"),
            Self::Byte => f.write_str("BYTE"),
            Self::SInt => f.write_str("SINT"),
            Self::USInt => f.write_str("USINT"),
            Self::Char => f.write_str("CHAR"),
            Self::Word => f.write_str("WORD"),
            Self::Int => f.write_str("INT"),
            Self::UInt => f.write_str("UINT"),
            Self::DWord => f.write_str("DWORD"),
            Self::DInt => f.write_str("DINT"),
            Self::UDInt => f.write_str("UDINT"),
            Self::Real => f.write_str("REAL"),
            Self::Time => f.write_str("TIME"),
            Self::LWord => f.write_str("LWORD"),
            Self::LInt => f.write_str("LINT"),
            Self::ULInt => f.write_str("ULINT"),
            Self::LReal => f.write_str("LREAL"),
            Self::String(capacity) => write!(f, "STRING[{capacity}]"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::string::ToString;

    /// The sizes of §4 item 4's table: 1, 2, 4 and 8 bytes, and 2 + n for a string. A size one
    /// off would read the neighbouring variable's bytes into the value.
    #[test]
    fn each_type_has_the_size_the_table_gives() {
        for (ty, size) in [
            (PointType::Bool, 1),
            (PointType::Byte, 1),
            (PointType::SInt, 1),
            (PointType::USInt, 1),
            (PointType::Char, 1),
            (PointType::Word, 2),
            (PointType::Int, 2),
            (PointType::UInt, 2),
            (PointType::DWord, 4),
            (PointType::DInt, 4),
            (PointType::UDInt, 4),
            (PointType::Real, 4),
            (PointType::Time, 4),
            (PointType::LWord, 8),
            (PointType::LInt, 8),
            (PointType::ULInt, 8),
            (PointType::LReal, 8),
            (PointType::String(1), 3),
            (PointType::String(254), 256),
        ] {
            assert_eq!(ty.size(), size, "{ty}");
        }
    }

    /// A name in any case, and `STRING[n]` with its length; a string without its length, with
    /// 0 or 255 characters or a name of no type is refused with what to write.
    #[test]
    fn a_type_is_read_from_its_name() {
        assert_eq!(PointType::parse("REAL"), Ok(PointType::Real));
        assert_eq!(PointType::parse("lreal"), Ok(PointType::LReal));
        assert_eq!(PointType::parse("String[40]"), Ok(PointType::String(40)));
        assert_eq!(PointType::parse("STRING[254]"), Ok(PointType::String(254)));
        assert_eq!(PointType::parse("STRING"), Err(TypeError::StringLength));
        assert_eq!(PointType::parse("STRING[0]"), Err(TypeError::StringLength));
        assert_eq!(
            PointType::parse("STRING[255]"),
            Err(TypeError::StringLength)
        );
        assert_eq!(PointType::parse("STRING[x]"), Err(TypeError::StringLength));
        assert_eq!(PointType::parse("WSTRING[8]"), Err(TypeError::Unknown));
        assert_eq!(PointType::parse("DATE"), Err(TypeError::Unknown));
        assert_eq!(PointType::parse("STR"), Err(TypeError::Unknown));
        assert_eq!(PointType::String(40).to_string(), "STRING[40]");
    }

    /// §4 item 4's address column: a word for an `INT`, a double word for a `REAL`, a bit for a
    /// `BOOL`, and the first byte for an 8-byte type or a string. A `REAL` at a word address, the
    /// mistake the specification's example names, would read half a value.
    #[test]
    fn an_address_must_have_the_types_width() {
        assert!(PointType::Real.accepts(Width::DoubleWord));
        assert!(!PointType::Real.accepts(Width::Word));
        assert!(PointType::Int.accepts(Width::Word));
        assert!(!PointType::Int.accepts(Width::Byte));
        assert!(PointType::Bool.accepts(Width::Bit(5)));
        assert!(!PointType::Bool.accepts(Width::Byte));
        assert!(PointType::Byte.accepts(Width::Byte));
        assert!(!PointType::Byte.accepts(Width::Bit(0)));
        assert!(PointType::LReal.accepts(Width::Byte));
        assert!(!PointType::LReal.accepts(Width::DoubleWord));
        assert!(PointType::String(8).accepts(Width::Byte));
        assert!(!PointType::String(8).accepts(Width::Word));
    }

    /// Values as the CPU holds them, worked out by hand: `REAL` 100.0 is `42 C8 00 00`, as the
    /// frame of §10 item 7 carries it; -2.5 is `C0 20 00 00`; `INT` 1234 is `04 D2` and -2 is
    /// `FF FE`; `DINT` -1 is `FF FF FF FF`; `LREAL` 1.5 is `3F F8` and six zero bytes; `TIME`
    /// 1,500 ms is `00 00 05 DC`. Little-endian bytes would give another number each time.
    #[test]
    fn values_lie_big_endian_in_the_cpu() {
        let mut out = [0xEE; 8];
        PointType::Real
            .encode(Scalar::Real(100.0), &mut out)
            .unwrap();
        assert_eq!(out[..4], [0x42, 0xC8, 0x00, 0x00]);
        assert_eq!(PointType::Real.decode(&out[..4]), Some(Scalar::Real(100.0)));
        PointType::Real
            .encode(Scalar::Real(-2.5), &mut out)
            .unwrap();
        assert_eq!(out[..4], [0xC0, 0x20, 0x00, 0x00]);
        PointType::Int
            .encode(Scalar::Signed(1234), &mut out)
            .unwrap();
        assert_eq!(out[..2], [0x04, 0xD2]);
        PointType::Int.encode(Scalar::Signed(-2), &mut out).unwrap();
        assert_eq!(out[..2], [0xFF, 0xFE]);
        assert_eq!(PointType::Int.decode(&out[..2]), Some(Scalar::Signed(-2)));
        PointType::DInt
            .encode(Scalar::Signed(-1), &mut out)
            .unwrap();
        assert_eq!(out[..4], [0xFF; 4]);
        assert_eq!(
            PointType::UDInt.decode(&out[..4]),
            Some(Scalar::Unsigned(0xFFFF_FFFF))
        );
        PointType::LReal
            .encode(Scalar::LReal(1.5), &mut out)
            .unwrap();
        assert_eq!(out, [0x3F, 0xF8, 0, 0, 0, 0, 0, 0]);
        PointType::Time
            .encode(Scalar::Signed(1_500), &mut out)
            .unwrap();
        assert_eq!(out[..4], [0x00, 0x00, 0x05, 0xDC]);
        assert_eq!(
            PointType::Time.decode(&out[..4]),
            Some(Scalar::Signed(1_500))
        );
        PointType::LWord
            .encode(Scalar::Unsigned(0x0102_0304_0506_0708), &mut out)
            .unwrap();
        assert_eq!(out, [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(
            PointType::LWord.decode(&out),
            Some(Scalar::Unsigned(0x0102_0304_0506_0708))
        );
    }

    /// A `TIME` beyond the CPU's 32 bits goes as its nearest limit, not as a wrapped number that
    /// would run a timer for a different time; other types refuse a value that does not fit.
    #[test]
    fn a_time_beyond_the_cpus_range_is_clamped_and_other_overflows_are_refused() {
        let mut out = [0; 4];
        PointType::Time
            .encode(Scalar::Signed(i64::from(i32::MAX) + 1), &mut out)
            .unwrap();
        assert_eq!(out, i32::MAX.to_be_bytes());
        PointType::Time
            .encode(Scalar::Signed(i64::MIN), &mut out)
            .unwrap();
        assert_eq!(out, i32::MIN.to_be_bytes());
        assert_eq!(
            PointType::Int.encode(Scalar::Signed(40_000), &mut [0; 2]),
            Err(Error::BadItem)
        );
        assert_eq!(
            PointType::Byte.encode(Scalar::Unsigned(256), &mut [0; 1]),
            Err(Error::BadItem)
        );
        assert_eq!(
            PointType::Real.encode(Scalar::LReal(1.0), &mut [0; 4]),
            Err(Error::BadItem)
        );
        assert_eq!(
            PointType::Real.encode(Scalar::Real(1.0), &mut [0; 3]),
            Err(Error::BufferTooSmall { needed: 4 })
        );
    }

    /// A `BOOL` is one byte, 0 or 1, and any other byte than 0 reads TRUE; bytes of another number
    /// than the type's give no value rather than half of one.
    #[test]
    fn a_bool_is_one_byte_and_a_short_read_gives_no_value() {
        let mut out = [9; 1];
        PointType::Bool
            .encode(Scalar::Bool(true), &mut out)
            .unwrap();
        assert_eq!(out, [1]);
        PointType::Bool
            .encode(Scalar::Bool(false), &mut out)
            .unwrap();
        assert_eq!(out, [0]);
        assert_eq!(PointType::Bool.decode(&[2]), Some(Scalar::Bool(true)));
        assert_eq!(PointType::Real.decode(&[0, 0, 0]), None);
        assert_eq!(PointType::Real.decode(&[0, 0, 0, 0, 0]), None);
        assert_eq!(PointType::SInt.decode(&[0xFF]), Some(Scalar::Signed(-1)));
        assert_eq!(PointType::Byte.decode(&[0xFF]), Some(Scalar::Unsigned(255)));
    }

    /// A string as the CPU holds it: declared length, current length, characters and zeros.
    #[test]
    fn a_string_lies_as_the_cpu_declares_it() {
        let mut out = [0xEE; 10];
        PointType::String(8)
            .encode(Scalar::Text(b"Pump"), &mut out)
            .unwrap();
        assert_eq!(out, [8, 4, b'P', b'u', b'm', b'p', 0, 0, 0, 0]);
        assert_eq!(
            PointType::String(8).decode(&out),
            Some(Scalar::Text(b"Pump"))
        );
        PointType::String(3)
            .encode(Scalar::Text(b"Valve"), &mut out)
            .unwrap();
        assert_eq!(out[..5], [3, 3, b'V', b'a', b'l']);
    }
}
