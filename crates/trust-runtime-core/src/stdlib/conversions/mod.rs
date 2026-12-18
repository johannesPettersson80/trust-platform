//! Type conversion functions.

mod bcd;
mod bitstring;
mod dispatch;
mod numeric;
mod spec;
mod string;
mod time;
mod types;
mod util;

pub use types::ConversionType;

use super::StandardLibrary;
use crate::error::RuntimeError;
use crate::value::Value;

pub use spec::ConversionSpec;

/// The rules of the type conversion functions (docs/specs/07-standard-functions.md 2.10).
/// `Iec` is truST's IEC 61131-3 behaviour; `Codesys` follows CODESYS.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ConversionProfile {
    /// truST's IEC 61131-3 conversion rules.
    #[default]
    Iec,
    /// The conversion rules of CODESYS, Beckhoff and TwinCAT projects.
    Codesys,
}

/// The accepted `vendor_profile` names, which `trust_language` resolves.
pub use trust_language::VENDOR_PROFILES;

/// The conversion rules of the language rules a project selected: the CODESYS rules for the
/// CODESYS language rules, the IEC rules for the IEC ones (specification 07 §2.10).
impl From<trust_language::Dialect> for ConversionProfile {
    fn from(language: trust_language::Dialect) -> Self {
        match language {
            trust_language::Dialect::Iec => Self::Iec,
            trust_language::Dialect::Codesys => Self::Codesys,
        }
    }
}

impl ConversionProfile {
    /// The conversion rules of a `vendor_profile` name (trimmed, any case): those of the
    /// language rules the name selects (`trust_language::Dialect::from_profile_name`); `None` for
    /// an empty name and for a name that is not in [`VENDOR_PROFILES`].
    #[must_use]
    pub fn from_vendor_profile(name: &str) -> Option<Self> {
        trust_language::Dialect::from_profile_name(name).map(Self::from)
    }

    /// The name of the rules: `iec` or `codesys`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Iec => "iec",
            Self::Codesys => "codesys",
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum ConversionMode {
    Round,
    Trunc,
}

/// Conversion recognition is algorithmic; no stored function registration is required.
pub fn register(_lib: &mut StandardLibrary) {}

/// Whether a name denotes a supported conversion syntax.
pub fn is_conversion_name(name: &str) -> bool {
    conversion_spec(name).is_some()
}

/// Recognize and execute a conversion, retaining recognition separately from errors.
pub fn call_conversion(name: &str, args: &[Value]) -> Option<Result<Value, RuntimeError>> {
    call_conversion_with(name, args, ConversionProfile::Iec)
}

/// A conversion function under the given rules.
pub fn call_conversion_with(
    name: &str,
    args: &[Value],
    profile: ConversionProfile,
) -> Option<Result<Value, RuntimeError>> {
    let spec = conversion_spec(name)?;
    Some(call_conversion_spec_with(spec, args, profile))
}

/// Parse a conversion name to a reusable typed descriptor.
pub fn conversion_spec(name: &str) -> Option<ConversionSpec> {
    spec::parse_conversion_spec(name)
}

/// Execute a parsed conversion with its original width and fault rules, under the IEC rules.
pub fn call_conversion_spec(spec: ConversionSpec, args: &[Value]) -> Result<Value, RuntimeError> {
    call_conversion_spec_with(spec, args, ConversionProfile::Iec)
}

/// Execute a parsed conversion under the given rules.
pub fn call_conversion_spec_with(
    spec: ConversionSpec,
    args: &[Value],
    profile: ConversionProfile,
) -> Result<Value, RuntimeError> {
    dispatch::apply_conversion(spec, args, profile)
}
