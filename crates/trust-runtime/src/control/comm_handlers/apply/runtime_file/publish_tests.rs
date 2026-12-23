//! The files of a communication apply are published as one change (specification 11 §6.8.1a,
//! "Communication apply mutation and security"): a successful operation replaces the complete
//! output set, and a failure staging, creating, writing, syncing, renaming or removing any member
//! preserves the complete pre-operation set. Each expected file is worked out from the files that
//! the test writes.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::{publish, publish_with, replace_files, Change};

static NEXT_FOLDER_ID: AtomicU64 = AtomicU64::new(0);

/// A project folder of its own for one test, removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(label: &str) -> Self {
        let id = NEXT_FOLDER_ID.fetch_add(1, Ordering::Relaxed);
        let root = trust_test_support::unique_temp_path(&format!(
            "trust-comm-publish-{}-{label}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create the test folder");
        Self(root)
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.0.join(relative)
    }

    fn write(&self, relative: &str, text: &str) -> PathBuf {
        let path = self.path(relative);
        fs::create_dir_all(path.parent().expect("a folder")).expect("create the file's folder");
        fs::write(&path, text).expect("write the file");
        path
    }

    fn read(&self, relative: &str) -> String {
        fs::read_to_string(self.path(relative)).expect("read the file")
    }

    /// Every file and folder below the test folder, by its path from there, sorted.
    fn entries(&self) -> Vec<String> {
        fn walk(root: &Path, folder: &Path, found: &mut Vec<String>) {
            for entry in fs::read_dir(folder).expect("read the folder") {
                let path = entry.expect("an entry").path();
                let relative = path.strip_prefix(root).expect("below the root");
                found.push(relative.to_string_lossy().replace('\\', "/"));
                if path.is_dir() {
                    walk(root, &path, found);
                }
            }
        }
        let mut found = Vec::new();
        walk(&self.0, &self.0, &mut found);
        found.sort();
        found
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A rename that fails for `refused`, and renames every other file.
fn rename_refusing(refused: &Path) -> impl Fn(&Path, &Path) -> io::Result<()> + '_ {
    move |staged, target| {
        if target == refused {
            Err(io::Error::other("refused by the test"))
        } else {
            fs::rename(staged, target)
        }
    }
}

fn sync_every_folder(_: &Path) -> io::Result<()> {
    Ok(())
}

/// Wrong behaviour caught: a member left unwritten or unremoved, a missing sidecar folder not
/// created, a missing file to remove taken as a failure, or a staged file left beside its target.
#[test]
fn a_published_set_holds_every_new_text_and_no_removed_file() {
    let folder = Folder::new("complete");
    let runtime = folder.write("runtime.toml", "[runtime]\nold = true\n");
    let stale = folder.write("stale.toml", "stale sidecar\n");
    let sidecar = folder.path("configs/opcua/client.toml");
    let never_written = folder.path("never.toml");

    publish(&[
        Change::Write {
            path: &sidecar,
            text: "new sidecar\n",
        },
        Change::Write {
            path: &runtime,
            text: "[runtime]\nnew = true\n",
        },
        Change::Remove { path: &stale },
        Change::Remove {
            path: &never_written,
        },
    ])
    .expect("every member is published");

    assert_eq!(folder.read("configs/opcua/client.toml"), "new sidecar\n");
    assert_eq!(folder.read("runtime.toml"), "[runtime]\nnew = true\n");
    assert_eq!(
        folder.entries(),
        [
            "configs",
            "configs/opcua",
            "configs/opcua/client.toml",
            "runtime.toml"
        ]
    );
}

/// Specification 11: publication syncs the folders whose entries changed. Wrong behaviour caught:
/// the removal of a file that was not there syncing that file's folder, which may be missing too,
/// so that the sync fails and takes the other changes back (Codex on #1218).
#[test]
fn removing_a_missing_file_syncs_no_folder_for_it() {
    let folder = Folder::new("missing-removal");
    let runtime = folder.write("runtime.toml", "[runtime]\nold = true\n");
    let gone = folder.path("configs/client.toml");
    let synced = std::cell::RefCell::new(Vec::new());

    publish_with(
        &[
            Change::Write {
                path: &runtime,
                text: "[runtime]\nnew = true\n",
            },
            Change::Remove { path: &gone },
        ],
        |staged, target| fs::rename(staged, target),
        |synced_folder| {
            synced.borrow_mut().push(synced_folder.to_path_buf());
            Ok(())
        },
    )
    .expect("the set is published");

    assert_eq!(folder.read("runtime.toml"), "[runtime]\nnew = true\n");
    assert_eq!(synced.into_inner(), std::slice::from_ref(&folder.0));
}

/// Wrong behaviour caught: the new sidecar left in place beside the old `runtime.toml` when the
/// rename of `runtime.toml` fails, so the project is half applied; or the staged `runtime.toml`
/// left beside its target.
#[test]
fn a_failed_rename_gives_every_changed_file_its_earlier_content() {
    let folder = Folder::new("rename");
    let runtime = folder.write("runtime.toml", "[runtime]\nold = true\n");
    let sidecar = folder.write("client.toml", "old sidecar\n");

    let failure = publish_with(
        &[
            Change::Write {
                path: &sidecar,
                text: "new sidecar\n",
            },
            Change::Write {
                path: &runtime,
                text: "[runtime]\nnew = true\n",
            },
        ],
        rename_refusing(&runtime),
        sync_every_folder,
    )
    .expect_err("the rename of runtime.toml fails");

    assert_eq!(failure.path, runtime);
    assert_eq!(
        failure.message,
        format!("failed to write {}: refused by the test", runtime.display())
    );
    assert_eq!(folder.read("client.toml"), "old sidecar\n");
    assert_eq!(folder.read("runtime.toml"), "[runtime]\nold = true\n");
    assert_eq!(folder.entries(), ["client.toml", "runtime.toml"]);
}

/// Wrong behaviour caught: a sidecar that the failed operation created, or the folders that it
/// created for it, left behind, so the pre-operation set gains files.
#[test]
fn a_failed_rename_removes_the_files_and_folders_that_the_operation_created() {
    let folder = Folder::new("created");
    let runtime = folder.write("runtime.toml", "[runtime]\nold = true\n");
    let sidecar = folder.path("configs/ads/ads.toml");

    publish_with(
        &[
            Change::Write {
                path: &sidecar,
                text: "new sidecar\n",
            },
            Change::Write {
                path: &runtime,
                text: "[runtime]\nnew = true\n",
            },
        ],
        rename_refusing(&runtime),
        sync_every_folder,
    )
    .expect_err("the rename of runtime.toml fails");

    assert_eq!(folder.read("runtime.toml"), "[runtime]\nold = true\n");
    assert_eq!(folder.entries(), ["runtime.toml"]);
}

/// Wrong behaviour caught: a failure syncing the folders, after every member was put in place,
/// that keeps the new files, or that does not bring back a removed sidecar.
#[test]
fn a_failed_folder_sync_gives_every_file_its_earlier_content() {
    let folder = Folder::new("sync");
    let runtime = folder.write("runtime.toml", "[runtime]\nold = true\n");
    let sidecar = folder.write("client.toml", "old sidecar\n");

    let failure = publish_with(
        &[
            Change::Write {
                path: &runtime,
                text: "[runtime]\nnew = true\n",
            },
            Change::Remove { path: &sidecar },
        ],
        |staged, target| fs::rename(staged, target),
        |folder| Err(io::Error::other(format!("{} refused", folder.display()))),
    )
    .expect_err("the folder sync fails");

    assert!(
        failure.message.starts_with("failed to sync "),
        "{}",
        failure.message
    );
    assert_eq!(folder.read("runtime.toml"), "[runtime]\nold = true\n");
    assert_eq!(folder.read("client.toml"), "old sidecar\n");
    assert_eq!(folder.entries(), ["client.toml", "runtime.toml"]);
}

/// Wrong behaviour caught: an operation that changes `runtime.toml` before it finds that another
/// member cannot be read, so an unreadable input is replaced instead of failing closed.
#[test]
fn a_member_that_cannot_be_read_refuses_the_operation_before_any_change() {
    let folder = Folder::new("unreadable");
    let runtime = folder.write("runtime.toml", "[runtime]\nold = true\n");
    let sidecar = folder.path("client.toml");
    fs::create_dir_all(&sidecar).expect("a folder where the sidecar should be");

    let failure = publish(&[
        Change::Write {
            path: &runtime,
            text: "[runtime]\nnew = true\n",
        },
        Change::Write {
            path: &sidecar,
            text: "new sidecar\n",
        },
    ])
    .expect_err("the sidecar is a folder");

    assert_eq!(failure.path, sidecar);
    assert!(
        failure.message.starts_with("failed to read "),
        "{}",
        failure.message
    );
    assert_eq!(folder.read("runtime.toml"), "[runtime]\nold = true\n");
    assert_eq!(folder.entries(), ["client.toml", "runtime.toml"]);
}

/// The permission bits of the file at `path`.
#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).expect("metadata").permissions().mode() & 0o777
}

/// Wrong behaviour caught: an owner-only file that a publish, or the restore after a failed one,
/// leaves readable by other users.
#[cfg(unix)]
#[test]
fn a_replaced_or_restored_file_keeps_its_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let folder = Folder::new("permissions");
    let runtime = folder.write("runtime.toml", "[runtime]\nold = true\n");
    let sidecar = folder.write("client.toml", "old sidecar\n");
    for path in [&runtime, &sidecar] {
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).expect("owner-only");
    }

    publish(&[Change::Write {
        path: &runtime,
        text: "[runtime]\nnew = true\n",
    }])
    .expect("published");
    assert_eq!(mode(&runtime), 0o600);

    publish_with(
        &[
            Change::Remove { path: &sidecar },
            Change::Write {
                path: &runtime,
                text: "[runtime]\nnewer = true\n",
            },
        ],
        rename_refusing(&runtime),
        sync_every_folder,
    )
    .expect_err("the rename of runtime.toml fails");
    assert_eq!(folder.read("client.toml"), "old sidecar\n");
    assert_eq!(mode(&sidecar), 0o600);
    assert_eq!(folder.read("runtime.toml"), "[runtime]\nnew = true\n");
    assert_eq!(mode(&runtime), 0o600);
}

/// Specification 34 §11.2: the files of a folder without a store are replaced as one change, and a
/// project's file arrives as the project holds it. Wrong behaviour caught: the computer's own comment
/// and spacing kept in a file that the project brings, a program image read as a text, and a file that
/// stays although the change takes it away.
#[test]
fn a_file_that_a_deployment_brings_takes_exactly_its_bytes() {
    let folder = Folder::new("exact");
    let client = folder.write(
        "s7.toml",
        "[[connections]]\nname = 'meter'  # of the computer\n",
    );
    let image = folder.path("program.tpi");
    let gone = folder.write("enip.toml", "[[connections]]\n");
    let brought = b"[[connections]]\nname=\"meter\"\n";
    let program = [0xFF, 0x00, 0xFE, 0x0A];

    replace_files(&[
        (client.clone(), Some(brought)),
        (image.clone(), Some(&program)),
        (gone, None),
    ])
    .expect("every file changes");

    assert_eq!(fs::read(&client).expect("s7.toml"), brought);
    assert_eq!(fs::read(&image).expect("program.tpi"), program);
    assert_eq!(folder.entries(), ["program.tpi", "s7.toml"]);
}

/// Wrong behaviour caught: exact bytes that stay when a later step of the same change fails.
#[test]
fn exact_bytes_go_back_with_the_rest_of_the_change() {
    let folder = Folder::new("exact-undone");
    let runtime = folder.write("runtime.toml", "[runtime]\nold = true\n");
    let client = folder.write("s7.toml", "old = true\n");
    let changes = [
        Change::Put {
            path: &client,
            bytes: b"new = true\n",
        },
        Change::Put {
            path: &runtime,
            bytes: b"[runtime]\nnew = true\n",
        },
    ];

    publish_with(&changes, rename_refusing(&runtime), sync_every_folder)
        .expect_err("the rename of runtime.toml fails");

    assert_eq!(folder.read("s7.toml"), "old = true\n");
    assert_eq!(folder.read("runtime.toml"), "[runtime]\nold = true\n");
    assert_eq!(folder.entries(), ["runtime.toml", "s7.toml"]);
}

#[test]
fn sending_a_form_cannot_reformat_the_sidecar_or_unrelated_runtime_settings() {
    // Specification 25 §5.9. A renderer may have printed a normalized TOML
    // value. Only a genuine edit is allowed to change the operator's files.
    let folder = Folder::new("canvas-layout");
    let source = "# installation\r\n[runtime.web]\r\nport = 8000 # display";
    let sidecar = "[[connections]]\r\nname = 'meter'  # untouched\n";
    let runtime = folder.write("runtime.toml", source);
    let client = folder.write("ads.toml", sidecar);
    publish(&[
        Change::Write {
            path: &runtime,
            text: "[runtime.web]\nport=8001\n",
        },
        Change::Write {
            path: &client,
            text: "[[connections]]\nname='meter'\n",
        },
    ])
    .unwrap();
    assert_eq!(folder.read("runtime.toml"), source.replace("8000", "8001"));
    assert_eq!(folder.read("ads.toml"), sidecar);
}
