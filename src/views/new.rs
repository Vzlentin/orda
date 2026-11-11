//! The new screen: the line of a new work item, the list of the work items of the project, and what starts on the work
//! item.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::home::Columns;
use super::{ACCENT, BACKGROUND, MUTED, TEXT, cut, tail};
use crate::model::Model;
use crate::model::new::{NewView, Section, WITH};

/// The key line of the new screen.
pub const KEYS: &str = "type, or ↑↓ · tab · enter";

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
/// heading `with` and its entries. The work items scroll to keep the selected one in view, and `with` keeps its rows
/// under them. The selected row of each section has the selected background.
pub fn draw(frame: &mut Frame, area: Rect, model: &Model, view: &NewView, wide: bool) {
    let items = model.items();
    let cursor = view.cursor(&items);
    let width = area.width.saturating_sub(INDENT);
    let columns = Columns::new(width, wide, items.iter().map(|item| item.what()));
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
    let fixed = 4 + WITH.len();
    let shown = usize::from(area.height).saturating_sub(fixed);
    let first = cursor.map_or(0, |cursor| (cursor + 1).saturating_sub(shown));

    for (index, item) in items.iter().enumerate().skip(first).take(shown) {
        let place = item.place().map(|place| (place.to_owned(), MUTED));
        let line = columns.row(item.mark(), item.what(), item.title(), place);
        put(line, INDENT, cursor == Some(index));
    }

    put(Line::default(), 0, false);
    put(heading(view, Section::With, "with"), 0, false);

    for with in WITH {
        let name = with.name();
        let field = columns.before().max(name.width() + 2);
        let about = cut(with.about(), usize::from(width).saturating_sub(field), true);
        let line = Line::from(vec![
            Span::raw(name),
            Span::raw(" ".repeat(field - name.width())),
            Span::styled(about, Style::new().fg(MUTED)),
        ]);
        put(line, INDENT, view.with == with);
    }
}
