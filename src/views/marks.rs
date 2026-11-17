//! The marks of the text of a parley, of the answer of an agent and of a note of the vault: bold between `**` pairs,
//! tables of rows between `|`, lined up in columns, and the headings of a note in bold; the wiki links of the text of
//! the parley view (an ask, the goal and the terms) and of a note, underlined, with the selected one on the selected
//! background, and in a note a missing note muted and a file that is not a note as plain text; the wrap of a marked
//! line in styled spans; and the marked lines and the typed lines that the parley view, the agent view and a note show;
//! and the plain wrapped lines of the todos and the name of an agent and of the messages of a thread. Each tab of a
//! text shows as four spaces, so that a view measures and wraps the text with the tabs replaced.

use std::ops::Range;

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::wrap::{breaks, hung, kept_at};
use super::{BACKGROUND, MUTED};
use crate::model::wiki::{self, NoteLink, Piece};

/// The mark of bold text.
const BOLD: &str = "**";

/// The spaces that show in place of a tab.
const TAB: &str = "    ";

/// The columns between two cells of a table.
const GAP: usize = 2;

/// A line with no marks, and the byte ranges of its styled text, bold or links, in order and apart.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Marked {
    text: String,
    styled: Vec<(Range<usize>, Style)>,
}

/// The count of the links that a view drew, the number of its selected link, and the sorted names of the notes of the
/// vault that its links name, in a note.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Links<'a> {
    next: usize,
    selected: Option<usize>,
    notes: Option<&'a [String]>,
}

impl<'a> Links<'a> {
    /// No link drawn yet, with `selected` the number of the selected link: each link counts and shows the same.
    pub(super) fn new(selected: Option<usize>) -> Self {
        Self {
            next: 0,
            selected,
            notes: None,
        }
    }

    /// No link of a note drawn yet, with `selected` the number of the selected link, among the notes `notes`.
    pub(super) fn among(selected: Option<usize>, notes: &'a [String]) -> Self {
        Self {
            notes: Some(notes),
            ..Self::new(selected)
        }
    }
}

impl Marked {
    /// `line` with its bold marks: the text between a `**` and the next `**` is bold, and the two `**` do not show. A
    /// last `**` with no pair shows as typed. Each tab shows as `TAB`.
    pub(super) fn parse(line: &str) -> Self {
        let line = &untab(line);
        let mut marks: Vec<usize> = line.match_indices(BOLD).map(|(at, _)| at).collect();
        if marks.len() % 2 == 1 {
            marks.pop();
        }
        let mut marked = Self::default();
        let mut start = 0;

        for pair in marks.chunks(2) {
            marked.text.push_str(&line[start..pair[0]]);
            let from = marked.text.len();
            marked.text.push_str(&line[pair[0] + BOLD.len()..pair[1]]);
            marked.styled.push((
                from..marked.text.len(),
                Style::new().add_modifier(Modifier::BOLD),
            ));
            start = pair[1] + BOLD.len();
        }
        marked.text.push_str(&line[start..]);
        marked
    }

    /// `line` with its bold marks, as `parse` gives them, and its wiki links: each link shows its text, underlined, and
    /// the selected link of `links` has the selected background. Among the notes of `links`, a link to a note that is
    /// not there is muted too, and a link to a file that is not a note shows its text with no style and does not count.
    /// `links` counts each other link.
    pub(super) fn linked(line: &str, links: &mut Links) -> Self {
        let parts = wiki::pieces(line).into_iter().map(|piece| match piece {
            Piece::Text(text) => Self::parse(text),
            Piece::Link { target, shown } => {
                let mut style = Style::new().add_modifier(Modifier::UNDERLINED);
                if let Some(notes) = links.notes {
                    match wiki::note_link(target, notes) {
                        None => return Self::plain(shown),
                        Some(NoteLink::Missing(_)) => style = style.fg(MUTED),
                        Some(NoteLink::Note(_)) => {}
                    }
                }
                if links.selected == Some(links.next) {
                    style = style.bg(BACKGROUND);
                }
                links.next += 1;
                let text = untab(shown);
                Self {
                    styled: vec![(0..text.len(), style)],
                    text,
                }
            }
        });

        Self::join(parts.collect::<Vec<_>>())
    }

    /// The text, all in bold, with the styles of its styled ranges.
    fn bold(self) -> Self {
        let bold = Style::new().add_modifier(Modifier::BOLD);
        let mut styled = Vec::new();
        let mut at = 0;

        for (range, style) in self.styled {
            if at < range.start {
                styled.push((at..range.start, bold));
            }
            at = range.end;
            styled.push((range, style.add_modifier(Modifier::BOLD)));
        }
        if at < self.text.len() {
            styled.push((at..self.text.len(), bold));
        }
        Self {
            text: self.text,
            styled,
        }
    }

    /// The columns of the text.
    pub(super) fn width(&self) -> usize {
        self.text.width()
    }

    /// `parts` joined, with their styled ranges.
    fn join(parts: impl IntoIterator<Item = Self>) -> Self {
        let mut joined = Self::default();

        for part in parts {
            let at = joined.text.len();
            joined.text.push_str(&part.text);
            joined.styled.extend(
                part.styled
                    .into_iter()
                    .map(|(range, style)| (range.start + at..range.end + at, style)),
            );
        }
        joined
    }

    /// `text` with no style. Each tab shows as `TAB`.
    pub(super) fn plain(text: &str) -> Self {
        Self {
            text: untab(text),
            styled: Vec::new(),
        }
    }

    /// The spans of the text in `range`: with the style of a styled range where it meets one, else plain.
    fn spans(&self, range: Range<usize>) -> Vec<Span<'static>> {
        let mut spans = Vec::new();
        let mut at = range.start;

        for (styled, style) in &self.styled {
            let from = styled.start.clamp(at, range.end);
            let to = styled.end.clamp(from, range.end);
            if from == to {
                continue;
            }
            if at < from {
                spans.push(Span::raw(self.text[at..from].to_owned()));
            }
            spans.push(Span::styled(self.text[from..to].to_owned(), *style));
            at = to;
        }
        if at < range.end {
            spans.push(Span::raw(self.text[at..range.end].to_owned()));
        }
        spans
    }

    /// The text in lines of at most `width` columns, as `rows` wraps it after its first `kept_at` bytes, with its
    /// styled spans.
    fn kept(&self, width: usize) -> Vec<Line<'static>> {
        self.hang(kept_at(&self.text, width), width)
    }

    /// The text in lines of at most `width` columns, as `hung` wraps it after `lead`, with its styled spans. The
    /// text starts with `lead`, which has no marks, and `lead` counts with each tab as `TAB`.
    pub(super) fn rows(&self, lead: &str, width: usize) -> Vec<Line<'static>> {
        self.hang(untab(lead).len(), width)
    }

    /// The text in lines of at most `width` columns, as `hung` wraps it after its first `at` bytes, with its styled
    /// spans.
    fn hang(&self, at: usize, width: usize) -> Vec<Line<'static>> {
        self.lay(at, hung(&self.text, at, width))
    }

    /// The text in lines as `rows` gives them, where the last line also has room for `tail` more columns at its end:
    /// when it has not, only that line wraps again, in `tail` fewer columns.
    pub(super) fn rows_before(&self, lead: &str, width: usize, tail: usize) -> Vec<Line<'static>> {
        let at = untab(lead).len();
        let pad = self.text[..at].width();
        let mut ranges = hung(&self.text, at, width);

        if let Some(last) = ranges.pop() {
            match pad + self.text[last.clone()].width() + tail > width {
                true => {
                    let room = width.saturating_sub(pad).saturating_sub(tail);
                    ranges.extend(
                        breaks(&self.text[last.clone()], room, room)
                            .into_iter()
                            .map(|range| last.start + range.start..last.start + range.end),
                    );
                }
                false => ranges.push(last),
            }
        }
        self.lay(at, ranges)
    }

    /// The lines of the text in `ranges`, each a line of text after the first `at` bytes: the first line after those
    /// bytes, and each next line after as many spaces as those bytes have columns. This is the one place that pads the
    /// next lines of a wrapped text.
    fn lay(&self, at: usize, ranges: Vec<Range<usize>>) -> Vec<Line<'static>> {
        let pad = " ".repeat(self.text[..at].width());

        ranges
            .into_iter()
            .enumerate()
            .map(|(index, range)| match index {
                0 => Line::from(self.spans(0..range.end)),
                _ => {
                    let mut spans = vec![Span::raw(pad.clone())];
                    spans.extend(self.spans(range));
                    Line::from(spans)
                }
            })
            .collect()
    }
}

/// `text` with each tab as `TAB`, so that the wrap and the column of the next lines count the spaces of a tab.
fn untab(text: &str) -> String {
    text.replace('\t', TAB)
}

/// The lines of `text` in `width` columns, as typed: each line of `text` with each tab as `TAB`, broken by `breaks`
/// with its next lines at the start of the line.
pub(super) fn wrapped(text: &str, width: usize) -> Vec<String> {
    text.lines()
        .map(untab)
        .flat_map(|line| {
            breaks(&line, width, width)
                .into_iter()
                .map(|range| line[range].to_owned())
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The lines of `text` in `width` columns, with their marks (see `lines`), each wrapped as `Marked::kept` wraps it.
pub(super) fn marked<'a>(
    text: impl IntoIterator<Item = &'a str>,
    width: usize,
) -> Vec<Line<'static>> {
    lines(text, &mut Marked::parse)
        .into_iter()
        .flat_map(|line| line.kept(width))
        .collect()
}

/// The lines of `text` in `width` columns, as `marked` gives them, with their wiki links (see `Marked::linked`).
pub(super) fn linked<'a>(
    text: impl IntoIterator<Item = &'a str>,
    width: usize,
    links: &mut Links,
) -> Vec<Line<'static>> {
    lines(text, &mut |line| Marked::linked(line, links))
        .into_iter()
        .flat_map(|line| line.kept(width))
        .collect()
}

/// The lines of the body `text` of a note in `width` columns, as `linked` gives them, where a heading, a line of one to
/// six `#` then a space or nothing, shows its text in bold with no `#`.
pub(super) fn note<'a>(
    text: impl IntoIterator<Item = &'a str>,
    width: usize,
    links: &mut Links,
) -> Vec<Line<'static>> {
    let mut parse = |line: &str| match heading(line) {
        Some(heading) => Marked::linked(heading, links).bold(),
        None => Marked::linked(line, links),
    };

    lines(text, &mut parse)
        .into_iter()
        .flat_map(|line| line.kept(width))
        .collect()
}

/// The text of the heading `line`, one to six `#` then a space or nothing, trimmed, or none when it is no heading.
fn heading(line: &str) -> Option<&str> {
    let text = line.trim_start_matches('#');
    let marks = line.len() - text.len();

    ((1..=6).contains(&marks) && (text.is_empty() || text.starts_with(' '))).then(|| text.trim())
}

/// The lines of `text` in `width` columns, as typed, each wrapped as `Marked::kept` wraps it.
pub(super) fn typed<'a>(
    text: impl IntoIterator<Item = &'a str>,
    width: usize,
) -> Vec<Line<'static>> {
    text.into_iter()
        .flat_map(|line| Marked::plain(line).kept(width))
        .collect()
}

/// The lines of `text` with their marks. A table is two or more lines in a row that start with `|`, the second one a
/// delimiter row, until the first line that does not start with `|`. Its cells line up in columns, each as wide as its
/// widest cell, two spaces apart and with no `|`, and the delimiter row is a `─` run as wide as each column. `parse`
/// gives the marks of each line and of each cell, in the order of the text.
fn lines<'a>(
    text: impl IntoIterator<Item = &'a str>,
    parse: &mut dyn FnMut(&str) -> Marked,
) -> Vec<Marked> {
    let text: Vec<&str> = text.into_iter().collect();
    let mut lines = Vec::new();
    let mut at = 0;

    while at < text.len() {
        let rows = text[at..]
            .iter()
            .take_while(|line| line.trim_start().starts_with('|'))
            .count();

        if rows >= 2 && delimiter(text[at + 1]) {
            lines.extend(table(&text[at..at + rows], parse));
            at += rows;
        } else {
            lines.push(parse(text[at]));
            at += 1;
        }
    }
    lines
}

/// The cells of the table row `line`: split on each `|` outside a wiki link, after one leading and one trailing `|`,
/// each trimmed.
fn cells(line: &str) -> Vec<&str> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = line.strip_suffix('|').unwrap_or(line);
    let mut cells = Vec::new();
    let mut start = 0;

    let links = wiki::spans(line);

    for (bar, _) in line.match_indices('|') {
        if !links.iter().any(|link| link.contains(&bar)) {
            cells.push(line[start..bar].trim());
            start = bar + 1;
        }
    }
    cells.push(line[start..].trim());
    cells
}

/// Whether `line` is the delimiter row of a table: each cell one or more `-`, with an optional `:` at each end.
fn delimiter(line: &str) -> bool {
    cells(line).iter().all(|cell| {
        let cell = cell.strip_prefix(':').unwrap_or(cell);
        let cell = cell.strip_suffix(':').unwrap_or(cell);

        !cell.is_empty() && cell.chars().all(|char| char == '-')
    })
}

/// The lines of the table of `rows`, whose second row is its delimiter row, with the indent of its first row: the
/// header row, a rule of `─` runs as wide as each column, then the body rows. `parse` gives the marks of each cell.
fn table(rows: &[&str], parse: &mut dyn FnMut(&str) -> Marked) -> Vec<Marked> {
    let indent = &rows[0][..rows[0].len() - rows[0].trim_start().len()];
    let mut row = |row: &str| -> Vec<Marked> { cells(row).into_iter().map(&mut *parse).collect() };
    let header = row(rows[0]);
    let body: Vec<Vec<Marked>> = rows[2..].iter().map(|line| row(line)).collect();
    let shown: Vec<&Vec<Marked>> = [&header].into_iter().chain(&body).collect();
    let columns = shown.iter().map(|row| row.len()).max().unwrap_or(0);
    let widths: Vec<usize> = (0..columns)
        .map(|column| {
            shown
                .iter()
                .filter_map(|row| row.get(column).map(Marked::width))
                .max()
                .unwrap_or(0)
        })
        .collect();
    let rule: Vec<Marked> = widths
        .iter()
        .map(|width| Marked::plain(&"─".repeat(*width)))
        .collect();

    [header, rule]
        .into_iter()
        .chain(body)
        .map(|row| table_row(indent, row, &widths))
        .collect()
}

/// The table row of `cells` after `indent`: each cell padded to the width of its column in `widths`, then two spaces,
/// but only when a cell with text comes after it, so that the row has no trailing pad. A row with no text is empty.
fn table_row(indent: &str, cells: Vec<Marked>, widths: &[usize]) -> Marked {
    let Some(last) = cells.iter().rposition(|cell| !cell.text.is_empty()) else {
        return Marked::default();
    };
    let mut parts = vec![Marked::plain(indent)];

    for (column, cell) in cells.into_iter().take(last + 1).enumerate() {
        let pad = widths[column] - cell.width() + GAP;

        parts.push(cell);
        if column < last {
            parts.push(Marked::plain(&" ".repeat(pad)));
        }
    }
    Marked::join(parts)
}
