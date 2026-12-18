//! Language rules supplied to the semantic model.

pub use trust_language::{
    Dialect, FunctionResult, MemberVisibility, OutputBinding, SizeOfType, StringIndex,
    VENDOR_PROFILES,
};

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

#[cfg(test)]
mod rule_tests {
    use super::Dialect;

    #[test]
    fn profile_rules_preserve_legacy_decisions() {
        // Specifications 04, 09 and 10 §4.8. The legacy Siemens preset keeps
        // IEC binding and lifecycle semantics. TwinCAT uses the CODESYS departures.
        for name in ["iec", "siemens", "gxworks3", "mitsubishi"] {
            let rule = Dialect::from_vendor_profile(name).unwrap().rules();
            assert!(
                rule.arguments.outputs == crate::dialect::OutputBinding::PositionalOrNamed
                    && !rule.arguments.empty_named_arguments,
                "{name}"
            );
            assert!(
                !rule.references.implicit_reference_deref
                    && rule.values.string_index == crate::dialect::StringIndex::CharacterPosition,
                "{name}"
            );
            assert!(
                !rule.lifecycle.fb_init && !rule.lifecycle.fb_exit && !rule.lifecycle.fb_reinit,
                "{name}"
            );
        }
        for name in ["codesys", "beckhoff", "twincat"] {
            let rule = Dialect::from_vendor_profile(name).unwrap().rules();
            assert!(
                rule.arguments.outputs == crate::dialect::OutputBinding::NamedOnly
                    && rule.arguments.empty_named_arguments,
                "{name}"
            );
            assert!(
                rule.references.implicit_reference_deref
                    && rule.values.string_index == crate::dialect::StringIndex::CodeUnitOffset,
                "{name}"
            );
            assert!(
                rule.lifecycle.fb_init && rule.lifecycle.fb_exit && rule.lifecycle.fb_reinit,
                "{name}"
            );
        }
    }
}
