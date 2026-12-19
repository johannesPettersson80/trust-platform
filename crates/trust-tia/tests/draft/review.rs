//! Specification 53 §8. All messages are synthetic engineering fixtures.

use serde_json::json;
use std::{fs, path::PathBuf};
use trust_tia::review::{Reply, Review, Stage};

use super::input;

#[test]
fn a_document_path_identifies_the_block_without_inventing_a_source_location() {
    let (app, settings) = input();
    let review = Review::new(&app, &settings).unwrap();
    let reply: Reply = serde_json::from_value(json!({
        "review_sha256": review.identity(),
        "messages": [{
            "diagnostic": {
                "stage": "import", "severity": "warning", "text": "Inspect instance",
                "path": "scl/DB_P1.db"
            },
            "children": [{
                "diagnostic": {
                    "stage": "compile", "severity": "error", "text": "Check port",
                    "path": "scl/FB_Main.scl",
                    "position": {"unit": "utf16", "line": 6, "column": 4}
                }
            }]
        }]
    }))
    .unwrap();
    let mapped = review.map(&reply).unwrap();
    assert_eq!(mapped[0].diagnostic.object.as_deref(), Some("DB_P1"));
    assert!(mapped[0].origin.is_none());
    assert!(mapped[0].diagnostic.position.is_none());
    let child = &mapped[0].children[0];
    assert_eq!(child.diagnostic.object.as_deref(), Some("FB_Main"));
    assert_eq!(child.origin.unwrap().source.start, 323);
    assert!(reply.messages[0].diagnostic.object.is_none());
}

#[test]
fn nested_error_keeps_parent_and_origin() {
    let (app, settings) = input();
    let review = Review::new(&app, &settings).unwrap();
    let fb = &review.draft().documents[0];
    let reply: Reply = serde_json::from_value(json!({
        "review_sha256": review.identity(),
        "messages": [{
            "diagnostic": {
                "stage": "import", "severity": "warning", "text": "Check the block",
                "object": "FB_EdgeCounter", "path": fb.path
            },
            "children": [{
                "diagnostic": {
                    "stage": "source_generation", "severity": "error", "text": "Check increment",
                    "object": "FB_EdgeCounter", "path": fb.path,
                    "position": {"unit": "byte", "offset": fb.text.find("DINT#1").unwrap()}
                }
            }, {
                "diagnostic": {
                    "stage": "compile", "severity": "info", "text": "No position"
                }
            }]
        }]
    }))
    .unwrap();
    let result = review.map(&reply).unwrap();
    assert_eq!(result[0].diagnostic.severity, "warning");
    assert_eq!(
        result[0].diagnostic.object.as_deref(),
        Some("FB_EdgeCounter")
    );
    assert!(result[0].origin.is_none());
    let child = &result[0].children[0];
    assert!(matches!(child.diagnostic.stage, Stage::SourceGeneration));
    let source =
        include_str!("../../../../examples/siemens_scl_v1/src/Main.st").replace("\r\n", "\n");
    assert_eq!(
        child.origin.unwrap().source.start as usize,
        source.find("+ 1;").unwrap() + 2
    );
    assert_eq!(child.diagnostic.text, "Check increment");
    assert!(result[0].children[1].origin.is_none());
    assert!(result[0].children[1].diagnostic.object.is_none());
}

#[test]
fn stale_mapping_or_conflicting_object_invalidates_the_reply() {
    let (mut app, settings) = input();
    let original = Review::new(&app, &settings).unwrap();
    let mut reply: Reply = serde_json::from_value(json!({
        "review_sha256": original.identity(),
        "messages": [{"diagnostic": {
            "stage": "compile", "severity":"error", "text":"Field",
            "object":"FB_EdgeCounter", "path":"scl/FB_Main.scl",
            "position":{"unit":"utf16","line":6,"column":4}
        }}]
    }))
    .unwrap();
    assert_eq!(
        original.map(&reply).unwrap_err().reason,
        "document_mismatch"
    );
    reply.messages[0].diagnostic.object = Some("FB_Main".into());
    let mapped = original.map(&reply).unwrap();
    assert_eq!(mapped[0].origin.unwrap().source.start, 323);
    // Same generated call, different physical bit. A source text hash alone
    // would incorrectly allow the old reply on this edited preview.
    app.bindings[0].address = "%IX0.6".into();
    app.bindings[0].bit = Some(6);
    let revised = Review::new(&app, &settings).unwrap();
    assert_eq!(revised.map(&reply).unwrap_err().reason, "stale_review");
}

fn workspace(case: &str) -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("trust-review-{case}-{}", std::process::id()));
    fs::create_dir(&base).unwrap();
    let project = base.join("project");
    fs::create_dir(&project).unwrap();
    (base, project)
}

#[test]
fn failed_publication_preserves_previous_bundle() {
    let (app, settings) = input();
    let review = Review::new(&app, &settings).unwrap();
    let (base, project) = workspace("race");
    assert!(review.publish(&project, &project).is_err());
    let results = std::thread::scope(|s| {
        let attempt = || review.publish(&project, &base);
        let first = s.spawn(attempt);
        let second = attempt();
        [first.join().unwrap(), second]
    });
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    let bytes = fs::read(base.join("review.json")).unwrap();
    let independent = Review::new(&app, &settings).unwrap();
    assert_eq!(bytes, serde_json::to_vec_pretty(&independent).unwrap());
    fs::write(base.join("review.json"), "user work").unwrap();
    assert!(review.publish(&project, &base).is_err());
    assert_eq!(fs::read(base.join("review.json")).unwrap(), b"user work");
    assert_eq!(fs::read_dir(&base).unwrap().count(), 2);
    fs::remove_dir_all(&base).unwrap();
}

#[cfg(unix)]
#[test]
fn aliases_into_sources_and_output_symlinks_are_refused() {
    use std::os::unix::fs::symlink;
    let (app, settings) = input();
    let review = Review::new(&app, &settings).unwrap();
    let (base, project) = workspace("alias");
    symlink(&project, base.join("alias")).unwrap();
    assert!(review.publish(&project, &base.join("alias")).is_err());
    symlink(project.join("source.st"), base.join("review.json")).unwrap();
    assert!(review.publish(&project, &base).is_err());
    assert!(base.join("review.json").is_symlink());
    assert_eq!(fs::read_dir(&project).unwrap().count(), 0);
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn a_concurrent_draft_cannot_replace_the_first_directory() {
    let (app, settings) = input();
    let review = Review::new(&app, &settings).unwrap();
    let (base, project) = workspace("draft");
    let out = base.join("out");
    let results = std::thread::scope(|s| {
        let attempt = || review.export_draft(&project, &out);
        let first = s.spawn(attempt);
        let second = attempt();
        [first.join().unwrap(), second]
    });
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    let read = |file: &str| fs::read(out.join(file)).unwrap();
    assert_eq!(
        read("review.json"),
        serde_json::to_vec_pretty(&review).unwrap()
    );
    assert_eq!(
        read("tags.json"),
        serde_json::to_vec_pretty(&review.draft().tags).unwrap()
    );
    for doc in &review.draft().documents {
        assert_eq!(read(&doc.path), doc.text.as_bytes());
    }
    assert!(review.export_draft(&project, &project.join("out")).is_err());
    assert!(!project.join("out").exists());
    #[cfg(unix)]
    {
        let alias = base.join("alias");
        std::os::unix::fs::symlink(&project, &alias).unwrap();
        assert!(review.export_draft(&project, &alias.join("draft")).is_err());
        assert!(!project.join("draft").exists());
    }
    fs::remove_dir_all(&base).unwrap();
}
