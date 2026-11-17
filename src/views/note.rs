//! A note of the vault: its place in the vault and its type on the top line, and its body with its marks, its links and
//! its flowcharts, wrapped at 96 columns at most and scrolled, with the index of the vault on its left when it is
//! unfolded and the view is not short. A person page has its note, then the threads of its person.

use ratatui::Frame;
use ratatui::layout::{Rect, Size};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use super::marks::{self, Links};
use super::{
    BACKGROUND, MUTED, SHORT, TEXT, WIDE, cut, draw_rows, path_spans, reading, tail_spans,
};
use super::{flowchart, knowledge};
use crate::model::Model;
use crate::model::knowledge::KnowledgeLine;
use crate::model::note_walk::NoteView;

/// The columns of the index on the left of the note.
const PANE: u16 = 28;

/// The columns between the index and the note.
const GAP: u16 = 2;

/// The most columns of a line of a note.
const WRAP: usize = 96;

/// The top line: `vault` in bold, then each folder of the note and its name after ` › `, or on a person page `people`
/// in bold, then the name of the person after ` › `. A line that does not fit shows its end after `…`.
pub fn top(view: &NoteView, width: usize) -> Line<'static> {
    let spans = match view.person_page() {
        Some(person) => path_spans("people", std::slice::from_ref(&person.name)),
        None => {
            let parts: Vec<String> = view.page.name.split('/').map(str::to_owned).collect();
            path_spans("vault", &parts)
        }
    };

    Line::from(tail_spans(spans, width))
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
/// links or the person page has threads, `e edit` and `n thread` on a person page, then `↑↓ scroll`, `B index` and
/// `esc back`. The short form has no `B index`.
pub fn keys(model: &Model, view: &NoteView, short: bool) -> String {
    let mut keys = Vec::new();

    if view.selected().is_some() {
        keys.push("enter open");
    }
    if !view.links(model.store_notes()).is_empty() || !model.page_threads(view).is_empty() {
        keys.push("tab link");
    }
    if view.person_page().is_some() {
        keys.extend(["e edit", "n thread"]);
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

/// The rows of the note that show in the body of a terminal of `terminal`, with the index when it is unfolded: the
/// first row that shows, and the rows that do not fit.
pub fn shown(model: &Model, view: &NoteView, terminal: Size) -> (usize, usize) {
    let wide = terminal.width >= WIDE;

    super::shown(terminal, view.page.scroll, |width| {
        let area = Rect::new(0, 0, u16::try_from(width).unwrap_or(u16::MAX), 1);
        let note = split(area, model.index_open()).1;
        lines(model, view, usize::from(note.width), wide).len()
    })
}

/// Draws the note of `view` in `area`, from the first row that shows, with the index on its left when it is unfolded,
/// and the columns of a `wide` frame.
pub fn draw(frame: &mut Frame, area: Rect, model: &Model, view: &NoteView, wide: bool) {
    let (pane, note) = split(area, model.index_open());

    if let Some(pane) = pane {
        draw_index(frame, pane, model, view);
    }
    super::draw_scrolled(
        frame,
        note,
        lines(model, view, usize::from(note.width), wide),
        view.page.scroll,
    );
}

/// Draws the entries of the list of the vault in `area`: the note that shows in bold, and a note that the vault does
/// not have muted, from the row that keeps the note that shows in view.
fn draw_index(frame: &mut Frame, area: Rect, model: &Model, view: &NoteView) {
    let entries = model.store_entries();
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
/// comes, else its body, with each flowchart that `flowchart::draw` draws in place of its block, then on a person page
/// its threads, as `threads` gives them.
fn lines(model: &Model, view: &NoteView, width: usize, wide: bool) -> Vec<Line<'static>> {
    let Some(text) = &view.page.text else {
        return vec![reading()];
    };
    let width = width.min(WRAP);
    let links = &mut Links::among(view.link(), model.store_notes());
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
    if view.person_page().is_some() {
        rows = threads(model, view, rows, width, wide);
    }
    rows
}

/// The rows of a person page after `note`, the rows of its note, in `width` columns: a blank row when the note has
/// rows, the heading `threads` in bold, then a row for each thread of the person, as on the messages of the knowledge
/// screen, the selected one with the selected background, or the muted `No messages.` for a person with no thread.
fn threads(
    model: &Model,
    view: &NoteView,
    mut note: Vec<Line<'static>>,
    width: usize,
    wide: bool,
) -> Vec<Line<'static>> {
    let threads = model.page_threads(view);

    if !note.is_empty() {
        note.push(Line::default());
    }
    note.push(Line::styled(
        "threads",
        Style::new().fg(TEXT).add_modifier(Modifier::BOLD),
    ));
    if threads.is_empty() {
        note.push(Line::styled("No messages.", Style::new().fg(MUTED)));
        return note;
    }
    let lines = threads.into_iter().map(KnowledgeLine::Thread).collect();
    let width = u16::try_from(width).unwrap_or(u16::MAX);
    let rows = knowledge::rows(lines, model, width, wide);

    note.extend(
        rows.into_iter()
            .enumerate()
            .map(|(at, row)| match view.thread() == Some(at) {
                true => row.style(Style::new().bg(BACKGROUND)),
                false => row,
            }),
    );
    note
}
