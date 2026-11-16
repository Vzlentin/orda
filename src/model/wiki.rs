//! The wiki links of the text of the parley view: `[[note]]`, `[[note|text]]` and `[[note\|text]]` in an ask, a goal or
//! a term, the note of the vault that each one names, and the text that it shows.

use std::ops::Range;

/// The mark that opens a link.
const OPEN: &str = "[[";

/// The mark that closes a link.
const CLOSE: &str = "]]";

/// A part of a line: text, or a link with its target, as typed, and the text that it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    Text(&'a str),
    Link { target: &'a str, shown: &'a str },
}

/// The parts of `line`, in order. A link is `[[`, a target that is not blank, an optional `|` or `\|` and the text that
/// shows, then `]]`, all on one line. With no text, the target shows. A `[[` with no such end shows as typed.
pub fn pieces(line: &str) -> Vec<Piece<'_>> {
    let mut pieces = Vec::new();
    let mut at = 0;

    for (range, target, shown) in links(line) {
        if range.start > at {
            pieces.push(Piece::Text(&line[at..range.start]));
        }
        pieces.push(Piece::Link { target, shown });
        at = range.end;
    }
    if at < line.len() {
        pieces.push(Piece::Text(&line[at..]));
    }
    pieces
}

/// The byte ranges of the links of `line`, from `[[` to `]]`, in order.
pub fn spans(line: &str) -> Vec<Range<usize>> {
    links(line).into_iter().map(|(range, ..)| range).collect()
}

/// The links of `line`, in order: the byte range of each, from `[[` to `]]`, its target and the text that it shows.
fn links(line: &str) -> Vec<(Range<usize>, &str, &str)> {
    let mut links = Vec::new();
    let mut from = 0;

    while let Some(start) = line[from..].find(OPEN).map(|start| from + start) {
        let inner_at = start + OPEN.len();
        let Some(end) = line[inner_at..].find(CLOSE).map(|end| inner_at + end) else {
            break;
        };
        let Some((target, shown)) = split(&line[inner_at..end]) else {
            from = inner_at;
            continue;
        };
        from = end + CLOSE.len();
        links.push((start..from, target, shown));
    }
    links
}

/// The target and the shown text of the inside of a link, or none when it is no link: its target is blank, or it has a
/// line break.
fn split(inner: &str) -> Option<(&str, &str)> {
    if inner.contains('\n') {
        return None;
    }
    let (target, shown) = match inner.find('|') {
        Some(at) => (
            inner[..at].strip_suffix('\\').unwrap_or(&inner[..at]),
            &inner[at + 1..],
        ),
        None => (inner, inner),
    };

    (!note(target).is_empty()).then_some((target, shown))
}

/// The note that `target` names: the target with no `#` heading, trimmed, and with no `.md` at its end.
pub fn note(target: &str) -> &str {
    let name = target.split('#').next().unwrap_or_default().trim();
    name.strip_suffix(".md").unwrap_or(name)
}

/// The notes of the links of `text`, in order, line by line.
pub fn notes(text: &str) -> impl Iterator<Item = String> {
    text.lines().flat_map(|line| {
        pieces(line).into_iter().filter_map(|piece| match piece {
            Piece::Link { target, .. } => Some(note(target).to_owned()),
            Piece::Text(_) => None,
        })
    })
}
