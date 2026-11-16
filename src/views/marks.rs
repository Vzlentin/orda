//! The marks of the text of a parley and of the answer of an agent: bold between `**` pairs, and tables of rows
//! between `|`, lined up in columns; the wrap of a marked line in styled spans; and the marked lines and the typed
//! lines that the parley view and the agent view show; and the plain wrapped lines of the todos and the name of an
//! agent and of the messages of a thread. Each tab of a text shows as four spaces, so that a view measures and wraps
//! the text with the tabs replaced.

use std::ops::Range;

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::wrap::{breaks, hung, kept_at};

/// The mark of bold text.
const BOLD: &str = "**";

/// The spaces that show in place of a tab.
const TAB: &str = "    ";

/// The columns between two cells of a table.
const GAP: usize = 2;

/// A line with no marks, and the byte ranges of its bold text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Marked {
    text: String,
    bold: Vec<Range<usize>>,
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
            marked.bold.push(from..marked.text.len());
            start = pair[1] + BOLD.len();
        }
        marked.text.push_str(&line[start..]);
        marked
    }

    /// The columns of the text.
    pub(super) fn width(&self) -> usize {
        self.text.width()
    }

    /// `parts` joined, with their bold ranges.
    fn join(parts: impl IntoIterator<Item = Self>) -> Self {
        let mut joined = Self::default();

        for part in parts {
            let at = joined.text.len();
            joined.text.push_str(&part.text);
            joined.bold.extend(
                part.bold
                    .into_iter()
                    .map(|range| range.start + at..range.end + at),
            );
        }
        joined
    }

    /// `text` with no bold. Each tab shows as `TAB`.
    pub(super) fn plain(text: &str) -> Self {
        Self {
            text: untab(text),
            bold: Vec::new(),
        }
    }

    /// The spans of the text in `range`: bold where it meets a bold range, else plain.
    fn spans(&self, range: Range<usize>) -> Vec<Span<'static>> {
        let mut spans = Vec::new();
        let mut at = range.start;

        for bold in &self.bold {
            let from = bold.start.clamp(at, range.end);
            let to = bold.end.clamp(from, range.end);
            if from == to {
                continue;
            }
            if at < from {
                spans.push(Span::raw(self.text[at..from].to_owned()));
            }
            spans.push(Span::styled(
                self.text[from..to].to_owned(),
                Style::new().add_modifier(Modifier::BOLD),
            ));
            at = to;
        }
        if at < range.end {
            spans.push(Span::raw(self.text[at..range.end].to_owned()));
        }
        spans
    }

    /// The text in lines of at most `width` columns, as `rows` wraps it after its first `kept_at` bytes, with its bold
    /// spans.
    fn kept(&self, width: usize) -> Vec<Line<'static>> {
        self.hang(kept_at(&self.text, width), width)
    }

    /// The text in lines of at most `width` columns, as `hung` wraps it after `lead`, with its bold spans. The text
    /// starts with `lead`, which has no bold marks, and `lead` counts with each tab as `TAB`.
    pub(super) fn rows(&self, lead: &str, width: usize) -> Vec<Line<'static>> {
        self.hang(untab(lead).len(), width)
    }

    /// The text in lines of at most `width` columns, as `hung` wraps it after its first `at` bytes, with its bold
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
    lines(text)
        .into_iter()
        .flat_map(|line| line.kept(width))
        .collect()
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
/// widest cell, two spaces apart and with no `|`, and the delimiter row is a `─` run as wide as each column.
fn lines<'a>(text: impl IntoIterator<Item = &'a str>) -> Vec<Marked> {
    let text: Vec<&str> = text.into_iter().collect();
    let mut lines = Vec::new();
    let mut at = 0;

    while at < text.len() {
        let rows = text[at..]
            .iter()
            .take_while(|line| line.trim_start().starts_with('|'))
            .count();

        if rows >= 2 && delimiter(text[at + 1]) {
            lines.extend(table(&text[at..at + rows]));
            at += rows;
        } else {
            lines.push(Marked::parse(text[at]));
            at += 1;
        }
    }
    lines
}

/// The cells of the table row `line`: split on `|`, after one leading and one trailing `|`, each trimmed.
fn cells(line: &str) -> Vec<&str> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = line.strip_suffix('|').unwrap_or(line);

    line.split('|').map(str::trim).collect()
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
/// header row, a rule of `─` runs as wide as each column, then the body rows.
fn table(rows: &[&str]) -> Vec<Marked> {
    let indent = &rows[0][..rows[0].len() - rows[0].trim_start().len()];
    let parse = |row: &&str| -> Vec<Marked> { cells(row).into_iter().map(Marked::parse).collect() };
    let header = parse(&rows[0]);
    let body: Vec<Vec<Marked>> = rows[2..].iter().map(parse).collect();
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
