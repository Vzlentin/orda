//! The agent view: its name and its model, then its todos, its answer and its prompt, each after a label. A string
//! answer shows with its marks, and the prompt shows as typed.

use ratatui::Frame;
use ratatui::layout::{Position, Rect, Size};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use serde_json::{Map, Value};
use unicode_width::UnicodeWidthStr;

use super::marks::{self, Marked};
use super::{MUTED, TEXT, color};
use crate::model::agent::{AgentView, Answer, Scroll};

/// The key line of the agent view.
const KEYS: &str = "↑↓ scroll · o open in Pi, beside Orda · esc up";

/// The key line of the agent view below 60 columns.
const SHORT_KEYS: &str = "↑↓ scroll · o open in Pi · esc up";

/// The key line of the agent view, in its short form when `short`.
pub fn keys(short: bool) -> &'static str {
    if short { SHORT_KEYS } else { KEYS }
}

/// The columns of a label, with the spaces after it.
const LABEL: usize = 9;

/// The columns that the fields of an object and the items of a list go in under their key.
const STEP: usize = 2;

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

/// The rows of `agent` in a terminal of `terminal`: the first row that shows, and the rows that do not fit. A terminal
/// with no body gives none.
pub fn shown(agent: &AgentView, terminal: Size) -> (usize, usize) {
    super::body(Rect::from((Position::ORIGIN, terminal))).map_or((0, 0), |body| {
        let over = lines(agent, usize::from(body.width))
            .len()
            .saturating_sub(usize::from(body.height));
        (first_row(agent.scroll, over), over)
    })
}

/// The first row that shows at the scroll `scroll`, with `over` rows that do not fit: it stops when the last line
/// shows, and the last rows follow the end.
fn first_row(scroll: Scroll, over: usize) -> usize {
    match scroll {
        Scroll::Row(row) => row.min(over),
        Scroll::Last => over,
    }
}

/// Draws the lines of `agent` in `area`, from the first row that shows.
pub fn draw(frame: &mut Frame, area: Rect, agent: &AgentView) {
    let lines = lines(agent, usize::from(area.width));
    let over = lines.len().saturating_sub(usize::from(area.height));

    for (line, y) in lines
        .into_iter()
        .skip(first_row(agent.scroll, over))
        .zip(area.top()..area.bottom())
    {
        frame.render_widget(line, Rect::new(area.x, y, area.width, 1));
    }
}

/// The lines of `agent` in `width` columns: its name, a blank line, then its todos, its answer and its prompt, each
/// after its label. Each text wraps in the room after the labels, and no text is cut.
fn lines(agent: &AgentView, width: usize) -> Vec<Line<'static>> {
    let room = width.saturating_sub(LABEL).max(1);
    let mut lines = name(agent, width);
    lines.push(Line::default());

    for (index, todo) in agent.todos.iter().enumerate() {
        let symbol = todo.mark.symbol();
        let rest = format!(" {} ", todo.id);
        let at = symbol.width() + rest.width();
        let pad = " ".repeat(at);

        for (row, part) in parts(&todo.text, room.saturating_sub(at).max(1))
            .into_iter()
            .enumerate()
        {
            let spans = if row == 0 {
                vec![
                    Span::styled(symbol, color(todo.mark)),
                    Span::raw(format!("{rest}{part}")),
                ]
            } else {
                vec![Span::raw(format!("{pad}{part}"))]
            };
            let label = if index == 0 && row == 0 { "todos" } else { "" };
            lines.push(field(label, spans));
        }
    }

    let answer = match &agent.answer {
        Some(Answer::Text(text)) => marks::marked(text.lines(), room),
        Some(Answer::Json(value)) => json(value, room),
        None => Vec::new(),
    };
    let prompt = agent
        .prompt
        .as_deref()
        .map_or_else(Vec::new, |prompt| marks::typed(prompt.lines(), room));

    for (label, mut rows) in [("answer", answer), ("prompt", prompt)] {
        while rows
            .last()
            .is_some_and(|row| line_text(row).trim().is_empty())
        {
            rows.pop();
        }
        for (at, row) in rows.into_iter().enumerate() {
            lines.push(field(if at == 0 { label } else { "" }, row.spans));
        }
    }

    lines
}

/// The name of `agent` in bold, with its model at the end of the line when it fits after two spaces. A name that does
/// not fit wraps, with no model.
fn name(agent: &AgentView, width: usize) -> Vec<Line<'static>> {
    let bold = Style::new().fg(TEXT).add_modifier(Modifier::BOLD);
    let used = agent.name.width() + agent.model.width();

    if agent.model.is_empty() || used + 2 > width {
        return marks::wrapped(&agent.name, width)
            .into_iter()
            .map(|row| Line::styled(row, bold))
            .collect();
    }

    vec![Line::from(vec![
        Span::styled(agent.name.clone(), bold),
        Span::raw(" ".repeat(width - used)),
        Span::styled(agent.model.clone(), Style::new().fg(MUTED)),
    ])]
}

/// The rows of the JSON `value` in `room` columns: an object as its fields, a list as its items, and another value as
/// JSON.
fn json(value: &Value, room: usize) -> Vec<Line<'static>> {
    let mut rows = Vec::new();

    match value {
        Value::Object(fields) if !fields.is_empty() => object(fields, "", 0, room, &mut rows),
        Value::Array(items) if !items.is_empty() => list(items, "", 0, room, &mut rows),
        value => rows.extend(hang_rows("", &value.to_string(), room)),
    }

    rows
}

/// Adds to `rows` the fields of an object at the column `at` of `room` columns, with `first` in place of the pad of
/// the first row: one row `key: value` for each field, with the value on the next row, `STEP` columns in, when
/// `key: ` takes more than half of the room. A list or an object that is not empty comes after `key:`, `STEP` columns
/// in.
fn object(
    fields: &Map<String, Value>,
    first: &str,
    at: usize,
    room: usize,
    rows: &mut Vec<Line<'static>>,
) {
    let pad = " ".repeat(at);
    let inner = " ".repeat(at + STEP);

    for (index, (key, value)) in fields.iter().enumerate() {
        let start = if index == 0 { first } else { &pad };

        match value {
            Value::Object(fields) if !fields.is_empty() => {
                rows.extend(hang_rows(start, &format!("{key}:"), room));
                object(fields, &inner, at + STEP, room, rows);
            }
            Value::Array(items) if !items.is_empty() => {
                rows.extend(hang_rows(start, &format!("{key}:"), room));
                list(items, &inner, at + STEP, room, rows);
            }
            value => {
                let head = format!("{key}: ");

                if head.width() * 2 > room.saturating_sub(at) {
                    rows.extend(hang_rows(start, &format!("{key}:"), room));
                    rows.extend(hang_rows(&inner, &scalar(value), room));
                } else {
                    rows.extend(hang_rows(&format!("{start}{head}"), &scalar(value), room));
                }
            }
        }
    }
}

/// Adds to `rows` the items of a list at the column `at` of `room` columns, each after `- `, with `first` in place of
/// the pad of the first row. A list or an object that is not empty starts after `- `, and its next rows are `STEP`
/// columns in.
fn list(items: &[Value], first: &str, at: usize, room: usize, rows: &mut Vec<Line<'static>>) {
    let pad = " ".repeat(at);

    for (index, item) in items.iter().enumerate() {
        let head = format!("{}- ", if index == 0 { first } else { &pad });

        match item {
            Value::Object(fields) if !fields.is_empty() => {
                object(fields, &head, at + STEP, room, rows);
            }
            Value::Array(items) if !items.is_empty() => list(items, &head, at + STEP, room, rows),
            item => rows.extend(hang_rows(&head, &scalar(item), room)),
        }
    }
}

/// The text of a JSON value that has no fields to show: a string as it is, another value as JSON, such as `[]`.
fn scalar(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        value => value.to_string(),
    }
}

/// `text` in rows of `room` columns, after `first` on the first row and after as many spaces as `first` has columns on
/// the next rows: each line of `text` wraps in the columns after `first`.
fn hang_rows(first: &str, text: &str, room: usize) -> Vec<Line<'static>> {
    let pad = " ".repeat(Marked::plain(first).width());
    let width = room.max(pad.len() + 1);
    let mut lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        lines.push("");
    }

    lines
        .into_iter()
        .enumerate()
        .flat_map(|(index, line)| {
            let lead = if index == 0 { first } else { &pad };
            Marked::plain(&format!("{lead}{line}")).rows(lead, width)
        })
        .collect()
}

/// The text of the spans of `line`.
fn line_text(line: &Line) -> String {
    line.spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

/// The parts of `text` in `width` columns, as `marks::wrapped` gives them, and an empty text gives one empty part.
fn parts(text: &str, width: usize) -> Vec<String> {
    let parts = marks::wrapped(text, width);

    if parts.is_empty() {
        vec![String::new()]
    } else {
        parts
    }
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
