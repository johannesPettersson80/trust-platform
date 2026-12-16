//! How a global's type lies over a tag's bytes (specification 50 §4 item 2): which types of the
//! controller a global takes, and the value of its bytes and the bytes of its value.

use smol_str::SmolStr;
use trust_enip::logix::{code, DataType};
use trust_runtime_core::native::image::type_kind;
use trust_runtime_core::native::memory::TypeShape;

use crate::value::{ArrayValue, Value};

/// The booleans a controller packs into one `DWORD`.
const BOOLS_PER_DWORD: usize = 32;
/// The bytes before the characters of a string: its length, a `DINT`.
const STRING_HEADER: usize = 4;
/// The characters of Logix's own `STRING`, which follow its length and precede two pad bytes
/// (1756-PM020).
const STRING_CHARACTERS: usize = 82;

/// The type of one element of a global (§4 item 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scalar {
    Bool,
    SInt,
    Int,
    DInt,
    LInt,
    USInt,
    UInt,
    UDInt,
    ULInt,
    Real,
    LReal,
    Byte,
    Word,
    DWord,
    LWord,
    /// `STRING[n]`, by its capacity.
    Text(u32),
}

impl Scalar {
    fn of_kind(kind: u32) -> Option<Self> {
        Some(match kind {
            type_kind::BOOL => Self::Bool,
            type_kind::SINT => Self::SInt,
            type_kind::INT => Self::Int,
            type_kind::DINT => Self::DInt,
            type_kind::LINT => Self::LInt,
            type_kind::USINT => Self::USInt,
            type_kind::UINT => Self::UInt,
            type_kind::UDINT => Self::UDInt,
            type_kind::ULINT => Self::ULInt,
            type_kind::REAL => Self::Real,
            type_kind::LREAL => Self::LReal,
            type_kind::BYTE => Self::Byte,
            type_kind::WORD => Self::Word,
            type_kind::DWORD => Self::DWord,
            type_kind::LWORD => Self::LWord,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Self::Bool => "BOOL",
            Self::SInt => "SINT",
            Self::Int => "INT",
            Self::DInt => "DINT",
            Self::LInt => "LINT",
            Self::USInt => "USINT",
            Self::UInt => "UINT",
            Self::UDInt => "UDINT",
            Self::ULInt => "ULINT",
            Self::Real => "REAL",
            Self::LReal => "LREAL",
            Self::Byte => "BYTE",
            Self::Word => "WORD",
            Self::DWord => "DWORD",
            Self::LWord => "LWORD",
            Self::Text(_) => "STRING",
        }
    }

    /// The bytes of one element; none for a string, whose size the controller's type gives.
    fn width(self) -> Option<usize> {
        match self {
            Self::Bool | Self::SInt | Self::USInt | Self::Byte => Some(1),
            Self::Int | Self::UInt | Self::Word => Some(2),
            Self::DInt | Self::UDInt | Self::Real | Self::DWord => Some(4),
            Self::LInt | Self::ULInt | Self::LReal | Self::LWord => Some(8),
            Self::Text(_) => None,
        }
    }

    /// The type codes of the controller that take this type: one, but for a bit string, which
    /// takes the bit string and the signed and unsigned integers of its width, the bits unchanged.
    fn codes(self) -> &'static [u16] {
        match self {
            Self::Bool => &[code::BOOL],
            Self::SInt => &[code::SINT],
            Self::Int => &[code::INT],
            Self::DInt => &[code::DINT],
            Self::LInt => &[code::LINT],
            Self::USInt => &[code::USINT],
            Self::UInt => &[code::UINT],
            Self::UDInt => &[code::UDINT],
            Self::ULInt => &[code::ULINT],
            Self::Real => &[code::REAL],
            Self::LReal => &[code::LREAL],
            Self::Byte => &[code::BYTE, code::SINT, code::USINT],
            Self::Word => &[code::WORD, code::INT, code::UINT],
            Self::DWord => &[code::DWORD, code::DINT, code::UDINT],
            Self::LWord => &[code::LWORD, code::LINT, code::ULINT],
            Self::Text(_) => &[],
        }
    }
}

/// What the controller's tag turned out to be, which a point keeps after its first read: the type
/// and the bytes of one element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wire {
    /// The controller's type.
    pub ty: DataType,
    /// The bytes of one element.
    pub element: usize,
}

/// Why the controller's type is not the global's: the controller's type in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mismatch {
    /// The type the controller has, as its programming tool names it.
    pub controller: String,
}

/// How a global's value lies over the bytes of its tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    scalar: Scalar,
    /// The bounds of each dimension of an array; empty for a scalar.
    dimensions: Vec<(i64, i64)>,
    /// The elements of the global.
    elements: usize,
    /// An array of `BOOL`, which the controller packs 32 to a `DWORD`.
    packed: bool,
}

impl Layout {
    /// The layout of a global of `shape`.
    ///
    /// # Errors
    ///
    /// Why the type has no Logix type a point can take, in words.
    pub fn of(shape: &TypeShape) -> Result<Self, String> {
        match shape {
            TypeShape::Array {
                element,
                dimensions,
            } => {
                let scalar = Self::scalar(element)?;
                let mut elements = 1usize;
                for (low, high) in dimensions {
                    let size = usize::try_from(high - low + 1)
                        .map_err(|_| "an array with a dimension of no element".to_string())?;
                    elements = elements
                        .checked_mul(size)
                        .ok_or_else(|| "an array too large".to_string())?;
                }
                let packed = scalar == Scalar::Bool;
                if packed && !elements.is_multiple_of(BOOLS_PER_DWORD) {
                    return Err(format!(
                        "an array of BOOL holds a multiple of {BOOLS_PER_DWORD} elements, as the controller packs {BOOLS_PER_DWORD} to a DWORD; this one holds {elements}"
                    ));
                }
                Ok(Self {
                    scalar,
                    dimensions: dimensions.clone(),
                    elements,
                    packed,
                })
            }
            other => Ok(Self {
                scalar: Self::scalar(other)?,
                dimensions: Vec::new(),
                elements: 1,
                packed: false,
            }),
        }
    }

    fn scalar(shape: &TypeShape) -> Result<Scalar, String> {
        match shape {
            TypeShape::Elementary(kind) | TypeShape::Subrange(kind) => Scalar::of_kind(*kind)
                .ok_or_else(|| "a type with no Logix type a point can take".to_string()),
            TypeShape::Text {
                wide: false,
                capacity,
            } => Ok(Scalar::Text(*capacity)),
            TypeShape::Text { wide: true, .. } => {
                Err("a WSTRING has no Logix type a point can take".into())
            }
            TypeShape::Enumeration { .. } => {
                Err("an enumeration has no Logix type a point can take".into())
            }
            TypeShape::Array { .. } => Err("an array of arrays has no Logix type".into()),
            TypeShape::Other => Err(
                "a structure, a union or an instance has no Logix type a point can take: bind its members, each by its own point"
                    .into(),
            ),
        }
    }

    /// The type as the declaration names it: `DINT`, or `ARRAY[..] OF DINT` for an array.
    #[must_use]
    pub fn declared(&self) -> String {
        if self.dimensions.is_empty() {
            self.scalar.name().to_string()
        } else {
            format!("ARRAY[..] OF {}", self.scalar.name())
        }
    }

    /// The elements of the controller's tag that the global exchanges: its own, or for an array
    /// of `BOOL` one `DWORD` to 32 of them.
    #[must_use]
    pub fn request_elements(&self) -> usize {
        if self.packed {
            self.elements / BOOLS_PER_DWORD
        } else {
            self.elements
        }
    }

    /// Whether the global is `REAL` or `LREAL` or an array of them, which a point writes only
    /// when its numbers are finite (§5 item 4).
    #[must_use]
    pub fn is_float(&self) -> bool {
        matches!(self.scalar, Scalar::Real | Scalar::LReal)
    }

    /// Checks the controller's type `ty`, with the `bytes` of its `request_elements` elements,
    /// against the global's, and gives what the point keeps of it.
    ///
    /// # Errors
    ///
    /// The controller's type in words when it is not one the global takes (§4 item 2): a signed
    /// and an unsigned type, and two widths, never match.
    pub fn check(&self, ty: DataType, bytes: usize) -> Result<Wire, Mismatch> {
        let mismatch = || Mismatch {
            controller: ty.name().to_string(),
        };
        let count = self.request_elements().max(1);
        let element = bytes / count;
        if !bytes.is_multiple_of(count) {
            return Err(mismatch());
        }
        if self.packed {
            return if ty == DataType::Atomic(code::DWORD) && element == 4 {
                Ok(Wire { ty, element })
            } else {
                Err(mismatch())
            };
        }
        match (self.scalar, ty) {
            (Scalar::Text(_), DataType::Structure(handle)) => {
                // Logix's STRING, or a string type of the user's: a length and the characters.
                // The structure's template is not read, so a handle other than STRING's passes
                // when its bytes can be a length and as many characters.
                let string = handle == code::STRING_HANDLE
                    || (element > STRING_HEADER && element.is_multiple_of(STRING_HEADER));
                if string {
                    Ok(Wire { ty, element })
                } else {
                    Err(mismatch())
                }
            }
            (scalar, DataType::Atomic(found))
                if scalar.codes().contains(&found) && Some(element) == scalar.width() =>
            {
                Ok(Wire { ty, element })
            }
            _ => Err(mismatch()),
        }
    }

    /// The value of the global that the `bytes` of a read give, `wire` being what the point
    /// learned of the tag.
    ///
    /// # Errors
    ///
    /// Words for bytes that are not the global's elements.
    pub fn decode(&self, wire: &Wire, bytes: &[u8]) -> Result<Value, String> {
        let wanted = self.request_elements() * wire.element;
        if bytes.len() != wanted {
            return Err(format!("{} bytes came, {wanted} were due", bytes.len()));
        }
        if self.dimensions.is_empty() {
            return Ok(self.element(wire, bytes));
        }
        let elements = if self.packed {
            (0..self.elements)
                .map(|index| {
                    let at = index / BOOLS_PER_DWORD * 4;
                    let word = u32::from_le_bytes([
                        bytes[at],
                        bytes[at + 1],
                        bytes[at + 2],
                        bytes[at + 3],
                    ]);
                    Value::Bool(((word >> (index % BOOLS_PER_DWORD)) & 1) == 1)
                })
                .collect()
        } else {
            bytes
                .chunks_exact(wire.element)
                .map(|chunk| self.element(wire, chunk))
                .collect()
        };
        Ok(Value::Array(Box::new(ArrayValue::from_canonical_parts(
            elements,
            self.dimensions.clone(),
        ))))
    }

    /// One element of the global from the `element` bytes of one element of the tag.
    fn element(&self, wire: &Wire, bytes: &[u8]) -> Value {
        fn take<const N: usize>(bytes: &[u8]) -> [u8; N] {
            let mut array = [0u8; N];
            array.copy_from_slice(&bytes[..N]);
            array
        }
        match self.scalar {
            Scalar::Bool => Value::Bool(bytes[0] != 0),
            Scalar::SInt => Value::SInt(i8::from_le_bytes(take(bytes))),
            Scalar::Int => Value::Int(i16::from_le_bytes(take(bytes))),
            Scalar::DInt => Value::DInt(i32::from_le_bytes(take(bytes))),
            Scalar::LInt => Value::LInt(i64::from_le_bytes(take(bytes))),
            Scalar::USInt => Value::USInt(bytes[0]),
            Scalar::UInt => Value::UInt(u16::from_le_bytes(take(bytes))),
            Scalar::UDInt => Value::UDInt(u32::from_le_bytes(take(bytes))),
            Scalar::ULInt => Value::ULInt(u64::from_le_bytes(take(bytes))),
            Scalar::Real => Value::Real(f32::from_le_bytes(take(bytes))),
            Scalar::LReal => Value::LReal(f64::from_le_bytes(take(bytes))),
            Scalar::Byte => Value::Byte(bytes[0]),
            Scalar::Word => Value::Word(u16::from_le_bytes(take(bytes))),
            Scalar::DWord => Value::DWord(u32::from_le_bytes(take(bytes))),
            Scalar::LWord => Value::LWord(u64::from_le_bytes(take(bytes))),
            Scalar::Text(capacity) => {
                let room = room(wire);
                let length = i32::from_le_bytes(take(bytes));
                let length = usize::try_from(length).unwrap_or(0).min(room);
                // The characters are bytes: a character above 127 passes as its byte
                // (ISO 8859-1), and a string longer than the global's capacity is cut (§4 item 2).
                let text: String = bytes[STRING_HEADER..STRING_HEADER + length]
                    .iter()
                    .take(usize::try_from(capacity).unwrap_or(usize::MAX))
                    .map(|byte| char::from(*byte))
                    .collect();
                Value::String(SmolStr::new(text))
            }
        }
    }

    /// The bytes of a write of `value`, `wire` being what the point learned of the tag.
    ///
    /// # Errors
    ///
    /// Words for a value that is not one of the global's type.
    pub fn encode(&self, wire: &Wire, value: &Value) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::with_capacity(self.request_elements() * wire.element);
        if self.dimensions.is_empty() {
            self.push(wire, value, &mut bytes)?;
            return Ok(bytes);
        }
        let Value::Array(array) = value else {
            return Err("the global does not hold an array".into());
        };
        if array.elements().len() != self.elements {
            return Err(format!(
                "the array holds {} elements, {} were due",
                array.elements().len(),
                self.elements
            ));
        }
        if self.packed {
            let mut words = vec![0u32; self.elements / BOOLS_PER_DWORD];
            for (index, element) in array.elements().iter().enumerate() {
                if matches!(element, Value::Bool(true)) {
                    words[index / BOOLS_PER_DWORD] |= 1 << (index % BOOLS_PER_DWORD);
                }
            }
            for word in words {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
            return Ok(bytes);
        }
        for element in array.elements() {
            self.push(wire, element, &mut bytes)?;
        }
        Ok(bytes)
    }

    fn push(&self, wire: &Wire, value: &Value, out: &mut Vec<u8>) -> Result<(), String> {
        match (self.scalar, value) {
            (Scalar::Bool, Value::Bool(on)) => out.push(if *on { 0xFF } else { 0 }),
            (Scalar::SInt, Value::SInt(v)) => out.extend_from_slice(&v.to_le_bytes()),
            (Scalar::Int, Value::Int(v)) => out.extend_from_slice(&v.to_le_bytes()),
            (Scalar::DInt, Value::DInt(v)) => out.extend_from_slice(&v.to_le_bytes()),
            (Scalar::LInt, Value::LInt(v)) => out.extend_from_slice(&v.to_le_bytes()),
            (Scalar::USInt, Value::USInt(v)) | (Scalar::Byte, Value::Byte(v)) => out.push(*v),
            (Scalar::UInt, Value::UInt(v)) | (Scalar::Word, Value::Word(v)) => {
                out.extend_from_slice(&v.to_le_bytes());
            }
            (Scalar::UDInt, Value::UDInt(v)) | (Scalar::DWord, Value::DWord(v)) => {
                out.extend_from_slice(&v.to_le_bytes());
            }
            (Scalar::ULInt, Value::ULInt(v)) | (Scalar::LWord, Value::LWord(v)) => {
                out.extend_from_slice(&v.to_le_bytes());
            }
            (Scalar::Real, Value::Real(v)) => out.extend_from_slice(&v.to_le_bytes()),
            (Scalar::LReal, Value::LReal(v)) => out.extend_from_slice(&v.to_le_bytes()),
            (Scalar::Text(_), Value::String(text)) => {
                let room = room(wire);
                // The characters are bytes: ISO 8859-1, and a character it lacks passes as `?`; what
                // the controller's string cannot hold is cut.
                let characters: Vec<u8> = text
                    .chars()
                    .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
                    .take(room)
                    .collect();
                let length = i32::try_from(characters.len()).unwrap_or(i32::MAX);
                out.extend_from_slice(&length.to_le_bytes());
                out.extend_from_slice(&characters);
                // The rest of the characters, and any pad bytes, are zeros.
                out.resize(
                    out.len() + wire.element - STRING_HEADER - characters.len(),
                    0,
                );
            }
            _ => return Err(format!("the global does not hold a {}", self.scalar.name())),
        }
        Ok(())
    }
}

/// The characters that the controller's string of `wire` holds: Logix's own `STRING` holds 82 of
/// the bytes after its length, a string type of the user's the bytes it has.
fn room(wire: &Wire) -> usize {
    let after_length = wire.element.saturating_sub(STRING_HEADER);
    if wire.ty == DataType::Structure(code::STRING_HANDLE) {
        after_length.min(STRING_CHARACTERS)
    } else {
        after_length
    }
}

/// Whether `value`, a `REAL` or `LREAL` or an array of them, holds only finite numbers.
#[must_use]
pub fn is_finite(value: &Value) -> bool {
    match value {
        Value::Real(v) => v.is_finite(),
        Value::LReal(v) => v.is_finite(),
        Value::Array(array) => array.elements().iter().all(is_finite),
        _ => true,
    }
}
