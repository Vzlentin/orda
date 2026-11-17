//! The text of a note of the vault and its wiki links: `[[note]]`, `[[note|text]]` and `[[note\|text]]` in a note, an
//! ask, a goal or a term, the note of the vault that each one names, and the text that it shows; the front matter and
//! the body of a note, the entries of the index `_index.md`, the note that a link names among the notes of the vault,
//! the selected link of a view after `tab`, the flowcharts of a note (see `flowchart`), and the check of the structure
//! of the vault (see `structure`).

pub mod flowchart;
pub mod structure;

use std::ops::Range;
use std::path::Path;

use super::Turn;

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

/// The hint of a link to the note `name` that the vault does not have.
pub fn missing(name: &str) -> String {
    format!("no note {name} in the vault")
}

/// What the link to the note `name` opens among the sorted names of the notes of the vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The note with this name.
    Note(String),
    /// No note: the vault does not have it.
    Missing,
    /// A file of the vault that is not a note, such as an image.
    File,
}

/// What the link to the note `name` opens: the note of that path from the vault, else for a name with no `/` the first
/// note whose last part is that name, as Obsidian finds it. A name with no note whose last part has an extension that
/// is not `md` is a file, and another name is missing.
pub fn resolve(name: &str, notes: &[String]) -> Target {
    let last = |note: &str| note.rsplit('/').next().unwrap_or_default().to_owned();
    let found = notes.iter().find(|note| *note == name).or_else(|| {
        (!name.contains('/'))
            .then(|| notes.iter().find(|note| last(note) == name))
            .flatten()
    });

    match found {
        Some(note) => Target::Note(note.clone()),
        None if Path::new(&last(name))
            .extension()
            .is_some_and(|extension| extension != "md") =>
        {
            Target::File
        }
        None => Target::Missing,
    }
}

/// A link of a note that counts: to a note of the vault, or to the note `name` that the vault does not have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoteLink {
    Note(String),
    Missing(String),
}

/// The link of a note to `target` among the sorted names of the notes of the vault, as `resolve` finds its note, or
/// none for a link to a file that is not a note, which is no link.
pub fn note_link(target: &str, notes: &[String]) -> Option<NoteLink> {
    let name = note(target);

    match resolve(name, notes) {
        Target::Note(note) => Some(NoteLink::Note(note)),
        Target::Missing => Some(NoteLink::Missing(name.to_owned())),
        Target::File => None,
    }
}

/// The links of the lines `body` of a note among the sorted names of the notes of the vault, in order, as `note_link`
/// gives them.
pub fn note_links<'a>(body: impl IntoIterator<Item = &'a str>, notes: &[String]) -> Vec<NoteLink> {
    body.into_iter()
        .flat_map(|line| links(line).into_iter().map(|(_, target, _)| target))
        .filter_map(|target| note_link(target, notes))
        .collect()
}

/// A note of the vault: the type and the description of its front matter, when it has them, the lines of its body,
/// and the flowcharts of its body.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoteText {
    pub kind: Option<String>,
    pub description: Option<String>,
    pub body: Vec<String>,
    pub charts: Vec<flowchart::Chart>,
}

impl NoteText {
    /// The note of `text`. Its front matter is the lines between a first line `---` and the next line `---`, its
    /// `type:` line gives the type and its `description:` line the description, with no quotes around them. The body is
    /// the lines after it, and its flowcharts are the blocks that `flowchart::charts` reads.
    pub fn read(text: &str) -> NoteText {
        let lines: Vec<&str> = text.lines().collect();
        let end = (lines.first() == Some(&"---"))
            .then(|| lines.iter().skip(1).position(|line| *line == "---"))
            .flatten()
            .map(|at| at + 1);
        let Some(end) = end else {
            return NoteText::of(None, None, &lines);
        };

        let field = |key: &str| {
            lines[1..end].iter().find_map(|line| {
                let value = line.strip_prefix(key)?.trim();
                Some(
                    value
                        .trim_matches(|char| char == '"' || char == '\'')
                        .to_owned(),
                )
            })
        };
        NoteText::of(field("type:"), field("description:"), &lines[end + 1..])
    }

    /// The note of the type `kind`, the description `description` and the body `body`, with its flowcharts.
    fn of(kind: Option<String>, description: Option<String>, body: &[&str]) -> NoteText {
        let body: Vec<String> = body.iter().map(|line| (*line).to_owned()).collect();

        NoteText {
            kind,
            description,
            charts: flowchart::charts(&body),
            body,
        }
    }
}

/// An entry of the list of the vault: the name of a note, the text after its link on the line of the index, and
/// whether the vault has that note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub note: String,
    pub about: String,
    pub found: bool,
}

/// The entries of the index `text` among the sorted names of the notes of the vault: each line `- ` or `* ` whose first
/// link names a note, in order, with that note, else its name as typed, and the text after the link with no leading
/// `- ` and its links as the text that they show.
pub fn index(text: &str, notes: &[String]) -> Vec<Entry> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim_start();
            let item = line.strip_prefix("- ").or(line.strip_prefix("* "))?;
            let (range, target, _) = links(item).into_iter().next()?;
            let name = note(target);
            let (note, found) = match resolve(name, notes) {
                Target::Note(note) => (note, true),
                Target::Missing => (name.to_owned(), false),
                Target::File => return None,
            };
            let after = item[range.end..].trim();
            let about = after.strip_prefix("- ").unwrap_or(after);

            Some(Entry {
                note,
                about: shown(about),
                found,
            })
        })
        .collect()
}

/// `line` with each link as the text that it shows.
fn shown(line: &str) -> String {
    pieces(line)
        .into_iter()
        .map(|piece| match piece {
            Piece::Text(text) => text,
            Piece::Link { shown, .. } => shown,
        })
        .collect()
}

/// The selected link of `count` links after `tab` with `Turn::Next` from `link`: the next one, and the first one after
/// the last one or with none selected. With `Turn::Back`, the link before, and the last one before the first one or
/// with none selected. With no link, none.
pub fn cycle(link: Option<usize>, count: usize, turn: Turn) -> Option<usize> {
    (count > 0).then(|| match (link, turn) {
        (None, Turn::Next) => 0,
        (None, Turn::Back) => count - 1,
        (Some(link), Turn::Next) => (link + 1) % count,
        (Some(link), Turn::Back) => (link + count - 1) % count,
    })
}
