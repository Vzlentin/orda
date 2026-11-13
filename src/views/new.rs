//! The new screen: the line of a new work item, the list of the work items of the project, and what starts on the work
//! item.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::home::Columns;
use super::{ACCENT, BACKGROUND, MUTED, TEXT, cut, cut_spans, tail};
use crate::model::Model;
use crate::model::new::{NewView, Row, Section, With};

/// The key line of the new screen, in its short form when `short`. `enter` starts an agent, and opens the map before
/// the run of a workflow or of a custom chain. Typing only writes the work item, so the long form names it only while
/// the work item has the focus.
pub fn keys(view: &NewView, short: bool) -> String {
    let enter = match view.with {
        With::Parley | With::Khan => "start",
        With::Workflow(_) | With::Custom => "map",
    };
    let keys = format!("tab · enter {enter} · esc back");

    match (short, view.focus) {
        (true, _) => keys,
        (false, Section::Item) => format!("type, or ↑↓ · {keys}"),
        (false, Section::With) => format!("↑↓ · {keys}"),
    }
}

/// The columns before the rows of the work items and of `with`.
const INDENT: u16 = 2;

/// What comes before the typed work item.
const PROMPT: &str = "› ";

/// What comes after the typed work item.
const CARET: &str = "▏";

/// The left part of the top line: `new` in bold.
pub fn top() -> Line<'static> {
    Line::styled("new", Style::new().fg(TEXT).add_modifier(Modifier::BOLD))
}

/// The heading of `section`: bold `#ffffff` when it has the focus of `view`, else muted.
fn heading(view: &NewView, section: Section, text: &'static str) -> Line<'static> {
    let style = if view.focus == section {
        Style::new().fg(TEXT).add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(MUTED)
    };

    Line::styled(text, style)
}

/// Draws `view` of `model` in `area`: the heading `work item`, the typed line, the work items, a blank line, then the
/// heading `with` and its entries. The descriptions of `with` start at one column: after the widest name and two
/// spaces, and not before the titles of the work items. The work items scroll to keep the selected one in view, and
/// `with` keeps its rows under them. The selected row of each section has the selected background.
pub fn draw(frame: &mut Frame, area: Rect, model: &Model, view: &NewView, wide: bool) {
    let items = model.items();
    let cursor = view.cursor(&items);
    let width = area.width.saturating_sub(INDENT);
    let marked = items.iter().map(|item| (Some(item.mark()), item.what()));
    let columns = Columns::new(width, wide, marked);
    let mut rows = area.top()..area.bottom();
    let mut put = |line: Line<'static>, indent: u16, selected: bool| {
        let Some(y) = rows.next() else { return };
        let row = Rect::new(area.x, y, area.width, 1);
        let inside = Rect::new(area.x + indent, y, area.width.saturating_sub(indent), 1);

        frame.render_widget(line, inside);
        if selected {
            frame
                .buffer_mut()
                .set_style(row, Style::new().bg(BACKGROUND));
        }
    };

    put(heading(view, Section::Item, "work item"), 0, false);
    let room = usize::from(area.width).saturating_sub(PROMPT.width() + CARET.width());
    let typed = Line::from(vec![
        Span::styled(PROMPT, Style::new().fg(MUTED)),
        Span::raw(tail(&view.text, room)),
        Span::styled(CARET, Style::new().fg(ACCENT)),
    ]);
    put(typed, 0, cursor.is_none());

    // The heading, the typed line, a blank line, the heading of `with` and its entries keep their rows.
    let withs = view.rows();
    let fixed = 4 + withs.len();
    let shown = usize::from(area.height).saturating_sub(fixed);
    let first = cursor.map_or(0, |cursor| (cursor + 1).saturating_sub(shown));

    for (index, item) in items.iter().enumerate().skip(first).take(shown) {
        let place = item.place().map(|place| (place.to_owned(), MUTED));
        let line = columns.row(Some(item.mark()), item.what(), item.title(), place);
        put(line, INDENT, cursor == Some(index));
    }

    put(Line::default(), 0, false);
    put(heading(view, Section::With, "with"), 0, false);

    let widest = withs.iter().filter_map(|row| match row {
        Row::One { with, .. } => Some(with.name().width()),
        Row::Others(_) => None,
    });
    let field = columns.before().max(widest.max().unwrap_or(0) + 2);

    for row in &withs {
        let selected = row.contains(&view.with);
        let line = match row {
            Row::One { with, about } => {
                let name = with.name().to_owned();
                let about = cut(about, usize::from(width).saturating_sub(field), true);
                let pad = " ".repeat(field - name.width());
                Line::from(vec![
                    Span::raw(name),
                    Span::raw(pad),
                    Span::styled(about, Style::new().fg(MUTED)),
                ])
            }
            Row::Others(others) => Line::from(cut_spans(
                others_spans(others, selected.then_some(view.with.name())),
                usize::from(width),
                true,
            )),
        };
        put(line, INDENT, selected);
    }
}

/// The row of the other workflows: their names joined with ` · `. When `picked` is one of them, its name is bold
/// `#ffffff`, and the other names and the dots are muted.
fn others_spans(others: &[String], picked: Option<&str>) -> Vec<Span<'static>> {
    let mut spans = Vec::new();

    for (index, name) in others.iter().enumerate() {
        let style = match picked {
            None => Style::new(),
            Some(picked) if picked == name => Style::new().fg(TEXT).add_modifier(Modifier::BOLD),
            Some(_) => Style::new().fg(MUTED),
        };

        if index > 0 {
            spans.push(Span::styled(
                " · ",
                picked.map_or(Style::new(), |_| Style::new().fg(MUTED)),
            ));
        }
        spans.push(Span::styled(name.clone(), style));
    }

    spans
}
