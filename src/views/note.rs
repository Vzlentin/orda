//! A note of the vault: its place in the vault and its type on the top line, and its body with its marks, its links and
//! its flowcharts, wrapped at 96 columns at most and scrolled, with the index of the vault on its left when it is
//! unfolded and the view is not short.

use ratatui::Frame;
use ratatui::layout::{Rect, Size};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use super::flowchart;
use super::marks::{self, Links};
use super::{MUTED, SHORT, cut, draw_rows, path_spans, reading, tail_spans};
use crate::model::note_walk::NoteView;

/// The columns of the index on the left of the note.
const PANE: u16 = 28;

/// The columns between the index and the note.
const GAP: u16 = 2;

/// The most columns of a line of a note.
const WRAP: usize = 96;

/// The top line: `vault` in bold, then each folder of the note and its name after ` › `. A line that does not fit
/// shows its end after `…`.
pub fn top(view: &NoteView, width: usize) -> Line<'static> {
    let parts: Vec<String> = view.page.name.split('/').map(str::to_owned).collect();

    Line::from(tail_spans(path_spans("vault", &parts), width))
}

/// The right part of the top line: the type of the note, muted, once its text comes and when it has one.
pub fn right(view: &NoteView) -> Vec<Span<'static>> {
    view.page
        .text
        .iter()
        .filter_map(|text| text.kind.clone())
        .map(|kind| Span::styled(kind, Style::new().fg(MUTED)))
        .collect()
}

/// The key line, in its short form when `short`: `enter open` with a selected link, `tab link` when the note has
/// links, then `↑↓ scroll`, `B index` and `esc back`. The short form has no `B index`.
pub fn keys(view: &NoteView, short: bool) -> String {
    let mut keys = Vec::new();

    if view.page.link.is_some() {
        keys.push("enter open");
    }
    if !view.links().is_empty() {
        keys.push("tab link");
    }
    keys.push("↑↓ scroll");
    if !short {
        keys.push("B index");
    }
    keys.push("esc back");

    keys.join(" · ")
}

/// The area of the index and the area of the note in `area`: with `index` and from 60 columns, the index on the left,
/// then the gap, then the note. Else the note only.
fn split(area: Rect, index: bool) -> (Option<Rect>, Rect) {
    if !index || area.width < SHORT {
        return (None, area);
    }
    let note = PANE + GAP;

    (
        Some(Rect::new(area.x, area.y, PANE, area.height)),
        Rect::new(area.x + note, area.y, area.width - note, area.height),
    )
}

/// The rows of the note that show in the body of a terminal of `terminal`, with the index when `index`: the first row
/// that shows, and the rows that do not fit.
pub fn shown(view: &NoteView, index: bool, terminal: Size) -> (usize, usize) {
    super::shown(terminal, view.page.scroll, |width| {
        let area = Rect::new(0, 0, u16::try_from(width).unwrap_or(u16::MAX), 1);
        lines(view, usize::from(split(area, index).1.width)).len()
    })
}

/// Draws the note of `view` in `area`, from the first row that shows, with the index on its left when `index`.
pub fn draw(frame: &mut Frame, area: Rect, view: &NoteView, index: bool) {
    let (pane, note) = split(area, index);

    if let Some(pane) = pane {
        draw_index(frame, pane, view);
    }
    super::draw_scrolled(
        frame,
        note,
        lines(view, usize::from(note.width)),
        view.page.scroll,
    );
}

/// Draws the entries of the list of the vault in `area`: the note that shows in bold, and a note that the vault does
/// not have muted, from the row that keeps the note that shows in view.
fn draw_index(frame: &mut Frame, area: Rect, view: &NoteView) {
    let entries = view.knowledge.entries();
    let rows = entries
        .iter()
        .map(|entry| {
            let style = match (entry.note == view.page.name, entry.found) {
                (true, _) => Style::new().add_modifier(Modifier::BOLD),
                (false, true) => Style::new(),
                (false, false) => Style::new().fg(MUTED),
            };
            Line::styled(cut(&entry.note, usize::from(area.width), true), style)
        })
        .collect();
    let shown = entries
        .iter()
        .position(|entry| entry.note == view.page.name)
        .unwrap_or(0);

    draw_rows(frame, area, rows, shown, None);
}

/// The lines of the note of `view` in `width` columns, wrapped at `WRAP` columns at most: `reading…` until its text
/// comes, else its body, with each flowchart that `flowchart::draw` draws in place of its block.
fn lines(view: &NoteView, width: usize) -> Vec<Line<'static>> {
    let Some(text) = &view.page.text else {
        return vec![reading()];
    };
    let width = width.min(WRAP);
    let links = &mut Links::among(view.page.link, view.knowledge.notes());
    let marked = |lines: &[String], links: &mut Links| {
        marks::note(lines.iter().map(String::as_str), width, links)
    };
    let mut rows = Vec::new();
    let mut at = 0;

    for chart in &text.charts {
        rows.extend(marked(&text.body[at..chart.lines.start], links));
        rows.extend(
            flowchart::draw(&chart.flowchart, width)
                .unwrap_or_else(|| marked(&text.body[chart.lines.clone()], links)),
        );
        at = chart.lines.end;
    }
    rows.extend(marked(&text.body[at..], links));
    rows
}
