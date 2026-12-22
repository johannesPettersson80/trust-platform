//! `Undo` of a saved change (specification 25 §5.9). The panel keeps the texts of the files that its
//! last change replaced, for as long as it is open, and puts them back while nobody else has
//! changed the files since. The texts can hold credentials, so they stay in this process.

use std::collections::BTreeSet;
use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use trust_runtime::bundle_builder::device_variables::WITHOUT_DEVICE;
use trust_runtime::control::write_project_files;

use crate::texts::settings as texts;

/// The files that a change of a connection can touch: the settings, and the variables that truST
/// declares in the program for the devices.
const CONNECTION_FILES: [&str; 12] = [
    "runtime.toml",
    "io.toml",
    "ads.toml",
    "opcua_client.toml",
    "s7.toml",
    "enip.toml",
    crate::plants::FILE,
    trust_runtime::control::ADS_DECLARATIONS,
    trust_runtime::opcua::CLIENT_DECLARATIONS,
    trust_runtime::s7::S7_DECLARATIONS,
    trust_runtime::enip::ENIP_DECLARATIONS,
    WITHOUT_DEVICE,
];

/// Where a project keeps what its `TwinCAT` controllers offered.
const SNAPSHOTS: &str = "ads/snapshots";

/// The texts of files at one moment.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Texts {
    /// Each file with its text, or `None` when it was not there.
    read: Vec<(PathBuf, Option<String>)>,
    /// The files that could not be read: what was not read is never written back.
    unread: Vec<PathBuf>,
}

/// What a change replaced, and what it wrote.
#[derive(Clone, PartialEq, Eq)]
pub struct UndoStep {
    before: Texts,
    after: Texts,
}

// The texts can hold credentials: a debug print names the files only.
impl fmt::Debug for Texts {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_list()
            .entries(self.read.iter().map(|(path, _)| path))
            .finish()
    }
}

impl fmt::Debug for UndoStep {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.before.fmt(formatter)
    }
}

impl Texts {
    /// The texts of `paths` now.
    #[must_use]
    pub fn read(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        let mut texts = Self::default();
        for path in paths {
            match std::fs::read_to_string(&path) {
                Ok(text) => texts.read.push((path, Some(text))),
                Err(error) if error.kind() == ErrorKind::NotFound => texts.read.push((path, None)),
                Err(_) => texts.unread.push(path),
            }
        }
        texts
    }

    /// The files in `folder` that a change of a connection can touch.
    #[must_use]
    pub fn of_connections(folder: &Path) -> Self {
        Self::read(connection_files(folder))
    }

    /// As [`Self::changed`] for the connections of `folder`, with the files that came since.
    #[must_use]
    pub fn connections_changed(mut self, folder: &Path) -> Option<UndoStep> {
        for path in connection_files(folder) {
            if !self.unread.contains(&path) && !self.read.iter().any(|(known, _)| *known == path) {
                self.read.push((path, None));
            }
        }
        self.changed()
    }

    /// What changed since these texts were read; `None` when nothing did.
    #[must_use]
    pub fn changed(self) -> Option<UndoStep> {
        let now = Self::read(self.read.iter().map(|(path, _)| path.clone()));
        let (before, after): (Vec<_>, Vec<_>) = self
            .read
            .into_iter()
            .filter_map(|(path, old)| {
                let new = now.read.iter().find(|(other, _)| *other == path)?;
                (old != new.1).then(|| ((path, old), new.clone()))
            })
            .unzip();
        let texts = |read| Self {
            read,
            unread: Vec::new(),
        };
        (!before.is_empty()).then_some(UndoStep {
            before: texts(before),
            after: texts(after),
        })
    }
}

/// The files in `folder` that a change of a connection can touch, among them the client files that
/// `runtime.toml` keeps under a name of its own.
fn connection_files(folder: &Path) -> BTreeSet<PathBuf> {
    let mut paths: BTreeSet<PathBuf> = CONNECTION_FILES
        .iter()
        .map(|name| folder.join(name))
        .collect();
    let configured = std::fs::read_to_string(folder.join("runtime.toml"))
        .ok()
        .and_then(|text| text.parse::<toml::Table>().ok());
    if let Some(sections) = configured
        .as_ref()
        .and_then(|table| table.get("runtime"))
        .and_then(toml::Value::as_table)
    {
        paths.extend(
            sections
                .values()
                .filter_map(|section| section.get("config_path")?.as_str())
                .map(|path| folder.join(path)),
        );
    }
    let snapshots = std::fs::read_dir(folder.join(SNAPSHOTS));
    paths.extend(
        snapshots
            .into_iter()
            .flatten()
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| path.to_string_lossy().ends_with(".symbols.json")),
    );
    paths
}

impl UndoStep {
    /// Puts the earlier texts back.
    ///
    /// # Errors
    ///
    /// One of the files changed after the change that this step undoes, or it could not be
    /// written. Then every file stays as it is.
    pub fn restore(&self) -> Result<(), String> {
        if Texts::read(self.after.read.iter().map(|(path, _)| path.clone())) != self.after {
            return Err(texts::CHANGED_SINCE.to_owned());
        }
        write_project_files(&self.before.read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A folder with the given files.
    fn project(files: &[(&str, &str)]) -> PathBuf {
        let folder = trust_test_support::unique_temp_path("devices-undo");
        for (name, text) in files {
            let path = folder.join(name);
            fs::create_dir_all(path.parent().expect("a file has a folder")).expect("folder");
            fs::write(path, text).expect("file");
        }
        folder
    }

    #[test]
    fn undo_gives_every_changed_file_its_earlier_text_back() {
        // Specification 25 §5.9. A change that wrote two files and created a third is undone as
        // a whole. An undo that restored only `runtime.toml` would leave a client file that no
        // section enables, and one that kept the created file would leave a half connection.
        let runtime = "# line 3\n[runtime.ads]\nconfig_path = \"links/ads.toml\"\n";
        let folder = project(&[
            ("runtime.toml", runtime),
            ("links/ads.toml", "# plc\n"),
            ("notes.toml", "mine = 1\n"),
        ]);
        let before = Texts::of_connections(&folder);
        fs::write(folder.join("runtime.toml"), "[runtime]\n").expect("write");
        fs::write(folder.join("links/ads.toml"), "changed = true\n").expect("write");
        fs::write(folder.join("io.toml"), "[io]\n").expect("write");
        fs::write(folder.join("notes.toml"), "mine = 2\n").expect("write");

        before
            .changed()
            .expect("three files changed")
            .restore()
            .expect("undo");

        let read = |name: &str| fs::read_to_string(folder.join(name)).ok();
        assert_eq!(read("runtime.toml").as_deref(), Some(runtime));
        assert_eq!(read("links/ads.toml").as_deref(), Some("# plc\n"));
        assert_eq!(read("io.toml"), None, "the created file must go again");
        // A file that no connection owns is not part of the change.
        assert_eq!(read("notes.toml").as_deref(), Some("mine = 2\n"));
    }

    #[test]
    fn undo_of_chosen_variables_takes_their_declarations_and_snapshots_back() {
        // Specification 25 §5.9. Choosing the variables of a controller also declares them in the
        // program and keeps what the controller offered. An undo of the settings alone would leave
        // variables that no device fills, and an old snapshot that the next choice starts from.
        let declared = trust_runtime::control::ADS_DECLARATIONS;
        let folder = project(&[(declared, "VAR_GLOBAL\nEND_VAR\n")]);
        let before = Texts::of_connections(&folder);
        fs::write(folder.join(declared), "VAR_GLOBAL\n  level : REAL;\nEND_VAR\n").expect("write");
        fs::write(folder.join("ads.toml"), "# plc\n").expect("write");
        let snapshot = folder.join("ads/snapshots/line1.symbols.json");
        fs::create_dir_all(folder.join("ads/snapshots")).expect("folder");
        fs::write(&snapshot, "{}").expect("write");

        before
            .connections_changed(&folder)
            .expect("three files changed")
            .restore()
            .expect("undo");

        assert_eq!(
            fs::read_to_string(folder.join(declared)).expect("read"),
            "VAR_GLOBAL\nEND_VAR\n"
        );
        assert!(!folder.join("ads.toml").exists());
        assert!(!snapshot.exists(), "the new snapshot must go again");
    }

    #[test]
    fn undo_never_overwrites_what_someone_wrote_afterwards() {
        // Specification 25 §5.9. The user edited the file by hand after the save. Restoring the
        // text from before the save would throw that edit away without a word.
        let folder = project(&[("io.toml", "[io]\n")]);
        let before = Texts::of_connections(&folder);
        fs::write(folder.join("io.toml"), "[io]\n# saved\n").expect("write");
        let step = before.changed().expect("one file changed");
        fs::write(folder.join("io.toml"), "[io]\n# by hand\n").expect("write");

        assert_eq!(step.restore(), Err(texts::CHANGED_SINCE.to_owned()));
        assert_eq!(
            fs::read_to_string(folder.join("io.toml")).expect("read"),
            "[io]\n# by hand\n"
        );
    }

    #[test]
    fn a_change_that_wrote_nothing_has_no_undo() {
        // A `Saved` without a difference must not offer an Undo that does nothing.
        let folder = project(&[("io.toml", "[io]\n")]);
        assert_eq!(Texts::of_connections(&folder).changed(), None);
    }

    #[test]
    fn a_debug_print_names_the_files_and_shows_no_text() {
        // The texts can hold a broker's password, and a debug print can reach a log.
        let folder = project(&[("io.toml", "password = \"hunter2\"\n")]);
        let texts = Texts::read([folder.join("io.toml")]);
        assert!(format!("{texts:?}").contains("io.toml"));
        assert!(!format!("{texts:?}").contains("hunter2"));
    }
}
