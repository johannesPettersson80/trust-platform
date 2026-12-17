//! The addresses of S7 data as Siemens's tools write them (specification 51 §4 item 3), such as
//! `DB10.DBD4`, `MW20` and `I0.3`, and the items that read or write them (§10 item 6).

use core::fmt;
use core::str::FromStr;

use crate::Error;

/// An area of the CPU that S7 communication reads and writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Area {
    /// The process image of the inputs, `I`.
    Inputs,
    /// The process image of the outputs, `Q`.
    Outputs,
    /// The flags, Siemens's bit memory, `M`.
    Flags,
    /// The data block of this number, 1 to 65,535.
    DataBlock(u16),
}

impl Area {
    /// The area's code in an item (§10 item 6).
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Inputs => 0x81,
            Self::Outputs => 0x82,
            Self::Flags => 0x83,
            Self::DataBlock(_) => 0x84,
        }
    }

    /// The data block's number; 0 for another area.
    #[must_use]
    pub const fn block(self) -> u16 {
        match self {
            Self::DataBlock(number) => number,
            Self::Inputs | Self::Outputs | Self::Flags => 0,
        }
    }

    /// The area's letter in an address: `I`, `Q` or `M`; none for a data block.
    const fn letter(self) -> Option<char> {
        match self {
            Self::Inputs => Some('I'),
            Self::Outputs => Some('Q'),
            Self::Flags => Some('M'),
            Self::DataBlock(_) => None,
        }
    }
}

/// What an address names of its byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Width {
    /// This bit of the byte, 0 to 7.
    Bit(u8),
    /// The byte, `B`.
    Byte,
    /// The byte and the next, `W`.
    Word,
    /// The byte and the next three, `D`.
    DoubleWord,
}

impl Width {
    /// The bytes it names; a bit is moved in one byte.
    #[must_use]
    pub const fn bytes(self) -> u16 {
        match self {
            Self::Bit(_) | Self::Byte => 1,
            Self::Word => 2,
            Self::DoubleWord => 4,
        }
    }

    /// Its letter in an address: `X` for a bit, `B`, `W` or `D`.
    const fn letter(self) -> char {
        match self {
            Self::Bit(_) => 'X',
            Self::Byte => 'B',
            Self::Word => 'W',
            Self::DoubleWord => 'D',
        }
    }
}

/// An address of S7 data: its area, its byte and what it names of it, such as `DB10.DBD4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Address {
    /// The area.
    pub area: Area,
    /// The byte, 0 to 65,535.
    pub byte: u16,
    /// A bit of the byte, or the byte and the bytes after it.
    pub width: Width,
}

/// Why a text is no S7 address; its words follow the address in a refusal (§7, `BadAddress`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    /// The text is empty.
    Empty,
    /// It starts with no area: `DB`, `M`, `I`, `Q`, `E` or `A`.
    NoArea,
    /// A data block's number goes on without `.DBX`, `.DBB`, `.DBW` or `.DBD`.
    NoBlockWidth,
    /// The data block's number is missing, or not 1 to 65,535.
    BlockNumber,
    /// The byte is missing, or not 0 to 65,535.
    ByteNumber,
    /// A bit address lacks its bit, or the bit is not 0 to 7.
    Bit,
    /// A byte, word or double word address goes on after its byte.
    Trailing,
}

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "it is empty",
            Self::NoArea => "it names no area: it starts with DB, M, I or Q",
            Self::NoBlockWidth => "a data block's number goes on with .DBX, .DBB, .DBW or .DBD",
            Self::BlockNumber => "a data block's number is 1 to 65,535",
            Self::ByteNumber => "the byte is a number from 0 to 65,535",
            Self::Bit => "a bit address ends with its bit, 0 to 7",
            Self::Trailing => "a byte, word or double word address ends with its byte",
        })
    }
}

impl FromStr for Address {
    type Err = Invalid;

    /// Reads an address as Siemens's tools write it, with the English or the German mnemonics, in
    /// upper or lower case, with or without a leading `%` (§4 item 3).
    fn from_str(text: &str) -> Result<Self, Invalid> {
        let text = text.trim();
        let text = text.strip_prefix('%').unwrap_or(text).as_bytes();
        if text.is_empty() {
            return Err(Invalid::Empty);
        }
        let mut rest = Rest(text);
        let block_start = text.len() > 2 && text[..2].eq_ignore_ascii_case(b"DB");
        let area = if block_start && text[2].is_ascii_digit() {
            rest.0 = &text[2..];
            let number = rest.number().ok_or(Invalid::BlockNumber)?;
            let block = u16::try_from(number)
                .ok()
                .filter(|block| *block > 0)
                .ok_or(Invalid::BlockNumber)?;
            if !(rest.letters(".") && rest.letters("DB")) {
                return Err(Invalid::NoBlockWidth);
            }
            Area::DataBlock(block)
        } else {
            match rest.letter() {
                Some(b'M') => Area::Flags,
                Some(b'I' | b'E') => Area::Inputs,
                Some(b'Q' | b'A') => Area::Outputs,
                _ => return Err(Invalid::NoArea),
            }
        };
        let block = matches!(area, Area::DataBlock(_));
        let width = match rest.0.first().map(u8::to_ascii_uppercase) {
            Some(b'X') if block => Some(Width::Bit(0)),
            Some(b'B') => Some(Width::Byte),
            Some(b'W') => Some(Width::Word),
            Some(b'D') => Some(Width::DoubleWord),
            Some(digit) if digit.is_ascii_digit() && !block => None,
            _ if block => return Err(Invalid::NoBlockWidth),
            _ => return Err(Invalid::ByteNumber),
        };
        if width.is_some() {
            rest.0 = &rest.0[1..];
        }
        let byte = rest
            .number()
            .and_then(|byte| u16::try_from(byte).ok())
            .ok_or(Invalid::ByteNumber)?;
        let width = match width {
            None | Some(Width::Bit(_)) => {
                if !rest.letters(".") {
                    return Err(Invalid::Bit);
                }
                let bit = rest
                    .number()
                    .and_then(|bit| u8::try_from(bit).ok())
                    .filter(|bit| *bit <= 7)
                    .ok_or(Invalid::Bit)?;
                Width::Bit(bit)
            }
            Some(width) => width,
        };
        if !rest.0.is_empty() {
            return Err(if matches!(width, Width::Bit(_)) {
                Invalid::Bit
            } else {
                Invalid::Trailing
            });
        }
        Ok(Self { area, byte, width })
    }
}

impl fmt::Display for Address {
    /// The address as specification 51 §7 item 3 writes it: in upper case, with the English
    /// mnemonics and without `%`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let byte = self.byte;
        match (self.area.letter(), self.width) {
            (None, Width::Bit(bit)) => write!(f, "DB{}.DBX{byte}.{bit}", self.area.block()),
            (None, width) => write!(f, "DB{}.DB{}{byte}", self.area.block(), width.letter()),
            (Some(area), Width::Bit(bit)) => write!(f, "{area}{byte}.{bit}"),
            (Some(area), width) => write!(f, "{area}{}{byte}", width.letter()),
        }
    }
}

impl Address {
    /// The item that reads or writes `length` bytes from this address; for a bit address, its one
    /// bit, whatever `length` is (§6 item 6).
    #[must_use]
    pub fn item(self, length: u16) -> Item {
        let byte = u32::from(self.byte);
        match self.width {
            Width::Bit(bit) => Item::bit(self.area, byte, bit),
            Width::Byte | Width::Word | Width::DoubleWord => Item::bytes(self.area, byte, length),
        }
    }
}

/// The rest of an address being read.
struct Rest<'a>(&'a [u8]);

impl Rest<'_> {
    /// Takes `letters` when the rest starts with them in any case.
    fn letters(&mut self, letters: &str) -> bool {
        let letters = letters.as_bytes();
        match self.0.get(..letters.len()) {
            Some(start) if start.eq_ignore_ascii_case(letters) => {
                self.0 = &self.0[letters.len()..];
                true
            }
            _ => false,
        }
    }

    /// Takes the first letter, in upper case.
    fn letter(&mut self) -> Option<u8> {
        let (first, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(first.to_ascii_uppercase())
    }

    /// Takes the decimal number it starts with, at most 1,000,000; none without a digit.
    fn number(&mut self) -> Option<u32> {
        let digits = self
            .0
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        if digits == 0 {
            return None;
        }
        let mut value: u32 = 0;
        for digit in &self.0[..digits] {
            value = value
                .checked_mul(10)?
                .checked_add(u32::from(digit - b'0'))?
                .min(1_000_000);
        }
        self.0 = &self.0[digits..];
        Some(value)
    }
}

/// The most bits an item's address holds: three bytes (§10 item 6).
const ADDRESS_BITS: u32 = 1 << 24;

/// What one item of a request reads or writes (§10 item 6): bytes from a byte, or one bit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Item {
    /// The area.
    pub area: Area,
    /// The first byte.
    pub byte: u32,
    /// The bit, for an item of one bit.
    pub bit: Option<u8>,
    /// The bytes it moves, 1 for a bit.
    pub length: u16,
}

impl Item {
    /// The item of `length` bytes from `byte` of `area`.
    #[must_use]
    pub const fn bytes(area: Area, byte: u32, length: u16) -> Self {
        Self {
            area,
            byte,
            bit: None,
            length,
        }
    }

    /// The item of bit `bit` of `byte` of `area`.
    #[must_use]
    pub const fn bit(area: Area, byte: u32, bit: u8) -> Self {
        Self {
            area,
            byte,
            bit: Some(bit),
            length: 1,
        }
    }

    /// The item in parts of at most `part` bytes each, one after the other, for a range longer
    /// than one request carries (§10 item 6). A bit, and an item of at most `part` bytes, is its
    /// own one part; a `part` of 0 gives none.
    #[must_use]
    pub const fn parts(self, part: u16) -> Parts {
        Parts {
            item: self,
            done: 0,
            part,
        }
    }

    /// Writes the item's 12 bytes of a request (§10 item 6) into `out`.
    pub(crate) fn encode(self, out: &mut [u8; 12]) -> Result<(), Error> {
        let bit = self.bit.unwrap_or(0);
        let address = self
            .byte
            .checked_mul(8)
            .map(|bits| bits + u32::from(bit))
            .filter(|address| *address < ADDRESS_BITS && bit <= 7 && self.length > 0)
            .ok_or(Error::BadItem)?;
        let [_, high, middle, low] = address.to_be_bytes();
        let [length_high, length_low] = self.length.to_be_bytes();
        let [block_high, block_low] = self.area.block().to_be_bytes();
        // A bit moves as transport size 01 with a count of 1, bytes as 02 with their count.
        let size = if self.bit.is_some() { 0x01 } else { 0x02 };
        *out = [
            0x12,
            0x0A,
            0x10,
            size,
            length_high,
            length_low,
            block_high,
            block_low,
            self.area.code(),
            high,
            middle,
            low,
        ];
        Ok(())
    }
}

/// An item's parts: see [`Item::parts`].
#[derive(Debug, Clone)]
pub struct Parts {
    item: Item,
    /// The bytes the parts given so far cover.
    done: u16,
    part: u16,
}

impl Iterator for Parts {
    type Item = Item;

    fn next(&mut self) -> Option<Item> {
        if self.done >= self.item.length || self.part == 0 {
            return None;
        }
        if self.item.bit.is_some() {
            self.done = self.item.length;
            return Some(self.item);
        }
        let length = (self.item.length - self.done).min(self.part);
        let part = Item::bytes(
            self.item.area,
            self.item.byte.saturating_add(u32::from(self.done)),
            length,
        );
        self.done += length;
        Some(part)
    }
}

#[cfg(test)]
mod tests;
