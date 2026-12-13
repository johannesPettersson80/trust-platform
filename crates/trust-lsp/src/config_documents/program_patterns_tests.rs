//! Specification 25 §12.6: the lists of `runtime.toml` that hold patterns over the names of the
//! program's variables, and only those.

use trust_runtime::historian::RecordingMode;

use super::super::key_path::read;
use super::{runtime_toml, PatternList, ProgramPatterns};

/// The patterns of `text`, each as its text and list; each one's bytes must hold its text.
fn patterns(text: &str) -> (Vec<(String, PatternList)>, ProgramPatterns) {
    let read = runtime_toml(&read(text, 0).1);
    let listed = read
        .patterns
        .iter()
        .map(|pattern| {
            assert_eq!(&text[pattern.bytes.clone()], pattern.text, "{pattern:?}");
            (pattern.text.clone(), pattern.list)
        })
        .collect();
    (listed, read)
}

/// `[runtime.opcua] expose` and `[runtime.ads_server] expose` and `writable` hold patterns, each
/// text of its list; the ADS server's `symbol_namespace` is read without the spaces around it, as
/// the runtime reads it, and its `expose` lists the texts that `writable` is read against. Catches
/// a pattern of one list taken as another's, a text of another setting read as a pattern, such as
/// the mesh's `publish`, and a text with an escape, whose bytes are not its text.
#[test]
fn runtime_toml_holds_the_patterns_of_the_servers_lists() {
    let text = "[runtime.opcua]\nexpose = [\"Main.*\", \"Pressure\"]\n\n\
                [runtime.ads_server]\nsymbol_namespace = \" Plant \"\n\
                expose = [\"global.*\", \"Le\\u0076el\"]\nwritable = ['global.Setpoint']\n\n\
                [runtime.mesh]\npublish = [\"Main.Speed\"]\n";
    let (listed, read) = patterns(text);
    assert_eq!(
        listed,
        vec![
            ("Main.*".to_owned(), PatternList::OpcUaExpose),
            ("Pressure".to_owned(), PatternList::OpcUaExpose),
            ("global.*".to_owned(), PatternList::AdsExpose),
            ("global.Setpoint".to_owned(), PatternList::AdsWritable),
        ]
    );
    assert_eq!(read.symbol_namespace, "Plant");
    assert_eq!(read.ads_expose(), vec!["global.*"]);
}

/// A file without the servers' lists holds no pattern, the ADS server publishes under no
/// namespace, and the historian records in `all` mode, the runtime's default (specification 11).
/// Catches a namespace or a mode that the file does not set.
#[test]
fn a_runtime_toml_without_the_servers_lists_holds_no_pattern() {
    let (listed, read) = patterns("[resource]\nname = \"Cell\"\n");
    assert_eq!(listed, Vec::new());
    assert_eq!(read.symbol_namespace, "");
    assert_eq!(read.historian_mode, Some(RecordingMode::All));
}

/// `[runtime.observability] include` holds the historian's patterns, and its `mode` is read as the
/// runtime reads it, whatever its letter case and the spaces around it; a text that names no mode
/// names none. Catches an `include` entry read as another list's, an alert's `variable` read as a
/// pattern, and the historian's `mode` read otherwise than the runtime reads it.
#[test]
fn runtime_toml_holds_the_historians_include_and_its_mode() {
    let text = "[runtime.observability]\nmode = \" AllowList \"\n\
                include = [\"Main.*\", \"Main.Levels[1]\"]\n\n\
                [[runtime.observability.alerts]]\nname = \"High\"\nvariable = \"Main.Level\"\n";
    let (listed, read) = patterns(text);
    assert_eq!(
        listed,
        vec![
            ("Main.*".to_owned(), PatternList::HistorianInclude),
            ("Main.Levels[1]".to_owned(), PatternList::HistorianInclude),
        ]
    );
    assert_eq!(read.historian_mode, Some(RecordingMode::Allowlist));
    let (_, read) = patterns("[runtime.observability]\nmode = \"every\"\n");
    assert_eq!(read.historian_mode, None);
}
