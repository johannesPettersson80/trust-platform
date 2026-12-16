//! Specification 25 §12.6: the lists of `runtime.toml` that hold patterns over the names of the
//! program's variables, and only those.

use trust_runtime::historian::RecordingMode;

use super::super::key_path::read;
use super::{runtime_toml, PatternList, ProgramPatterns};

/// The patterns of `text`, each as its text, its list and whether the editor places it; the bytes
/// of each one placed must hold its text.
fn patterns(text: &str) -> (Vec<(String, PatternList, bool)>, ProgramPatterns) {
    let read = runtime_toml(&read(text, 0).1);
    let listed = read
        .patterns
        .iter()
        .map(|pattern| {
            if let Some(bytes) = &pattern.bytes {
                assert_eq!(&text[bytes.clone()], pattern.text, "{pattern:?}");
            }
            (pattern.text.clone(), pattern.list, pattern.bytes.is_some())
        })
        .collect();
    (listed, read)
}

/// `[runtime.opcua] expose` and `[runtime.ads_server] expose` and `writable` hold patterns, each
/// text of its list as the runtime decodes it, but the editor places only a text written plain: not
/// `"""Main.Mode"""`, a multi-line string, nor `"Le\u0076el"`, written with an escape, which is
/// `Level`. The ADS server's `symbol_namespace` is read without the spaces around it, as the runtime
/// reads it, and its `expose` lists each text that `writable` is read against, `Level` among them.
/// Catches a pattern of one list taken as another's, a text of another setting read as a pattern,
/// such as the mesh's `publish`, a text with an escape placed at bytes that are not its text, and
/// one left out of `expose`, which left `writable` matching nothing that the runtime publishes.
#[test]
fn runtime_toml_holds_the_patterns_of_the_servers_lists() {
    let text = "[runtime.opcua]\nexpose = [\"Main.*\", \"Pressure\", \"\"\"Main.Mode\"\"\"]\n\n\
                [runtime.ads_server]\nsymbol_namespace = \" Plant \"\n\
                expose = [\"global.*\", \"Le\\u0076el\"]\nwritable = ['global.Setpoint']\n\n\
                [runtime.mesh]\npublish = [\"Main.Speed\"]\n";
    let (listed, read) = patterns(text);
    assert_eq!(
        listed,
        vec![
            ("Main.*".to_owned(), PatternList::OpcUaExpose, true),
            ("Pressure".to_owned(), PatternList::OpcUaExpose, true),
            ("Main.Mode".to_owned(), PatternList::OpcUaExpose, false),
            ("global.*".to_owned(), PatternList::AdsExpose, true),
            ("Level".to_owned(), PatternList::AdsExpose, false),
            ("global.Setpoint".to_owned(), PatternList::AdsWritable, true),
        ]
    );
    assert_eq!(read.symbol_namespace, "Plant");
    assert_eq!(read.ads_expose(), vec!["global.*", "Level"]);
}

/// A file without the servers' lists holds no pattern, the ADS server publishes under no
/// namespace, and the historian records in `all` mode, the runtime's default (specification 11).
/// Catches a namespace or a mode that the file does not set.
#[test]
fn a_runtime_toml_without_the_servers_lists_holds_no_pattern() {
    let (listed, read) = patterns("[resource]\nname = \"Cell\"\n");
    assert_eq!(listed, Vec::new());
    assert_eq!(read.symbol_namespace, "");
    assert_eq!(read.ads_max_string_bytes, Some(4096));
    assert_eq!(read.historian_mode, Some(RecordingMode::All));
}

/// The ADS server's `max_string_bytes` is read as the runtime reads it (specification 11, "ADS
/// server runtime publication and lifecycle"): 8,192 where the file sets 8192, and 4,096, its
/// default, where the file does not set it; none where the runtime refuses the file, as for 0, -1
/// or the text `"8192"`. Catches the default read whatever the file sets, by which the editor
/// listed a `STRING[5000]` that a limit of 8,192 publishes as matching nothing.
#[test]
fn runtime_toml_holds_the_ads_servers_string_limit_as_the_runtime_reads_it() {
    let limit = |text: &str| patterns(text).1.ads_max_string_bytes;
    assert_eq!(
        limit("[runtime.ads_server]\nmax_string_bytes = 8192\n"),
        Some(8192)
    );
    assert_eq!(
        limit("[runtime.ads_server]\nexpose = [\"global.*\"]\n"),
        Some(4096)
    );
    assert_eq!(limit("[runtime.ads_server]\nmax_string_bytes = 0\n"), None);
    assert_eq!(limit("[runtime.ads_server]\nmax_string_bytes = -1\n"), None);
    assert_eq!(
        limit("[runtime.ads_server]\nmax_string_bytes = \"8192\"\n"),
        None
    );
}

/// `[runtime.observability] include` holds the historian's patterns, each as the runtime decodes
/// it, `"Main.\u0053peed"` as `Main.Speed`, which the editor does not place; its `mode` is read as
/// the runtime reads it, whatever its letter case and the spaces around it; a text that names no
/// mode names none. Catches an `include` entry read as another list's, one written with an escape
/// left out, an alert's `variable` read as a pattern, and the historian's `mode` read otherwise
/// than the runtime reads it.
#[test]
fn runtime_toml_holds_the_historians_include_and_its_mode() {
    let text = "[runtime.observability]\nmode = \" AllowList \"\n\
                include = [\"Main.*\", \"Main.Levels[1]\", \"Main.\\u0053peed\"]\n\n\
                [[runtime.observability.alerts]]\nname = \"High\"\nvariable = \"Main.Level\"\n";
    let (listed, read) = patterns(text);
    assert_eq!(
        listed,
        vec![
            ("Main.*".to_owned(), PatternList::HistorianInclude, true),
            (
                "Main.Levels[1]".to_owned(),
                PatternList::HistorianInclude,
                true
            ),
            (
                "Main.Speed".to_owned(),
                PatternList::HistorianInclude,
                false
            ),
        ]
    );
    assert_eq!(read.historian_mode, Some(RecordingMode::Allowlist));
    let (_, read) = patterns("[runtime.observability]\nmode = \"every\"\n");
    assert_eq!(read.historian_mode, None);
}
