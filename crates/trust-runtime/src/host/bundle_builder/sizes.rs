//! Whose the bytes of a program's image are (specification 52 RC-61): the report of a build, and the
//! refusal of a program that is too large for the chips of its target.

use std::collections::BTreeMap;
use std::path::Path;

use super::{libraries, preferred_dependency_sources_root};
use crate::native::{triple, Build, CodeOwner, Target};

/// The owner of a part of an image, by the names that `build.json` has for it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    Project,
    Library(String),
    Trust,
    Crates,
    Constants,
    StartingValues,
    Tables,
}

impl Owner {
    fn part(&self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Library(_) => "library",
            Self::Trust => "trust",
            Self::Crates => "crates",
            Self::Constants => "constants",
            Self::StartingValues => "starting_values",
            Self::Tables => "tables",
        }
    }

    /// What a person reads.
    fn name(&self) -> String {
        match self {
            Self::Project => "the project".into(),
            Self::Library(library) => format!("library {library}"),
            Self::Trust => "truST's own functions".into(),
            Self::Crates => "Rust's library and other crates".into(),
            Self::Constants => "constants".into(),
            Self::StartingValues => "starting values".into(),
            Self::Tables => "tables of names, types and statements".into(),
        }
    }
}

/// The parts of an image and their bytes, the largest first; together they are the image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageSizes(Vec<(Owner, u64)>);

impl ImageSizes {
    /// Those of the image `built` of the project in `bundle_root`.
    ///
    /// # Errors
    ///
    /// The project's libraries cannot be read.
    pub(super) fn of(built: &Build, bundle_root: &Path) -> anyhow::Result<Self> {
        let canonical = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let folders: Vec<_> = libraries(bundle_root)?
            .into_iter()
            .map(|library| {
                let sources = preferred_dependency_sources_root(&library.folder);
                (canonical(&sources), library.name)
            })
            .collect();
        let library_of = |file: &str| {
            let file = canonical(&bundle_root.join(file));
            let mut folders = folders.iter();
            folders
                .find(|(folder, _)| file.starts_with(folder))
                .map(|(_, name)| name.clone())
        };
        let mut parts: BTreeMap<Owner, u64> = BTreeMap::new();
        for (owner, bytes) in &built.code_owners {
            let owner = match owner {
                CodeOwner::File(file) => library_of(file).map_or(Owner::Project, Owner::Library),
                CodeOwner::ProjectCrate => Owner::Project,
                CodeOwner::LibraryCrate(library) => Owner::Library(library.clone()),
                CodeOwner::Trust => Owner::Trust,
                CodeOwner::OtherCrates => Owner::Crates,
            };
            *parts.entry(owner).or_default() += bytes;
        }
        let functions: u64 = parts.values().sum();
        let figure = &built.figure;
        let (code, rodata, init) = (figure.code.into(), figure.rodata.into(), figure.init.into());
        let image = built.image.len() as u64;
        parts.insert(
            Owner::Constants,
            u64::saturating_sub(code, functions) + rodata,
        );
        parts.insert(Owner::StartingValues, init);
        parts.insert(Owner::Tables, image.saturating_sub(code + rodata + init));
        let mut parts: Vec<_> = parts.into_iter().filter(|(_, bytes)| *bytes > 0).collect();
        parts.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
        Ok(Self(parts))
    }

    /// Refuses a program whose container, its image with its record, takes `container` bytes, when the
    /// program slot of no chip of the processor `target` holds it. A processor that no chip file names,
    /// such as a computer's, has no slot.
    ///
    /// # Errors
    ///
    /// The refusal, or a chip file that does not read.
    pub(super) fn check_slot(&self, container: usize, target: Target) -> anyhow::Result<()> {
        let catalog = trust_chips::Catalog::embedded()?;
        let chips = catalog.chips().iter();
        let slots = chips
            .filter(|chip| chip.processor.rust_target == triple(target))
            .map(|chip| {
                let slot = chip.layout.application_a.unwrap_or(chip.layout.application);
                (chip.identity.name.as_str(), slot.bytes())
            });
        self.check_slots(container as u64, slots)
    }

    /// Refuses a program that needs `needed` bytes when none of the slots `slots`, each a chip's name and
    /// its slot's bytes, holds it.
    fn check_slots<'c>(
        &self,
        needed: u64,
        slots: impl Iterator<Item = (&'c str, u64)>,
    ) -> anyhow::Result<()> {
        match slots.max_by_key(|(_, bytes)| *bytes) {
            Some((chip, slot)) if needed > slot => anyhow::bail!(
                "the program needs {needed} bytes and the program slot of the {chip} holds {slot} \
                 (specification 52 RC-61). The program's bytes:\n{}",
                self.lines().join("\n")
            ),
            _ => Ok(()),
        }
    }

    /// The parts as `build.json` has them.
    pub(super) fn json(&self) -> serde_json::Value {
        let parts = self.0.iter().map(|(owner, bytes)| {
            let mut part = serde_json::json!({ "part": owner.part(), "bytes": bytes });
            if let Owner::Library(library) = owner {
                part["library"] = library.as_str().into();
            }
            part
        });
        parts.collect()
    }

    /// The parts for a person, each on a line of its own: its bytes and its name.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let parts = self.0.iter();
        parts
            .map(|(owner, bytes)| format!("{bytes:>10}  {}", owner.name()))
            .collect()
    }
}

#[cfg(test)]
#[path = "sizes_tests.rs"]
mod tests;
