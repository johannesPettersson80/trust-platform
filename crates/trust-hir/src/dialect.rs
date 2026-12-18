//! Language rules supplied to the semantic model.

pub use trust_language::{Dialect, VENDOR_PROFILES};

#[cfg(test)]
mod tests {
    use super::Dialect;

    /// Every vendor profile of specification 14 selects the rules its conversion profile selects
    /// (specification 07 §2.10), any case and with white space around it; an empty name is IEC;
    /// a misspelled one selects nothing. Catches TwinCAT or Beckhoff analyzed under the IEC rules
    /// while they convert under CODESYS's, and a typo silently analyzed as IEC.
    #[test]
    fn the_vendor_profiles() {
        for name in ["codesys", "CODESYS", " beckhoff ", "TwinCAT"] {
            assert_eq!(
                Dialect::from_vendor_profile(name),
                Some(Dialect::Codesys),
                "{name}"
            );
        }
        for name in ["iec", "Siemens", "mitsubishi", "GXWorks3", "", "  "] {
            assert_eq!(
                Dialect::from_vendor_profile(name),
                Some(Dialect::Iec),
                "{name:?}"
            );
        }
        assert_eq!(Dialect::from_vendor_profile("codesis"), None);
        assert_eq!(Dialect::default(), Dialect::Iec);
    }

    /// A profile name selects nothing when it is empty, where the setting selects IEC, and each
    /// rules' name selects them again. Catches an empty `load` profile taken as IEC and a name
    /// that does not round-trip through a saved selection.
    #[test]
    fn the_dialect_profile_names() {
        assert_eq!(Dialect::from_profile_name(""), None);
        assert_eq!(Dialect::from_profile_name("  "), None);
        assert_eq!(
            Dialect::from_profile_name(" TwinCAT "),
            Some(Dialect::Codesys)
        );
        for dialect in [Dialect::Iec, Dialect::Codesys] {
            assert_eq!(Dialect::from_profile_name(dialect.name()), Some(dialect));
        }
        assert_eq!(
            super::VENDOR_PROFILES,
            [
                "beckhoff",
                "codesys",
                "gxworks3",
                "iec",
                "mitsubishi",
                "siemens",
                "twincat"
            ]
        );
    }
}
