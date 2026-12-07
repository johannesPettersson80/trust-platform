use super::control_config::{
    config_set, control_response_error, set_config_response, set_simple_response,
};
use super::menu_nav::open_menu;
use super::*;
pub(super) fn handle_control_command(
    args: Vec<&str>,
    client: &mut ControlClient,
    state: &mut UiState,
) -> anyhow::Result<()> {
    if args.is_empty() {
        open_menu(MenuKind::Control, state);
        return Ok(());
    }
    match args[0] {
        "pause" => {
            let response = client.request(json!({"id": 1, "type": "pause"}));
            set_simple_response(state, response, "Paused.");
        }
        "resume" => {
            let response = client.request(json!({"id": 1, "type": "resume"}));
            set_simple_response(state, response, "Resumed.");
        }
        "step" => {
            let response = client.request(json!({"id": 1, "type": "step_in"}));
            set_simple_response(state, response, "Step.");
        }
        "step-over" => {
            let response = client.request(json!({"id": 1, "type": "step_over"}));
            set_simple_response(state, response, "Step over.");
        }
        "step-out" => {
            let response = client.request(json!({"id": 1, "type": "step_out"}));
            set_simple_response(state, response, "Step out.");
        }
        "restart" => {
            if args.len() < 2 {
                open_menu(MenuKind::Restart, state);
                return Ok(());
            }
            let mode = args.get(1).copied().unwrap_or("warm");
            let response =
                client.request(json!({"id": 1, "type": "restart", "params": { "mode": mode }}));
            set_simple_response(state, response, "Restarting...");
        }
        "shutdown" => {
            state.prompt.mode = PromptMode::ConfirmAction(ConfirmAction::Shutdown);
            state.prompt.set_output(vec![PromptLine::plain(
                "This will stop the PLC. Are you sure? [y/N]",
                Style::default().fg(COLOR_AMBER),
            )]);
            state.prompt.activate_with("");
        }
        "break" => {
            if let Some(loc) = args.get(1)
                && let Some((file, line)) = loc.split_once(':')
            {
                // A one-based line, as an editor shows it; the protocol's are zero-based
                // (specification 11, 6.8.1).
                let Some(line) = line.parse::<u32>().ok().filter(|line| *line > 0) else {
                    state.prompt.set_output(vec![PromptLine::plain(
                        "break takes <file>:<line>, the line counted from 1".to_string(),
                        Style::default().fg(COLOR_RED),
                    )]);
                    return Ok(());
                };
                let response = client.request(json!({
                    "id": 1,
                    "type": "breakpoints.set",
                    "params": { "source": file, "lines": [line - 1] }
                }));
                set_simple_response(state, response, "Breakpoint set.");
            }
        }
        "breaks" => {
            let response = client.request(json!({"id": 1, "type": "breakpoints.list"}));
            match response {
                Ok(value) => {
                    if let Some(err) = value.get("error").and_then(|v| v.as_str()) {
                        state.prompt.set_output(vec![PromptLine::plain(
                            err.to_string(),
                            Style::default().fg(COLOR_RED),
                        )]);
                    } else if let Some(list) = value
                        .get("result")
                        .and_then(|r| r.get("breakpoints"))
                        .and_then(|v| v.as_array())
                    {
                        if list.is_empty() {
                            state.prompt.set_output(vec![PromptLine::plain(
                                "No breakpoints.",
                                Style::default().fg(COLOR_INFO),
                            )]);
                        } else {
                            let mut lines = Vec::new();
                            for bp in list {
                                let file_id =
                                    bp.get("file_id").and_then(|v| v.as_u64()).unwrap_or(0);
                                let line = bp.get("line").and_then(|v| v.as_u64()).unwrap_or(0);
                                lines.push(PromptLine::plain(
                                    format!("file {file_id} line {}", line + 1),
                                    Style::default().fg(COLOR_INFO),
                                ));
                            }
                            state.prompt.set_output(lines);
                        }
                    }
                }
                Err(err) => {
                    state.prompt.set_output(vec![PromptLine::plain(
                        format!("Error: {err}"),
                        Style::default().fg(COLOR_RED),
                    )]);
                }
            }
        }
        "delete" => {
            if let Some(target) = args.get(1) {
                if *target == "all" {
                    let response =
                        client.request(json!({"id": 1, "type": "breakpoints.clear_all"}));
                    set_simple_response(state, response, "Breakpoints cleared.");
                } else if let Ok(id) = target.parse::<u32>() {
                    let response = client.request(json!({
                        "id": 1,
                        "type": "breakpoints.clear_id",
                        "params": { "file_id": id }
                    }));
                    set_simple_response(state, response, "Breakpoint cleared.");
                }
            }
        }
        _ => {
            state.prompt.set_output(vec![PromptLine::plain(
                "Unknown /control command.",
                Style::default().fg(COLOR_RED),
            )]);
        }
    }
    Ok(())
}

pub(super) fn handle_access_command(
    args: Vec<&str>,
    client: &mut ControlClient,
    state: &mut UiState,
) -> anyhow::Result<()> {
    if args.is_empty() {
        open_menu(MenuKind::Access, state);
        return Ok(());
    }
    match args[0] {
        "start" => {
            let response = client.request(json!({"id": 1, "type": "pair.start"}));
            if let Ok(value) = response {
                if let Some(code) = value
                    .get("result")
                    .and_then(|r| r.get("code"))
                    .and_then(|v| v.as_str())
                {
                    state.prompt.set_output(vec![PromptLine::plain(
                        format!("Access code: {code} (valid 5 min)"),
                        Style::default().fg(COLOR_GREEN),
                    )]);
                } else {
                    set_simple_response(state, Ok(value), "Access code generated.");
                }
            }
        }
        "claim" => {
            if let Some(code) = args.get(1) {
                let response = client.request(json!({
                    "id": 1,
                    "type": "pair.claim",
                    "params": { "code": code }
                }));
                if let Ok(value) = response {
                    if let Some(token) = value
                        .get("result")
                        .and_then(|r| r.get("token"))
                        .and_then(|v| v.as_str())
                    {
                        state.prompt.set_output(vec![PromptLine::plain(
                            format!("Token: {token}"),
                            Style::default().fg(COLOR_GREEN),
                        )]);
                    } else {
                        set_simple_response(state, Ok(value), "Claimed.");
                    }
                }
            }
        }
        "list" => {
            let response = client.request(json!({"id": 1, "type": "pair.list"}));
            set_simple_response(state, response, "Tokens:");
        }
        "revoke" => {
            if let Some(id) = args.get(1) {
                let response = client.request(json!({
                    "id": 1,
                    "type": "pair.revoke",
                    "params": { "id": id }
                }));
                set_simple_response(state, response, "Revoked.");
            } else {
                state.prompt.set_output(vec![PromptLine::plain(
                    "Usage: /access revoke <id|all>",
                    Style::default().fg(COLOR_INFO),
                )]);
            }
        }
        _ => {
            state.prompt.set_output(vec![PromptLine::plain(
                "Unknown /access command.",
                Style::default().fg(COLOR_RED),
            )]);
        }
    }
    Ok(())
}

pub(super) fn handle_linking_command(
    args: Vec<&str>,
    client: &mut ControlClient,
    state: &mut UiState,
) -> anyhow::Result<()> {
    if args.is_empty() {
        open_menu(MenuKind::Linking, state);
        return Ok(());
    }
    let settings = state.data.settings.clone().unwrap_or_default();
    match args[0] {
        "enable" | "disable" => {
            let enabled = args[0] == "enable";
            let response = config_set(client, json!({ "mesh.enabled": enabled }));
            set_config_response(state, response, "Saved.");
        }
        "publish" => {
            if let Some(var) = args.get(1) {
                let mut publish = settings.mesh_publish.clone();
                if !publish.iter().any(|v| v == var) {
                    publish.push(var.to_string());
                }
                let response = config_set(client, json!({ "mesh.publish": publish }));
                set_config_response(state, response, "Saved.");
            }
        }
        "subscribe" => {
            if args.len() >= 3 {
                let mut subscribe = settings
                    .mesh_subscribe
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect::<std::collections::BTreeMap<_, _>>();
                subscribe.insert(args[1].to_string(), args[2].to_string());
                let map = subscribe
                    .iter()
                    .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
                    .collect::<serde_json::Map<_, _>>();
                let response = config_set(client, json!({ "mesh.subscribe": map }));
                set_config_response(state, response, "Saved.");
            }
        }
        _ => {
            state.prompt.set_output(vec![PromptLine::plain(
                "Unknown /linking command.",
                Style::default().fg(COLOR_RED),
            )]);
        }
    }
    Ok(())
}

pub(super) fn handle_log_command(
    args: Vec<&str>,
    client: &mut ControlClient,
    state: &mut UiState,
) -> anyhow::Result<()> {
    if args.is_empty() {
        open_menu(MenuKind::Log, state);
        return Ok(());
    }
    if args[0] == "tail" {
        let limit = args
            .get(1)
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(10);
        let response =
            client.request(json!({"id": 1, "type": "events.tail", "params": { "limit": limit }}));
        match response {
            Ok(value) => {
                if let Some(err) = value.get("error").and_then(|v| v.as_str()) {
                    state.prompt.set_output(vec![PromptLine::plain(
                        err.to_string(),
                        Style::default().fg(COLOR_RED),
                    )]);
                } else {
                    let events = parse_events(&value);
                    if events.is_empty() {
                        state.prompt.set_output(vec![PromptLine::plain(
                            "No events.",
                            Style::default().fg(COLOR_INFO),
                        )]);
                    } else {
                        let lines = events
                            .into_iter()
                            .map(|event| {
                                PromptLine::plain(event.label, Style::default().fg(COLOR_INFO))
                            })
                            .collect();
                        state.prompt.set_output(lines);
                    }
                }
            }
            Err(err) => {
                state.prompt.set_output(vec![PromptLine::plain(
                    format!("Error: {err}"),
                    Style::default().fg(COLOR_RED),
                )]);
            }
        }
        return Ok(());
    }
    let response = config_set(client, json!({ "log.level": args[0] }));
    set_config_response(state, response, "Saved.");
    Ok(())
}

pub(super) fn handle_layout_command(args: Vec<&str>, state: &mut UiState) -> anyhow::Result<()> {
    if args.is_empty() {
        let names = state
            .layout
            .iter()
            .map(|p| format!("{:?}", p).to_ascii_lowercase())
            .collect::<Vec<_>>()
            .join(" ");
        state.prompt.set_output(vec![PromptLine::plain(
            format!("Current: {names}"),
            Style::default().fg(COLOR_INFO),
        )]);
        return Ok(());
    }
    let mut panels = Vec::new();
    for arg in args.iter().take(4) {
        if let Some(panel) = PanelKind::parse(arg)
            && !panels.contains(&panel)
        {
            panels.push(panel);
        }
    }
    if !panels.is_empty() {
        while panels.len() < 4 {
            panels.push(PanelKind::Status);
        }
        state.layout = panels;
        state.panel_page = 0;
        state.prompt.set_output(vec![PromptLine::plain(
            "Layout updated.",
            Style::default().fg(COLOR_GREEN),
        )]);
    }
    Ok(())
}

pub(super) fn handle_focus_command(args: Vec<&str>, state: &mut UiState) -> anyhow::Result<()> {
    if let Some(name) = args.first()
        && let Some(panel) = PanelKind::parse(name)
    {
        state.focus = Some(panel);
        state.prompt.set_output(vec![PromptLine::plain(
            format!("Focused {name}."),
            Style::default().fg(COLOR_INFO),
        )]);
    }
    Ok(())
}

pub(super) fn handle_build_command(state: &mut UiState) -> anyhow::Result<()> {
    let Some(root) = state.bundle_root.as_ref() else {
        state.prompt.set_output(vec![PromptLine::plain(
            "Project path required.",
            Style::default().fg(COLOR_RED),
        )]);
        return Ok(());
    };
    // The toolchain is found, not installed: `trust-runtime toolchain install` downloads it.
    let built = crate::native::Toolchain::find()
        .map_err(anyhow::Error::from)
        .and_then(|toolchain| {
            let target = crate::native::Target::this_cpu()
                .ok_or_else(|| anyhow::anyhow!("this computer's CPU runs no program image"))?;
            build_program_image(root, &[], target, &toolchain, false, true)
        });
    match built {
        Ok(report) => {
            state.prompt.set_output(vec![PromptLine::plain(
                format!(
                    "Built {} ({} sources).",
                    crate::native::PROGRAM_IMAGE_FILE,
                    report.sources.len()
                ),
                Style::default().fg(COLOR_GREEN),
            )]);
        }
        Err(err) => {
            state.prompt.set_output(vec![PromptLine::plain(
                format!("Build failed: {err}"),
                Style::default().fg(COLOR_RED),
            )]);
        }
    }
    Ok(())
}

/// `/reload [--accept-broken-bindings]` changes the running program online to the project's program
/// image (`bytecode.reload`, specification 34, "Online change as a request"). With
/// `--accept-broken-bindings` the request accepts the bindings of the runtime's HMI that the new
/// program breaks (specification 39 §16.4 item 6), and the console lists them after the change, one
/// line `broken <file>:<line>: <message>` each, as `ctl install` does (specification 11, "Runtime
/// control audit and debug projection").
pub(super) fn handle_reload_command(
    args: Vec<&str>,
    client: &mut ControlClient,
    state: &mut UiState,
) -> anyhow::Result<()> {
    let accept_broken_bindings = match args.as_slice() {
        [] => false,
        ["--accept-broken-bindings"] => true,
        _ => {
            state.prompt.set_output(vec![PromptLine::plain(
                "Usage: /reload [--accept-broken-bindings]",
                Style::default().fg(COLOR_INFO),
            )]);
            return Ok(());
        }
    };
    let Some(root) = state.bundle_root.as_ref() else {
        state.prompt.set_output(vec![PromptLine::plain(
            "Project path required.",
            Style::default().fg(COLOR_RED),
        )]);
        return Ok(());
    };
    let path = root.join(crate::native::PROGRAM_IMAGE_FILE);
    let bytes = fs::read(&path)?;
    let mut params = json!({ "bytes": BASE64_STANDARD.encode(bytes) });
    if accept_broken_bindings {
        params["accept_broken_bindings"] = json!(true);
    }
    let response = client.request(json!({
        "id": 1,
        "type": "bytecode.reload",
        "params": params
    }));
    set_reload_response(state, &response);
    Ok(())
}

/// Shows the reply to `/reload`: the runtime's refusal, with the command that accepts the broken
/// bindings when the refusal names them (`hmi_bindings_broken`); or `Reloaded.` and one line
/// `broken <file>:<line>: <message>` for each binding of the HMI that the change accepted as broken.
fn set_reload_response(state: &mut UiState, response: &anyhow::Result<serde_json::Value>) {
    if let Some(error) = control_response_error(response) {
        let mut lines = vec![PromptLine::plain(error, Style::default().fg(COLOR_RED))];
        let code = response
            .as_ref()
            .ok()
            .and_then(|reply| reply.get("error_code"))
            .and_then(serde_json::Value::as_str);
        if code == Some("hmi_bindings_broken") {
            lines.push(PromptLine::plain(
                "To change the program anyway: /reload --accept-broken-bindings",
                Style::default().fg(COLOR_INFO),
            ));
        }
        state.prompt.set_output(lines);
        return;
    }
    let mut lines = vec![PromptLine::plain(
        "Reloaded.",
        Style::default().fg(COLOR_GREEN),
    )];
    let broken = response
        .as_ref()
        .ok()
        .and_then(|reply| reply.pointer("/result/broken"))
        .and_then(serde_json::Value::as_array);
    for binding in broken.into_iter().flatten() {
        let text = |member: &str| {
            binding.get(member).map_or_else(String::new, |value| {
                value
                    .as_str()
                    .map_or_else(|| value.to_string(), str::to_string)
            })
        };
        lines.push(PromptLine::plain(
            format!(
                "broken {}:{}: {}",
                text("file"),
                text("line"),
                text("message")
            ),
            Style::default().fg(COLOR_AMBER),
        ));
    }
    state.prompt.set_output(lines);
}
