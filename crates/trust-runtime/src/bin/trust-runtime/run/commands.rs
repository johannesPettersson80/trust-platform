pub struct PlayOptions {
    pub restart: String,
    pub verbose: bool,
    pub console: ConsoleMode,
    pub beginner: bool,
    pub simulation: bool,
    pub time_scale: u32,
    /// `--paused`: start paused, before the first scan, until `resume`.
    pub paused: bool,
}

pub fn run_default(verbose: bool) -> anyhow::Result<()> {
    let default_options = PlayOptions {
        restart: "cold".to_string(),
        verbose,
        console: ConsoleMode::Auto,
        beginner: false,
        simulation: false,
        time_scale: 1,
        paused: false,
    };
    match detect_bundle_path(None) {
        Ok(path) => run_play(Some(path), default_options),
        Err(_) => {
            if std::io::stdin().is_terminal() {
                setup::run_setup_default()
            } else {
                run_play(
                    None,
                    PlayOptions {
                        console: ConsoleMode::Disabled,
                        ..default_options
                    },
                )
            }
        }
    }
}

pub fn run_play(project: Option<PathBuf>, options: PlayOptions) -> anyhow::Result<()> {
    validate_runtime_launch_options(&options.restart, options.time_scale)?;
    let (project_path, created) = match plan_play_project(project, || detect_bundle_path(None))? {
        PlayProjectPlan::Use(path) => (path, false),
        PlayProjectPlan::Create(path) => (wizard::create_bundle_auto(path)?, true),
    };
    if created {
        outln!(
            "{}",
            style::accent("Welcome to trueST! Creating your first PLC project...")
        );
        outln!(
            "{}",
            style::success(format!(
                "Created project folder: {}",
                project_path.display()
            ))
        );
        outln!("What’s next: open http://localhost:8080 to monitor this PLC.");
    }
    run_runtime(
        Some(project_path),
        None,
        None,
        options.restart,
        options.verbose,
        true,
        options.console,
        options.beginner,
        options.simulation,
        options.time_scale,
        options.paused,
    )
}

pub fn run_validate(bundle: PathBuf, ci: bool) -> anyhow::Result<()> {
    let payload = validate_json_payload(bundle)?;
    if ci {
        outln!("{}", serde_json::to_string_pretty(&payload)?);
        return Ok(());
    }
    // Each warning the start would log, a composed overlap (specification 11 §6.5), an OPC UA
    // `expose` pattern that matches nothing or a mesh name that takes nothing, and then the
    // verdict: the project still starts.
    for warning in payload["warnings"].as_array().into_iter().flatten() {
        outln!("{}", style::warning(warning_line(warning)));
    }
    outln!("{}", style::success("Project ok"));
    Ok(())
}

/// The line of a warning, from its event's data.
fn warning_line(data: &serde_json::Value) -> String {
    if data["event_id"] == trust_runtime::opcua::EXPOSE_UNMATCHED_EVENT_ID {
        let pattern = data["pattern"].as_str().unwrap_or("");
        format!(
            "warning: [runtime.opcua] expose pattern '{pattern}' matches no variable that the OPC UA server can publish"
        )
    } else if data["event_id"] == trust_runtime::mesh::MESH_NAME_UNMATCHED_EVENT_ID {
        mesh_name_warning(data)
    } else {
        overlap_warning(data)
    }
}

/// The line of a mesh name that takes nothing, from the event's data, with the name as the file
/// writes it (specification 11, "A mesh name that takes nothing is warned about").
fn mesh_name_warning(data: &serde_json::Value) -> String {
    let (name, reason) = (data["name"].as_str().unwrap_or(""), data["reason"].as_str().unwrap_or(""));
    if data["setting"] == "subscribe" {
        let subscription = data["subscription"].as_str().unwrap_or("");
        format!("warning: [runtime.mesh] subscribe \"{subscription}\" = \"{name}\" takes no sample: {reason}")
    } else {
        format!("warning: [runtime.mesh] publish \"{name}\" publishes nothing: {reason}")
    }
}

/// The line of a composed overlap's warning, from the event's data.
fn overlap_warning(data: &serde_json::Value) -> String {
    let (earlier, later) = (data["earlier"].as_str().unwrap_or(""), data["later"].as_str().unwrap_or(""));
    let (first, last) = (data["first_byte"].as_u64().unwrap_or(0), data["last_byte"].as_u64().unwrap_or(0));
    let bytes = if first == last {
        format!("input byte {first}")
    } else {
        format!("input bytes {first} to {last}")
    };
    format!(
        "warning: {earlier} and {later} both fill {bytes}; {later}, the later, overwrites what {earlier} read there at every cycle"
    )
}

pub(crate) fn validate_json_payload(bundle: PathBuf) -> anyhow::Result<serde_json::Value> {
    Ok(trust_runtime::bundle::validate::validate_project(&bundle)?.report())
}

/// Why a project's runtime cannot run its program: runtime.toml names a resource the program's
/// configuration does not declare.
pub(crate) fn resource_mismatch(name: &str, declared: &[&str]) -> String {
    let declared = match declared {
        [] => "no resource".to_string(),
        [one] => format!("resource '{one}'"),
        many => format!(
            "the resources {}",
            many.iter()
                .map(|name| format!("'{name}'"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    format!(
        "runtime.toml names resource '{name}', but the program's configuration declares {declared}; use the same name in both"
    )
}
