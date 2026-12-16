//! The web interface's setup (`POST /api/setup/apply`) writes `runtime.toml`, `.gitignore` and
//! `io.toml` in the folder that the request names (specification 11, 6.9.7): it reads each first by
//! the web interface's rules, so that a symbolic link or a named pipe at one of those names refuses
//! the setup before it writes anything, and it replaces each file whole through a temporary file
//! renamed over it. Selecting system I/O removes `io.toml` whatever it holds. Unix, where the links
//! and the pipes are made.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use super::*;

/// The files that the setup writes.
const WRITTEN: [&str; 3] = ["runtime.toml", ".gitignore", "io.toml"];

/// A project folder for one test with a folder beside it for a link's target, both removed when
/// the test ends.
struct Project {
    base: PathBuf,
    root: PathBuf,
    outside: PathBuf,
}

impl Project {
    fn new(name: &str) -> Self {
        let base = trust_test_support::unique_temp_path(&format!("trust-setup-apply-{name}"));
        let project = Self {
            root: base.join("project"),
            outside: base.join("outside"),
            base,
        };
        fs::create_dir_all(&project.root).expect("create the project");
        fs::create_dir_all(&project.outside).expect("create the folder beside it");
        project
    }

    /// Links the project's `file` to a file of the same name beside the project holding `text`.
    fn link(&self, file: &str, text: &str) {
        let target = self.outside.join(file);
        fs::write(&target, text).expect("write the link's target");
        std::os::unix::fs::symlink(&target, self.root.join(file)).expect("link the file");
    }

    /// Makes the project's `file` a named pipe.
    fn pipe(&self, file: &str) {
        let made = std::process::Command::new("mkfifo")
            .arg(self.root.join(file))
            .status()
            .expect("run mkfifo");
        assert!(made.success(), "mkfifo makes the pipe");
    }

    /// The names in the project folder, sorted.
    fn entries(&self) -> Vec<String> {
        let mut names = fs::read_dir(&self.root)
            .expect("list the project")
            .map(|entry| {
                entry
                    .expect("a project entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect::<Vec<_>>();
        names.sort();
        names
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

/// The setup of the project at `root` as resource `Line1` with a 20 ms cycle, with the loopback
/// driver in the project's own `io.toml` or with system I/O. It never writes the system I/O.
fn setup(root: &Path, use_system_io: bool) -> SetupApplyRequest {
    SetupApplyRequest {
        project_path: Some(root.display().to_string()),
        resource_name: Some("Line1".to_string()),
        cycle_ms: Some(20),
        driver: Some("loopback".to_string()),
        write_system_io: Some(false),
        overwrite_system_io: Some(false),
        use_system_io: Some(use_system_io),
    }
}

/// Applies `request` to the project at `root` on another thread and gives its answer, which must
/// come within ten seconds, so that a setup that waits in a named pipe fails the test instead of
/// holding it.
fn apply_within_ten_seconds(root: &Path, request: SetupApplyRequest) -> Result<String, String> {
    let bundle_root = Some(root.to_path_buf());
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(apply_setup(&bundle_root, request).map_err(|error| error.to_string()));
    });
    receiver
        .recv_timeout(Duration::from_secs(10))
        .expect("the setup answers within ten seconds")
}

/// A symbolic link at any of the three names refuses the setup with the name and the reason, the
/// link's target keeps its text, and nothing is written beside the link. Wrong behaviour caught: the
/// setup wrote `runtime.toml` and `io.toml` through the link into the file that it leads to, outside
/// the project, and appended the endpoint folder's lines to the target of a linked `.gitignore`.
#[test]
fn a_symbolic_link_at_a_file_that_the_setup_writes_refuses_it_before_it_writes_anything() {
    for file in WRITTEN {
        let project = Project::new("link");
        project.link(file, "kept\n");

        let answer = apply_within_ten_seconds(&project.root, setup(&project.root, false));

        assert_eq!(
            answer,
            Err(format!("invalid config '{file} is a symbolic link'")),
            "{file}"
        );
        assert_eq!(
            fs::read_to_string(project.outside.join(file)).expect("the link's target"),
            "kept\n",
            "the target of the linked {file} keeps its text"
        );
        assert_eq!(
            project.entries(),
            [file],
            "nothing is written beside the linked {file}"
        );
    }
}

/// A named pipe at any of the three names refuses the setup at once, with the name and the reason,
/// and nothing is written beside it. Wrong behaviour caught: the setup opened the pipe to write
/// `runtime.toml` or `io.toml`, or to read `.gitignore`, and waited there until another process
/// opened its other end.
#[test]
fn a_named_pipe_at_a_file_that_the_setup_writes_refuses_it_at_once() {
    for file in WRITTEN {
        let project = Project::new("pipe");
        project.pipe(file);

        let answer = apply_within_ten_seconds(&project.root, setup(&project.root, false));

        assert_eq!(
            answer,
            Err(format!("invalid config '{file} is not a regular file'")),
            "{file}"
        );
        assert_eq!(
            project.entries(),
            [file],
            "nothing is written beside the pipe at {file}"
        );
    }
}

/// The setup replaces each file whole: a reader that holds the old file open still reads the old
/// text, the project then holds the new texts, the existing `.gitignore` with the endpoint folder's
/// lines appended on a line of their own (specification 11, 6.8.0a), and no temporary file stays.
/// Wrong behaviour caught: each file was cut and written again in place, so that a stop in the
/// middle left a part of it and a reader of the old file read the new text.
#[test]
fn the_setup_replaces_each_file_whole() {
    let project = Project::new("replace");
    let old = [
        ("runtime.toml", "# the old runtime.toml\n"),
        (".gitignore", "/build/"),
        ("io.toml", "# the old io.toml\n"),
    ];
    let mut held = old.map(|(file, text)| {
        fs::write(project.root.join(file), text).expect("write the old file");
        fs::File::open(project.root.join(file)).expect("hold the old file open")
    });

    let answer = apply_within_ten_seconds(&project.root, setup(&project.root, false));

    assert_eq!(
        answer.as_deref(),
        Ok("✓ Setup applied. Restart the runtime to load the new configuration.")
    );
    for ((file, text), reader) in old.iter().zip(held.iter_mut()) {
        let mut read = String::new();
        reader
            .read_to_string(&mut read)
            .expect("read the held file");
        assert_eq!(read, *text, "the reader of the old {file} reads it whole");
    }
    let runtime = fs::read_to_string(project.root.join("runtime.toml")).expect("runtime.toml");
    assert!(
        runtime.contains("[resource]\nname = \"Line1\"\ncycle_interval_ms = 20\n"),
        "{runtime}"
    );
    assert_eq!(
        fs::read_to_string(project.root.join(".gitignore")).expect(".gitignore"),
        "/build/\n# The runtime's endpoint file: it can hold a control token.\n/.trust-runtime/\n"
    );
    let io = fs::read_to_string(project.root.join("io.toml")).expect("io.toml");
    assert!(io.contains("driver = \"loopback\""), "{io}");
    assert_eq!(
        project.entries(),
        [".gitignore", "io.toml", "runtime.toml"],
        "no temporary file stays"
    );
}

/// Selecting system I/O removes the project's `io.toml` whatever it is: a symbolic link is removed
/// and never the file that it leads to, and so is a link that leads nowhere. Wrong behaviour caught:
/// the setup asked whether `io.toml` exists through the link, so a link that leads nowhere stayed.
#[test]
fn selecting_system_io_removes_the_io_toml_link_and_keeps_its_target() {
    let project = Project::new("system-io");
    project.link("io.toml", "kept\n");

    let answer = apply_within_ten_seconds(&project.root, setup(&project.root, true));

    assert!(answer.is_ok(), "{answer:?}");
    assert!(
        fs::symlink_metadata(project.root.join("io.toml")).is_err(),
        "the link is removed"
    );
    assert_eq!(
        fs::read_to_string(project.outside.join("io.toml")).expect("the link's target"),
        "kept\n"
    );

    let dangling = Project::new("system-io-dangling");
    std::os::unix::fs::symlink(
        dangling.outside.join("missing.toml"),
        dangling.root.join("io.toml"),
    )
    .expect("link io.toml to nothing");

    let answer = apply_within_ten_seconds(&dangling.root, setup(&dangling.root, true));

    assert!(answer.is_ok(), "{answer:?}");
    assert!(
        fs::symlink_metadata(dangling.root.join("io.toml")).is_err(),
        "a link that leads nowhere is removed"
    );
}
