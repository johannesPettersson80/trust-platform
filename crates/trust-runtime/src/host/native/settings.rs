//! The project's build settings in its settings file, `trust-lsp.toml` (specification 14): `[build]
//! debug`, which chooses the image it compiles into (specification 44 §13.2), `[build]
//! embed_source`, whether the image holds the sources' text (§5.3), `[signing] key`, the
//! key a deployed image is signed with (§5.11), `[project] vendor_profile`, which chooses the
//! language rules the program is compiled under and so its conversion rules (specification 07
//! §2.10), and a library's `[native] crate`, the folder of its Rust code (specification 48 RU-90).

use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::Deserialize;
use trust_hir::{Dialect, VENDOR_PROFILES};

use super::NativeError;
use crate::bundle_builder::PROJECT_SETTINGS_FILES;
use crate::stdlib::conversions::ConversionProfile;

/// The part of the settings file this reads; every other section and key is the language server's.
/// Each setting's description is the hover of the key in the file, after the language server's
/// own description of a key that both read (specification 14 §6.6.12).
#[derive(Default, Deserialize, JsonSchema)]
struct SettingsFile {
    /// How `trust-runtime build` compiles the project's program image: with the debugger's hooks
    /// or without, and with the text of the sources or without.
    #[serde(default)]
    build: BuildSection,
    /// The key that the tools sign the project's program images with.
    #[serde(default)]
    signing: SigningSection,
    /// The PLC whose rules `trust-runtime build` compiles the program with.
    #[serde(default)]
    project: ProjectSection,
    /// The Rust code of a library, which `trust-runtime build` compiles into the program of each
    /// project that selects the library.
    #[serde(default)]
    native: NativeSection,
}

#[derive(Default, Deserialize, JsonSchema)]
struct NativeSection {
    /// The folder of the library's Cargo crate, relative to the library's folder and inside it.
    /// Absent: the library has no Rust code.
    #[serde(rename = "crate")]
    folder: Option<String>,
}

#[derive(Default, Deserialize, JsonSchema)]
struct ProjectSection {
    /// The rules that `trust-runtime build` compiles the program with, and that the runtime, the
    /// debugger and the runtime's web IDE take: those of the name, and IEC 61131-3's when the name
    /// is absent or empty. Another name is refused, with the names that it may take, by
    /// `trust-runtime`, `trust-dev test`, a debug session and `trust-harness --project`.
    vendor_profile: Option<String>,
}

#[derive(Default, Deserialize, JsonSchema)]
struct BuildSection {
    /// Whether `trust-runtime build` compiles a debug image, with the debugger's hooks at each
    /// statement, or, for `false`, a release image without them; `trust-dev test` and
    /// `trust-runtime bench` compile as it chooses. Absent: `true`.
    debug: Option<bool>,
    /// Whether the program image holds the text of the project's sources, so that a tool can tell
    /// which files differ from the program that a runtime runs. Absent: `true` for a computer,
    /// `false` for a chip, whose flash the text would take.
    embed_source: Option<bool>,
}

#[derive(Default, Deserialize, JsonSchema)]
struct SigningSection {
    /// The file of the project's signing key, relative to the project folder, that the tools sign
    /// the project's program images with: an Ed25519 key in PKCS#8 PEM, alone or with an
    /// SLH-DSA-SHA2-128s key in PKCS#8 PEM, which they then sign with too. The file must exist.
    /// Absent: the user's own key in truST's configuration folder, which the first signing creates.
    key: Option<PathBuf>,
}

/// The JSON Schema of the settings that the runtime reads from the project's settings file,
/// `trust-lsp.toml`, with their descriptions, which the language server's hover on the file merges
/// with its own (specification 14 §6.6.12).
#[must_use]
pub fn settings_file_schema() -> serde_json::Value {
    schemars::schema_for!(SettingsFile).into()
}

/// The settings file of the project in folder `root`, the first of its names that is a file.
fn settings_path(root: &Path) -> Option<PathBuf> {
    PROJECT_SETTINGS_FILES
        .iter()
        .map(|name| root.join(name))
        .find(|path| path.is_file())
}

/// The settings file of the project in folder `root`, or the defaults without one.
fn settings_file(root: &Path) -> Result<SettingsFile, NativeError> {
    let Some(path) = settings_path(root) else {
        return Ok(SettingsFile::default());
    };
    let settings = |error: &dyn std::fmt::Display| {
        NativeError::Settings(format!("{}: {error}", path.display()))
    };
    let text = std::fs::read_to_string(&path).map_err(|error| settings(&error))?;
    toml::from_str(&text).map_err(|error| settings(&error))
}

/// Whether the project in folder `root` is compiled with statement hooks, a debug image: its
/// `[build] debug`, `true` when the setting or the settings file is absent. `false` builds a release
/// image (specification 44 §13.2).
///
/// # Errors
///
/// [`NativeError::Settings`] when the settings file cannot be read, is not TOML, or has a `debug`
/// that is not a Boolean.
pub fn debug_hooks(root: &Path) -> Result<bool, NativeError> {
    Ok(settings_file(root)?.build.debug.unwrap_or(true))
}

/// The settings file of the library in folder `root` and the folder that its `[native] crate` names
/// (specification 48 RU-90); none for a library without Rust code.
///
/// # Errors
///
/// [`NativeError::Settings`] when the settings file cannot be read, is not TOML, or has a `crate` that
/// is no text.
pub(super) fn library_crate(root: &Path) -> Result<Option<(PathBuf, String)>, NativeError> {
    let folder = settings_file(root)?.native.folder;
    Ok(settings_path(root).zip(folder))
}

/// The language rules the project in folder `root` is analyzed and compiled under (specification
/// 14 §7.6, specification 07 §2.10): the CODESYS rules for its `[project] vendor_profile`
/// `codesys`, `beckhoff` or `twincat`, the IEC rules for `iec`, `siemens`, `mitsubishi` or
/// `gxworks3`, and without a settings file, a `vendor_profile` or with an empty one. Names compare
/// without regard to case or the white space around them.
///
/// # Errors
///
/// [`NativeError::Settings`] when the settings file cannot be read or is not TOML, and for a
/// `vendor_profile` that is no vendor profile, with the file and the names it may take, so that a
/// misspelled profile never builds the program under other rules.
pub fn language_profile(root: &Path) -> Result<Dialect, NativeError> {
    project_profile(root).map(|(_, language)| language)
}

// Keep the selected preset: reporting a TwinCAT selection as CODESYS loses its identity.
pub(super) fn project_profile(root: &Path) -> Result<(String, Dialect), NativeError> {
    let name = settings_file(root)?
        .project
        .vendor_profile
        .unwrap_or_default();
    let rules = Dialect::from_vendor_profile(&name).ok_or_else(|| {
        let path = settings_path(root).unwrap_or_else(|| root.join(PROJECT_SETTINGS_FILES[0]));
        NativeError::Settings(format!(
            "{}: unknown vendor_profile '{}' (supported: {})",
            path.display(),
            name.trim(),
            VENDOR_PROFILES.join(", ")
        ))
    })?;
    let name = name.trim();
    Ok((
        if name.is_empty() {
            rules.name().into()
        } else {
            name.to_ascii_lowercase()
        },
        rules,
    ))
}

/// The conversion rules the project in folder `root` is compiled with: those of its language
/// rules, [`language_profile`].
///
/// # Errors
///
/// Those of [`language_profile`].
pub fn conversion_profile(root: &Path) -> Result<ConversionProfile, NativeError> {
    language_profile(root).map(ConversionProfile::from)
}

/// Whether the image of the project in folder `root` holds its sources' text: its `[build]
/// embed_source`, or `None` when the setting or the settings file is absent, so that the build
/// takes its target's default, true on a computer and false on a chip (specification 44 §5.3).
///
/// # Errors
///
/// [`NativeError::Settings`] when the settings file cannot be read, is not TOML, or has an
/// `embed_source` that is not a Boolean.
pub(super) fn embed_source(root: &Path) -> Result<Option<bool>, NativeError> {
    Ok(settings_file(root)?.build.embed_source)
}

/// The key file `[signing] key` names for the project in folder `root`, relative to it; `None`
/// when the project names none, and its images are signed with the user's own key (specification
/// 44 §5.11).
///
/// # Errors
///
/// [`NativeError::Settings`] when the settings file cannot be read or is not TOML.
pub fn signing_key_setting(root: &Path) -> Result<Option<PathBuf>, NativeError> {
    Ok(settings_file(root)?.signing.key.map(|key| {
        if key.is_relative() {
            root.join(key)
        } else {
            key
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The schema describes each key that this module reads from the settings file, `[build]
    /// debug` and `embed_source`, `[signing] key` and `[project] vendor_profile`, and each of its
    /// three sections, all optional, each with a description that names no internal document.
    /// Wrong behaviour caught: a key that the build reads but the hover of `trust-lsp.toml` does
    /// not describe, or one shown as required, though the build takes a default for each.
    #[test]
    fn the_schema_describes_every_key_that_the_runtime_reads_from_the_settings_file() {
        let schema = settings_file_schema();
        let definition = |property: &serde_json::Value| {
            let name = property["$ref"].as_str().expect("a section's definition");
            schema["$defs"][name.trim_start_matches("#/$defs/")].clone()
        };
        let mut found = Vec::new();
        for (section, property) in schema["properties"].as_object().expect("the sections") {
            found.push(section.clone());
            let table = definition(property);
            assert!(
                table.get("required").is_none(),
                "[{section}] requires a key"
            );
            for (key, setting) in table["properties"].as_object().expect("the keys") {
                found.push(format!("{section}.{key}"));
                for described in [property, setting] {
                    let text = described["description"].as_str().unwrap_or_default();
                    assert!(
                        !text.trim().is_empty(),
                        "{section}.{key} has no description"
                    );
                    assert!(!text.contains('§'), "{section}.{key}: {text}");
                }
            }
        }
        assert!(
            schema.get("required").is_none(),
            "the file requires a section"
        );
        found.sort();
        assert_eq!(
            found,
            [
                "build",
                "build.debug",
                "build.embed_source",
                "native",
                "native.crate",
                "project",
                "project.vendor_profile",
                "signing",
                "signing.key",
            ]
        );
    }

    /// A folder of its own with `text` as its `trust-lsp.toml`, or none for `None`.
    fn project(name: &str, text: Option<&str>) -> std::path::PathBuf {
        let root = trust_test_support::unique_temp_path(&format!("trust-native-settings-{name}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("a test folder");
        if let Some(text) = text {
            std::fs::write(root.join("trust-lsp.toml"), text).expect("the settings file");
        }
        root
    }

    #[test]
    fn the_build_setting_chooses_a_debug_or_a_release_image() {
        // Specification 44 §13.2 and specification 14: `[build] debug`, `true` when absent, in the
        // project's `trust-lsp.toml`; the other keys of `[build]` and the other sections are the
        // language server's and do not disturb it. Catches a default of `false`, which would make
        // every project's image undebuggable, and a reader that refuses the language server's keys.
        let none = project("none", None);
        assert!(debug_hooks(&none).expect("no settings file"));
        let absent = project(
            "absent",
            Some("[build]\nflags = [\"-O\"]\n\n[workspace]\npriority = 1\n"),
        );
        assert!(debug_hooks(&absent).expect("no debug key"));
        let release = project(
            "release",
            Some("[build]\ndebug = false\ndefines = [\"SIM=1\"]\n"),
        );
        assert!(!debug_hooks(&release).expect("a release build"));
        let debug = project("debug", Some("[build]\ndebug = true\n"));
        assert!(debug_hooks(&debug).expect("a debug build"));
        for root in [none, absent, release, debug] {
            let _ = std::fs::remove_dir_all(root);
        }
    }

    #[test]
    fn the_vendor_profile_chooses_the_conversion_rules() {
        // Specification 07 §2.10: `codesys`, `beckhoff` and `twincat` choose the CODESYS rules;
        // `iec`, `siemens`, `mitsubishi`, `gxworks3`, an empty value, no `vendor_profile` and no
        // settings file the IEC rules; names compare without case or surrounding white space; any
        // other name is refused with the file and the supported names. Catches a profile that
        // falls back to the IEC rules for a misspelling, and a case-sensitive comparison.
        let cases = [
            (
                "codesys",
                Some("[project]\nvendor_profile = \"codesys\"\n"),
                ConversionProfile::Codesys,
            ),
            (
                "beckhoff",
                Some("[project]\nvendor_profile = \" Beckhoff \"\n"),
                ConversionProfile::Codesys,
            ),
            (
                "twincat",
                Some("[project]\nvendor_profile = \"TWINCAT\"\n"),
                ConversionProfile::Codesys,
            ),
            (
                "siemens",
                Some("[project]\nvendor_profile = \"siemens\"\n"),
                ConversionProfile::Iec,
            ),
            (
                "gxworks3",
                Some("[project]\nvendor_profile = \"gxworks3\"\n"),
                ConversionProfile::Iec,
            ),
            (
                "empty",
                Some("[project]\nvendor_profile = \"\"\n"),
                ConversionProfile::Iec,
            ),
            (
                "blank",
                Some("[project]\nvendor_profile = \"  \"\n"),
                ConversionProfile::Iec,
            ),
            (
                "other-keys",
                Some("[project]\ninclude_paths = [\"src\"]\n"),
                ConversionProfile::Iec,
            ),
            (
                "unset",
                Some("[build]\ndebug = true\n"),
                ConversionProfile::Iec,
            ),
            ("nofile", None, ConversionProfile::Iec),
        ];
        for (name, text, expected) in cases {
            let root = project(&format!("profile-{name}"), text);
            assert_eq!(conversion_profile(&root).expect(name), expected, "{name}");
            let _ = std::fs::remove_dir_all(root);
        }
        let root = project(
            "profile-typo",
            Some("[project]\nvendor_profile = \"codesis\"\n"),
        );
        let error = conversion_profile(&root).expect_err("a misspelled profile");
        let text = error.to_string();
        assert!(text.contains("trust-lsp.toml"), "{text}");
        assert!(text.contains("unknown vendor_profile 'codesis'"), "{text}");
        assert!(
            text.contains("beckhoff, codesys, gxworks3, iec, mitsubishi, siemens, twincat"),
            "{text}"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn vendor_profile_names_resolve_once() {
        // Specification 07 §2.10 and 14 §7.6: one `vendor_profile` selects the language rules
        // and the conversion rules follow from them. By the table of §2.10, `codesys`, `beckhoff`
        // and `twincat` select the CODESYS rules and `iec`, `siemens`, `mitsubishi` and
        // `gxworks3` the IEC rules, in any case and with white space around them. The project
        // setting, a `trust-harness` `load` name and the conversion lookup answer alike; only an
        // empty name differs: an empty setting is IEC, an empty `load` name selects nothing.
        // Catches a second table that disagrees with the first (a project analyzed under the
        // CODESYS rules and converted under the IEC ones), an alias lost from one reader, a name
        // listed without an answer here, and an empty `load` name taken as IEC.
        let cases = [
            ("codesys", Dialect::Codesys, ConversionProfile::Codesys),
            (" Beckhoff ", Dialect::Codesys, ConversionProfile::Codesys),
            ("TWINCAT", Dialect::Codesys, ConversionProfile::Codesys),
            ("iec", Dialect::Iec, ConversionProfile::Iec),
            ("Siemens", Dialect::Iec, ConversionProfile::Iec),
            ("mitsubishi", Dialect::Iec, ConversionProfile::Iec),
            ("GXWorks3 ", Dialect::Iec, ConversionProfile::Iec),
        ];
        for (name, language, conversions) in cases {
            let settings = format!("[project]\nvendor_profile = \"{name}\"\n");
            let root = project(&format!("resolve-{}", name.trim()), Some(&settings));
            assert_eq!(language_profile(&root).expect(name), language, "{name}");
            assert_eq!(
                conversion_profile(&root).expect(name),
                conversions,
                "{name}"
            );
            assert_eq!(Dialect::from_profile_name(name), Some(language), "{name}");
            assert_eq!(
                ConversionProfile::from_vendor_profile(name),
                Some(conversions),
                "{name}"
            );
            assert_eq!(ConversionProfile::from(language), conversions, "{name}");
            let _ = std::fs::remove_dir_all(root);
        }
        for listed in VENDOR_PROFILES {
            assert!(
                cases
                    .iter()
                    .any(|(name, ..)| name.trim().eq_ignore_ascii_case(listed)),
                "{listed}"
            );
        }
        for empty in ["", "  "] {
            assert_eq!(Dialect::from_vendor_profile(empty), Some(Dialect::Iec));
            assert_eq!(Dialect::from_profile_name(empty), None);
            assert_eq!(ConversionProfile::from_vendor_profile(empty), None);
        }
        assert_eq!(Dialect::from_vendor_profile("codesis"), None);
        assert_eq!(ConversionProfile::from_vendor_profile("codesis"), None);
        for language in [Dialect::Iec, Dialect::Codesys] {
            let saved = ConversionProfile::from(language).name();
            assert_eq!(saved, language.name());
            assert_eq!(Dialect::from_profile_name(saved), Some(language));
        }
    }

    #[test]
    fn the_vendor_profile_is_read_under_each_settings_file_name() {
        // Specification 07 §2.10 and specification 14: the settings file is `trust-lsp.toml`,
        // `.trust-lsp.toml` or `trustlsp.toml`, as the language server finds it, and the
        // `vendor_profile` is read from whichever the project has. Catches a reader that knows one
        // name only, which would build a CODESYS project under the IEC rules.
        let root = project("profile-names", None);
        for name in PROJECT_SETTINGS_FILES {
            std::fs::write(
                root.join(name),
                "[project]\nvendor_profile = \" CoDeSys \"\n",
            )
            .expect("the settings file");
            assert_eq!(
                conversion_profile(&root).expect(name),
                ConversionProfile::Codesys,
                "{name}"
            );
            let _ = std::fs::remove_file(root.join(name));
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_embed_source_setting_is_read_and_its_absence_leaves_the_targets_default() {
        // Specification 44 §5.3 and specification 14: `[build] embed_source` in the project's
        // `trust-lsp.toml`; absent, the build takes its target's default, so the reader answers
        // none. Catches an absent setting read as `false`, which would leave every computer's image
        // without its sources, and a setting read from another key.
        let none = project("embed-none", None);
        assert_eq!(embed_source(&none).expect("no settings file"), None);
        let absent = project("embed-absent", Some("[build]\ndebug = false\n"));
        assert_eq!(embed_source(&absent).expect("no embed_source key"), None);
        let off = project("embed-off", Some("[build]\nembed_source = false\n"));
        assert_eq!(embed_source(&off).expect("a setting"), Some(false));
        let on = project("embed-on", Some("[build]\nembed_source = true\n"));
        assert_eq!(embed_source(&on).expect("a setting"), Some(true));
        let text = project("embed-text", Some("[build]\nembed_source = \"true\"\n"));
        let error = embed_source(&text).expect_err("a text is no Boolean");
        assert!(error.to_string().contains("trust-lsp.toml"), "{error}");
        for root in [none, absent, off, on, text] {
            let _ = std::fs::remove_dir_all(root);
        }
    }

    #[test]
    fn a_debug_setting_that_is_no_boolean_is_refused_with_the_file() {
        // Specification 44 §13.2: `debug` is a Boolean. Catches a text "false", which a lenient
        // reader would take as a debug build without a word.
        let root = project("text", Some("[build]\ndebug = \"false\"\n"));
        let error = debug_hooks(&root).expect_err("a text is no Boolean");
        let text = error.to_string();
        assert!(text.starts_with("the project's settings: "), "{text}");
        assert!(text.contains("trust-lsp.toml"), "{text}");
        let _ = std::fs::remove_dir_all(root);
    }
}
