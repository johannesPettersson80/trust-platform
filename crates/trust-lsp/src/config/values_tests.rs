//! Each value list of `trust-lsp.toml` (`values.rs`) against the reading of its setting
//! (specification 25 §12.2): each value and each of its other spellings, as written and in capitals
//! with spaces around it, is read as the value of its own place, and a value of none of them is
//! refused or warned about. Each list of what the values are read as is written out by hand.

use tower_lsp::lsp_types::DiagnosticSeverity;
use trust_runtime::config::choices::{tie_mismatch, Choice};
use trust_runtime::stdlib::conversions::{ConversionProfile, VENDOR_PROFILES};

use super::diagnostics::configuration_issues;
use super::file::DiagnosticSection;
use super::{apply_rule_pack, parse_severity, values, DiagnosticSettings, WorkspaceVisibility};

/// Asserts that `check` and `list`, the values of `setting`, agree, as the file writes the values
/// and in capitals with spaces around them.
fn tied<T: PartialEq + std::fmt::Debug, E>(
    setting: &str,
    list: &[Choice],
    check: impl Fn(&str) -> Result<T, E>,
    variants: &[T],
) {
    assert_eq!(tie_mismatch(list, &check, variants), None, "{setting}");
    let shouted = |text: &str| check(&format!(" {} ", text.to_ascii_uppercase()));
    assert_eq!(
        tie_mismatch(list, shouted, variants),
        None,
        "{setting}, in capitals with spaces"
    );
}

/// Whether the settings file `text` warns with `code`.
fn warns(text: &str, code: &str) -> bool {
    configuration_issues(text)
        .iter()
        .any(|issue| issue.code == code)
}

/// The vendor profiles are the names that the runtime takes, read as the rules that the hover
/// gives each, and only `siemens` switches `W004` and `W005` off. Wrong behaviour caught: a name
/// that the runtime refuses offered, a TwinCAT name said to take IEC 61131-3's rules, or `W004`
/// said to stay on with `siemens`.
#[test]
fn the_vendor_profiles_are_the_names_that_the_runtime_takes() {
    let listed: Vec<&str> = values::VENDOR_PROFILE
        .iter()
        .map(|choice| choice.value)
        .collect();
    assert_eq!(listed, VENDOR_PROFILES);
    use ConversionProfile::{Codesys, Iec};
    tied(
        "project.vendor_profile",
        &values::VENDOR_PROFILE,
        |text| ConversionProfile::from_vendor_profile(text).ok_or(()),
        &[Codesys, Codesys, Iec, Iec, Iec, Iec, Codesys],
    );
    for name in VENDOR_PROFILES {
        let settings = DiagnosticSettings::from_config(Some(name), DiagnosticSection::default());
        let both_on = settings.warn_missing_else && settings.warn_implicit_conversion;
        assert_eq!(both_on, name != "siemens", "{name}");
    }
}

/// The workspace's visibility, the rule packs and the severities are those that the language
/// server reads: a visibility or a severity of none of them warns, and a rule pack of none of them
/// changes nothing; `siemens-safety` alone leaves `W004` and `W005` off. Wrong behaviour caught: a
/// hover that offers a value that warns or does nothing, or that leaves out one that is read.
#[test]
fn the_visibility_rule_pack_and_severity_values_are_those_that_the_editor_reads() {
    tied(
        "workspace.visibility",
        &values::VISIBILITY,
        |text| {
            if warns(&format!("[workspace]\nvisibility = \"{text}\""), "C004") {
                Err(())
            } else {
                Ok(WorkspaceVisibility::from_str(text))
            }
        },
        &[
            WorkspaceVisibility::Public,
            WorkspaceVisibility::Private,
            WorkspaceVisibility::Hidden,
        ],
    );
    let pack = |text: &str| {
        let mut settings = DiagnosticSettings::default();
        apply_rule_pack(&mut settings, text);
        // Every pack makes `W010` an error, and an unknown name changes nothing.
        let error = Some(&DiagnosticSeverity::ERROR);
        if settings.severity_overrides.get("W010") == error {
            Ok(settings.warn_missing_else)
        } else {
            Err(())
        }
    };
    tied(
        "diagnostics.rule_pack",
        &values::RULE_PACK,
        pack,
        &[true, false, true, true, true, true, true],
    );
    tied(
        "diagnostics.severity_overrides",
        &values::SEVERITY,
        |text| {
            let file = format!("[diagnostics.severity_overrides]\nW003 = \"{text}\"");
            parse_severity(text)
                .filter(|_| !warns(&file, "C005"))
                .ok_or(())
        },
        &[
            DiagnosticSeverity::ERROR,
            DiagnosticSeverity::WARNING,
            DiagnosticSeverity::INFORMATION,
            DiagnosticSeverity::HINT,
        ],
    );
}
