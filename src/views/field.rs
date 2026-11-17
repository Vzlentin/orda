//! A field of several lines: its prompt, and its text that wraps under the text and grows up to its room.

use ratatui::style::Style;
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::wrap::breaks;
use super::{MUTED, TEXT};

/// The rows of the field of `text`, with `\n` between its lines, in `width` columns and at most `room` rows: `prompt`
/// in the muted color, two spaces, then the text. Each line of the text wraps at spaces, and its rows hang under the
/// start of the text. A field with more rows than `room` shows its last rows, with the prompt on the top row.
pub fn lines(prompt: &str, text: &str, width: usize, room: usize) -> Vec<Line<'static>> {
    let lead = prompt.width() + 2;
    let columns = width.saturating_sub(lead).max(1);

    let rows: Vec<&str> = text
        .split('\n')
        .flat_map(|line| {
            breaks(line, columns, columns)
                .into_iter()
                .map(move |range| &line[range])
        })
        .collect();
    let skip = rows.len().saturating_sub(room.max(1));

    rows[skip..]
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let mut spans = if index == 0 {
                vec![
                    Span::styled(prompt.to_owned(), Style::new().fg(MUTED)),
                    Span::raw("  "),
                ]
            } else {
                vec![Span::raw(" ".repeat(lead))]
            };
            spans.push(Span::styled((*row).to_owned(), Style::new().fg(TEXT)));
            Line::from(spans)
        })
        .collect()
}
