//! The layout of a reference (specification 44 §7.3).

/// A reference as it lies in an area: 16 bytes on every target (specification 44 §7.3). A `REF_TO`
/// variable, an interface reference and a `POINTER TO` variable hold one.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RefValue {
    /// The id of the target's area, or [`AREA_CALL`](crate::AREA_CALL) for a call's own variable; 0
    /// with kind [`RefValue::NULL`].
    pub area: u8,
    /// What the reference names: [`RefValue::NULL`], [`RefValue::VARIABLE`],
    /// [`RefValue::INSTANCE`], [`RefValue::CHARACTER`], [`RefValue::POINTER`],
    /// [`RefValue::TEXT_BYTES`] or [`RefValue::TEXT_UNITS`].
    pub kind: u8,
    /// The generation the reference was taken in: [`crate::module::GENERATION`] for every reference
    /// a compiled program takes to a variable in an area. A dereference refuses a reference of
    /// another generation. For a call's own variable, the upper 16 of the 48 bits of the number
    /// that its first byte has while the call runs.
    pub generation: u16,
    /// The target's first byte in its area, or the lower 32 bits of its number for a call's own
    /// variable; a string's first byte, its length's, for a reference of kind
    /// [`RefValue::TEXT_BYTES`] or [`RefValue::TEXT_UNITS`].
    pub offset: u32,
    /// The bytes the target spans; for a reference of kind [`RefValue::POINTER`], the bytes from
    /// the target to the end of the pointer's object; for a reference of kind
    /// [`RefValue::TEXT_BYTES`], the string's length and its bytes, 2 + its capacity, and for one
    /// of kind [`RefValue::TEXT_UNITS`] its length and its code units, 2 + 2 × its capacity.
    pub extent: u32,
    /// Where the target lies in what the reference names: the 1-based index of a character
    /// reference's character; the 0-based index among a string's bytes of the first byte that a
    /// reference of kind [`RefValue::TEXT_BYTES`] names, or among a `WSTRING`'s code units of the
    /// unit that one of kind [`RefValue::TEXT_UNITS`] names; for a reference of kind
    /// [`RefValue::POINTER`], the bytes from the first byte of the pointer's object to the target;
    /// 0 otherwise.
    pub position: u32,
}

impl RefValue {
    /// `NULL`: no area, no target.
    pub const NULL_REF: Self = Self {
        area: 0,
        kind: Self::NULL,
        generation: 0,
        offset: 0,
        extent: 0,
        position: 0,
    };

    /// The kind of `NULL`.
    pub const NULL: u8 = 0;
    /// The kind of a reference to a variable.
    pub const VARIABLE: u8 = 1;
    /// The kind of a reference to a function block or class instance.
    pub const INSTANCE: u8 = 2;
    /// The kind of a reference to one character of a string.
    pub const CHARACTER: u8 = 3;
    /// The kind of a `POINTER TO` value.
    pub const POINTER: u8 = 4;
    /// The kind of a reference to bytes of a string, a byte or an array of bytes from the byte
    /// `position` (from 0), as the CODESYS profile takes a string as its bytes
    /// (`docs/IEC_DEVIATIONS.md` DEV-039). It names the whole string, so that a write through it
    /// can set the length the written bytes give the text (`module::Areas::bytes_written`).
    pub const TEXT_BYTES: u8 = 5;
    /// The kind of a reference to a code unit of a `WSTRING`, a `WORD` from the unit `position`
    /// (from 0), as the CODESYS profile takes `ws[i]` (`docs/IEC_DEVIATIONS.md` DEV-046). Like
    /// [`RefValue::TEXT_BYTES`] it names the whole string, so that a write through it sets the
    /// length the written units give the text.
    pub const TEXT_UNITS: u8 = 6;

    /// The bytes of a reference as it lies in an area.
    pub const SIZE: usize = 16;

    /// The reference as its [`RefValue::SIZE`] bytes lie in an area (specification 44 §7.3): the
    /// area id, the kind, the generation from byte 2, the offset from 4, the extent from 8 and the
    /// position from 12, each number little-endian.
    #[must_use]
    pub fn to_bytes(self) -> [u8; Self::SIZE] {
        let mut bytes = [0u8; Self::SIZE];
        bytes[0] = self.area;
        bytes[1] = self.kind;
        bytes[2..4].copy_from_slice(&self.generation.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.offset.to_le_bytes());
        bytes[8..12].copy_from_slice(&self.extent.to_le_bytes());
        bytes[12..16].copy_from_slice(&self.position.to_le_bytes());
        bytes
    }

    /// The reference that `bytes` hold, laid out as [`RefValue::to_bytes`] writes them.
    #[must_use]
    pub fn from_bytes(bytes: &[u8; Self::SIZE]) -> Self {
        let [area, kind, g0, g1, o0, o1, o2, o3, e0, e1, e2, e3, p0, p1, p2, p3] = *bytes;
        Self {
            area,
            kind,
            generation: u16::from_le_bytes([g0, g1]),
            offset: u32::from_le_bytes([o0, o1, o2, o3]),
            extent: u32::from_le_bytes([e0, e1, e2, e3]),
            position: u32::from_le_bytes([p0, p1, p2, p3]),
        }
    }
}
