//! The publication of WebAssembly generations (specification 44 §4.1.1): a generation is staged
//! beside its final folder, verified whole and renamed; `build.json` is written last; a failed
//! build leaves the previous generation selected, and a WebAssembly build leaves native images
//! where they are.

use super::*;

/// A folder of its own for a test.
fn temp_dir(prefix: &str) -> PathBuf {
    let dir = trust_test_support::unique_temp_path(prefix);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// The module, description and source map of a portable generation, with literal bytes.
fn portable_files() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("program.wasm", b"\0asm\x01\0\0\0".to_vec()),
        (
            "program.trust.json",
            b"{\"module\":{\"sha256\":\"00\"}}\n".to_vec(),
        ),
        ("program.map.json", b"{}\n".to_vec()),
    ]
}

/// `files` as the borrowed pairs a publication takes.
fn views<'a>(files: &'a [(&'static str, Vec<u8>)]) -> Vec<(&'static str, &'a [u8])> {
    files
        .iter()
        .map(|(name, bytes)| (*name, bytes.as_slice()))
        .collect()
}

/// The names in `folder`, sorted.
fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .expect("read folder")
        .map(|entry| {
            entry
                .expect("read entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

/// Specification 44 §4.1.1: a generation is staged beside its final folder and published whole,
/// the same artifacts always name the same generation, and a failed staging leaves neither a
/// partial generation nor a staging folder behind. Catches a publication that writes the final
/// folder file by file, that names a generation from the clock, and one that leaves a partial
/// `.staging-*` folder after a write fails.
#[test]
fn publication_is_atomic_and_reproducible() {
    let root = temp_dir("trust-runtime-wasm-publication");
    let adapter_root = root.join("build/wasm/portable");
    let files = portable_files();
    let entries = views(&files);
    let generation = generation_identity("portable", false, &entries);
    assert_eq!(generation.len(), 64, "a SHA-256 generation");
    assert_eq!(
        generation,
        generation_identity("portable", false, &entries),
        "the same artifacts name the same generation"
    );
    assert_ne!(
        generation,
        generation_identity("oip", false, &entries),
        "the adapter is part of the identity"
    );
    assert_ne!(
        generation,
        generation_identity("portable", true, &entries),
        "the emit-source state is part of the identity"
    );

    publish_generation(&adapter_root, &generation, &entries).expect("publish the generation");
    let published = adapter_root.join(&generation);
    for (name, bytes) in &files {
        assert_eq!(
            fs::read(published.join(name)).expect("read published artifact"),
            *bytes,
            "{name}"
        );
    }
    assert_eq!(names(&adapter_root), vec![generation.clone()]);

    publish_generation(&adapter_root, &generation, &entries)
        .expect("publishing the same generation again is idempotent");
    assert_eq!(names(&adapter_root), vec![generation.clone()]);

    let broken = vec![
        ("program.wasm", b"\0asm".to_vec()),
        ("missing/dir/file", b"unreachable".to_vec()),
    ];
    publish_generation(&adapter_root, "broken-generation", &views(&broken))
        .expect_err("a write below a missing folder fails");
    assert_eq!(
        names(&adapter_root),
        vec![generation],
        "a failed staging leaves no staging folder"
    );

    fs::remove_dir_all(root).ok();
}

/// Specification 44 §4.1.1: "A failure leaves the previously published generation selected." A
/// corrupted generation that would have a new name is refused and never overwritten, so the
/// adapter's `build.json` and the generation it names stay usable. Catches a publication that
/// replaces a folder in place and a failed build that rewrites `build.json`.
#[test]
fn failed_generation_leaves_last_build_usable() {
    let root = temp_dir("trust-runtime-wasm-last-build");
    let adapter_root = root.join("build/wasm/portable");
    let files = portable_files();
    let entries = views(&files);
    let generation = generation_identity("portable", false, &entries);
    publish_generation(&adapter_root, &generation, &entries).expect("publish the first generation");

    let build_json = adapter_root.join("build.json");
    let report = serde_json::json!({
        "version": 1,
        "command": "build",
        "status": "ok",
        "adapter": "portable",
        "generation": generation.clone(),
    });
    let report_bytes = serde_json::to_vec_pretty(&report).expect("serialize the report");
    fs::write(&build_json, &report_bytes).expect("write the current build.json");

    let corrupted = "f".repeat(64);
    let corrupted_dir = adapter_root.join(&corrupted);
    fs::create_dir_all(&corrupted_dir).expect("create the corrupted generation");
    fs::write(corrupted_dir.join("program.wasm"), b"corrupt").expect("write corrupted bytes");

    let error = publish_generation(&adapter_root, &corrupted, &entries)
        .expect_err("a corrupted generation is refused");
    assert!(
        error.to_string().contains("refusing to overwrite"),
        "{error}"
    );
    assert_eq!(
        fs::read(corrupted_dir.join("program.wasm")).expect("read the corrupted generation"),
        b"corrupt",
        "the corrupted generation is not overwritten"
    );
    assert_eq!(
        fs::read(&build_json).expect("read build.json"),
        report_bytes,
        "the failed build does not replace the current build.json"
    );
    for (name, bytes) in &files {
        assert_eq!(
            fs::read(adapter_root.join(&generation).join(name)).expect("read the published file"),
            *bytes,
            "{name}"
        );
    }
    let mut expected = vec!["build.json".to_string(), corrupted, generation];
    expected.sort();
    assert_eq!(names(&adapter_root), expected);

    fs::remove_dir_all(root).ok();
}

/// Specification 44 §4.1.1: "No WebAssembly build writes or signs a native image or installation
/// record." A WebAssembly generation is published below `build/wasm/<adapter>` only, so
/// `program.tpi`, `deployment-record.bin` and an install container keep their bytes. Catches a
/// WebAssembly build that reuses the native build folder or its file names.
#[test]
fn wasm_never_overwrites_a_native_image() {
    let root = temp_dir("trust-runtime-wasm-native-image");
    let native_image = root.join("program.tpi");
    let record = root.join("deployment-record.bin");
    let install = root.join("build/install.x86_64.bin");
    fs::create_dir_all(install.parent().expect("an install parent")).expect("create build");
    fs::write(&native_image, b"native image bytes").expect("write the native image");
    fs::write(&record, b"deployment record bytes").expect("write the deployment record");
    fs::write(&install, b"install container bytes").expect("write the install container");

    let files = portable_files();
    let entries = views(&files);
    let generation = generation_identity("portable", false, &entries);
    publish_generation(&root.join("build/wasm/portable"), &generation, &entries)
        .expect("publish the WebAssembly generation");

    assert_eq!(
        fs::read(&native_image).expect("read the native image"),
        b"native image bytes"
    );
    assert_eq!(
        fs::read(&record).expect("read the deployment record"),
        b"deployment record bytes"
    );
    assert_eq!(
        fs::read(&install).expect("read the install container"),
        b"install container bytes"
    );

    fs::remove_dir_all(root).ok();
}
