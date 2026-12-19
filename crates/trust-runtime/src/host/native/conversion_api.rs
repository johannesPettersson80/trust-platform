//! The original conversion-only API. Project entry points resolve a language
//! in settings and call the language-aware functions directly (specification 07 §2.10).

use std::path::Path;

use super::{
    build_project_with_language, build_with_language, check_project_with_language,
    generate_source_with_language, write_bindings_with_language, Build, NativeError, Options,
    RustDiagnostic, Toolchain,
};
use crate::harness::{legacy_language, SourceFile};
use crate::stdlib::conversions::ConversionProfile;

/// [`generate_source_with_language`] for callers that supply only conversion rules.
///
/// # Errors
///
/// As [`generate_source_with_language`].
pub fn generate_source_with_conversions(
    sources: &[SourceFile],
    options: &Options,
    conversions: ConversionProfile,
) -> Result<String, NativeError> {
    generate_source_with_language(sources, options, legacy_language(conversions))
}

/// [`build_with_language`] for callers that supply only conversion rules.
///
/// # Errors
///
/// As [`build_with_language`].
pub fn build_with_conversions(
    sources: &[SourceFile],
    tests: &[smol_str::SmolStr],
    options: &Options,
    conversions: ConversionProfile,
    toolchain: &Toolchain,
    work: &Path,
) -> Result<Build, NativeError> {
    build_with_language(
        sources,
        tests,
        options,
        legacy_language(conversions),
        toolchain,
        work,
    )
}

/// [`build_project_with_language`] for callers that supply only conversion rules.
///
/// # Errors
///
/// As [`build_project_with_language`].
pub fn build_project(
    project: &Path,
    sources: &[SourceFile],
    tests: &[smol_str::SmolStr],
    options: &Options,
    conversions: ConversionProfile,
    toolchain: &Toolchain,
    work: &Path,
) -> Result<Build, NativeError> {
    build_project_with_language(
        project,
        sources,
        tests,
        options,
        legacy_language(conversions),
        toolchain,
        work,
    )
}

/// [`check_project_with_language`] for callers that supply only conversion rules.
///
/// # Errors
///
/// As [`check_project_with_language`].
pub fn check_project(
    project: &Path,
    sources: &[SourceFile],
    options: &Options,
    conversions: ConversionProfile,
    toolchain: impl FnOnce() -> Result<Toolchain, NativeError>,
    work: &Path,
) -> Result<Vec<RustDiagnostic>, NativeError> {
    check_project_with_language(
        project,
        sources,
        options,
        legacy_language(conversions),
        toolchain,
        work,
    )
}

/// [`write_bindings_with_language`] for callers that supply only conversion rules.
///
/// # Errors
///
/// As [`write_bindings_with_language`].
pub fn write_bindings(
    project: &Path,
    sources: &[SourceFile],
    conversions: ConversionProfile,
) -> Result<(), NativeError> {
    write_bindings_with_language(project, sources, legacy_language(conversions))
}
