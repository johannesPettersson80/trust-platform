//! The resolver's offline rules and its lock file (specification 14, "Dependency graph, trust,
//! and lock integrity"): offline resolution takes a `git` dependency's checkout only at the commit
//! to use, pinned or locked, and changes neither the checkout nor the lock file; the lock is
//! published whole; the cache's folder names are stable. The language server's contract tests
//! (`trust-lsp` `config::dependency_contract_tests`) prove the rest of the resolver.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::*;

/// The source of the function that the build tests' programs call, `DepDouble(x) = 2 * x`.
const DEP_DOUBLE: &str = "
FUNCTION DepDouble : INT
VAR_INPUT
    x : INT;
END_VAR
DepDouble := x * 2;
END_FUNCTION
";

/// Runs git in `cwd`, which must succeed; its output, trimmed.
pub(in crate::bundle_builder) fn git(cwd: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(cwd)
        .args(args)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// A package's repository at `path`: version 1.0.0 with `DepDouble` in `src/lib.st` at its first
/// commit, tagged `v1`, and version 2.0.0 at its second. Its two commits.
pub(in crate::bundle_builder) fn package_repository(path: &Path) -> (String, String) {
    fs::create_dir_all(path.join("src")).expect("create the repository");
    git(path, &["init", "-q"]);
    git(path, &["config", "user.email", "test@example.com"]);
    git(path, &["config", "user.name", "truST test"]);
    git(path, &["config", "commit.gpgsign", "false"]);
    fs::write(path.join("src/lib.st"), DEP_DOUBLE).expect("write the package's source");
    fs::write(
        path.join("trust-lsp.toml"),
        "[package]\nversion = \"1.0.0\"\n",
    )
    .expect("write the package's settings");
    git(path, &["add", "."]);
    git(path, &["commit", "-q", "-m", "first"]);
    let first = git(path, &["rev-parse", "HEAD"]);
    git(path, &["tag", "v1"]);
    fs::write(
        path.join("trust-lsp.toml"),
        "[package]\nversion = \"2.0.0\"\n",
    )
    .expect("write the package's settings");
    git(path, &["commit", "-q", "-am", "second"]);
    let second = git(path, &["rev-parse", "HEAD"]);
    (first, second)
}

/// The repository at `path` as a `git` entry may name it: a local path with `/` separators, for
/// a TOML literal string.
pub(in crate::bundle_builder) fn git_source(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// A new folder for one test.
fn temp_dir(prefix: &str) -> PathBuf {
    let dir = trust_test_support::unique_temp_path(prefix);
    fs::create_dir_all(&dir).expect("create the test folder");
    dir
}

/// Resolves the `[dependencies]` of the settings file in `root`, unlocked, online or offline.
fn resolve(root: &Path, offline: bool) -> (Vec<ResolvedPackage>, Vec<DependencyResolutionIssue>) {
    let text = fs::read_to_string(root.join("trust-lsp.toml")).expect("read the settings");
    let manifest: DependencyManifestFile = toml::from_str(&text).expect("parse the settings");
    let (declared, issues) = parse_project_dependencies(root, &manifest.dependencies);
    assert!(issues.is_empty(), "the entries are valid: {issues:?}");
    resolve_manifest_dependencies(
        root,
        &declared,
        &DependencySettings::new(None, false, offline),
        &DependencyPolicy::default(),
    )
}

/// Specification 14: "Locked and offline resolution never rewrites the lock", and offline
/// resolution uses the cache's checkout at the commit to use. Online, the tag `v1` resolves to
/// the first commit (version 1.0.0) and the lock is written; with the lock removed, offline
/// resolution takes the same checkout, still at the first commit, and writes no lock. Catches an
/// offline resolution that rewrites the lock (as before G627), or that takes another commit.
#[test]
fn offline_resolution_takes_the_checkout_at_its_commit_and_writes_no_lock() {
    let root = temp_dir("trust-runtime-deps-offline");
    let (first, _second) = package_repository(&root.join("repos/lib"));
    fs::write(
        root.join("trust-lsp.toml"),
        format!(
            "[dependencies]\nLib = {{ git = '{}', tag = \"v1\" }}\n",
            git_source(&root.join("repos/lib"))
        ),
    )
    .expect("write the settings");

    let (online, issues) = resolve(&root, false);
    assert!(issues.is_empty(), "online: {issues:?}");
    assert_eq!(online.len(), 1);
    assert_eq!(online[0].version.as_deref(), Some("1.0.0"));
    let lock = root.join("trust-lsp.lock");
    assert!(lock.is_file(), "an online resolution writes the lock");
    fs::remove_file(&lock).expect("remove the lock");

    let (offline, issues) = resolve(&root, true);
    assert!(issues.is_empty(), "offline: {issues:?}");
    assert_eq!(offline.len(), 1);
    assert_eq!(offline[0].name, "Lib");
    assert_eq!(offline[0].path, online[0].path, "the same checkout");
    assert_eq!(offline[0].version.as_deref(), Some("1.0.0"));
    assert!(!lock.exists(), "an offline resolution writes no lock");
    assert_eq!(git(&offline[0].path, &["rev-parse", "HEAD"]), first);

    fs::remove_dir_all(root).ok();
}

/// Specification 14: offline resolution performs no "checkout that changes the cached
/// worktree" and reports `L007` when the cache's checkout is at another commit. The entry pins
/// the first commit; the online resolution checks it out; the checkout is then moved to the
/// second commit. Offline resolution refuses with `L007`, naming both commits, and the checkout
/// stays at the second. Catches an offline resolution that checks the first commit out again
/// (as before G627), or that takes the second commit's sources.
#[test]
fn offline_resolution_refuses_a_checkout_at_another_commit_and_leaves_it() {
    let root = temp_dir("trust-runtime-deps-moved");
    let (first, second) = package_repository(&root.join("repos/lib"));
    fs::write(
        root.join("trust-lsp.toml"),
        format!(
            "[dependencies]\nLib = {{ git = '{}', rev = \"{first}\" }}\n",
            git_source(&root.join("repos/lib"))
        ),
    )
    .expect("write the settings");
    let (online, issues) = resolve(&root, false);
    assert!(issues.is_empty(), "online: {issues:?}");
    let checkout = online[0].path.clone();
    git(&checkout, &["checkout", "-q", "--detach", &second]);

    let (offline, issues) = resolve(&root, true);
    assert!(offline.is_empty(), "nothing resolves: {offline:?}");
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].code, "L007");
    assert_eq!(issues[0].dependency, "Lib");
    assert!(
        issues[0]
            .message
            .contains(&format!("is checked out at {second}"))
            && issues[0].message.contains(&format!("not at {first}")),
        "{}",
        issues[0].message
    );
    assert_eq!(git(&checkout, &["rev-parse", "HEAD"]), second);

    fs::remove_dir_all(root).ok();
}

/// Specification 14: "Publication is atomic: create parent directories, write and flush a sibling
/// temporary file, then replace the destination", so that a failed write "preserves the previous
/// lock byte-for-byte". A reader that holds the previous lock open still reads its bytes after a
/// new lock is published, which only a replacement leaves so, and no temporary file stays beside
/// the lock. Catches a lock written in place (`std::fs::write`, before checklist G709), which
/// truncates the file first, so that a failed or interrupted write leaves a broken lock; the held
/// reader then reads the new text.
#[cfg(unix)]
#[test]
fn a_new_lock_replaces_the_previous_one_whole() {
    use std::io::Read;

    let root = temp_dir("trust-runtime-deps-lock-replace");
    let lock = root.join("trust-lsp.lock");
    let entry = |path: &str| DependencyLockEntry::Path {
        path: path.to_owned(),
    };
    write_dependency_lock(&lock, BTreeMap::from([("A".to_owned(), entry("/a"))]))
        .expect("write the first lock");
    let previous = fs::read(&lock).expect("read the first lock");
    let mut held = fs::File::open(&lock).expect("hold the first lock open");

    write_dependency_lock(&lock, BTreeMap::from([("B".to_owned(), entry("/b"))]))
        .expect("write the second lock");
    let mut held_bytes = Vec::new();
    held.read_to_end(&mut held_bytes)
        .expect("read the held lock");
    assert_eq!(
        held_bytes, previous,
        "the previous lock's bytes stay as they were"
    );
    let published = load_dependency_lock(&lock).expect("read the new lock");
    assert_eq!(
        published.dependencies.keys().collect::<Vec<_>>(),
        vec!["B"],
        "the new lock is the whole second one"
    );
    let names: Vec<_> = fs::read_dir(&root)
        .expect("list the folder")
        .map(|entry| entry.expect("a folder entry").file_name())
        .collect();
    assert_eq!(names, vec![std::ffi::OsString::from("trust-lsp.lock")]);

    fs::remove_dir_all(root).ok();
}

/// Specification 14: offline mode "requires the named cache plus a matching full commit from the
/// lock or explicit revision and reports `L007` when the source or revision is unavailable". An
/// entry with no `rev`, `tag` or `branch` resolves online to the repository's default branch, its
/// second commit (version 2.0.0), and the lock records it. Offline, it resolves to that commit
/// while the lock records it, and leaves the lock byte for byte; without the lock it is `L007`
/// naming the dependency, and nothing is written. Catches an offline resolution that takes the
/// default branch as the cache last fetched it (before checklist G708).
#[test]
fn offline_resolution_of_an_unpinned_dependency_takes_only_its_locked_commit() {
    let root = temp_dir("trust-runtime-deps-unpinned");
    let (_first, second) = package_repository(&root.join("repos/lib"));
    fs::write(
        root.join("trust-lsp.toml"),
        format!(
            "[dependencies]\nLib = {{ git = '{}' }}\n",
            git_source(&root.join("repos/lib"))
        ),
    )
    .expect("write the settings");

    let (online, issues) = resolve(&root, false);
    assert!(issues.is_empty(), "online: {issues:?}");
    assert_eq!(online[0].version.as_deref(), Some("2.0.0"));
    let lock = root.join("trust-lsp.lock");
    let locked = fs::read(&lock).expect("an online resolution writes the lock");

    let (offline, issues) = resolve(&root, true);
    assert!(issues.is_empty(), "offline with the lock: {issues:?}");
    assert_eq!(offline[0].version.as_deref(), Some("2.0.0"));
    assert_eq!(git(&offline[0].path, &["rev-parse", "HEAD"]), second);
    assert_eq!(fs::read(&lock).expect("read the lock"), locked);

    fs::remove_file(&lock).expect("remove the lock");
    let (offline, issues) = resolve(&root, true);
    assert!(offline.is_empty(), "nothing resolves: {offline:?}");
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(
        (issues[0].code, issues[0].dependency.as_str()),
        ("L007", "Lib")
    );
    assert!(
        issues[0]
            .message
            .contains("names no `rev`, `tag` or `branch`, and the lock file records no commit"),
        "{}",
        issues[0].message
    );
    assert!(!lock.exists(), "an offline resolution writes no lock");

    fs::remove_dir_all(root).ok();
}

/// Specification 14: "Cache directory names are stable across processes", and so across releases,
/// since the build (G627) takes a `git` dependency from the cache folder that the language server
/// named. The name's hash is the 64-bit FNV-1a hash, whose published test vectors are
/// `cbf29ce484222325` for "", `af63dc4c8601ec8c` for "a" and `85944171f73967e8` for "foobar"
/// (the FNV reference, http://www.isthe.com/chongo/tech/comp/fnv/). Catches a hash that a Rust
/// release may change, as std's `DefaultHasher` (before checklist G710).
#[test]
fn the_cache_folder_hash_is_64_bit_fnv_1a() {
    assert_eq!(stable_hash_hex(""), "cbf29ce484222325");
    assert_eq!(stable_hash_hex("a"), "af63dc4c8601ec8c");
    assert_eq!(stable_hash_hex("foobar"), "85944171f73967e8");
}
