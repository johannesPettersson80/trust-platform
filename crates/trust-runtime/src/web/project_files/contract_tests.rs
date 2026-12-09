use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(1);

struct TempPath {
    root: PathBuf,
}

impl TempPath {
    fn new(label: &str) -> Self {
        let root = trust_test_support::unique_temp_path(&format!(
            "trust-web-project-files-{}-{label}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).expect("create root");
        Self { root }
    }
}

impl Drop for TempPath {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_file_of_exactly_the_limit_is_read_and_one_byte_more_is_refused_with_its_size() {
    // Specification 11, 6.8.1e: reads "admit a file whose exact byte length equals the configured
    // limit; one byte over returns `too_large`". `åx` is 3 bytes in UTF-8. Wrong behaviour: a limit
    // that counts characters, which reads 2, or that refuses the file at its limit.
    let fixture = TempPath::new("limit");
    let path = fixture.root.join("main.st");
    std::fs::write(&path, "åx").expect("write source");
    assert_eq!(read_text(&path, 3).expect("read at the limit"), "åx");
    let refused = read_text(&path, 2).expect_err("one byte over the limit");
    assert!(
        matches!(refused, ProjectFileError::TooLarge { size: 3, limit: 2 }),
        "{refused:?}"
    );
    assert_eq!(
        format!("main.st {refused}"),
        "main.st exceeds the file limit (3 > 2 bytes)"
    );
}

#[test]
fn nothing_at_the_path_is_missing_and_a_folder_is_not_a_file() {
    // Specification 11, 6.8.1e: a path that is not a regular file, such as a folder, is refused
    // without being opened. Wrong behaviour: a missing file reported as unreadable, which a write
    // takes for a refusal instead of a new file, or a folder read as an empty text.
    let fixture = TempPath::new("kinds");
    let missing = read_text(&fixture.root.join("missing.st"), 100).expect_err("missing");
    assert!(matches!(missing, ProjectFileError::Missing), "{missing:?}");
    assert!(read_text_if_present(&fixture.root.join("missing.st"), 100)
        .expect("nothing there")
        .is_none());
    let folder = fixture.root.join("folder.st");
    std::fs::create_dir_all(&folder).expect("create the folder");
    let refused = read_text(&folder, 100).expect_err("a folder");
    assert!(matches!(refused, ProjectFileError::NotAFile), "{refused:?}");
    assert_eq!(
        format!("folder.st {refused}"),
        "folder.st is not a regular file"
    );
}

#[test]
fn a_file_whose_text_is_not_utf8_cannot_be_read() {
    // Specification 11, 6.8.1e: "Reads decode UTF-8". Wrong behaviour: a lossy decoding, which
    // returns a text that a save would write back with replacement characters.
    let fixture = TempPath::new("utf8");
    let path = fixture.root.join("main.st");
    std::fs::write(&path, [0x50, 0xff, 0x51]).expect("write bytes");
    let refused = read_text(&path, 100).expect_err("not UTF-8");
    assert_eq!(
        format!("main.st {refused}"),
        "main.st cannot be read: its text is not UTF-8"
    );
}

#[cfg(unix)]
#[test]
fn the_read_of_a_path_that_became_a_named_pipe_after_its_check_answers_at_once() {
    // Specification 11, 6.8.1e: no request waits in the read of a pipe, and "the open file is
    // checked in the same way before it is read". A path checked as a regular file may become a
    // named pipe before it is opened: the read of the checked path, given the pipe, answers at
    // once that it is not a regular file. Wrong behaviour: a plain open, which waits for a writer
    // that never comes, or a read without the second check, which returns the pipe's empty text.
    let fixture = TempPath::new("read-pipe-after-check");
    let pipe = fixture.root.join("main.st");
    let made = std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .expect("run mkfifo");
    assert!(made.success(), "mkfifo makes the pipe");
    let (answered, answer) = std::sync::mpsc::channel();
    let read_path = pipe.clone();
    std::thread::spawn(move || {
        let _ = answered.send(read_checked(&read_path, 100).map_err(|error| error.to_string()));
    });
    let Ok(result) = answer.recv_timeout(std::time::Duration::from_secs(10)) else {
        // The read waits in the pipe: a writer that comes and goes lets its thread end.
        drop(std::fs::OpenOptions::new().write(true).open(&pipe));
        panic!("the read of the checked path waited in the pipe");
    };
    assert_eq!(result, Err("is not a regular file".to_string()));
}

#[cfg(unix)]
#[test]
fn the_read_of_a_path_that_became_a_symbolic_link_after_its_check_follows_no_link() {
    // Specification 11, 6.9.7: a route opens a file "without following a symbolic link". A path
    // checked as a regular file may become a link before it is opened, here to a file outside the
    // project: the read of the checked path refuses it. Wrong behaviour: an open that follows the
    // link and returns the outside file's text.
    let fixture = TempPath::new("read-link-after-check");
    std::fs::write(fixture.root.join("outside.toml"), "secret = 1\n").expect("write outside");
    let link = fixture.root.join("io.toml");
    std::os::unix::fs::symlink(fixture.root.join("outside.toml"), &link).expect("link io.toml");
    let refused = read_checked(&link, 100).expect_err("a link is not followed");
    assert!(
        matches!(refused, ProjectFileError::Unreadable(_)),
        "{refused:?}"
    );
}

#[test]
fn a_path_with_a_parent_root_or_prefix_component_lies_outside_the_project() {
    // Specification 11, 6.9.7: a project file's folder lies in the project, and a path with a `..`
    // component is refused. `missing/../../outside.st` leads out of the project through a folder
    // that does not exist, so no existing folder of it lies outside, and a save that creates
    // `missing` would write `outside.st` beside the project. Wrong behaviour: `../outside.st`
    // resolved against the project's parent, an absolute path, which `Path::join` takes in place
    // of the project, or a check of the existing folders alone.
    let fixture = TempPath::new("components");
    std::fs::write(fixture.root.join("outside.st"), "secret").expect("write outside");
    let project = fixture.root.join("project");
    std::fs::create_dir_all(project.join("src")).expect("create src");
    for relative in [
        "../outside.st",
        "src/../../outside.st",
        "missing/../../outside.st",
    ] {
        let refused = path_within(&project, Path::new(relative)).expect_err(relative);
        assert!(
            matches!(refused, ProjectFileError::OutsideProject),
            "{relative}: {refused:?}"
        );
    }
    let absolute = fixture.root.join("outside.st");
    let refused = path_within(&project, &absolute).expect_err("an absolute path");
    assert!(
        matches!(refused, ProjectFileError::OutsideProject),
        "{refused:?}"
    );
    assert_eq!(
        format!("../outside.st {refused}"),
        "../outside.st lies outside the project"
    );
}

#[test]
fn a_path_in_folders_that_do_not_exist_yet_stays_in_the_project() {
    // A save may create the folders of its file, `src` among them, inside the project. Wrong
    // behaviour: refusing a path whose folders do not exist yet.
    let fixture = TempPath::new("missing-folders");
    assert_eq!(
        path_within(&fixture.root, Path::new("src/new/main.st")).expect("inside the project"),
        fixture.root.join("src/new/main.st")
    );
}

#[test]
fn a_project_that_does_not_exist_holds_no_file() {
    // Specification 11, 6.9.7: "A project folder that does not exist holds no file", so that the
    // I/O configuration routes fall back to the system or default configuration as for a project
    // without `io.toml`. Wrong behaviour: a missing project taken for one whose files lie outside
    // it, or a read that refuses its file instead of finding none.
    let fixture = TempPath::new("missing-project");
    let gone = fixture.root.join("gone");
    let refused = path_within(&gone, Path::new("runtime.toml")).expect_err("no project");
    assert!(matches!(refused, ProjectFileError::Missing), "{refused:?}");
    assert_eq!(
        read_project_text(&gone, "io.toml").expect("no file in no project"),
        None
    );
}

#[cfg(unix)]
#[test]
fn a_source_through_a_folder_link_to_another_part_of_the_project_lies_outside_src() {
    // Specification 11, 6.9.7: "a source must also lie in `src`". `src/up` leads to the project
    // folder, which holds `runtime.toml` and the deploy keys: `up/runtime.toml` and
    // `up/new/main.st`, whose closest existing folder is the project, lie outside `src`. A folder
    // link that stays in `src` is followed, and a project without `src` takes a new source in it.
    // Wrong behaviour: checking only that the path stays in the project, which serves the
    // project's configuration and keys as sources.
    let fixture = TempPath::new("source-folder-link");
    let project = fixture.root.join("project");
    std::fs::create_dir_all(project.join("src/real")).expect("create src/real");
    std::fs::write(project.join("runtime.toml"), "[resource]\n").expect("write runtime.toml");
    std::os::unix::fs::symlink("..", project.join("src/up")).expect("link src/up");
    std::os::unix::fs::symlink("real", project.join("src/inner")).expect("link src/inner");
    for name in ["up/runtime.toml", "up/new/main.st"] {
        let refused = source_path_within(&project, Path::new(name)).expect_err(name);
        assert!(
            matches!(refused, ProjectFileError::OutsideSources),
            "{name}: {refused:?}"
        );
        assert_eq!(
            format!("{name} {refused}"),
            format!("{name} lies outside src")
        );
    }
    assert_eq!(
        source_path_within(&project, Path::new("inner/main.st")).expect("inside src"),
        project.join("src/inner/main.st")
    );
    let bare = fixture.root.join("bare");
    std::fs::create_dir_all(&bare).expect("create a project without src");
    assert_eq!(
        source_path_within(&bare, Path::new("main.st")).expect("a new source"),
        bare.join("src/main.st")
    );
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_is_refused_even_when_it_leads_inside_the_project() {
    // Specification 11, 6.9.7: the project's files are read and written by their own paths, never
    // through a symbolic link, as the Web IDE refuses them. Wrong behaviour: following a link whose
    // target lies inside the project, which lets `alias.st` stand for `io.toml`.
    let fixture = TempPath::new("final-link");
    let src = fixture.root.join("src");
    std::fs::create_dir_all(&src).expect("create src");
    std::fs::write(src.join("main.st"), "PROGRAM Main\nEND_PROGRAM\n").expect("write main");
    std::os::unix::fs::symlink("main.st", src.join("alias.st")).expect("symlink");
    let refused =
        path_within(&fixture.root, Path::new("src/alias.st")).expect_err("a symbolic link");
    assert!(
        matches!(refused, ProjectFileError::SymbolicLink),
        "{refused:?}"
    );
    assert_eq!(format!("alias.st {refused}"), "alias.st is a symbolic link");
}

#[cfg(unix)]
#[test]
fn a_path_through_a_folder_link_that_leads_outside_the_project_is_refused() {
    // Specification 11, 6.9.7: a source save through a folder link under `src` writes nothing
    // outside the project. `src/linked` leads to a folder outside the project, so
    // `src/linked/main.st` and `src/linked/new/main.st`, whose closest existing folder is the
    // link's target, lie outside it. A folder link that stays inside the project is followed, as
    // the Web IDE follows it. Wrong behaviour: checking the path's text alone, which
    // `src/linked/main.st` passes.
    let fixture = TempPath::new("folder-link");
    let project = fixture.root.join("project");
    let outside = fixture.root.join("outside");
    std::fs::create_dir_all(project.join("src/real")).expect("create src/real");
    std::fs::create_dir_all(&outside).expect("create outside");
    std::os::unix::fs::symlink(&outside, project.join("src/linked")).expect("symlink outside");
    std::os::unix::fs::symlink("real", project.join("src/inner")).expect("symlink inside");
    for relative in ["src/linked/main.st", "src/linked/new/main.st"] {
        let refused = path_within(&project, Path::new(relative)).expect_err(relative);
        assert!(
            matches!(refused, ProjectFileError::OutsideProject),
            "{relative}: {refused:?}"
        );
    }
    assert_eq!(
        path_within(&project, Path::new("src/inner/main.st")).expect("inside the project"),
        project.join("src/inner/main.st")
    );
}

#[test]
fn a_named_project_file_is_read_or_refused_with_its_name_and_reason() {
    // The routes name the file and the reason of a refusal (specification 11, 6.9.7), and a missing
    // file is no refusal, so that a write may create it. Wrong behaviour: a refusal read as a
    // missing file, which a write would take for a new, empty one.
    let fixture = TempPath::new("named");
    std::fs::write(fixture.root.join("io.toml"), "[io]\n").expect("write io.toml");
    std::fs::create_dir_all(fixture.root.join("runtime.toml")).expect("a folder as runtime.toml");
    assert_eq!(
        read_project_text(&fixture.root, "io.toml").expect("read"),
        Some("[io]\n".to_string())
    );
    assert_eq!(
        read_project_text(&fixture.root, "missing.st").expect("nothing"),
        None
    );
    assert_eq!(
        read_project_text(&fixture.root, "runtime.toml")
            .expect_err("a folder")
            .to_string(),
        "invalid config 'runtime.toml is not a regular file'"
    );
}

#[test]
fn the_closest_existing_folder_walks_up_from_a_missing_descendant() {
    let fixture = TempPath::new("existing-parent");
    let missing = fixture.root.join("missing").join("child");
    assert_eq!(
        closest_existing_folder(Some(&missing), &fixture.root).expect("parent"),
        fixture.root.canonicalize().expect("canonical root")
    );
}

#[test]
fn the_closest_existing_folder_is_the_fallback_without_a_path() {
    let fixture = TempPath::new("fallback");
    assert_eq!(
        closest_existing_folder(None, &fixture.root).expect("fallback"),
        fixture.root
    );
}
