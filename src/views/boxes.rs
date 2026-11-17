//! The boxes of a level of a map in a row, or below 60 columns the lines of a list: what the map of a run and the map
//! before a run share, and the border of a box that a flowchart of a note shares with them. Also the list of `+` and its
//! key line, which the map before a run and the thread view share.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Widget};
use unicode_width::UnicodeWidthStr;

use super::{BACKGROUND, MUTED, SELECTED, cut, cut_spans};
use crate::model::walk::Cursor;

/// The columns before the main row, and after the widest row.
pub const PAD: u16 = 2;

/// The columns between two boxes of a row.
pub const GAP: u16 = 3;

/// The key line of a list of `+`: of the workflows to add to a chain, or of the persons to add to a thread.
pub const LIST_KEYS: &str = "↑↓ select · enter add · esc back";

/// The width of the view for which the boxes have their natural width. A wider view makes the boxes wider.
const NATURAL: usize = 98;

/// A box of a map at its place: its rectangle, its lines, the index of the line of each try, its row and its column,
/// and whether its border and the link into it are muted.
pub struct Placed {
    pub rect: Rect,
    pub lines: Vec<Line<'static>>,
    pub tries: Vec<usize>,
    pub row: usize,
    pub column: usize,
    pub muted: bool,
}

/// The widths of the boxes of the rows of a view of `width` columns, from their `natural` widths: from 98 columns, each
/// box gets `natural × width / 98` columns while the first row fits.
pub fn scale(natural: Vec<Vec<usize>>, width: u16) -> Vec<Vec<usize>> {
    let body = usize::from(width);
    let span = |widths: &[usize]| -> usize {
        widths.iter().sum::<usize>() + usize::from(GAP) * widths.len().saturating_sub(1)
    };
    let scaled: Vec<Vec<usize>> = natural
        .iter()
        .map(|widths| widths.iter().map(|width| width * body / NATURAL).collect())
        .collect();
    let fits = scaled
        .first()
        .is_some_and(|row| span(row) + 2 * usize::from(PAD) <= body);

    if body > NATURAL && fits {
        scaled
    } else {
        natural
    }
}

/// Draws the boxes `placed` in `area`, with `───` between two boxes of a row, muted into a muted box, and the `labels`
/// of the rows, at their places. It draws them in a buffer of their own, and copies the part that keeps the box of
/// `cursor` in view, or from the top when no box has the cursor, as on a level with only muted boxes. It gives the rows
/// of `area` that the boxes take, 0 when there is no box.
pub fn paint(
    frame: &mut Frame,
    area: Rect,
    placed: &[Placed],
    labels: &[(u16, u16, String)],
    cursor: Cursor,
) -> u16 {
    if placed.is_empty() {
        return 0;
    }
    let selected = placed
        .iter()
        .find(|placed| selected(placed, cursor))
        .map_or(Rect::default(), |placed| placed.rect);

    let right = placed
        .iter()
        .map(|placed| placed.rect.right())
        .chain(labels.iter().map(|(x, _, label)| {
            x.saturating_add(u16::try_from(label.width()).unwrap_or(u16::MAX))
        }))
        .max()
        .unwrap_or(0);
    let bottom = placed
        .iter()
        .map(|placed| placed.rect.bottom())
        .max()
        .unwrap_or(0);
    let mut buffer = Buffer::empty(Rect::new(0, 0, right.saturating_add(PAD), bottom));

    for pair in placed.windows(2) {
        let [before, after] = pair else { continue };

        if before.row == after.row {
            let gap = after.rect.x.saturating_sub(before.rect.right());
            buffer.set_string(
                before.rect.right(),
                before.rect.y + 1,
                "─".repeat(usize::from(gap)),
                style(after),
            );
        }
    }

    for placed in placed {
        draw_box(&mut buffer, placed, cursor);
    }

    for (x, y, label) in labels {
        buffer.set_string(*x, *y, label, Style::new().fg(MUTED));
    }

    let dx = selected.right().saturating_sub(area.width);
    let dy = selected.bottom().saturating_sub(area.height);
    let target = frame.buffer_mut();

    for y in 0..area.height {
        for x in 0..area.width {
            let source = buffer.cell((x.saturating_add(dx), y.saturating_add(dy)));

            if let (Some(source), Some(cell)) = (source, target.cell_mut((area.x + x, area.y + y)))
            {
                *cell = source.clone();
            }
        }
    }

    bottom.saturating_sub(dy).min(area.height)
}

/// Draws `placed` in `buffer`: thick when it has the cursor, with the selected background on the line of the selected
/// try, else rounded, with a muted border when it is muted.
fn draw_box(buffer: &mut Buffer, placed: &Placed, cursor: Cursor) {
    let selected = selected(placed, cursor);
    let rect = placed.rect;
    let border = if selected {
        BorderType::Thick
    } else {
        BorderType::Rounded
    };
    outline(buffer, rect, border, style(placed));

    let row = |line: usize| rect.y + 1 + u16::try_from(line).unwrap_or(u16::MAX);

    for (index, line) in placed.lines.iter().enumerate() {
        buffer.set_line(rect.x + 2, row(index), line, rect.width.saturating_sub(4));
    }

    if selected && let Some(&line) = placed.tries.get(cursor.attempt) {
        let inside = Rect::new(rect.x + 1, row(line), rect.width.saturating_sub(2), 1);
        buffer.set_style(inside, SELECTED);
    }
}

/// Draws the border of a box at `rect` in `buffer`, of the type `border` and in the style `style`.
pub(super) fn outline(buffer: &mut Buffer, rect: Rect, border: BorderType, style: Style) {
    Block::bordered()
        .border_type(border)
        .border_style(style)
        .render(rect, buffer);
}

/// Whether `placed` has `cursor`: a muted box never has it.
fn selected(placed: &Placed, cursor: Cursor) -> bool {
    !placed.muted && cursor.on(placed.row, placed.column)
}

/// The style of the border of `placed` and of the link into it: muted when it is muted.
fn style(placed: &Placed) -> Style {
    if placed.muted {
        Style::new().fg(MUTED)
    } else {
        Style::new()
    }
}

/// A line of a list of boxes: its left part, its right part, and whether it has the cursor.
pub type Entry = (Vec<Span<'static>>, String, bool);

/// Draws `entries` in `area`, from the line that keeps the last line of the cursor in view. The lines of the cursor
/// have the selected background. It gives the rows of `area` that the lines take.
pub fn list(frame: &mut Frame, area: Rect, entries: Vec<Entry>) -> u16 {
    let target = entries
        .iter()
        .rposition(|(_, _, selected)| *selected)
        .unwrap_or(0);
    let first = (target + 1).saturating_sub(usize::from(area.height));
    let mut used = 0;

    for ((left, right, selected), y) in entries
        .into_iter()
        .skip(first)
        .zip(area.top()..area.bottom())
    {
        let row = Rect::new(area.x, y, area.width, 1);
        frame.render_widget(fit(left, &right, usize::from(area.width)), row);

        if selected {
            frame
                .buffer_mut()
                .set_style(row, Style::new().bg(BACKGROUND));
        }
        used += 1;
    }

    used
}

/// The line of `left` and `right` in `width` columns, with `right` at the end: `right` is cut to what `left` leaves
/// with one space, then `left` to what `right` leaves.
fn fit(left: Vec<Span<'static>>, right: &str, width: usize) -> Line<'static> {
    let left_width: usize = left.iter().map(Span::width).sum();
    let right = cut(right, width.saturating_sub(left_width + 1), true);
    let room = width.saturating_sub(right.width() + usize::from(!right.is_empty()));
    let mut spans = cut_spans(left, room, true);
    let used: usize = spans.iter().map(Span::width).sum();

    spans.push(Span::raw(
        " ".repeat(width.saturating_sub(used + right.width())),
    ));
    spans.push(Span::raw(right));
    Line::from(spans)
}
