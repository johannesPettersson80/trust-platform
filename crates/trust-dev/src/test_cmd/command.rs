/// What runs the tests: the kernel on this computer, or a device's kernel over its control link
/// (specification 44 §14.2).
#[derive(Clone, PartialEq, Eq)]
pub enum TestRunner {
    /// The project compiled for this computer and run by the kernel.
    Native,
    /// The project compiled for the device's target and run on the device at `port`.
    Device {
        /// A serial port, or `tcp://<host>:<port>` of a bridge to one.
        port: String,
        /// The device's target, as `trust-runtime build --target` names it.
        target: String,
        /// The control token of `--token` or `TRUST_CTL_TOKEN`, without which the project's
        /// `runtime.control.auth_token` is the device's (specification 11 §6.8.1).
        token: Option<String>,
    },
}

/// A runner as a log shows it, the token only as whether there is one (specification 34 PORT-06).
impl std::fmt::Debug for TestRunner {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Native => formatter.write_str("Native"),
            Self::Device {
                port,
                target,
                token,
            } => formatter
                .debug_struct("Device")
                .field("port", port)
                .field("target", target)
                .field("token", &token.as_ref().map(|_| "<set>"))
                .finish(),
        }
    }
}

impl TestRunner {
    /// The runner on the device that `device` names with its target, with the control token
    /// `token`, when it names one, and on this computer otherwise.
    #[must_use]
    pub fn of(device: Option<(String, String)>, token: Option<String>) -> Self {
        match device {
            Some((port, target)) => Self::Device {
                port,
                target,
                token,
            },
            None => Self::Native,
        }
    }
}

pub fn run_test(
    project: Option<PathBuf>,
    filter: Option<String>,
    list: bool,
    timeout: u64,
    output: TestOutput,
    ci: bool,
    runner: TestRunner,
) -> anyhow::Result<()> {
    let output = effective_output(output, ci);
    let project_root = match project {
        Some(path) => path,
        None => match detect_bundle_path(None) {
            Ok(path) => path,
            Err(_) => std::env::current_dir().context("failed to resolve current directory")?,
        },
    };
    let sources_root = resolve_sources_root(&project_root, None)?;

    let sources = load_sources(&sources_root)?;
    if sources.is_empty() {
        anyhow::bail!("no ST sources found under {}", sources_root.display());
    }

    let discovered = discover_tests(&sources);
    let mut tests = discovered.clone();
    let discovered_total = tests.len();
    if let Some(filter) = filter.as_deref() {
        let needle = filter.to_ascii_lowercase();
        tests.retain(|case| case.name.as_str().to_ascii_lowercase().contains(&needle));
    }

    if list {
        let rendered =
            render_list_output(&project_root, &tests, discovered_total, filter.as_deref());
        out!("{rendered}");
        return Ok(());
    }

    if tests.is_empty() && discovered_total > 0 {
        let rendered = render_output(
            output,
            &project_root,
            &[],
            TestSummary::default(),
            discovered_total,
            filter.as_deref(),
            0,
        )?;
        out!("{rendered}");
        return Ok(());
    }

    if tests.is_empty() {
        // A project without tests still compiles, so that its errors fail the run.
        check_project(&project_root)?;
        let rendered = render_output(
            output,
            &project_root,
            &[],
            TestSummary::default(),
            discovered_total,
            filter.as_deref(),
            0,
        )?;
        out!("{rendered}");
        return Ok(());
    }

    let total_started = Instant::now();
    let results = match &runner {
        TestRunner::Device {
            port,
            target,
            token,
        } => execute_native_tests_on_device(
            &project_root,
            &discovered,
            &tests,
            timeout,
            port,
            target,
            token.as_deref(),
        )?,
        TestRunner::Native => trust_runtime::native::on_program_stack(|| {
            execute_native_tests(&project_root, &discovered, &tests, timeout)
        })??,
    };
    let total_duration_ms = elapsed_ms(total_started.elapsed());

    let summary = summarize_results(&results);
    let rendered = render_output(
        output,
        &project_root,
        &results,
        summary,
        discovered_total,
        filter.as_deref(),
        total_duration_ms,
    )?;
    out!("{rendered}");

    if summary.has_failures() {
        anyhow::bail!("{} ST test(s) failed", summary.failed + summary.errors);
    }

    Ok(())
}

/// The outcome of `case` from its run's `result`: passed, failed with an assertion's message, or an
/// error, a timeout of `timeout` seconds among them.
fn executed(
    case: &DiscoveredTest,
    result: Result<(), RuntimeError>,
    timeout: u64,
    started: Instant,
) -> ExecutedTest {
    let (outcome, message) = match result {
        Ok(()) => (TestOutcome::Passed, None),
        Err(RuntimeError::AssertionFailed(message)) => {
            (TestOutcome::Failed, Some(message.to_string()))
        }
        Err(RuntimeError::ExecutionTimeout) => (TestOutcome::Error, Some(timeout_message(timeout))),
        Err(err) => (TestOutcome::Error, Some(err.to_string())),
    };
    ExecutedTest {
        case: case.clone(),
        outcome,
        message,
        duration_ms: elapsed_ms(started.elapsed()),
        cycles: None,
        failed_at: None,
        assertion: None,
    }
}
