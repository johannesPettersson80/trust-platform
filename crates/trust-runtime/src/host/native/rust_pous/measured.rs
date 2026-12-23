//! The measured times of a project's Rust POUs (specification 48 RU-48, Appendix B): what makes a
//! measurement current, the hash of what the image is built from, and the record of each in
//! `trust.toml` `[timing.measured]`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use toml_edit::{DocumentMut, InlineTable, Item, Table, Value};

use crate::harness::SourceFile;
use crate::native::cargo_build::cargo_path;

/// One POU's measurement on one target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measured {
    /// The POU's name in the image's Rust POU table: `FILTER_EMA`, `AXIS.JOG`.
    pub pou: String,
    /// Its longest call in nanoseconds.
    pub longest_ns: u64,
    /// The hash of what the image is built from ([`code`]).
    pub code: String,
    /// Where it ran: `computer`, or a device's runtime ID.
    pub device: String,
}

/// The SHA-256, in lower-case hexadecimal, of what the program image of the project in `project`
/// is built from for `triple` (RU-48): the project's Structured Text sources, the files that its Rust
/// code comes from (`code_files`), this bundle's version, which fixes the SDK, the
/// vendored crates and `rustc`, and the target. A bench's test programs and the choice of a debug or a
/// release image are no part of it.
///
/// # Errors
///
/// The text of a file that cannot be read.
pub fn code(project: &Path, triple: &str) -> Result<String, String> {
    let sources = crate::bundle_builder::collect_project_sources_labelled(project, &[])
        .map_err(|error| format!("the project's sources: {error}"))?;
    code_for_sources(project, triple, &sources)
}

/// The identity of a bench's inputs, before adding its own test programs.
///
/// # Errors
///
/// As for [`code`].
pub fn code_for_sources(
    project: &Path,
    triple: &str,
    sources: &[SourceFile],
) -> Result<String, String> {
    let libraries =
        crate::native::library_crate_folders(project).map_err(|error| error.to_string())?;
    let folders = libraries.into_iter().map(|(_, folder)| folder).collect();
    image_code(project, project, triple, sources, folders, &BTreeMap::new())
}

/// The compiler's inputs. For an isolated run, the files are in `project`, the source labels are relative to
/// `origin`, and `originals` holds the project's own text of each file that the copy changed.
pub(in crate::native) fn image_code(
    project: &Path,
    origin: &Path,
    triple: &str,
    sources: &[SourceFile],
    libraries: Vec<PathBuf>,
    originals: &BTreeMap<PathBuf, String>,
) -> Result<String, String> {
    let mut hash = Sha256::new();
    let mut part = |label: &str, bytes: &[u8]| {
        hash.update(label.as_bytes());
        hash.update(b"\n");
        hash.update(u64::try_from(bytes.len()).unwrap_or(u64::MAX).to_le_bytes());
        hash.update(bytes);
    };
    part("trust-rust-code/2", b"");
    part("bundle", env!("CARGO_PKG_VERSION").as_bytes());
    part("target", triple.as_bytes());
    let root = origin
        .canonicalize()
        .unwrap_or_else(|_| origin.to_path_buf());
    let root = cargo_path(&root);
    let mut labelled: Vec<_> = sources
        .iter()
        .map(|source| {
            let path = Path::new(source.path.as_deref().unwrap_or_default());
            let path = cargo_path(path);
            (
                super::label(Path::new(&root), Path::new(&path)),
                &source.text,
            )
        })
        .collect();
    labelled.sort_by(|left, right| left.0.cmp(&right.0));
    for (label, text) in labelled {
        part(&format!("st {label}"), text.as_bytes());
    }
    let layout = super::layout(project).map_err(|message| format!("trust.toml: {message}"))?;
    let folder = project.join(&layout.crate_folder);
    let rust = super::code_files::hash(project, &folder, libraries, originals)?;
    part("rust", &rust);
    Ok(hex::encode(hash.finalize()))
}

/// Writes `measured`, measured on `triple`, into `[timing.measured]` of the project's `trust.toml`,
/// each POU's entry of that target replaced, every other entry and every comment kept, through a
/// file of its own renamed over it.
///
/// # Errors
///
/// The text of a `trust.toml` that does not read or parse, or cannot be written.
pub fn write(project: &Path, triple: &str, measured: &[Measured]) -> Result<(), String> {
    let file = project.join("trust.toml");
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("trust.toml: {error}")),
    };
    let mut document: DocumentMut = text
        .parse()
        .map_err(|error| format!("trust.toml: {error}"))?;
    let timing = document
        .entry("timing")
        .or_insert_with(|| Item::Table(implicit()))
        .as_table_mut()
        .ok_or("trust.toml: [timing] is no table")?;
    let table = timing
        .entry("measured")
        .or_insert_with(|| Item::Table(Table::new()))
        .as_table_mut()
        .ok_or("trust.toml: [timing.measured] is no table")?;
    for entry in measured {
        let pou = table
            .entry(&entry.pou)
            .or_insert_with(|| Item::Value(Value::InlineTable(InlineTable::new())));
        let targets = pou.as_inline_table_mut().ok_or_else(|| {
            format!(
                "trust.toml: [timing.measured] {} is no inline table",
                entry.pou
            )
        })?;
        let mut record = InlineTable::new();
        record.insert(
            "longest",
            i64::try_from(entry.longest_ns).unwrap_or(i64::MAX).into(),
        );
        record.insert("code", entry.code.as_str().into());
        record.insert("device", entry.device.as_str().into());
        targets.insert(triple, Value::InlineTable(record));
    }
    let written = project.join(format!("trust.toml.{}.tmp", std::process::id()));
    std::fs::write(&written, document.to_string())
        .map_err(|error| format!("trust.toml: {error}"))?;
    std::fs::rename(&written, &file).map_err(|error| format!("trust.toml: {error}"))
}

/// A table written only through its sub-tables, as `[timing.measured]` writes `[timing]`.
fn implicit() -> Table {
    let mut table = Table::new();
    table.set_implicit(true);
    table
}

/// A POU's measurement on one target, as `[timing.measured]` holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    /// Its longest call in nanoseconds.
    pub longest_ns: u64,
    /// The code of the image it was measured on ([`code`]).
    pub code: String,
}

/// `[timing.measured]` of the project's `trust.toml`: each POU's measurements, by its name in
/// capitals and then by target; none without the file or the table.
///
/// # Errors
///
/// The text of a `trust.toml` that does not read or parse, and of an entry that is no
/// measurement.
pub fn read(
    project: &Path,
) -> Result<std::collections::HashMap<String, std::collections::HashMap<String, Recorded>>, String>
{
    let file = project.join("trust.toml");
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(std::collections::HashMap::new())
        }
        Err(error) => return Err(format!("trust.toml: {error}")),
    };
    let table: toml::Table =
        toml::from_str(&text).map_err(|error| format!("trust.toml: {error}"))?;
    let Some(measured) = table
        .get("timing")
        .and_then(|timing| timing.get("measured"))
        .and_then(toml::Value::as_table)
    else {
        return Ok(std::collections::HashMap::new());
    };
    let mut all = std::collections::HashMap::new();
    for (pou, targets) in measured {
        let refused = |target: &str| {
            format!(
                "trust.toml: [timing.measured] {pou} {target} is no measurement: `{{ longest = <ns>, \
                 code = \"...\", device = \"...\" }}`, as `trust-dev rust bench` writes it \
                 (specification 48 RU-48)"
            )
        };
        let targets = targets.as_table().ok_or_else(|| refused("(all targets)"))?;
        let mut by_target = std::collections::HashMap::new();
        for (target, record) in targets {
            let longest_ns = record
                .get("longest")
                .and_then(toml::Value::as_integer)
                .and_then(|longest| u64::try_from(longest).ok())
                .ok_or_else(|| refused(target))?;
            let code = record
                .get("code")
                .and_then(toml::Value::as_str)
                .ok_or_else(|| refused(target))?
                .to_string();
            by_target.insert(target.clone(), Recorded { longest_ns, code });
        }
        all.insert(pou.to_ascii_uppercase(), by_target);
    }
    Ok(all)
}

/// The budgets that RU-47's sum takes in a `production` build of the image of the project in
/// `project` for `triple` (specification 48 RU-48): for each Rust POU or method of `reached`, by
/// its name in capitals, the larger of its budget in `budgets` and its measured time when it has a
/// current measurement, one of the image's `code`; with them, the text that names each POU of
/// `reached` without one and the command that measures it, which refuses the image, when there is
/// one. `on_this_computer` says whether the target is this computer's, which `trust-dev rust bench`
/// measures without `--device`. The command repeats the source `folders` the build selected.
///
/// # Errors
///
/// The errors of [`read`].
pub(crate) fn production_budgets(
    project: &Path,
    triple: &str,
    current: &str,
    on_this_computer: bool,
    folders: &[PathBuf],
    reached: &[String],
    budgets: &std::collections::HashMap<String, u64>,
) -> Result<(std::collections::HashMap<String, u64>, Option<String>), String> {
    let measured = read(project)?;
    let mut summed = budgets.clone();
    let mut missing = Vec::new();
    for pou in reached {
        match measured.get(pou).and_then(|targets| targets.get(triple)) {
            Some(recorded) if recorded.code == current => {
                let budget = summed.entry(pou.clone()).or_insert(0);
                *budget = (*budget).max(recorded.longest_ns);
            }
            Some(_) => missing.push(format!("{pou} (measured on an older image)")),
            None => missing.push(pou.clone()),
        }
    }
    if missing.is_empty() {
        return Ok((summed, None));
    }
    let mut bench = String::from("trust-dev rust bench");
    for folder in folders {
        let name = folder.to_string_lossy();
        bench.push_str(" --sources ");
        if !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || "/._-".contains(c))
        {
            bench.push_str(&name);
        } else {
            bench.push_str(&crate::computer_install::plan::shell_quote(&name));
        }
    }
    let command = if on_this_computer {
        format!("`{bench}`")
    } else {
        format!("`{bench} --device <port> --target {triple}` on the device")
    };
    let unmeasured = format!(
        "a production build needs a current measurement for {triple} of each Rust POU its tasks \
         run (specification 48 RU-48): {}; measure them with {command}",
        missing.join(", ")
    );
    Ok((summed, Some(unmeasured)))
}
