use super::menu_nav::open_menu;
use super::*;

pub(super) struct ConfigSetResult {
    pub(super) ok: bool,
    pub(super) restart_required: bool,
    pub(super) error: Option<String>,
}
pub(super) fn config_set(client: &mut ControlClient, params: serde_json::Value) -> ConfigSetResult {
    let response = client.request(json!({"id": 1, "type": "config.set", "params": params}));
    if let Ok(value) = response {
        if let Some(err) = value.get("error").and_then(|v| v.as_str()) {
            return ConfigSetResult {
                ok: false,
                restart_required: false,
                error: Some(err.to_string()),
            };
        }
        let restart_required = value
            .get("result")
            .and_then(|r| r.get("restart_required"))
            .and_then(|v| v.as_array())
            .map(|arr| !arr.is_empty())
            .unwrap_or(false);
        return ConfigSetResult {
            ok: true,
            restart_required,
            error: None,
        };
    }
    ConfigSetResult {
        ok: false,
        restart_required: false,
        error: Some("request failed".to_string()),
    }
}

pub(super) fn set_config_response(state: &mut UiState, result: ConfigSetResult, success: &str) {
    if !result.ok {
        state.prompt.set_output(vec![PromptLine::plain(
            result.error.unwrap_or_else(|| "error".into()),
            Style::default().fg(COLOR_RED),
        )]);
        return;
    }
    if result.restart_required {
        open_menu(MenuKind::Restart, state);
    } else {
        state.prompt.set_output(vec![PromptLine::plain(
            success,
            Style::default().fg(COLOR_GREEN),
        )]);
    }
}

pub(super) fn set_simple_response(
    state: &mut UiState,
    response: anyhow::Result<serde_json::Value>,
    success: &str,
) {
    if let Some(error) = control_response_error(&response) {
        state.prompt.set_output(vec![PromptLine::plain(
            error,
            Style::default().fg(COLOR_RED),
        )]);
    } else {
        state.prompt.set_output(vec![PromptLine::plain(
            success.to_string(),
            Style::default().fg(COLOR_GREEN),
        )]);
    }
}

pub(super) fn control_response_error(
    response: &anyhow::Result<serde_json::Value>,
) -> Option<String> {
    match response {
        Ok(value) => {
            if let Some(error) = value.get("error").and_then(|value| value.as_str()) {
                return Some(error.to_string());
            }
            (value.get("ok").and_then(|value| value.as_bool()) == Some(false))
                .then(|| "request rejected".to_string())
        }
        Err(error) => Some(format!("Error: {error}")),
    }
}

/// Writes the setting that the console changed into the project's `runtime.toml` under `root`:
/// `value` at `key`, a dotted name such as `resource.cycle_interval_ms`, with every other line and
/// comment kept (specification 11, the `trust-runtime ui` console). A file that the runtime would
/// not load is not written.
pub(super) fn update_runtime_toml(root: &Path, key: &str, value: &str) -> anyhow::Result<()> {
    let path = root.join("runtime.toml");
    let text = fs::read_to_string(&path)?;
    let output = runtime_toml_with_setting(&text, key, value)?;
    crate::config::validate_runtime_toml_text(&output)
        .map_err(|err| anyhow::anyhow!(err.to_string()))?;
    fs::write(&path, output)?;
    Ok(())
}

/// `text` with `value` at the dotted `key`, as `edit_runtime_toml_keys` writes a key: every other
/// line and comment stays, a replaced value keeps the comment after it, and a missing table is
/// created. `value` is a Boolean or a whole number where it reads as one, and otherwise text.
pub(super) fn runtime_toml_with_setting(
    text: &str,
    key: &str,
    value: &str,
) -> anyhow::Result<String> {
    let (section, key) = key
        .rsplit_once('.')
        .ok_or_else(|| anyhow::anyhow!("invalid toml path: {key} names no table"))?;
    let setting = crate::config::RuntimeTomlValue {
        section: section.to_owned(),
        key: key.to_owned(),
        value: serde_json::to_value(parse_toml_value(value))?,
    };
    crate::config::edit_runtime_toml_keys(text, &[setting], &[])
        .map_err(|err| anyhow::anyhow!(err.to_string()))
}

pub(super) fn parse_toml_value(value: &str) -> toml::Value {
    let trimmed = value.trim();
    if trimmed.eq_ignore_ascii_case("true") {
        return toml::Value::Boolean(true);
    }
    if trimmed.eq_ignore_ascii_case("false") {
        return toml::Value::Boolean(false);
    }
    if let Ok(number) = trimmed.parse::<i64>() {
        return toml::Value::Integer(number);
    }
    toml::Value::String(trimmed.to_string())
}

pub(super) fn parse_bool_value(value: &str) -> Option<bool> {
    let trimmed = value.trim().to_ascii_lowercase();
    match trimmed.as_str() {
        "true" | "1" | "yes" | "on" | "enable" | "enabled" => Some(true),
        "false" | "0" | "no" | "off" | "disable" | "disabled" => Some(false),
        _ => None,
    }
}

pub(super) fn is_bool_value(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.eq_ignore_ascii_case("true") || trimmed.eq_ignore_ascii_case("false") {
        return true;
    }
    matches!(trimmed, "Bool(true)" | "Bool(false)")
}
