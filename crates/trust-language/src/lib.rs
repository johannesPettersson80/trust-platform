//! The project's source language. Shared with portable runtimes so the name
//! table can be used without a compiler or allocator (specification 07 §2.10).

#![no_std]
#![forbid(unsafe_code)]

mod rules;
pub use rules::*;

/// The rules a project's Structured Text follows where a vendor departs from IEC 61131-3.
///
/// The `[project] vendor_profile` of the project selects it, also determining the
/// conversion rules (specification 07 §2.10). The names `codesys`, `beckhoff` and `twincat` select
/// [`Dialect::Codesys`]. The names `iec`, `siemens`, `mitsubishi` and `gxworks3`, an
/// empty name or none select [`Dialect::Iec`]. Each departure of a profile is recorded in
/// `docs/IEC_DEVIATIONS.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Dialect {
    /// IEC 61131-3 Ed.3 as truST reads it (`docs/IEC_DECISIONS.md`).
    #[default]
    Iec,
    /// The IEC rules with the CODESYS departures: public function block variables, assignment to
    /// a function block's inputs in its body, access to a program's variables by its name,
    /// references dereferenced without `^`, a derived function block's variable named like a
    /// base's `VAR_TEMP` variable, and a derived function block's method that overrides its
    /// base's by its name, without `OVERRIDE`.
    Codesys,
}

/// Each `vendor_profile` name and the rules it selects, in alphabetical order: the one table by
/// which every tool resolves a name (specification 07 §2.10, specification 14 §7.6).
const VENDOR_PROFILE_RULES: [(&str, Dialect); 7] = [
    ("beckhoff", Dialect::Codesys),
    ("codesys", Dialect::Codesys),
    ("gxworks3", Dialect::Iec),
    ("iec", Dialect::Iec),
    ("mitsubishi", Dialect::Iec),
    ("siemens", Dialect::Iec),
    ("twincat", Dialect::Codesys),
];

/// The accepted `vendor_profile` names, in alphabetical order: the vendor profiles of
/// `trust-lsp.toml` (docs/public/reference/config/vendor-profiles.md) and `iec`.
pub const VENDOR_PROFILES: [&str; 7] = {
    let mut names = [""; 7];
    let mut index = 0;
    while index < names.len() {
        names[index] = VENDOR_PROFILE_RULES[index].0;
        index += 1;
    }
    names
};

impl Dialect {
    /// The rules a `vendor_profile` name selects (trimmed, any case); `None` for an empty name
    /// and for a name not in [`VENDOR_PROFILES`], which the caller reports instead of guessing.
    #[must_use]
    pub fn from_profile_name(name: &str) -> Option<Self> {
        let name = name.trim();
        VENDOR_PROFILE_RULES
            .iter()
            .find(|(candidate, _)| name.eq_ignore_ascii_case(candidate))
            .map(|&(_, dialect)| dialect)
    }

    /// The rules of a `[project] vendor_profile` setting: an empty or blank setting selects the
    /// default rules, as no setting does; any other name as [`Dialect::from_profile_name`].
    #[must_use]
    pub fn from_vendor_profile(name: &str) -> Option<Self> {
        if name.trim().is_empty() {
            Some(Self::default())
        } else {
            Self::from_profile_name(name)
        }
    }

    /// The name that selects these rules again: `iec` or `codesys`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Iec => "iec",
            Self::Codesys => "codesys",
        }
    }

    /// Whether the CODESYS departures apply.
    #[must_use]
    pub fn is_codesys(self) -> bool {
        self == Self::Codesys
    }
}
