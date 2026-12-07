use super::*;

mod panels;

pub(super) fn render_ui(
    area: Rect,
    frame: &mut ratatui::Frame<'_>,
    state: &UiState,
    no_input: bool,
) {
    // The rows that the prompt panel's text wraps to, and its input line (specification 11, the
    // terminal console contract).
    let rows = prompt_rows(&prompt_lines(state), area.width);
    let mut prompt_height = u16::try_from(rows + 1).unwrap_or(u16::MAX);
    let is_menu = matches!(
        state.prompt.mode,
        PromptMode::SettingsSelect
            | PromptMode::Menu(_)
            | PromptMode::IoSelect(_)
            | PromptMode::IoValueSelect
    );
    let max_prompt = if is_menu { 14 } else { 8 };
    if prompt_height < 3 {
        prompt_height = 3;
    }
    if prompt_height > max_prompt {
        prompt_height = max_prompt;
    }
    let min_panel_height = 8;
    if prompt_height + min_panel_height >= area.height {
        prompt_height = area.height.saturating_sub(min_panel_height).max(3);
    }
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(area.height.saturating_sub(prompt_height)),
            Constraint::Length(prompt_height),
        ])
        .split(area);
    render_panels(layout[0], frame, state);
    render_prompt(layout[1], frame, state, no_input);
}

pub(super) fn render_panels(area: Rect, frame: &mut ratatui::Frame<'_>, state: &UiState) {
    if let Some(panel) = state.focus {
        panels::render_panel(area, frame, state, panel, true);
        return;
    }
    let width = area.width;
    let panels = state.layout.as_slice();
    if width >= 120 && panels.len() >= 4 {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(area);
        let left = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(cols[0]);
        let right = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(cols[1]);
        panels::render_panel(left[0], frame, state, panels[0], false);
        panels::render_panel(right[0], frame, state, panels[1], false);
        panels::render_panel(left[1], frame, state, panels[2], false);
        panels::render_panel(right[1], frame, state, panels[3], false);
        return;
    }

    if width >= 80 {
        let pages = panels.len().div_ceil(2);
        let page = state.panel_page % pages.max(1);
        let start = page * 2;
        let stack = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(area);
        if let Some(panel) = panels.get(start) {
            panels::render_panel(stack[0], frame, state, *panel, false);
        }
        if let Some(panel) = panels.get(start + 1) {
            panels::render_panel(stack[1], frame, state, *panel, false);
        }
        return;
    }

    let panel = panels
        .get(state.panel_page % panels.len().max(1))
        .copied()
        .unwrap_or(PanelKind::Status);
    panels::render_panel(area, frame, state, panel, false);
}

pub(super) fn render_prompt(
    area: Rect,
    frame: &mut ratatui::Frame<'_>,
    state: &UiState,
    no_input: bool,
) {
    let output_height = area.height.saturating_sub(1);
    let output_area = Rect {
        x: area.x,
        y: area.y,
        width: area.width,
        height: output_height,
    };
    let lines = fitted(prompt_lines(state), area.width, output_height);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), output_area);

    let prompt_area = Rect {
        x: area.x,
        y: area.y + output_height,
        width: area.width,
        height: 1,
    };
    if no_input {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "Read-only mode",
                Style::default().fg(COLOR_INFO),
            ))),
            prompt_area,
        );
        return;
    }
    if state.prompt.active {
        let prompt = Line::from(vec![
            Span::styled(
                "> ",
                Style::default().fg(COLOR_TEAL).add_modifier(Modifier::BOLD),
            ),
            Span::raw(state.prompt.input.clone()),
        ]);
        frame.render_widget(
            Paragraph::new(prompt).style(Style::default().bg(COLOR_PROMPT_BG)),
            prompt_area,
        );
        frame.set_cursor_position((
            prompt_area.x + 2 + state.prompt.cursor as u16,
            prompt_area.y,
        ));
    } else {
        let hint = Line::from(Span::styled(
            "Press / to type command",
            Style::default()
                .fg(COLOR_INFO)
                .add_modifier(Modifier::DIM)
                .bg(COLOR_PROMPT_BG),
        ));
        frame.render_widget(
            Paragraph::new(hint).style(Style::default().bg(COLOR_PROMPT_BG)),
            prompt_area,
        );
    }
}

/// The text of the prompt panel: up to three alerts, then the prompt's output.
fn prompt_lines(state: &UiState) -> Vec<Line<'_>> {
    state
        .alerts
        .iter()
        .take(3)
        .chain(state.prompt.output.iter())
        .map(prompt_line_to_line)
        .collect()
}

/// The rows that `lines` take in the prompt panel, wrapped at `width` as the panel draws them.
fn prompt_rows(lines: &[Line<'_>], width: u16) -> usize {
    Paragraph::new(lines.to_vec())
        .wrap(Wrap { trim: true })
        .line_count(width)
}

/// `lines` as the prompt panel shows them in `rows` rows of `width`: all of them when they fit;
/// otherwise the first lines that fit in all rows but the last, and in that row how many lines it
/// leaves out, so that the panel never cuts its text unseen (specification 11, the terminal
/// console contract). When not even the first line fits, the panel shows what it can of it.
fn fitted(lines: Vec<Line<'_>>, width: u16, rows: u16) -> Vec<Line<'_>> {
    let rows = usize::from(rows);
    if rows < 2 || prompt_rows(&lines, width) <= rows {
        return lines;
    }
    let mut used = 0;
    let shown = lines
        .iter()
        .take_while(|line| {
            used += prompt_rows(std::slice::from_ref(*line), width);
            used < rows
        })
        .count();
    if shown == 0 {
        return lines;
    }
    let left = lines.len() - shown;
    let mut fitted: Vec<Line<'_>> = lines.into_iter().take(shown).collect();
    fitted.push(Line::from(Span::styled(
        format!("… {left} more {}", if left == 1 { "line" } else { "lines" }),
        Style::default().fg(COLOR_INFO),
    )));
    fitted
}
