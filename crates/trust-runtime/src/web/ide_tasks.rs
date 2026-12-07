//! IDE task job helpers.

#![allow(missing_docs)]

use super::*;

pub(super) fn ide_task_to_snapshot(job: &IdeTaskJob) -> IdeTaskSnapshot {
    IdeTaskSnapshot {
        job_id: job.job_id,
        kind: job.kind.clone(),
        status: job.status.clone(),
        success: job.success,
        output: job.output.clone(),
        locations: parse_task_locations(job.output.as_str()),
        started_ms: job.started_ms,
        finished_ms: job.finished_ms,
        accept_broken_bindings_offered: job.accept_broken_bindings_offered,
    }
}

/// The source locations of a task's output (specification 11, the Web IDE's build, test and
/// validate endpoints): each line that begins with `<path>.st:<line>[:<column>]` once the
/// `[stderr] ` of the error stream and the `Error: ` with which the command reports its error
/// (section 6.8.1d) are taken off, each place once, at most 80.
pub(super) fn parse_task_locations(output: &str) -> Vec<IdeTaskLocation> {
    let mut seen = std::collections::BTreeSet::new();
    let mut locations = Vec::new();
    for raw in output.lines() {
        let line = raw.trim();
        let line = line.strip_prefix("[stderr] ").unwrap_or(line);
        let line = line.strip_prefix("Error: ").unwrap_or(line);
        let Some(location) = parse_task_location_line(line) else {
            continue;
        };
        let key = format!("{}:{}:{}", location.path, location.line, location.column);
        if seen.insert(key) {
            locations.push(location);
        }
        if locations.len() >= 80 {
            break;
        }
    }
    locations
}

pub(super) fn parse_task_location_line(line: &str) -> Option<IdeTaskLocation> {
    let marker = ".st:";
    let marker_pos = line.find(marker)?;
    // The project's path of the file, with `/` between its parts (specification 11).
    let path = line[..marker_pos + marker.len() - 1]
        .trim()
        .replace('\\', "/");
    let path = path.strip_prefix("./").unwrap_or(&path).to_string();
    if path.is_empty() {
        return None;
    }

    let mut rest = &line[marker_pos + marker.len()..];
    let line_end = rest
        .find(|ch: char| !ch.is_ascii_digit())
        .unwrap_or(rest.len());
    if line_end == 0 {
        return None;
    }
    let line_number = rest[..line_end].parse::<u32>().ok()?;
    rest = &rest[line_end..];

    let mut column_number = 1_u32;
    if let Some(after_colon) = rest.strip_prefix(':') {
        let column_end = after_colon
            .find(|ch: char| !ch.is_ascii_digit())
            .unwrap_or(after_colon.len());
        if column_end > 0 {
            column_number = after_colon[..column_end].parse::<u32>().unwrap_or(1);
            rest = &after_colon[column_end..];
        } else {
            rest = after_colon;
        }
    }

    let message = rest
        .trim_start_matches(':')
        .trim_start_matches('-')
        .trim()
        .to_string();
    Some(IdeTaskLocation {
        path,
        line: line_number,
        column: column_number,
        message,
    })
}

pub(super) fn ide_task_snapshot(
    store: Arc<Mutex<HashMap<u64, IdeTaskJob>>>,
    job_id: u64,
) -> Option<IdeTaskSnapshot> {
    let guard = store.lock().ok()?;
    guard.get(&job_id).map(ide_task_to_snapshot)
}

pub(super) fn ide_task_append_output(
    store: &Arc<Mutex<HashMap<u64, IdeTaskJob>>>,
    job_id: u64,
    chunk: &str,
) {
    const MAX_OUTPUT_BYTES: usize = 512 * 1024;
    if let Ok(mut guard) = store.lock()
        && let Some(job) = guard.get_mut(&job_id)
    {
        job.output.push_str(chunk);
        if job.output.len() > MAX_OUTPUT_BYTES {
            let excess = job.output.len() - MAX_OUTPUT_BYTES;
            job.output.drain(..excess);
        }
    }
}

pub(super) fn ide_task_finish(
    store: &Arc<Mutex<HashMap<u64, IdeTaskJob>>>,
    job_id: u64,
    success: bool,
    tail_message: &str,
) {
    if let Ok(mut guard) = store.lock()
        && let Some(job) = guard.get_mut(&job_id)
    {
        job.status = "completed".to_string();
        job.success = Some(success);
        job.finished_ms = Some(now_ms());
        if !tail_message.is_empty() {
            job.output.push_str(tail_message);
        }
    }
}

fn stream_pipe_to_job<R: std::io::Read + Send + 'static>(
    reader: R,
    prefix: &'static str,
    store: Arc<Mutex<HashMap<u64, IdeTaskJob>>>,
    job_id: u64,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let buffered = BufReader::new(reader);
        for line in buffered.lines().map_while(Result::ok) {
            ide_task_append_output(&store, job_id, format!("{prefix}{line}\n").as_str());
        }
    })
}

fn configure_ide_task_command(command: &mut Command, kind: &str, project_root: &Path) {
    if kind == "build" {
        // Keep parity with CLI: `trust-runtime build --project <root>`
        // and let runtime resolve sources from `<project>/src` by default.
        command.arg("build").arg("--project").arg(project_root);
    } else if kind == "validate" {
        command.arg("validate").arg("--project").arg(project_root);
    } else {
        command.arg("test").arg("--project").arg(project_root);
    }
}

/// Records a new task of `kind` as running, and gives it.
pub(super) fn begin_ide_task_job(
    kind: &str,
    store: &Arc<Mutex<HashMap<u64, IdeTaskJob>>>,
    seq: &AtomicU64,
) -> IdeTaskJob {
    let job = new_ide_task_job(kind, seq);
    if let Ok(mut guard) = store.lock() {
        guard.insert(job.job_id, job.clone());
    }
    job
}

/// Records a new task of `kind` as running and gives it, unless a task of that kind runs: then the
/// number of the one that runs. One lock covers the look and the record, so of two requests at once
/// only one begins (specification 11, "Unified Web IDE deploy contract": one deployment at a time).
pub(super) fn begin_sole_ide_task_job(
    kind: &str,
    store: &Arc<Mutex<HashMap<u64, IdeTaskJob>>>,
    seq: &AtomicU64,
) -> Result<IdeTaskJob, u64> {
    let mut guard = store
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(running) = guard
        .values()
        .filter(|job| job.kind == kind && job.status == "running")
        .map(|job| job.job_id)
        .min()
    {
        return Err(running);
    }
    let job = new_ide_task_job(kind, seq);
    guard.insert(job.job_id, job.clone());
    Ok(job)
}

/// A new task of `kind`, running, with the next number.
fn new_ide_task_job(kind: &str, seq: &AtomicU64) -> IdeTaskJob {
    IdeTaskJob {
        job_id: seq.fetch_add(1, Ordering::Relaxed),
        kind: kind.to_string(),
        status: "running".to_string(),
        success: None,
        output: String::new(),
        started_ms: now_ms(),
        finished_ms: None,
        accept_broken_bindings_offered: false,
    }
}

/// Runs `command` with its output streamed into the task `job_id`, standard error marked
/// `[stderr] `: its exit status, or the line that ends the task when it could not run.
pub(super) fn run_ide_task_process(
    mut command: Command,
    store: &Arc<Mutex<HashMap<u64, IdeTaskJob>>>,
    job_id: u64,
) -> Result<std::process::ExitStatus, String> {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|err| format!("[error] failed to start task: {err}\n"))?;
    let stdout_handle = child
        .stdout
        .take()
        .map(|stdout| stream_pipe_to_job(stdout, "", store.clone(), job_id));
    let stderr_handle = child
        .stderr
        .take()
        .map(|stderr| stream_pipe_to_job(stderr, "[stderr] ", store.clone(), job_id));
    let wait_result = child.wait();
    if let Some(handle) = stdout_handle {
        let _ = handle.join();
    }
    if let Some(handle) = stderr_handle {
        let _ = handle.join();
    }
    wait_result.map_err(|err| format!("\n[error] failed waiting for task: {err}\n"))
}

pub(super) fn start_ide_task_job(
    kind: &str,
    project_root: PathBuf,
    store: Arc<Mutex<HashMap<u64, IdeTaskJob>>>,
    seq: Arc<AtomicU64>,
) -> IdeTaskSnapshot {
    let job = begin_ide_task_job(kind, &store, &seq);
    let job_id = job.job_id;
    let kind_text = kind.to_string();
    let store_bg = store.clone();
    thread::spawn(move || {
        let exe = match std::env::current_exe() {
            Ok(path) => path,
            Err(err) => {
                ide_task_finish(
                    &store_bg,
                    job_id,
                    false,
                    format!("[error] cannot resolve runtime executable: {err}\n").as_str(),
                );
                return;
            }
        };
        let mut command = Command::new(exe);
        configure_ide_task_command(&mut command, kind_text.as_str(), project_root.as_path());
        command.current_dir(project_root);
        match run_ide_task_process(command, &store_bg, job_id) {
            Ok(status) => {
                let success = status.success();
                let tail = if success {
                    "\n[done] task completed successfully\n".to_string()
                } else {
                    format!(
                        "\n[failed] task exited with code {}\n",
                        status.code().unwrap_or(-1)
                    )
                };
                ide_task_finish(&store_bg, job_id, success, tail.as_str());
            }
            Err(tail) => ide_task_finish(&store_bg, job_id, false, tail.as_str()),
        }
    });
    ide_task_to_snapshot(&job)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Specification 11, "Unified Web IDE deploy contract": a deployment begins only while none
    /// runs. Catches a second deployment begun beside the first, a running build that blocks a
    /// deployment, and a guard that stays after the first has ended.
    #[test]
    fn a_sole_task_begins_only_while_none_of_its_kind_runs() {
        let store = Arc::new(Mutex::new(HashMap::new()));
        let seq = AtomicU64::new(1);
        let build = begin_ide_task_job("build", &store, &seq);
        let first = begin_sole_ide_task_job("deploy", &store, &seq).expect("no deployment runs");
        assert_ne!(first.job_id, build.job_id);
        assert_eq!(
            begin_sole_ide_task_job("deploy", &store, &seq).map(|job| job.job_id),
            Err(first.job_id)
        );
        ide_task_finish(&store, first.job_id, false, "");
        let second = begin_sole_ide_task_job("deploy", &store, &seq).expect("the first has ended");
        assert_eq!(second.job_id, first.job_id + 1);
    }

    #[test]
    fn parse_task_location_line_extracts_st_coordinates() {
        let parsed = parse_task_location_line("main.st:18:7 expected ';'")
            .expect("expected parsed location");
        assert_eq!(parsed.path, "main.st");
        assert_eq!(parsed.line, 18);
        assert_eq!(parsed.column, 7);
        assert!(parsed.message.contains("expected"));
    }

    #[test]
    fn parse_task_locations_deduplicates_repeated_hits() {
        let output = "\
[stderr] main.st:4:2 bad token\n\
[stderr] main.st:4:2 bad token\n\
[stderr] folder/aux.st:9:1 unresolved symbol\n";
        let parsed = parse_task_locations(output);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].path, "main.st");
        assert_eq!(parsed[1].path, "folder/aux.st");
    }

    /// Specification 11, the Web IDE's build, test and validate endpoints, and §6.8.1d: a failed
    /// build's errors, and a test run's after its line `the project does not compile:`, as the task
    /// keeps them, each name its file, line and column, the path with `/` between its parts.
    /// Catches the first error's path read as `Error: src/task-error.st`, a Windows path
    /// `.\src\pump.st` kept as it is, neither of which the IDE can open, and a place made of the
    /// line that names no file.
    #[test]
    fn a_failed_builds_errors_are_the_tasks_source_locations() {
        let output = "\
[stderr] Error: src/task-error.st:2:1: error[E101]: undefined identifier 'Undeclared'\n\
[stderr] .\\src\\pump.st:7:12: error[E203]: cannot assign 'DINT' to 'INT'\n\
[stderr] Error: the project does not compile:\n\
[stderr] src/tests.st:4:9: error[E002]: expected expression\n\
\n\
[failed] task exited with code 1\n";
        let parsed = parse_task_locations(output);
        let found: Vec<_> = parsed
            .iter()
            .map(|at| (at.path.as_str(), at.line, at.column, at.message.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                (
                    "src/task-error.st",
                    2,
                    1,
                    "error[E101]: undefined identifier 'Undeclared'"
                ),
                (
                    "src/pump.st",
                    7,
                    12,
                    "error[E203]: cannot assign 'DINT' to 'INT'"
                ),
                ("src/tests.st", 4, 9, "error[E002]: expected expression"),
            ]
        );
    }

    #[test]
    fn build_task_command_matches_cli_project_only_contract() {
        let mut command = Command::new("trust-runtime");
        configure_ide_task_command(&mut command, "build", Path::new("/tmp/project"));
        let args = command
            .get_args()
            .map(|value| value.to_string_lossy().to_string())
            .collect::<Vec<_>>();
        assert_eq!(args, vec!["build", "--project", "/tmp/project"]);
    }
}
