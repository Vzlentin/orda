//! The check of the structure of the vault, as the rules of the vault set it: each checked note has a type and a
//! description in its front matter and no Markdown link to a note, and each folder that holds a checked note has its
//! index. The notes that break it, with what each one lacks.

use std::collections::{BTreeSet, HashSet};

use super::NoteText;

/// The name of the index of a folder.
pub const INDEX: &str = "_index";

/// The last parts of the names of the notes that the check skips, at any depth.
const EXEMPT: [&str; 4] = [INDEX, "AGENTS", "README", "_log"];

/// The note at the root of the vault that Orda writes, which the check skips.
const RULES: &str = "rules";

/// What a note of the vault lacks, or breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lack {
    /// The index of a folder that holds a checked note: the vault does not have it.
    Index,
    /// No `type` in the front matter, or a blank one.
    Type,
    /// No `description` in the front matter, or a blank one.
    Description,
    /// A Markdown link to a note, where the rules want a wiki link.
    MarkdownLink,
}

impl Lack {
    /// What the list of the notes that break the structure shows for it.
    pub fn text(self) -> &'static str {
        match self {
            Lack::Index => "missing",
            Lack::Type => "no type",
            Lack::Description => "no description",
            Lack::MarkdownLink => "a Markdown link",
        }
    }
}

/// A note that breaks the structure of the vault: its name, with no `.md`, and what it lacks, in the order of `Lack`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Break {
    pub note: String,
    pub lacks: Vec<Lack>,
}

/// The notes that break the structure of the vault of the notes `notes`, each a name with no `.md` and its text,
/// sorted by name. The check skips the notes whose last part is `_index`, `AGENTS`, `README` or `_log`, and the note
/// `rules` at the root. A checked note breaks it with no type or a blank one, with no description or a blank one, or
/// with a Markdown link to a note. A folder, the root too, that holds a checked note and has no `_index` gives the
/// missing note `<folder>/_index`.
pub fn breaks(notes: &[(String, String)]) -> Vec<Break> {
    let names: HashSet<&str> = notes.iter().map(|(name, _)| name.as_str()).collect();
    let mut folders = BTreeSet::new();
    let mut breaks = Vec::new();

    for (name, text) in notes.iter().filter(|(name, _)| !exempt(name)) {
        folders.insert(name.rsplit_once('/').map_or("", |(folder, _)| folder));

        let note = NoteText::read(text);
        let blank =
            |value: &Option<String>| value.as_deref().is_none_or(|value| value.trim().is_empty());
        let lacks: Vec<Lack> = [
            (blank(&note.kind), Lack::Type),
            (blank(&note.description), Lack::Description),
            (markdown_link(&note.body), Lack::MarkdownLink),
        ]
        .into_iter()
        .filter_map(|(lacks, lack)| lacks.then_some(lack))
        .collect();

        if !lacks.is_empty() {
            breaks.push(Break {
                note: name.clone(),
                lacks,
            });
        }
    }

    for folder in folders {
        let index = match folder {
            "" => INDEX.to_owned(),
            folder => format!("{folder}/{INDEX}"),
        };
        if !names.contains(index.as_str()) {
            breaks.push(Break {
                note: index,
                lacks: vec![Lack::Index],
            });
        }
    }

    breaks.sort_by(|a, b| a.note.cmp(&b.note));
    breaks
}

/// Whether the check skips the note `name`.
fn exempt(name: &str) -> bool {
    let last = name.rsplit('/').next().unwrap_or_default();

    EXEMPT.contains(&last) || name == RULES
}

/// Whether a line of `body` has a Markdown link to a note, `[text](target)`, out of a fenced block and of inline code.
fn markdown_link(body: &[String]) -> bool {
    let mut fence: Option<&str> = None;

    body.iter().any(|line| {
        let trimmed = line.trim_start();
        let mark = ["```", "~~~"]
            .into_iter()
            .find(|mark| trimmed.starts_with(mark));

        match (fence, mark) {
            (Some(open), Some(mark)) if open == mark => fence = None,
            (Some(_), _) => {}
            (None, Some(mark)) => fence = Some(mark),
            (None, None) => {
                // The parts at even places are out of inline code.
                return line.split('`').step_by(2).any(has_note_link);
            }
        }
        false
    })
}

/// Whether `text` has a Markdown link whose target is a note: a target with no URL scheme whose path, before `#` or
/// `?`, ends with `.md`.
fn has_note_link(text: &str) -> bool {
    text.match_indices("](").any(|(at, _)| {
        let Some((rest, _)) = text[at + 2..].split_once(')') else {
            return false;
        };
        if !text[..at].contains('[') {
            return false;
        }
        let target = match rest.trim_start().strip_prefix('<') {
            Some(inside) => inside.split('>').next().unwrap_or_default(),
            None => rest.split_whitespace().next().unwrap_or_default(),
        };
        let path = target.split(['#', '?']).next().unwrap_or_default();

        !scheme(target) && path.ends_with(".md")
    })
}

/// Whether `target` starts with a URL scheme, such as `https:` or `mailto:`.
fn scheme(target: &str) -> bool {
    target.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|char: char| char.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|char| char.is_ascii_alphanumeric() || "+.-".contains(char))
    })
}
