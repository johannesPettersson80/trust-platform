//! Specification 53 §10. Use fresh projections and re-read the actual files.
use super::{fs, snapshot, Command, Demo, Path, Value};

fn siemens(command: &str) -> Command {
    let mut cli = Command::new(std::env::var_os("CARGO_BIN_EXE_trust-runtime").unwrap());
    cli.args(["siemens", command, "--json"]);
    cli
}

fn export(demo: &Demo, out: &Path) -> Command {
    let mut cli = siemens("export");
    cli.arg("--project").arg(&demo.0).arg("--out").arg(out);
    cli
}

#[test]
fn exported_sources_recheck_together_and_remain_unqualified() {
    let project = Demo::new();
    project.install_runtime_settings();
    let workspace = Demo::new();
    let before = snapshot(&project.0);
    let mut first = None;
    for name in ["draft", "repeat"] {
        let dir = workspace.0.join(name);
        let result = export(&project, &dir).arg("--draft").output().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let report: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(report["status"], "unqualified");
        assert_eq!(report["documents"], 4);
        assert_eq!(report["tags"], 2);
        let bytes = fs::read(dir.join("review.json")).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap()["review_sha256"],
            report["review_sha256"]
        );
        assert_eq!(first.get_or_insert(bytes.clone()), &bytes);
        let files =
            ["scl/DB_P1.db", "scl/FB_Main.scl", "scl/FB_EdgeCounter.scl"].map(|p| dir.join(p));
        let result = siemens("check").args(&files).output().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stdout)
        );
        let checked: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(checked["ok"], true);
        assert_eq!(checked["qualified"], false);
        let original = fs::read_to_string(&files[2]).unwrap();
        assert!(original.starts_with("\u{feff}//"));
        assert!(original.contains("#Count := (#Count + DINT#1);\r\n"));
        let changed = original.replace("#Count +", "#Missing +");
        fs::write(&files[2], &changed).unwrap();
        let result = siemens("check").args(&files).output().unwrap();
        assert!(!result.status.success());
        let checked: Value = serde_json::from_slice(&result.stdout).unwrap();
        let start = changed.find("#Missing").unwrap();
        let line = changed[..start].lines().count();
        assert!(
            checked["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["file"] == files[2].to_str().unwrap()
                    && d["line"] == line
                    && d["start"] == start
                    && d["end"] == start + 8),
            "{checked}"
        );
        assert!(!export(&project, &dir)
            .arg("--draft")
            .output()
            .unwrap()
            .status
            .success());
        assert_eq!(fs::read_to_string(&files[2]).unwrap(), changed);
    }
    assert_eq!(snapshot(&project.0), before);
}

#[test]
fn no_draft_without_deployment_opt_in_and_supported_configuration() {
    let project = Demo::new();
    let workspace = Demo::new();
    let dir = workspace.0.join("new");
    let refused = |command: &mut Command| {
        assert!(!command.output().unwrap().status.success());
        assert!(!dir.exists());
    };
    refused(export(&project, &dir).arg("--draft"));
    project.install_runtime_settings();
    refused(&mut export(&project, &dir));
    let path = project.0.join("src/Configuration.st");
    let configuration = fs::read_to_string(&path)
        .unwrap()
        .replace("PROGRAM P1", "PROGRAM RETAIN P1");
    fs::write(path, configuration).unwrap();
    refused(export(&project, &dir).arg("--draft"));
}
