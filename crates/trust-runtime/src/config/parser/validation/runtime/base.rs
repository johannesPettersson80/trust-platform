fn validate_base_sections(cfg: &RuntimeToml) -> Result<(), RuntimeError> {
    if cfg.bundle.version != 1 {
        return Err(RuntimeError::InvalidConfig(
            format!("unsupported bundle.version {}", cfg.bundle.version).into(),
        ));
    }
    if cfg.resource.name.trim().is_empty() {
        return Err(RuntimeError::InvalidConfig(
            "resource.name must not be empty".into(),
        ));
    }
    if cfg.resource.cycle_interval_ms == 0 {
        return Err(RuntimeError::InvalidConfig(
            "resource.cycle_interval_ms must be >= 1".into(),
        ));
    }
    if let Some(budget) = cfg.resource.max_statements_per_scan
        && (budget == 0 || u32::try_from(budget).is_err())
    {
        return Err(RuntimeError::InvalidConfig(
            format!(
                "resource.max_statements_per_scan must be between 1 and {}",
                u32::MAX
            )
            .into(),
        ));
    }
    if cfg
        .runtime
        .control
        .endpoint
        .as_deref()
        .is_some_and(|endpoint| endpoint.trim().is_empty())
    {
        return Err(RuntimeError::InvalidConfig(
            "runtime.control.endpoint must not be empty".into(),
        ));
    }
    let log_level = cfg.runtime.log.level.trim().to_ascii_lowercase();
    if log_level.is_empty() {
        return Err(RuntimeError::InvalidConfig(
            "runtime.log.level must not be empty".into(),
        ));
    }
    if trust_runtime_core::deployment::LogLevel::parse(&log_level).is_none() {
        return Err(RuntimeError::InvalidConfig(
            "runtime.log.level must be error, warn, warning, info, debug, or trace".into(),
        ));
    }
    if cfg.runtime.retain.save_interval_ms == 0 {
        return Err(RuntimeError::InvalidConfig(
            "runtime.retain.save_interval_ms must be >= 1".into(),
        ));
    }
    if let Some(capacity) = cfg
        .runtime
        .events
        .as_ref()
        .and_then(|events| events.capacity)
        && !(EVENT_STORE_CAPACITY_MIN..=EVENT_STORE_CAPACITY_MAX).contains(&capacity)
    {
        return Err(RuntimeError::InvalidConfig(
            format!(
                "runtime.events.capacity must be {EVENT_STORE_CAPACITY_MIN} to \
                 {EVENT_STORE_CAPACITY_MAX}"
            )
            .into(),
        ));
    }
    if cfg.runtime.watchdog.timeout_ms == 0 {
        return Err(RuntimeError::InvalidConfig(
            "runtime.watchdog.timeout_ms must be >= 1".into(),
        ));
    }
    check_tls_control_endpoint(&cfg.runtime.control, cfg.runtime.tls.as_ref())?;
    Ok(())
}

fn parse_tasks(tasks: Option<Vec<TaskSection>>) -> Result<Option<Vec<TaskOverride>>, RuntimeError> {
    tasks
        .map(|tasks| {
            tasks
                .into_iter()
                .map(parse_task)
                .collect::<Result<Vec<_>, RuntimeError>>()
        })
        .transpose()
}

fn parse_task(task: TaskSection) -> Result<TaskOverride, RuntimeError> {
    if task.name.trim().is_empty() {
        return Err(RuntimeError::InvalidConfig(
            "resource.tasks[].name must not be empty".into(),
        ));
    }
    if task.interval_ms == 0 {
        return Err(RuntimeError::InvalidConfig(
            "resource.tasks[].interval_ms must be >= 1".into(),
        ));
    }
    if task.programs.is_empty() {
        return Err(RuntimeError::InvalidConfig(
            "resource.tasks[].programs must not be empty".into(),
        ));
    }
    if task
        .programs
        .iter()
        .any(|program| program.trim().is_empty())
    {
        return Err(RuntimeError::InvalidConfig(
            "resource.tasks[].programs entries must not be empty".into(),
        ));
    }
    let single = task
        .single
        .map(|value| parse_nonempty_entry(value, "resource.tasks[].single"))
        .transpose()?
        .map(SmolStr::new);

    Ok(TaskOverride {
        name: SmolStr::new(task.name),
        interval: parse_runtime_duration_millis(
            task.interval_ms,
            1,
            "resource.tasks[].interval_ms",
        )?,
        priority: task.priority,
        programs: task.programs.into_iter().map(SmolStr::new).collect(),
        single,
    })
}

fn parse_control(control: &ControlSection) -> Result<ParsedControl, RuntimeError> {
    let auth_token = control
        .auth_token
        .clone()
        .map(|value| parse_nonempty_entry(value, "runtime.control.auth_token"))
        .transpose()?
        .map(SmolStr::new);
    let mode = ControlMode::parse(control.mode.as_deref().unwrap_or("production"))?;
    let debug_enabled = match control.debug_enabled {
        Some(value) => value,
        None => matches!(mode, ControlMode::Debug),
    };
    // An omitted endpoint is the platform default, which generates its own token when it is TCP.
    let explicit_tcp = control
        .endpoint
        .as_deref()
        .is_some_and(|endpoint| endpoint.starts_with("tcp://"));
    if explicit_tcp && auth_token.is_none() {
        return Err(RuntimeError::InvalidConfig(
            "runtime.control.auth_token required for tcp endpoint".into(),
        ));
    }
    let start_paused = control.start_paused.unwrap_or(false);
    // Only `resume` ends the pause, and it is a debug operation, as `pause` is: without the debug
    // surface the program would stay paused until a restart (specification 11 §6.8).
    if start_paused && !debug_enabled {
        return Err(RuntimeError::InvalidConfig(
            "runtime.control.start_paused needs the debug surface, since only `resume`, a debug \
             operation, ends the pause: set runtime.control.debug_enabled = true or mode = \"debug\""
                .into(),
        ));
    }
    Ok(ParsedControl {
        auth_token,
        mode,
        debug_enabled,
        start_paused,
    })
}
