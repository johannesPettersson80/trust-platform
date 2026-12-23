//! The variables of a project's program that its devices fill. A client of the runtime binds each of
//! its points to a global variable by name, and a runtime whose program lacks one does not start. So
//! a change of a client's servers also declares the variables that the program does not declare
//! itself, in one file for each client among the sources. A variable that lost its device while the
//! program still uses it moves to a file of its own, so that removing a device breaks no build
//! (specification 11, "Communication apply mutation and security").

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use trust_hir::{is_reserved_keyword, is_valid_identifier};
use trust_syntax::syntax::{SyntaxKind as K, SyntaxNode};

use super::collect_project_source_files;

/// Where a variable is declared that no device fills any more while the program still uses it, seen
/// from the project's folder.
pub const WITHOUT_DEVICE: &str = "src/generated/without_device.st";

/// How each file begins that truST keeps for the variables of a client.
const HEADER: &str = "(* The variables that this project's ";

/// Where the variables of a client are declared in `project`, seen from its folder: at `path`, unless the
/// user has a file of that name, which stays theirs.
#[must_use]
pub fn own_file(project: &Path, path: &str) -> String {
    let theirs = match std::fs::read_to_string(project.join(path)) {
        Ok(text) => !text.trim().is_empty() && !text.starts_with(HEADER),
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    };
    match path.strip_suffix(".st").filter(|_| theirs) {
        Some(name) => format!("{name}_devices.st"),
        None => path.to_owned(),
    }
}

/// A file of the project and the text that it takes, or none for one that goes.
pub type FileChange = (PathBuf, Option<String>);

/// What a project's sources call by a name, apart from the declarations of one client.
#[derive(Debug, Default)]
pub struct ProjectNames {
    /// The global variables, each with its type as it is written.
    globals: BTreeMap<String, String>,
    /// The programs, function blocks, types and other units.
    units: BTreeSet<String>,
    /// Every name that the sources use.
    used: BTreeSet<String>,
}

/// The file with the declarations of one client.
#[derive(Debug, Clone, Copy)]
pub struct ClientFile<'a> {
    /// Where it is, seen from the project's folder, unless that is a file of the user
    /// ([`own_file`]).
    pub path: &'a str,
    /// The client in the words of the file's first line, such as `OPC UA client`.
    pub client: &'a str,
}

/// A device and the variables that it fills.
#[derive(Debug, Clone)]
pub struct Device<'a> {
    /// The connection's name.
    pub name: &'a str,
    /// Where it is reached.
    pub address: &'a str,
    /// Its variables.
    pub variables: Vec<Variable<'a>>,
}

/// One variable that a device fills.
#[derive(Debug, Clone)]
pub struct Variable<'a> {
    /// The name in the program.
    pub name: &'a str,
    /// The type in Structured Text.
    pub data_type: String,
    /// What it is on the device: a node, an address or a tag.
    pub source: &'a str,
}

impl ProjectNames {
    /// The names in the sources of `project` apart from `own`, the file with a client's
    /// declarations. Sources with mistakes give the names that can be read.
    #[must_use]
    pub fn of(project: &Path, own: &str) -> Self {
        let mut names = Self::default();
        for source in collect_project_source_files(project, &[]).unwrap_or_default() {
            let is_own = source.path.as_deref().is_some_and(|path| {
                [own, WITHOUT_DEVICE]
                    .iter()
                    .any(|own| Path::new(path).ends_with(own))
            });
            if !is_own {
                names.add(&trust_syntax::parser::parse(&source.text).syntax());
            }
        }
        names
    }

    fn add(&mut self, root: &SyntaxNode) {
        self.globals.extend(globals(root));
        for node in root.descendants() {
            if matches!(
                node.kind(),
                K::Program
                    | K::Function
                    | K::FunctionBlock
                    | K::Class
                    | K::Interface
                    | K::TypeDecl
                    | K::Namespace
                    | K::Configuration
                    | K::Resource
                    | K::ProgramConfig
            ) {
                self.units.extend(
                    node.children()
                        .filter(|child| child.kind() == K::Name)
                        .map(|name| key(&written(&name))),
                );
            }
        }
        self.used.extend(
            root.descendants_with_tokens()
                .filter_map(|element| element.into_token())
                .filter(|token| token.kind() == K::Ident)
                .map(|token| key(token.text())),
        );
    }

    /// The name that a variable of a device gets in the program: `wanted` as the language can write
    /// it, where no other thing has it. The program's own variable of that name and of `data_type`,
    /// for a client that can fill it, is free as well. A name in `taken` belongs to another point.
    #[must_use]
    pub fn free_name(
        &self,
        wanted: &str,
        data_type: Option<&str>,
        taken: &BTreeSet<String>,
    ) -> String {
        let free = |name: &str| {
            let key = key(name);
            is_valid_identifier(name)
                && !is_reserved_keyword(name)
                && !taken.contains(&key)
                && !self.units.contains(&key)
                && self.globals.get(&key).is_none_or(|declared| {
                    data_type.is_some_and(|data_type| declared.eq_ignore_ascii_case(data_type))
                })
        };
        let wanted = identifier(wanted);
        std::iter::once(wanted.clone())
            .chain((2..=usize::MAX).map(|number| format!("{wanted}_{number}")))
            .take(taken.len() + self.globals.len() + self.units.len() + 2)
            .find(|name| free(name))
            .unwrap_or(wanted)
    }
}

/// `text` as an identifier (IEC 61131-3, 6.1.2): letters, digits and single underscores, and no
/// digit first.
fn identifier(text: &str) -> String {
    let words: Vec<&str> = text
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let name = words.join("_");
    if name.starts_with(|first: char| first.is_ascii_alphabetic()) {
        name
    } else if name.is_empty() {
        "Value".to_owned()
    } else {
        format!("V{name}")
    }
}

/// The files that change once the client of `file` has `devices`; none for a client that is removed.
#[must_use]
pub fn declare(project: &Path, file: ClientFile<'_>, devices: &[Device<'_>]) -> Vec<FileChange> {
    let path = own_file(project, file.path);
    let mut declared: BTreeSet<String> = ProjectNames::of(project, &path)
        .globals
        .into_keys()
        .collect();
    let mut body = String::new();
    for device in devices {
        let mut heading = Some(format!(
            "    (* {}: {} *)\n",
            comment(device.name),
            comment(device.address)
        ));
        for variable in &device.variables {
            if !is_valid_identifier(variable.name) || !declared.insert(key(variable.name)) {
                continue;
            }
            body.push_str(&heading.take().unwrap_or_default());
            let _ = writeln!(
                body,
                "    {} : {}; (* {} *)",
                variable.name,
                variable.data_type,
                comment(variable.source)
            );
        }
    }
    let text = (!body.is_empty()).then(|| {
        format!(
            "{HEADER}{} fills. Devices & Connections keeps this file:\n   \
             a change made here is gone after the next one made there. *)\n\
             VAR_GLOBAL\n{body}END_VAR\n",
            file.client
        )
    });
    settle(project, &path, text)
}

/// The files that change once the file `own` with a client's declarations takes `text`: the file
/// itself and [`WITHOUT_DEVICE`]. A folder without sources, such as a runtime's copy of a project,
/// has no program to declare a variable in.
#[must_use]
pub fn settle(project: &Path, own: &str, text: Option<String>) -> Vec<FileChange> {
    if !project.join("src").is_dir() {
        return Vec::new();
    }
    let stored = |path: &str| std::fs::read_to_string(project.join(path)).ok();
    let (own_before, left_before) = (stored(own), stored(WITHOUT_DEVICE));
    let declared_in = |text: &Option<String>| {
        text.iter()
            .flat_map(|text| named_globals(&trust_syntax::parser::parse(text).syntax()))
            .collect::<Vec<_>>()
    };
    let names = ProjectNames::of(project, own);
    let mut declared: BTreeSet<String> = names.globals.into_keys().collect();
    declared.extend(declared_in(&text).into_iter().map(|(key, _, _)| key));
    let mut left = String::new();
    for (key, name, data_type) in declared_in(&own_before)
        .into_iter()
        .chain(declared_in(&left_before))
    {
        if names.used.contains(&key) && declared.insert(key) {
            let _ = writeln!(left, "    {name} : {data_type};");
        }
    }
    let left = (!left.is_empty()).then(|| {
        format!(
            "(* No device fills these variables any more, but the program still uses them. Devices &\n   \
             Connections removes each one that the program stops using. *)\n\
             VAR_GLOBAL\n{left}END_VAR\n"
        )
    });
    [(own, text, own_before), (WITHOUT_DEVICE, left, left_before)]
        .into_iter()
        .filter(|(_, new, before)| new != before)
        .map(|(path, new, _)| (project.join(path), new))
        .collect()
}

/// How two spellings of one name are compared.
fn key(name: &str) -> String {
    name.trim().to_ascii_uppercase()
}

/// The variables that no device fills any more while the program of `project` still uses them.
#[must_use]
pub fn without_device(project: &Path) -> Vec<String> {
    std::fs::read_to_string(project.join(WITHOUT_DEVICE))
        .map(|text| named_globals(&trust_syntax::parser::parse(&text).syntax()))
        .unwrap_or_default()
        .into_iter()
        .map(|(_, name, _)| name)
        .collect()
}

fn globals(root: &SyntaxNode) -> impl Iterator<Item = (String, String)> {
    named_globals(root)
        .into_iter()
        .map(|(key, _, data_type)| (key, data_type))
}

/// The global variables that `root` declares: how each compares, its name and its type as written.
fn named_globals(root: &SyntaxNode) -> Vec<(String, String, String)> {
    root.descendants()
        .filter(|node| {
            node.kind() == K::VarBlock
                && node
                    .children_with_tokens()
                    .filter_map(|element| element.into_token())
                    .any(|token| token.kind() == K::KwVarGlobal)
        })
        .flat_map(|block| block.children().filter(|node| node.kind() == K::VarDecl))
        .flat_map(|declaration| {
            let data_type = declaration
                .children()
                .find(|node| node.kind() == K::TypeRef)
                .map(|node| written(&node))
                .unwrap_or_default();
            declaration
                .children()
                .filter(|node| node.kind() == K::Name)
                .map(|name| written(&name))
                .map(move |name| (key(&name), name, data_type.clone()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The text of `node` as it is written, without the comments and blanks around it.
fn written(node: &SyntaxNode) -> String {
    let tokens: Vec<_> = node
        .descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .collect();
    let is_text = |token: &trust_syntax::syntax::SyntaxToken| !token.kind().is_trivia();
    let (Some(first), Some(last)) = (
        tokens.iter().position(is_text),
        tokens.iter().rposition(is_text),
    ) else {
        return String::new();
    };
    tokens[first..=last]
        .iter()
        .map(|token| token.text())
        .collect()
}

/// Text of a device as a comment can hold it.
fn comment(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect::<String>()
        .replace("*)", "* )")
        .replace("(*", "( *")
}

#[cfg(test)]
#[path = "device_variables_tests.rs"]
mod tests;
