//! The little-endian fields of every frame (specification 50 §2), written into the caller's buffer
//! and read from the bytes that came.

use crate::Error;

/// Writes fields into the caller's buffer from its start, refusing what does not fit.
#[derive(Debug)]
pub struct Writer<'a> {
    buf: &'a mut [u8],
    len: usize,
}

impl<'a> Writer<'a> {
    /// A writer at the start of `buf`.
    pub fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, len: 0 }
    }

    /// The bytes written so far.
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether nothing is written yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The bytes written so far.
    #[must_use]
    pub fn written(&self) -> &[u8] {
        &self.buf[..self.len]
    }

    /// Writes `bytes`.
    ///
    /// # Errors
    ///
    /// [`Error::BufferTooSmall`] when they do not fit; nothing is written then.
    pub fn bytes(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let end = self.len + bytes.len();
        let Some(room) = self.buf.get_mut(self.len..end) else {
            return Err(Error::BufferTooSmall {
                needed: end,
                available: self.buf.len(),
            });
        };
        room.copy_from_slice(bytes);
        self.len = end;
        Ok(())
    }

    /// Writes a byte.
    ///
    /// # Errors
    ///
    /// [`Error::BufferTooSmall`] when it does not fit.
    pub fn u8(&mut self, value: u8) -> Result<(), Error> {
        self.bytes(&[value])
    }

    /// Writes a UINT, low byte first.
    ///
    /// # Errors
    ///
    /// [`Error::BufferTooSmall`] when it does not fit.
    pub fn u16(&mut self, value: u16) -> Result<(), Error> {
        self.bytes(&value.to_le_bytes())
    }

    /// Writes a UDINT, low byte first.
    ///
    /// # Errors
    ///
    /// [`Error::BufferTooSmall`] when it does not fit.
    pub fn u32(&mut self, value: u32) -> Result<(), Error> {
        self.bytes(&value.to_le_bytes())
    }

    /// Writes `value` over the two bytes at `at`, which were written before: a length known only
    /// once what it counts is written.
    pub(crate) fn patch_u16(&mut self, at: usize, value: u16) {
        self.buf[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }

    /// Writes `value` over the byte at `at`, which was written before.
    pub(crate) fn patch_u8(&mut self, at: usize, value: u8) {
        self.buf[at] = value;
    }

    /// Writes a UINT placeholder and then what `body` writes, and puts the length of that into
    /// the placeholder.
    pub(crate) fn counted_u16(
        &mut self,
        what: &'static str,
        body: impl FnOnce(&mut Self) -> Result<(), Error>,
    ) -> Result<usize, Error> {
        let at = self.len;
        self.u16(0)?;
        body(self)?;
        let size = self.len - at - 2;
        self.patch_u16(at, u16_of(what, size)?);
        Ok(size)
    }
}

/// `size` as a UINT field.
pub(crate) fn u16_of(what: &'static str, size: usize) -> Result<u16, Error> {
    u16::try_from(size).map_err(|_| Error::TooLarge {
        what,
        size,
        max: usize::from(u16::MAX),
    })
}

/// Reads fields from the bytes that came, from their start, refusing what is missing.
#[derive(Debug, Clone)]
pub struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    /// A reader at the start of `bytes`.
    #[must_use]
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    /// The next `len` bytes.
    ///
    /// # Errors
    ///
    /// [`Error::Truncated`] naming `what` when fewer are left.
    pub fn take(&mut self, len: usize, what: &'static str) -> Result<&'a [u8], Error> {
        let end = self.at.checked_add(len).ok_or(Error::Truncated { what })?;
        let taken = self
            .bytes
            .get(self.at..end)
            .ok_or(Error::Truncated { what })?;
        self.at = end;
        Ok(taken)
    }

    /// The next byte.
    ///
    /// # Errors
    ///
    /// [`Error::Truncated`] naming `what` when none is left.
    pub fn u8(&mut self, what: &'static str) -> Result<u8, Error> {
        Ok(self.take(1, what)?[0])
    }

    /// The next UINT, low byte first.
    ///
    /// # Errors
    ///
    /// [`Error::Truncated`] naming `what` when fewer than two bytes are left.
    pub fn u16(&mut self, what: &'static str) -> Result<u16, Error> {
        let bytes = self.take(2, what)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    /// The next UDINT, low byte first.
    ///
    /// # Errors
    ///
    /// [`Error::Truncated`] naming `what` when fewer than four bytes are left.
    pub fn u32(&mut self, what: &'static str) -> Result<u32, Error> {
        let bytes = self.take(4, what)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// The bytes not read yet.
    #[must_use]
    pub fn rest(&self) -> &'a [u8] {
        &self.bytes[self.at..]
    }

    /// How many bytes were read.
    #[must_use]
    pub fn position(&self) -> usize {
        self.at
    }
}
