//! The agent view: its name and its model, then its prompt, its todos and its answer, each after a label.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::{MUTED, TEXT, color, cut, cut_spans};
use crate::model::agent::AgentView;

/// The key line of the agent view.
pub const KEYS: &str = "o open in Pi, beside Orda · esc up";

/// The columns of a label, with the spaces after it.
const LABEL: usize = 9;

/// The left part of the top line, in `width` columns: its first word in bold, and the others after ` › `.
pub fn path(agent: &AgentView, width: usize) -> Line<'static> {
    match agent.path.split_first() {
        Some((first, rest)) => super::path(first, rest, width),
        None => Line::default(),
    }
}

/// The right part of the top line, with none when `short`: the mark and the first part in the color of the mark, then
/// the other parts, muted.
pub fn status(agent: &AgentView, short: bool) -> Vec<Span<'static>> {
    if short {
        return Vec::new();
    }
    let mut parts = agent.status.iter();
    let first = match parts.next() {
        Some(part) => format!("{} {part}", agent.mark.symbol()),
        None => agent.mark.symbol().to_owned(),
    };

    [Span::styled(first, color(agent.mark))]
        .into_iter()
        .chain(parts.map(|part| Span::styled(part.clone(), Style::new().fg(MUTED))))
        .collect()
}

/// Draws `agent` in `area`: its name in bold with its model at the end of the line, a blank line, then its prompt, its
/// todos and the lines of its answer, as many as fit. A text that is wider than its room is cut with `…`.
pub fn draw(frame: &mut Frame, area: Rect, agent: &AgentView) {
    let width = usize::from(area.width);
    let room = width.saturating_sub(LABEL);
    let mut lines = vec![name(agent, width), Line::default()];

    let prompt = agent.prompt.lines().next().unwrap_or_default();
    lines.push(field("prompt", vec![Span::raw(cut(prompt, room, true))]));

    for (index, todo) in agent.todos.iter().enumerate() {
        let spans = vec![
            Span::styled(todo.mark.symbol(), color(todo.mark)),
            Span::raw(format!(" {} {}", todo.id, todo.text)),
        ];
        let label = if index == 0 { "todos" } else { "" };
        lines.push(field(label, cut_spans(spans, room, true)));
    }

    if let Some(answer) = &agent.answer {
        for (index, line) in answer.lines().enumerate() {
            let label = if index == 0 { "answer" } else { "" };
            lines.push(field(label, vec![Span::raw(cut(line, room, true))]));
        }
    }

    for (line, y) in lines.into_iter().zip(area.top()..area.bottom()) {
        frame.render_widget(line, Rect::new(area.x, y, area.width, 1));
    }
}

/// The name of `agent` in bold, with its model at the end of the line when it fits after two spaces.
fn name(agent: &AgentView, width: usize) -> Line<'static> {
    let name = cut(&agent.name, width, true);
    let used = name.width() + agent.model.width();
    let mut spans = vec![Span::styled(
        name,
        Style::new().fg(TEXT).add_modifier(Modifier::BOLD),
    )];

    if !agent.model.is_empty() && used + 2 <= width {
        spans.extend([
            Span::raw(" ".repeat(width - used)),
            Span::styled(agent.model.clone(), Style::new().fg(MUTED)),
        ]);
    }

    Line::from(spans)
}

/// The line of `value` after `label` in the muted color, in a column of `LABEL` columns.
fn field(label: &str, value: Vec<Span<'static>>) -> Line<'static> {
    let mut spans = vec![Span::styled(
        format!("{label:LABEL$}"),
        Style::new().fg(MUTED),
    )];
    spans.extend(value);
    Line::from(spans)
}
