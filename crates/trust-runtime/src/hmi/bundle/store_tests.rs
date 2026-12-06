//! Specification 39, §16.2.3–5: atomic activation, the previous bundle kept, and rollback.

use std::sync::Arc;

use super::store::{BundleStore, Versions};
use super::HmiBundle;

fn bundle(title: &str) -> HmiBundle {
    HmiBundle {
        files: [
            ("hmi/screen.toml".to_string(), b"format = 1\n".to_vec()),
            (
                "hmi/pages/overview.toml".to_string(),
                format!("title = \"{title}\"\n").into_bytes(),
            ),
        ]
        .into_iter()
        .collect(),
    }
}

fn project(name: &str, first: &HmiBundle) -> std::path::PathBuf {
    let root = trust_test_support::unique_temp_path(&format!("trust-hmi-store-{name}"));
    std::fs::create_dir_all(&root).expect("a folder");
    first.write(&root).expect("the first bundle");
    root
}

#[test]
fn activating_a_bundle_makes_it_the_hmi_folder_and_keeps_the_previous() {
    let (one, two) = (bundle("One"), bundle("Two"));
    let root = project("activate", &one);
    let store = BundleStore::new(root.clone());
    assert_eq!(
        store.versions(),
        Versions {
            active: Some(one.version()),
            previous: None
        }
    );
    let versions = store.activate(&two).expect("activated");
    assert_eq!(
        versions,
        Versions {
            active: Some(two.version()),
            previous: Some(one.version())
        }
    );
    assert_eq!(store.read(HmiBundle::read).expect("readable"), two);
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn activating_the_active_version_again_keeps_the_previous_bundle() {
    let (one, two) = (bundle("One"), bundle("Two"));
    let root = project("again", &one);
    let store = BundleStore::new(root.clone());
    store.activate(&two).expect("activated");
    let versions = store.activate(&two).expect("activated again");
    assert_eq!(
        versions,
        Versions {
            active: Some(two.version()),
            previous: Some(one.version())
        }
    );
    store.rollback().expect("rolled back");
    assert_eq!(store.read(HmiBundle::read).expect("readable"), one);
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn a_rollback_restores_the_previous_bundle() {
    let (one, two) = (bundle("One"), bundle("Two"));
    let root = project("rollback", &one);
    let store = BundleStore::new(root.clone());
    store.activate(&two).expect("activated");
    let versions = store.rollback().expect("rolled back");
    assert_eq!(
        versions,
        Versions {
            active: Some(one.version()),
            previous: Some(two.version())
        }
    );
    assert_eq!(store.read(HmiBundle::read).expect("readable"), one);
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn without_a_previous_bundle_a_rollback_changes_nothing() {
    let one = bundle("One");
    let root = project("no-previous", &one);
    let store = BundleStore::new(root.clone());
    let refused = store.rollback().expect_err("nothing to roll back to");
    assert!(refused.contains("previous"), "{refused}");
    assert_eq!(store.read(HmiBundle::read).expect("readable"), one);
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn a_read_never_sees_a_bundle_half_switched() {
    let (one, two) = (bundle("One"), bundle("Two"));
    let root = project("concurrent", &one);
    let store = Arc::new(BundleStore::new(root.clone()));
    let readers: Vec<_> = (0..4)
        .map(|_| {
            let store = store.clone();
            let (one, two) = (one.clone(), two.clone());
            std::thread::spawn(move || {
                for _ in 0..200 {
                    let read = store.read(HmiBundle::read).expect("readable");
                    assert!(
                        read == one || read == two,
                        "a half-switched read: {:?}",
                        read.files.keys().collect::<Vec<_>>()
                    );
                }
            })
        })
        .collect();
    for round in 0..40 {
        store
            .activate(if round % 2 == 0 { &two } else { &one })
            .expect("activated");
    }
    for reader in readers {
        reader.join().expect("a reader");
    }
    std::fs::remove_dir_all(root).ok();
}

/// Specification 39 §16.4 items 3 and 6: a rollback of the project selects another deployment,
/// whose folder holds its own bundles. A read that comes while the folder switches waits for the
/// switch, then reads the deployment it selected. Catches a switch that reads do not wait for, so
/// that a read could take one deployment's files beside another's.
#[cfg(unix)]
#[test]
fn a_read_waits_while_the_project_folder_switches() {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    let (one, two) = (bundle("One"), bundle("Two"));
    let deployments = trust_test_support::unique_temp_path("trust-hmi-store-switch");
    for (name, bundle) in [("first", &one), ("second", &two)] {
        let folder = deployments.join(name);
        std::fs::create_dir_all(&folder).expect("a deployment");
        bundle.write(&folder).expect("its bundle");
    }
    let current = deployments.join("current");
    std::os::unix::fs::symlink(deployments.join("second"), &current).expect("current");
    let store = Arc::new(BundleStore::new(current.clone()));
    let (entered, switching) = channel();
    let (release, released) = channel::<()>();
    let switcher = {
        let store = store.clone();
        let first = deployments.join("first");
        std::thread::spawn(move || {
            store.switch_folder(|| {
                entered.send(()).expect("the switch has begun");
                released.recv().expect("released");
                // One rename replaces the link, as the program store's rollback replaces it.
                let next = current.with_file_name("current.next");
                std::os::unix::fs::symlink(&first, &next).expect("the new link");
                std::fs::rename(&next, &current).expect("the link replaced");
            });
        })
    };
    switching.recv().expect("the switch has begun");
    let (sent, read) = channel();
    let reader = {
        let store = store.clone();
        std::thread::spawn(move || sent.send(store.read(HmiBundle::read)).expect("sent"))
    };
    assert!(
        read.recv_timeout(Duration::from_millis(200)).is_err(),
        "a read while the folder switches waits for the switch"
    );
    release.send(()).expect("release");
    let after = read
        .recv_timeout(Duration::from_secs(10))
        .expect("the read ends once the folder has switched")
        .expect("readable");
    assert_eq!(
        after, one,
        "the read takes the deployment that the switch selected"
    );
    switcher.join().expect("the switch");
    reader.join().expect("the read");
    std::fs::remove_dir_all(deployments).ok();
}
