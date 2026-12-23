//! The rules the build holds a crate to (specification 48 RU-08): a library of edition 2024 without a
//! binary, which depends on the SDK, a project's crate at exactly this release's version and a
//! library's at one that this release meets (RU-90), and whose root keeps the standard library out of
//! the scan and forbids `unsafe` code. Each refusal names the line to write.

use std::path::Path;

use semver::{Version, VersionReq};
use syn::{Attribute, Meta};

use super::{label, Layout, Manifest, RustPouError};
use crate::native::cargo_workspace::Workspace;

/// The version of the SDK of this release.
const SDK_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Refuses the project's crate in `project`, which lies where `layout` says, where it breaks RU-08;
/// `root` is its root file.
///
/// # Errors
///
/// Every rule the manifest and the root file break, each with the line to write.
pub(in crate::native) fn check_crate(
    project: &Path,
    layout: &Layout,
    root: &Path,
) -> Result<(), Vec<RustPouError>> {
    let folder = project.join(&layout.crate_folder);
    let manifest = std::fs::read_to_string(folder.join("Cargo.toml"))
        .ok()
        .and_then(|text| toml::from_str::<toml::Table>(&text).ok())
        .unwrap_or_default();
    let sdk = (sdk_requirement(&folder, &manifest) != Some(format!("={SDK_VERSION}"))).then(|| {
        format!(
            "the crate depends on the SDK at exactly this release's version (specification 48 RU-08): \
             `trust-plc = \"={SDK_VERSION}\"` in [dependencies]"
        )
    });
    let manifest_label = layout.crate_file("Cargo.toml");
    check(&manifest, &manifest_label, sdk, root, &label(project, root))
}

/// Refuses the crate of a library with the manifest `manifest` where it breaks RU-90; messages name a
/// file inside `project` by its path there.
///
/// # Errors
///
/// Every rule the manifest and the root file break, each with the line to write.
pub(in crate::native) fn check_library_crate(
    project: &Path,
    folder: &Path,
    manifest: &Manifest,
) -> Result<(), Vec<RustPouError>> {
    let requirement = sdk_requirement(folder, &manifest.table);
    let met = requirement.as_deref().is_some_and(|text| {
        let requirement = VersionReq::parse(text);
        let release = Version::parse(SDK_VERSION);
        matches!((requirement, release), (Ok(asked), Ok(release)) if asked.matches(&release))
    });
    let sdk = (!met).then(|| {
        let asked = requirement.map_or_else(
            || "it names no version".to_string(),
            |asked| format!("it asks for \"{asked}\""),
        );
        format!(
            "a library's crate depends on the SDK at a version that this release, {SDK_VERSION}, meets \
             (specification 48 RU-90), `trust-plc = \"{}\"` in [dependencies]: {asked}",
            SDK_VERSION
                .rsplit_once('.')
                .map_or(SDK_VERSION, |(series, _)| series)
        )
    });
    let root = &manifest.root;
    check(
        &manifest.table,
        &manifest.label,
        sdk,
        root,
        &label(project, root),
    )
}

/// The version of the SDK that a crate's manifest asks for.
fn sdk_requirement(folder: &Path, manifest: &toml::Table) -> Option<String> {
    let sdk = manifest.get("dependencies")?.get("trust-plc")?;
    let workspace = Workspace::of(folder);
    let (_, sdk) = workspace.dependency(folder, "trust-plc", sdk);
    sdk.as_str()
        .or_else(|| sdk.get("version").and_then(toml::Value::as_str))
        .map(str::to_owned)
}

/// The rules for every crate: `manifest`, which messages name `manifest_label`, and the root file
/// `root`, which they name `root_label`; `sdk` is what is wrong with the version of the SDK.
fn check(
    manifest: &toml::Table,
    manifest_label: &str,
    sdk: Option<String>,
    root: &Path,
    root_label: &str,
) -> Result<(), Vec<RustPouError>> {
    let mut errors = Vec::new();
    let mut refuse =
        |file: &str, message: String| errors.push(RustPouError::of_file(file, message));
    let package = manifest.get("package").and_then(toml::Value::as_table);
    if package
        .and_then(|package| package.get("edition"))
        .and_then(toml::Value::as_str)
        != Some("2024")
    {
        refuse(
            manifest_label,
            "the crate's edition is 2024 (specification 48 RU-08): `edition = \"2024\"` in \
             [package]"
                .into(),
        );
    }
    if manifest.contains_key("bin") {
        refuse(
            manifest_label,
            "the crate is a library without a [[bin]] (specification 48 RU-08): the program's \
             module is built from it"
                .into(),
        );
    }
    let crate_types = manifest
        .get("lib")
        .and_then(|lib| lib.get("crate-type"))
        .and_then(toml::Value::as_array);
    if crate_types.is_some_and(|types| !types.iter().any(|kind| kind.as_str() == Some("rlib"))) {
        refuse(
            manifest_label,
            "the crate's library is an rlib (specification 48 RU-08): remove `crate-type` from \
             [lib], or name \"rlib\" in it"
                .into(),
        );
    }
    if let Some(sdk) = sdk {
        refuse(manifest_label, sdk);
    }
    let attributes = std::fs::read_to_string(root)
        .ok()
        .and_then(|text| syn::parse_file(&text).ok())
        .map(|file| file.attrs)
        .unwrap_or_default();
    if !attributes.iter().any(is_no_std) {
        refuse(
            root_label,
            "the crate's root keeps the standard library out of the scan (specification 48 RU-08, \
             RU-19): `#![cfg_attr(not(test), no_std)]` as its first line"
                .into(),
        );
    }
    if !attributes.iter().any(forbids_unsafe) {
        refuse(
            root_label,
            "the crate's root forbids unsafe code (specification 48 RU-08, RU-20): \
             `#![forbid(unsafe_code)]` as its first line"
                .into(),
        );
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// `#![no_std]`, or `#![cfg_attr(not(test), no_std)]`, which lets the crate's tests use the
/// standard library (RU-19).
fn is_no_std(attribute: &Attribute) -> bool {
    if attribute.path().is_ident("no_std") {
        return true;
    }
    let Meta::List(list) = &attribute.meta else {
        return false;
    };
    list.path.is_ident("cfg_attr")
        && list
            .tokens
            .to_string()
            .replace(' ', "")
            .eq_ignore_ascii_case("not(test),no_std")
}

/// `#![forbid(unsafe_code)]`, also among other lints.
fn forbids_unsafe(attribute: &Attribute) -> bool {
    let Meta::List(list) = &attribute.meta else {
        return false;
    };
    list.path.is_ident("forbid")
        && list
            .tokens
            .to_string()
            .split(',')
            .any(|lint| lint.trim() == "unsafe_code")
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
