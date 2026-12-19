//! CLI entrypoint for ST runtime.

// First: the macros of `output`, `outln!` and `out!`, serve every module declared after it.
#[macro_use]
#[path = "trust-runtime/output.rs"]
mod output;

#[path = "trust-runtime/ads.rs"]
mod ads;
#[path = "trust-runtime/agent.rs"]
mod agent;
#[path = "trust-runtime/bench.rs"]
mod bench;
#[path = "trust-runtime/build.rs"]
mod build;
#[path = "trust-runtime/check.rs"]
mod check;
#[path = "trust-runtime/ci.rs"]
mod ci;
#[path = "trust-runtime/cli.rs"]
mod cli;
#[path = "trust-runtime/comm.rs"]
mod comm;
#[path = "trust-runtime/commit.rs"]
mod commit;
#[path = "trust-runtime/completions.rs"]
mod completions;
#[path = "trust-runtime/computer.rs"]
mod computer;
#[path = "trust-runtime/config_ui.rs"]
mod config_ui;
#[path = "trust-runtime/conformance.rs"]
mod conformance;
// The check of the CPU at the start on 32-bit ARM Linux (specification 44 §4.4); its tests run on
// every computer.
#[cfg(any(test, all(target_arch = "arm", target_os = "linux")))]
#[path = "trust-runtime/cpu.rs"]
mod cpu;
#[path = "trust-runtime/ctl.rs"]
mod ctl;
#[path = "trust-runtime/deploy.rs"]
mod deploy;
#[path = "trust-runtime/dev_forward.rs"]
mod dev_forward;
#[path = "trust-runtime/discover.rs"]
mod discover;
#[path = "trust-runtime/docs.rs"]
mod docs;
#[path = "trust-runtime/firmware.rs"]
mod firmware;
#[path = "trust-runtime/fleet.rs"]
mod fleet;
#[path = "trust-runtime/git.rs"]
mod git;
#[path = "trust-runtime/hmi_check.rs"]
mod hmi_check;
#[path = "trust-runtime/hmi_password.rs"]
mod hmi_password;
#[path = "trust-runtime/hmi_test.rs"]
mod hmi_test;
#[path = "trust-runtime/identify.rs"]
mod identify;
#[path = "trust-runtime/new.rs"]
mod new;
#[path = "trust-runtime/plant.rs"]
mod plant;
#[path = "trust-runtime/plcopen.rs"]
mod plcopen;
#[path = "trust-runtime/prompt.rs"]
mod prompt;
#[path = "trust-runtime/registry.rs"]
mod registry;
#[path = "trust-runtime/run.rs"]
mod run;
#[path = "trust-runtime/setup.rs"]
mod setup;
#[path = "trust-runtime/style.rs"]
mod style;
#[path = "trust-runtime/test.rs"]
mod test;
#[path = "trust-runtime/tls.rs"]
mod tls;
#[path = "trust-runtime/toolchain.rs"]
mod toolchain;
#[path = "trust-runtime/wizard.rs"]
mod wizard;

use clap::error::ErrorKind;
use clap::Parser;
use std::alloc::{GlobalAlloc, Layout, System};
use trust_runtime::memory_budget;

use cli::{Cli, Command};

/// The program's allocator: the system's, counting each thread's allocator operations for the
/// allocation count the runtime reports with its scans (specification 34, "The allocation count"),
/// and keeping an isolated worker's memory budget (protocol annex E8.1).
struct CountingAllocator;

// SAFETY: every operation forwards the caller's unchanged layout, pointer and new size to
// `System` and returns its result, or refuses an allocation beyond the memory budget with null,
// as an allocator may; the counting and the budget touch only atomics and a const-initialized
// thread-local `Cell`, so they allocate nothing and cannot unwind.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        trust_runtime::allocation_count::count_operation();
        // SAFETY: the caller's valid layout of non-zero size, unchanged.
        memory_budget::allocate(layout.size(), || unsafe { System.alloc(layout) })
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        trust_runtime::allocation_count::count_operation();
        // SAFETY: the caller's valid layout of non-zero size, unchanged.
        memory_budget::allocate(layout.size(), || unsafe { System.alloc_zeroed(layout) })
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        trust_runtime::allocation_count::count_operation();
        // SAFETY: the caller returns a pointer/layout pair that `System` produced.
        unsafe { System.dealloc(pointer, layout) };
        memory_budget::release(layout.size());
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        trust_runtime::allocation_count::count_operation();
        // SAFETY: the caller's pair from `System` and its valid new size, unchanged.
        memory_budget::resize(layout.size(), new_size, || unsafe {
            System.realloc(pointer, layout, new_size)
        })
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[path = "trust-runtime/siemens.rs"]
mod siemens;

fn main() -> anyhow::Result<()> {
    // First: a 32-bit ARM CPU without the registers that truST's code uses ends here, naming them.
    #[cfg(all(target_arch = "arm", target_os = "linux"))]
    cpu::require_vfp_d32();
    let raw_args: Vec<String> = std::env::args().collect();
    let ci_mode = raw_args.iter().any(|arg| arg == "--ci");
    // A program that asked for JSON words its own guidance; the command-line tip is for a person (specification 11, 6.8.1d).
    let json_mode = raw_args.iter().any(|arg| arg == "--json");
    let ci_command = raw_args
        .iter()
        .skip(1)
        .find(|arg| !arg.starts_with('-'))
        .map(|arg| arg.as_str());
    if let Err(err) = run() {
        let message = format_error_with_tip(&err);
        let plain = err.to_string();
        let shown = if json_mode { &plain } else { &message };
        eprintln!("{}", style::error(format!("Error: {shown}")));
        let exit_code = if ci_mode {
            ci::classify_error_with_command(&message, ci_command)
        } else {
            1
        };
        std::process::exit(exit_code);
    }
    Ok(())
}

fn run() -> anyhow::Result<()> {
    let raw_args: Vec<String> = std::env::args().collect();
    let used_bundle_flag = raw_args
        .iter()
        .any(|arg| arg == "--bundle" || arg.starts_with("--bundle="));
    let cli = match Cli::try_parse_from(&raw_args) {
        Ok(cli) => cli,
        Err(err) => {
            if err.kind() == ErrorKind::InvalidSubcommand
                && let Some(input) = raw_args.iter().skip(1).find(|arg| !arg.starts_with('-'))
                && let Some(suggestion) = suggest_subcommand(input)
            {
                eprintln!("Did you mean: {suggestion}?");
            }
            err.exit();
        }
    };
    if used_bundle_flag {
        eprintln!(
            "{}",
            style::warning("Warning: --bundle is deprecated. Use --project instead.")
        );
    }
    match cli.command {
        None => run::run_default(cli.verbose),
        Some(Command::Simulate { project }) => run::run_simulator(project),
        Some(Command::Run {
            project,
            config,
            runtime_root,
            restart,
            simulation,
            time_scale,
            paused,
            install_toolchain,
        }) => {
            if install_toolchain {
                toolchain::consent_to_install();
            }
            run::run_runtime(
                project,
                config,
                runtime_root,
                restart,
                cli.verbose,
                false,
                run::ConsoleMode::Disabled,
                false,
                simulation,
                time_scale,
                paused,
            )
        }
        Some(Command::Play {
            project,
            restart,
            console,
            no_console,
            beginner,
            simulation,
            time_scale,
            paused,
            install_toolchain,
        }) => {
            if install_toolchain {
                toolchain::consent_to_install();
            }
            let console_mode = if no_console {
                run::ConsoleMode::Disabled
            } else if console {
                run::ConsoleMode::Enabled
            } else {
                run::ConsoleMode::Auto
            };
            run::run_play(
                project,
                run::PlayOptions {
                    restart,
                    verbose: cli.verbose,
                    console: console_mode,
                    beginner,
                    simulation,
                    time_scale,
                    paused,
                },
            )
        }
        Some(Command::Ui {
            project,
            endpoint,
            token,
            refresh,
            no_input,
            beginner,
        }) => {
            trust_runtime::ui::run_ui(project, endpoint, token, None, refresh, no_input, beginner)
        }
        Some(Command::Ctl {
            project,
            endpoint,
            token,
            cert_sha256,
            action,
        }) => ctl::run_control(project, endpoint, token, cert_sha256, action),
        Some(Command::Validate { project, ci }) => run::run_validate(project, ci),
        Some(Command::Check {
            project,
            sources,
            json,
            ci,
        }) => check::run_check(project, sources, json, ci),
        Some(Command::Build {
            project,
            sources,
            ci,
            json,
            target,
            emit_source,
            install_toolchain,
        }) => {
            if install_toolchain {
                toolchain::consent_to_install();
            }
            build::run_build_command(project, sources, ci, json, target, emit_source)
        }
        Some(Command::HmiPassword { iterations }) => hmi_password::run_hmi_password(iterations),
        Some(Command::Hmi {
            action: cli::HmiAction::Check { project, json },
        }) => hmi_check::run_hmi_check(project, json),
        Some(Command::Hmi {
            action:
                cli::HmiAction::Test {
                    project,
                    update,
                    chromium,
                },
        }) => hmi_test::run_hmi_test(project, update, chromium),
        Some(Command::ControlSearchWorker) => {
            trust_runtime::control::search::worker_stdio().map_err(anyhow::Error::msg)
        }
        Some(Command::Test {
            project,
            filter,
            list,
            timeout,
            output,
            ci,
        }) => test::run_test(project, filter, list, timeout, output, ci),
        Some(Command::Docs {
            project,
            out_dir,
            format,
        }) => docs::run_docs(project, out_dir, format),
        Some(Command::Plcopen { action }) => plcopen::run_plcopen(action),
        Some(Command::Siemens { action }) => siemens::run(action),
        Some(Command::Ads { action }) => ads::run_ads(action),
        Some(Command::Comm { action }) => comm::run_comm(action),
        Some(Command::Plant { action }) => plant::run_plant(action),
        Some(Command::Discover(args)) => discover::run_discover(args),
        Some(Command::Identify(args)) => identify::run_identify(args),
        Some(Command::Fleet { action }) => fleet::run_fleet(action),
        Some(Command::Registry { action }) => registry::run_registry(action),
        Some(Command::Setup {
            mode,
            access,
            project,
            bind,
            port,
            token_ttl_minutes,
            dry_run,
            driver,
            backend,
            path,
            force,
        }) => setup::run_setup(setup::SetupCommandOptions {
            mode,
            access,
            project,
            bind,
            port,
            token_ttl_minutes,
            dry_run,
            driver,
            backend,
            path,
            force,
        }),
        Some(Command::Ide { action }) => match action {
            cli::ConfigUiAction::Serve { project, listen } => {
                config_ui::run_ide_serve(project, listen)
            }
        },
        Some(Command::Agent { action }) => match action {
            cli::AgentAction::Serve { project } => agent::run_agent_serve(project),
        },
        Some(Command::ConfigUi { action }) => match action {
            cli::ConfigUiAction::Serve { project, listen } => {
                config_ui::run_config_ui_serve(project, listen)
            }
        },
        Some(Command::Wizard { path, start }) => wizard::run_wizard(path, start),
        Some(Command::New(args)) => {
            let start = if args.rust_first {
                trust_runtime::new_project::ProjectStart::RustFirst
            } else if args.rust {
                trust_runtime::new_project::ProjectStart::StructuredTextWithRust
            } else {
                trust_runtime::new_project::ProjectStart::StructuredText
            };
            new::run_new(args.parent, args.name, start, args.force, args.json)
        }
        Some(Command::Commit {
            project,
            message,
            dry_run,
        }) => commit::run_commit(project, message, dry_run),
        Some(Command::Deploy {
            project,
            root,
            label,
            restart,
        }) => {
            let result = deploy::run_deploy(project, root, label)?;
            if let Some(mode) = restart {
                ctl::run_control(
                    Some(result.current_bundle),
                    None,
                    None,
                    None,
                    cli::ControlAction::Restart { mode },
                )?;
            }
            Ok(())
        }
        Some(Command::Rollback { root }) => deploy::run_rollback(root),
        Some(Command::Completions { shell }) => completions::run_completions(shell),
        Some(Command::Bench { action }) => bench::run_bench(action),
        Some(Command::Conformance(args)) => conformance::run_conformance(args),
        Some(Command::Toolchain { action }) => toolchain::run_toolchain(action),
        Some(Command::Firmware { action }) => firmware::run_firmware(action),
        Some(Command::Tls { action }) => tls::run_tls(action),
        Some(Command::Computer { action }) => computer::run_computer(action),
    }
}

fn suggest_subcommand(input: &str) -> Option<&'static str> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    let candidates = [
        "run",
        "play",
        "setup",
        "agent",
        "ide",
        "config-ui",
        "wizard",
        "ui",
        "ctl",
        "validate",
        "check",
        "build",
        "test",
        "docs",
        "plcopen",
        "siemens",
        "ads",
        "comm",
        "discover",
        "identify",
        "fleet",
        "registry",
        "deploy",
        "rollback",
        "commit",
        "completions",
        "bench",
        "conformance",
        "toolchain",
        "new",
        "computer",
    ];
    let mut best = None;
    let mut best_score = usize::MAX;
    for candidate in candidates {
        let score = levenshtein(input, candidate);
        if score < best_score {
            best_score = score;
            best = Some(candidate);
        }
    }
    if best_score <= 2 {
        best
    } else {
        None
    }
}

fn levenshtein(a: &str, b: &str) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0; b.len() + 1];
    for (i, ca) in a.chars().enumerate() {
        curr[0] = i + 1;
        for (j, cb) in b.chars().enumerate() {
            let cost = if ca == cb { 0 } else { 1 };
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        prev.clone_from_slice(&curr);
    }
    prev[b.len()]
}

fn format_error_with_tip(err: &anyhow::Error) -> String {
    let message = err.to_string();
    let tip = if message.contains("/etc/trust") && message.contains("Permission denied") {
        Some("Tip: run `sudo trust-runtime setup --force` to write system I/O, or run `trust-runtime --project <dir>` for a local project.")
    } else if message.contains("invalid project folder") {
        Some("Tip: run `trust-runtime` in an empty folder or `trust-runtime wizard --path <project-folder>` to create one.")
    } else if message.contains("invalid config") {
        Some(
            "Tip: check runtime.toml/io.toml or run `trust-runtime wizard` to regenerate defaults.",
        )
    } else if message.contains("auth_token") && message.contains("tcp control endpoint") {
        Some("Tip: set runtime.control.auth_token in runtime.toml for TCP control.")
    } else if message.contains("debug disabled") {
        Some("Tip: set runtime.control.debug_enabled=true in runtime.toml to use pause/step controls.")
    } else {
        None
    };
    match tip {
        Some(tip) => format!("{message}\n{tip}"),
        None => message,
    }
}
