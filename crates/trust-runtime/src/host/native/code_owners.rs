//! Whose the code of a linked module is (specification 52 RC-61), for the size report of the build: each
//! function is the part of whoever wrote it, by its name in the module.

use std::collections::BTreeMap;

use super::module_rules::RustCode;

/// Whose a function of a program's module is.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CodeOwner {
    /// Structured Text of the source file with this label.
    File(String),
    /// The project's Rust crate.
    ProjectCrate,
    /// The Rust crate of the library with this name, or those of all that it names (`Comm and Radio`,
    /// `Comm and the project`) when their crates have one name, which is all that a function's name says.
    LibraryCrate(String),
    /// truST: its standard functions and blocks, and what the build writes around the program's own code.
    Trust,
    /// Rust's own library, or a crate of others.
    OtherCrates,
}

/// A function of a linked module, by its name as Rust writes it, with the bytes of its code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SizedFunction {
    pub(super) name: String,
    pub(super) bytes: u64,
}

/// Rust's own library, whose generic code belongs to whoever has it compiled for their types.
const RUSTS_OWN: [&str; 4] = ["core", "alloc", "std", "compiler_builtins"];

/// The crates that hold the program's Structured Text: the generated one, and layer 1 of a project whose
/// Rust code calls Structured Text (specification 48 RU-39).
const GENERATED: [&str; 2] = ["trust_module", "st"];

/// The bytes of `functions` by their owners. `files` gives the label of the source file of each function
/// that is Structured Text, by its name in the generated code, and `rust` the crates of the project and of
/// its libraries.
pub(super) fn of(
    functions: &[SizedFunction],
    files: impl Fn(&str) -> Option<String>,
    rust: Option<RustCode<'_>>,
) -> BTreeMap<CodeOwner, u64> {
    let mut owners = BTreeMap::new();
    for function in functions {
        *owners
            .entry(owner(&function.name, &files, rust))
            .or_default() += function.bytes;
    }
    owners
}

/// The owner of the function `name`: of the first crate in the name that is not Rust's own.
fn owner(
    name: &str,
    files: impl Fn(&str) -> Option<String>,
    rust: Option<RustCode<'_>>,
) -> CodeOwner {
    let Some((krate, path)) = crates(name).find(|(krate, _)| !RUSTS_OWN.contains(krate)) else {
        // The generated entry points have names that are not Rust's.
        return if name.starts_with("trust_entry") {
            CodeOwner::Trust
        } else {
            CodeOwner::OtherCrates
        };
    };
    if GENERATED.contains(&krate) {
        let item = path.split("::").find(|part| *part != "__generated");
        let item = item.and_then(|part| part.split(|c| !in_a_name(c)).next());
        return item
            .and_then(files)
            .map_or(CodeOwner::Trust, CodeOwner::File);
    }
    let libraries = rust.into_iter().flat_map(|rust| rust.libraries);
    let named = libraries.filter(|library| library.name == krate);
    let mut named: Vec<_> = named.map(|library| library.library.as_str()).collect();
    let project = rust.and_then(|rust| rust.project);
    if project.is_some_and(|project| project.name == krate) {
        if named.is_empty() {
            return CodeOwner::ProjectCrate;
        }
        named.push("the project");
    }
    if !named.is_empty() {
        return CodeOwner::LibraryCrate(named.join(" and "));
    }
    if krate.starts_with("trust_plc") {
        CodeOwner::Trust
    } else {
        CodeOwner::OtherCrates
    }
}

/// The crates that the function's name `name` holds, in their order, each with the path behind it: every
/// name that a path begins with (`<my_crate::Block as core::fmt::Debug>::fmt` has `my_crate` and `core`).
fn crates(name: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut end = 0;
    std::iter::from_fn(move || loop {
        let start = end + name[end..].find(in_a_name)?;
        let rest = &name[start..];
        let length = rest.find(|c| !in_a_name(c)).unwrap_or(rest.len());
        end = start + length;
        if let Some(path) = rest[length..].strip_prefix("::")
            && !name[..start].ends_with("::")
        {
            return Some((&rest[..length], path));
        }
    })
}

fn in_a_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

#[cfg(test)]
#[path = "code_owners_tests.rs"]
mod tests;
