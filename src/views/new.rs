//! The new screen: the line of a new work item, the list of the work items of the project, or why the host does not
//! serve them, and what starts on the work item.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::home::Columns;
use super::{ACCENT, BACKGROUND, ERROR, MUTED, TEXT, cut, cut_spans, tail};
use crate::model::new::{NewView, Row, Section, With};
use crate::model::{HomeLine, Model};

/// The key line of the new screen, in its short form when `short`. `enter` starts an agent, opens the map before the
/// run of a workflow, which the line names, or opens the empty map of `custom`. The line then names what `enter` works
/// on: `on text` while the typed line is not empty, else `on item` for the selected work item. When `enter` starts
/// nothing on the selection (`Model::enter_starts`), the line has no `enter`. Typing only writes the work item, so the
/// long form names it only while the work item has the focus.
pub fn keys(model: &Model, view: &NewView, short: bool) -> String {
    let enter = match &view.with {
        With::Parley | With::Khan => "start".to_owned(),
        With::Workflow(name) => format!("map of {name}"),
        With::Custom => "empty map".to_owned(),
    };
    let items = model.items();
    let item = view.cursor(&items).map(|index| &items[index]);
    let on = match item {
        _ if !view.text.is_empty() => " on text",
        Some(_) => " on item",
        None => "",
    };
    let keys = if model.enter_starts(view) {
        format!("tab · enter {enter}{on} · esc back")
    } else {
        "tab · esc back".to_owned()
    };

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

/// What comes before a selection that does not have the focus.
const PICKED: &str = "▸";

/// How a row of the new screen shows the selection.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pick {
    /// Not selected.
    No,
    /// Selected, with the focus: the selected background.
    Focus,
    /// Selected, with the focus in the other section: `▸` in the accent color.
    Other,
}

impl Pick {
    /// The pick of a row that is `selected`, in a section that has the focus when `focus`.
    fn of(selected: bool, focus: bool) -> Pick {
        match (selected, focus) {
            (false, _) => Pick::No,
            (true, true) => Pick::Focus,
            (true, false) => Pick::Other,
        }
    }
}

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

/// Draws `view` of `model` in `area`: the heading `work item`, the typed line, the work items, or one muted row of why
/// the host does not serve the store, a blank line, then the heading `with` and its entries. The descriptions of
/// `with`, and the errors of the scripts with a bad meta in the error color, start at one column: after the widest name
/// and two spaces, and not before the titles of the work items. The work items scroll to keep the selected one in
/// view, and `with` keeps its rows under them. Only the selected row of the section of the focus has the selected
/// background. The selected row of the other section has `▸` in the accent color at its first column, except the typed
/// line: with no `▸` on a work item, the typed line is the work item.
pub fn draw(frame: &mut Frame, area: Rect, model: &Model, view: &NewView, wide: bool) {
    let items = model.items();
    let cursor = view.cursor(&items);
    let width = area.width.saturating_sub(INDENT);
    let lines: Vec<HomeLine> = items.iter().map(|item| HomeLine::Item(item.item)).collect();
    let columns = Columns::new(
        width,
        wide,
        lines.iter().map(|line| (Some(line.mark()), line.what())),
    );
    let mut rows = area.top()..area.bottom();
    let on_item = view.focus == Section::Item;
    let mut put = |line: Line<'static>, indent: u16, pick: Pick| {
        let Some(y) = rows.next() else { return };
        let row = Rect::new(area.x, y, area.width, 1);
        let inside = Rect::new(area.x + indent, y, area.width.saturating_sub(indent), 1);

        frame.render_widget(line, inside);
        match pick {
            Pick::No => {}
            Pick::Focus => {
                frame
                    .buffer_mut()
                    .set_style(row, Style::new().bg(BACKGROUND));
            }
            Pick::Other => {
                let mark = Rect::new(area.x, y, indent.min(area.width), 1);
                frame.render_widget(Span::styled(PICKED, Style::new().fg(ACCENT)), mark);
            }
        }
    };

    put(heading(view, Section::Item, "work item"), 0, Pick::No);
    let room = usize::from(area.width).saturating_sub(PROMPT.width() + CARET.width());
    let typed = Line::from(vec![
        Span::styled(PROMPT, Style::new().fg(MUTED)),
        Span::raw(tail(&view.text, room)),
        Span::styled(CARET, Style::new().fg(ACCENT)),
    ]);
    let typed_pick = if on_item && cursor.is_none() {
        Pick::Focus
    } else {
        Pick::No
    };
    put(typed, 0, typed_pick);

    // The heading, the typed line, a blank line, the heading of `with` and its entries keep their rows.
    let withs = view.rows();
    let fixed = 4 + withs.len();
    let shown = usize::from(area.height).saturating_sub(fixed);
    let first = cursor.map_or(0, |cursor| (cursor + 1).saturating_sub(shown));

    if let Some(unserved) = model.unserved() {
        let text = cut(&unserved.to_string(), usize::from(width), true);
        put(Line::styled(text, Style::new().fg(MUTED)), INDENT, Pick::No);
    } else {
        for (index, line) in lines.iter().enumerate().skip(first).take(shown) {
            let line = columns.line(*line, None, model.zone());
            put(line, INDENT, Pick::of(cursor == Some(index), on_item));
        }
    }

    put(Line::default(), 0, Pick::No);
    put(heading(view, Section::With, "with"), 0, Pick::No);

    let widest = withs.iter().filter_map(|row| match row {
        Row::One { with, .. } => Some(with.name().width()),
        Row::Bad { workflow, .. } => Some(workflow.width()),
        Row::Others(_) => None,
    });
    let field = columns.before().max(widest.max().unwrap_or(0) + 2);

    for row in &withs {
        let selected = row.contains(&view.with);
        let line = match row {
            Row::One { with, about } => described(with.name(), about, MUTED, field, width),
            Row::Bad { workflow, error } => described(workflow, error, ERROR, field, width),
            Row::Others(others) => Line::from(cut_spans(
                others_spans(others, selected.then_some(view.with.name())),
                usize::from(width),
                true,
            )),
        };
        put(line, INDENT, Pick::of(selected, !on_item));
    }
}

/// The row of `name` and its text `about` in `color`, which starts at the column `field`, cut to `width`.
fn described(name: &str, about: &str, color: Color, field: usize, width: u16) -> Line<'static> {
    let about = cut(about, usize::from(width).saturating_sub(field), true);
    let pad = " ".repeat(field.saturating_sub(name.width()));

    Line::from(vec![
        Span::raw(name.to_owned()),
        Span::raw(pad),
        Span::styled(about, Style::new().fg(color)),
    ])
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
