//! The board: from `WIDE` columns, the 5 columns of the stages side by side, each with its heading and its cards of up to 3
//! rows; below, one list of the stages, each with its heading and its cards of one line. Also the count of the top
//! line, and the key line for the card of the cursor.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::{ACCENT, MUTED, TEXT, WARNING, cut, draw_rows, draw_selected, wrap};
use crate::model::Model;
use crate::model::board::{Card, Column, Slot};
use crate::project::ItemStage;

/// The columns between two columns of the board.
const GAP: usize = 2;

/// The rows of the title of a card from `WIDE` columns.
const TITLE_ROWS: usize = 2;

/// The right part of the top line: `board`, and the count of its work items.
pub fn counts(model: &Model) -> Vec<Span<'static>> {
    let count = match model.board_count() {
        1 => "1 item".to_owned(),
        count => format!("{count} items"),
    };

    vec![
        Span::styled("board", Style::new().fg(TEXT).add_modifier(Modifier::BOLD)),
        Span::styled(count, Style::new().fg(MUTED)),
    ]
}

/// The key line of the board for the card of the cursor of `model`, in its short form when `short`: the short form
/// keeps only `enter`, `d`, `x` and `esc`.
pub fn keys(model: &Model, short: bool) -> String {
    let stage = model.board_stage();
    let enter = match stage {
        Some(ItemStage::Inbox) => Some("enter start"),
        Some(_) => Some("enter open"),
        None => None,
    };
    let open = stage.is_some_and(|stage| stage != ItemStage::Done);
    let keys = [
        (enter.is_some(), enter.unwrap_or_default()),
        (!short && model.pi().is_some(), "o in Pi"),
        (open, "d done"),
        (open, "x drop"),
        (!short, "n new"),
        (true, "esc home"),
        (!short, "q quit"),
    ];

    keys.iter()
        .filter(|(shown, _)| *shown)
        .map(|(_, key)| *key)
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Draws the board of `model` in `area`: its columns side by side when `wide`, else one list.
pub fn draw(frame: &mut Frame, area: Rect, model: &Model, wide: bool) {
    let columns = model.board_columns();
    let cursor = model.board_cursor(&columns);

    if wide {
        draw_columns(frame, area, &columns, cursor);
    } else {
        draw_list(frame, area, &columns, cursor);
    }
}

/// The heading of `column`: its stage in bold, and the count of its cards.
fn heading(column: &Column) -> Vec<Span<'static>> {
    vec![
        Span::styled(
            column.stage.as_str(),
            Style::new().fg(TEXT).add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        Span::styled(column.cards.len().to_string(), Style::new().fg(MUTED)),
    ]
}

/// The mark of `card`: `?` when its work item needs you, else a blank.
fn mark(card: &Card) -> Span<'static> {
    if card.item.needs_you {
        Span::styled("?", Style::new().fg(WARNING))
    } else {
        Span::raw(" ")
    }
}

/// The text and the color of the slot of `card`: what serves it in the accent color, else the muted color.
fn slot(card: &Card) -> Option<(String, Color)> {
    card.slot.map(|slot| {
        let color = match slot {
            Slot::Serves(_) => ACCENT,
            Slot::NotOnMain | Slot::Commit(_) => MUTED,
        };
        (slot.text().to_owned(), color)
    })
}

/// Draws `columns` side by side in `area`, each as wide as an equal part of the width of `area` less the gaps, with
/// its heading, a blank row, and its cards from the card that keeps the cursor in view.
fn draw_columns(frame: &mut Frame, area: Rect, columns: &[Column], cursor: Option<(usize, usize)>) {
    let column_width =
        usize::from(area.width).saturating_sub(GAP * (columns.len() - 1)) / columns.len();
    let cards = Rect {
        y: area.y + 2,
        height: area.height.saturating_sub(2),
        ..area
    };

    for (index, column) in columns.iter().enumerate() {
        let x = area.x + u16::try_from(index * (column_width + GAP)).unwrap_or(u16::MAX);
        if x >= area.right() {
            break;
        }
        let w = u16::try_from(column_width)
            .unwrap_or(u16::MAX)
            .min(area.right() - x);
        if area.height > 0 {
            frame.render_widget(Line::from(heading(column)), Rect::new(x, area.y, w, 1));
        }

        let mut rows = Vec::new();
        let mut selected = None;
        for (row, card) in column.cards.iter().enumerate() {
            let start = rows.len();
            rows.extend(card_rows(card, column_width));
            if cursor == Some((index, row)) {
                selected = Some(start..rows.len());
            }
            rows.push(Line::raw(""));
        }

        let shown = selected
            .as_ref()
            .map_or(0, |range| range.end.saturating_sub(1));
        let rect = Rect::new(x, cards.y, w, cards.height);
        draw_selected(frame, rect, rows, shown, selected);
    }
}

/// The rows of `card` in a column of `width`: the mark and a blank, its ID, and its slot at the right; then its title
/// in up to `TITLE_ROWS` rows, the last one cut with `…` when the title is longer.
fn card_rows(card: &Card, width: usize) -> Vec<Line<'static>> {
    let id = card.item.id.to_string();
    let mut first = vec![
        mark(card),
        Span::raw(" "),
        Span::styled(id.clone(), Style::new().fg(TEXT)),
    ];
    if let Some((text, color)) = slot(card) {
        let room = width.saturating_sub(2 + id.width() + 1);
        let text = cut(&text, room, true);
        let spaces = width.saturating_sub(2 + id.width() + text.width());
        first.extend([
            Span::raw(" ".repeat(spaces)),
            Span::styled(text, Style::new().fg(color)),
        ]);
    }

    let title = &card.item.title;
    let breaks = wrap::breaks(title, width, width);
    let titles = breaks
        .iter()
        .take(TITLE_ROWS)
        .enumerate()
        .map(|(row, range)| {
            if row + 1 == TITLE_ROWS && breaks.len() > TITLE_ROWS {
                cut(&title[range.start..], width, true)
            } else {
                title[range.clone()].to_owned()
            }
        });

    std::iter::once(Line::from(first))
        .chain(titles.map(Line::raw))
        .collect()
}

/// Draws `columns` as one list in `area`: for each stage, its heading, a line for each card, and a blank row, from the
/// line that keeps the cursor in view.
fn draw_list(frame: &mut Frame, area: Rect, columns: &[Column], cursor: Option<(usize, usize)>) {
    let width = usize::from(area.width);
    let mut rows = Vec::new();
    let mut selected = None;

    for (index, column) in columns.iter().enumerate() {
        rows.push(Line::from(heading(column)));
        for (row, card) in column.cards.iter().enumerate() {
            if cursor == Some((index, row)) {
                selected = Some(rows.len());
            }
            rows.push(card_line(card, width));
        }
        rows.push(Line::raw(""));
    }

    draw_rows(frame, area, rows, selected.unwrap_or(0), selected);
}

/// The line of `card` in `width` columns: its mark, a blank, its ID right-aligned in 2 columns, 2 blanks, its title,
/// and its slot at the end, with at least 2 blanks before it. The title is cut with `…` when it does not fit.
fn card_line(card: &Card, width: usize) -> Line<'static> {
    const BEFORE: usize = 6;
    let room = width.saturating_sub(BEFORE);
    let mut spans = vec![
        mark(card),
        Span::raw(" "),
        Span::styled(format!("{:>2}", card.item.id), Style::new().fg(TEXT)),
        Span::raw("  "),
    ];

    match slot(card) {
        Some((text, color)) => {
            let text = cut(&text, room, true);
            let title = cut(
                &card.item.title,
                room.saturating_sub(2 + text.width()),
                true,
            );
            let spaces = room.saturating_sub(title.width() + text.width());
            spans.extend([
                Span::raw(title),
                Span::raw(" ".repeat(spaces)),
                Span::styled(text, Style::new().fg(color)),
            ]);
        }
        None => spans.push(Span::raw(cut(&card.item.title, room, true))),
    }

    Line::from(spans)
}
