//! What the tests of a library with Rust code share (specification 48 RU-90): the folder of a project
//! that selects such a library, which lies beside it, and the build of that project.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`. With a toolchain that has
//! no cargo and SDK sources they end at the build's refusal, which names them.
#![allow(dead_code)]

pub mod pulse;

use std::path::{Path, PathBuf};

use trust_runtime::bundle_builder::collect_project_sources_labelled;
use trust_runtime::native::{
    build_project, triple, Build, NativeError, Options, Target, Toolchain,
};
use trust_runtime::stdlib::conversions::ConversionProfile;

/// A library with a crate.
pub struct Library<'t> {
    /// Its name in lower case, the name of its folder too.
    pub folder: &'t str,
    /// The name that the project gives it.
    pub name: &'t str,
    /// Its Structured Text.
    pub st: &'t str,
    /// Its crate's only source file.
    pub code: &'t str,
}

/// The folder `line` of a project whose program is `program`, in a new folder with the library that it
/// selects.
pub fn project(test: &str, library: &Library<'_>, program: &str) -> PathBuf {
    let parent = trust_test_support::unique_temp_path(test);
    let Library { folder, name, .. } = library;
    let manifest = format!(
        "[package]\nname = \"{folder}-native\"\nversion = \"1.2.0\"\nedition = \"2024\"\n\n\
         [dependencies]\ntrust-plc = \"{}\"\n",
        env!("CARGO_PKG_VERSION")
    );
    let selects = format!("[dependencies]\n{name} = \"../{folder}\"\n");
    for (path, text) in [
        ("line/trust-lsp.toml".to_owned(), selects.as_str()),
        ("line/src/main.st".to_owned(), program),
        (
            format!("{folder}/trust-lsp.toml"),
            "[native]\ncrate = \"native\"\n",
        ),
        (format!("{folder}/src/{folder}.st"), library.st),
        (format!("{folder}/native/Cargo.toml"), manifest.as_str()),
        (format!("{folder}/native/src/lib.rs"), library.code),
    ] {
        let file = parent.join(path);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
        std::fs::write(file, text).expect("the file");
    }
    parent.join("line")
}

/// Whether the toolchain has cargo and the SDK's sources, with which a library's crate builds.
pub fn builds_crates() -> bool {
    let toolchain =
        Toolchain::find().expect("TRUST_TOOLCHAIN names the toolchain of specification 44 §4.6");
    toolchain.cargo.is_some() && toolchain.sdk.is_some()
}

/// The project in `root` built for `target`, or the build's refusal; none with a toolchain without cargo
/// and the SDK's sources.
pub fn build(root: &Path, target: Target) -> Option<Result<Build, NativeError>> {
    let toolchain =
        Toolchain::find().expect("TRUST_TOOLCHAIN names the toolchain of specification 44 §4.6");
    let sources = collect_project_sources_labelled(root, &[root.join("src")]).expect("the sources");
    let options = Options {
        target,
        hooks: true,
    };
    let work = root.join("build/native").join(triple(target));
    let iec = ConversionProfile::Iec;
    let built = build_project(root, &sources, &[], &options, iec, &toolchain, &work);
    if !builds_crates() {
        let error = built.err().expect("the build is refused").to_string();
        assert!(error.contains("no cargo and SDK sources"), "{error}");
        return None;
    }
    Some(built)
}
