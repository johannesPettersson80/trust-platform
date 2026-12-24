//! `Undo` of a saved change (specification 25 §5.9). The panel keeps the texts of the files that its
//! last change replaced, for as long as it is open, and puts them back while nobody else has
//! changed the files since. The button names the change it takes back, so that one of an earlier
//! change never touches a later one. The texts can hold credentials, so they stay in this process.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, File, Permissions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::json;
use trust_runtime::bundle_builder::device_variables::{own_file, WITHOUT_DEVICE};
use trust_runtime::control::write_project_files;
use trust_runtime::search::project_choices;

use crate::texts::settings as texts;
use crate::view::types::{Action, Emphasis, Op};

/// The files that a change of a connection can touch: the settings, and the variables that truST
/// declares in the program for the devices.
const CONNECTION_FILES: [&str; 9] = [
    "runtime.toml",
    "io.toml",
    "ads.toml",
    "opcua_client.toml",
    "s7.toml",
    "enip.toml",
    crate::plants::FILE,
    trust_runtime::control::ADS_DECLARATIONS,
    WITHOUT_DEVICE,
];

/// Where the variables of the devices are declared, unless a file of the user has that name.
const DECLARATIONS: [&str; 4] = [
    trust_runtime::bundle_builder::io_variables::IO_DECLARATIONS,
    trust_runtime::opcua::CLIENT_DECLARATIONS,
    trust_runtime::s7::S7_DECLARATIONS,
    trust_runtime::enip::ENIP_DECLARATIONS,
];

/// Where a project keeps what its `TwinCAT` controllers offered.
const SNAPSHOTS: &str = "ads/snapshots";

static CHANGES: Mutex<()> = Mutex::new(());

/// The number of the next change.
static NUMBER: AtomicU64 = AtomicU64::new(1);

thread_local! {
    /// What the change that this thread makes wrote in the project, kept before the change goes on to
    /// a runtime. That can take seconds, in which the user can save one of the files.
    static WRITTEN: RefCell<Option<Texts>> = const { RefCell::new(None) };
}

/// Keeps what the change of this thread wrote in the connections of `folder`, before a runtime gets it
/// too.
pub(crate) fn written(folder: &Path) {
    WRITTEN.set(Some(Texts::of_connections(folder)));
}

/// Forgets what an earlier change of this thread wrote.
pub(crate) fn begin() {
    WRITTEN.set(None);
}

/// Waits until nobody else in this process changes files of a project. Whoever changes some holds
/// this from the reading of what it replaces on: then no change writes over another, and what it
/// replaced is its own.
pub fn alone() -> MutexGuard<'static, ()> {
    CHANGES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The texts of files at one moment.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Texts {
    /// Each file with its text, or `None` when it was not there.
    read: Vec<(PathBuf, Option<String>)>,
    /// Who may read and write each file that was there.
    rights: BTreeMap<PathBuf, Rights>,
    /// The files that could not be read: what was not read is never written back.
    unread: Vec<PathBuf>,
}

/// The permissions of a file.
type Rights = Permissions;

/// What a change replaced, and what it wrote.
#[derive(Clone, PartialEq, Eq)]
pub struct UndoStep {
    /// The change's number in this process; a later change has a greater one.
    number: u64,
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
            match fs::read_to_string(&path) {
                Ok(text) => {
                    if let Ok(file) = fs::metadata(&path) {
                        texts.rights.insert(path.clone(), file.permissions());
                    }
                    texts.read.push((path, Some(text)));
                }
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
        let now = WRITTEN
            .take()
            .unwrap_or_else(|| Self::read(self.read.iter().map(|(path, _)| path.clone())));
        let rights = self.rights;
        let (before, after): (Vec<_>, Vec<_>) = self
            .read
            .into_iter()
            .filter_map(|(path, old)| {
                let new = now.read.iter().find(|(other, _)| *other == path)?;
                (old != new.1).then(|| ((path, old), new.clone()))
            })
            .unzip();
        let texts = |read, rights| Self {
            read,
            rights,
            unread: Vec::new(),
        };
        (!before.is_empty()).then(|| UndoStep {
            number: NUMBER.fetch_add(1, Ordering::Relaxed),
            before: texts(before, rights),
            after: texts(after, BTreeMap::new()),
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
    paths.extend(DECLARATIONS.map(|path| folder.join(own_file(folder, path))));
    // A device that is added at a runtime elsewhere makes the project remember that runtime.
    paths.insert(project_choices::path(folder));
    let configured = fs::read_to_string(folder.join("runtime.toml"))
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
    let snapshots = fs::read_dir(folder.join(SNAPSHOTS));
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
    /// The change's number.
    #[must_use]
    pub fn number(&self) -> u64 {
        self.number
    }

    /// The button that takes this change back.
    #[must_use]
    pub fn button(&self) -> Action {
        Action {
            id: "undo".to_owned(),
            label: texts::UNDO.to_owned(),
            enabled: true,
            reason: None,
            emphasis: Emphasis::Quiet,
            confirm: None,
            op: Op::Rust {
                action: "project.undo".to_owned(),
                payload: json!({ "change": self.number }),
            },
        }
    }

    /// Puts the earlier texts back.
    ///
    /// # Errors
    ///
    /// One of the files changed after the change that this step undoes, or it could not be
    /// written. Then every file stays as it is.
    pub fn restore(&self) -> Result<(), String> {
        let now = Texts::read(self.after.read.iter().map(|(path, _)| path.clone()));
        if now.read != self.after.read || !now.unread.is_empty() {
            return Err(texts::CHANGED_SINCE.to_owned());
        }
        let created = self.created_with_their_rights();
        write_project_files(&self.before.read).inspect_err(|_| {
            for path in created {
                let _ = fs::remove_file(path);
            }
        })
    }

    /// The files that the change removed, empty again and with the rights that they had: a file that held
    /// a password is not readable for everybody when its text is back.
    fn created_with_their_rights(&self) -> Vec<&PathBuf> {
        let gone = self.before.read.iter().filter(|(_, text)| text.is_some());
        gone.filter_map(|(path, _)| {
            let rights = self.before.rights.get(path)?;
            fs::create_dir_all(path.parent()?).ok()?;
            File::create_new(path).ok()?;
            let _ = fs::set_permissions(path, rights.clone());
            Some(path)
        })
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        // The values of a Modbus device, and the channels of a bus.
        let values = folder.join("src/generated/io_devices.st");
        let before = Texts::of_connections(&folder);
        fs::write(&values, "VAR_GLOBAL\n  Level AT %IW4 : INT;\nEND_VAR\n").expect("write");
        fs::write(
            folder.join(declared),
            "VAR_GLOBAL\n  level : REAL;\nEND_VAR\n",
        )
        .expect("write");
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
        assert!(!values.exists(), "no value of a device that is gone");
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

    #[cfg(unix)]
    #[test]
    fn a_private_file_comes_back_private() {
        // Specification 25 §5.9. A client file with a password that only its owner reads is removed with
        // its last connection. An undo that wrote it anew would let everybody on the computer read it.
        use std::os::unix::fs::PermissionsExt;

        let folder = project(&[("s7.toml", "password = \"EXAMPLE\"\n")]);
        let file = folder.join("s7.toml");
        fs::set_permissions(&file, Permissions::from_mode(0o600)).expect("private");
        let before = Texts::of_connections(&folder);
        fs::remove_file(&file).expect("the last connection goes");

        before
            .changed()
            .expect("one file changed")
            .restore()
            .expect("undo");

        assert_eq!(
            fs::read_to_string(&file).expect("read"),
            "password = \"EXAMPLE\"\n"
        );
        let mode = fs::metadata(&file)
            .expect("its rights")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_save_in_the_editor_during_the_change_stays() {
        // Specification 25 §5.9. The change went on to a runtime, and meanwhile the user saved the file.
        // An undo that took that text for its own would throw it away.
        let folder = project(&[("io.toml", "[io]\n")]);
        let before = Texts::of_connections(&folder);
        fs::write(folder.join("io.toml"), "[io]\n# saved\n").expect("write");
        written(&folder);
        fs::write(folder.join("io.toml"), "[io]\n# by hand\n").expect("write");

        let step = before
            .connections_changed(&folder)
            .expect("one file changed");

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
