//! The breaks of a line of text in lines of a given width: at spaces, with the next lines after a lead or a list
//! marker.

use std::ops::Range;

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// `line` in lines of at most `width` columns, the first one in at most `first` columns, as `breaks` breaks it.
pub(super) fn wrap(line: &str, first: usize, width: usize) -> Vec<String> {
    breaks(line, first, width)
        .into_iter()
        .map(|range| line[range].to_owned())
        .collect()
}

/// The byte ranges of the lines of `line` in at most `width` columns, the first one in at most `first` columns: it
/// breaks at the last space that fits, and drops the spaces there, else at the last character that fits.
pub(super) fn breaks(line: &str, first: usize, width: usize) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;

    loop {
        let rest = &line[start..];
        let room = if ranges.is_empty() { first } else { width };

        if rest.width() <= room {
            break;
        }

        let mut used = 0;
        let mut end = 0;
        let mut space = None;

        for (at, char) in rest.char_indices() {
            used += char.width().unwrap_or(0);

            // A space just after the room is a place to break too.
            if char == ' ' {
                space = Some(at);
            }
            if used > room {
                break;
            }
            end = at + char.len_utf8();
        }

        // A first character wider than the line still takes a line of its own.
        let end = end.max(rest.chars().next().map_or(0, char::len_utf8));

        match space.filter(|space| *space > 0) {
            Some(space) => {
                ranges.push(start..start + rest[..space].trim_end().len());
                start = line.len() - rest[space..].trim_start_matches(' ').len();
            }
            None => {
                ranges.push(start..start + end);
                start += end;
            }
        }
    }

    ranges.push(start..line.len());
    ranges
}

/// The byte ranges of the text of the lines of `line` when its text after the first `at` bytes wraps by `breaks` in
/// the columns of `width` less the columns of those bytes. The first `at` bytes lead the first line, and each next
/// line is for the caller to put after as many spaces as those bytes have columns.
pub(super) fn hung(line: &str, at: usize, width: usize) -> Vec<Range<usize>> {
    let room = width.saturating_sub(line[..at].width());

    breaks(&line[at..], room, room)
        .into_iter()
        .map(|range| at + range.start..at + range.end)
        .collect()
}

/// The column of the next lines of `line` in `width` columns: the column of its first character that is not a space,
/// or after its list marker (`- `, `* ` or digits and `. `) when it has one. Zero when the next lines start at the
/// first column, also when that column leaves no room.
pub(super) fn kept_at(line: &str, width: usize) -> usize {
    let indent = line.len() - line.trim_start_matches(' ').len();
    let at = indent + marker(&line[indent..]);

    if at >= width { 0 } else { at }
}

/// The width of the list marker at the start of `text`: `- `, `* `, or ASCII digits then `. `. Zero when it has none.
fn marker(text: &str) -> usize {
    if text.starts_with("- ") || text.starts_with("* ") {
        return 2;
    }
    let digits = text.len()
        - text
            .trim_start_matches(|char: char| char.is_ascii_digit())
            .len();

    match digits > 0 && text[digits..].starts_with(". ") {
        true => digits + 2,
        false => 0,
    }
}
