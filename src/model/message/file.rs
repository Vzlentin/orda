//! The thread as one Markdown file for the editor: a title line, then a block for each message, with a heading of its
//! author, its time and its ID, and its text, with one more `\` before each line that starts with `## ` after zero or
//! more `\`; and the parse of the saved file into the changes of the messages.

use std::fmt::Write;

use crate::day::{Zone, day_year_time, parse_day_year_time};
use crate::model::store::person_name;
use crate::project::{Author, Change, Message, Person, ThreadMessages};

/// The author word of the user.
const YOU: &str = "you";

/// The start of a heading of a block.
const HEADING: &str = "## ";

/// The thread `thread` as a file for one edit: the messages that Orda wrote in it, to diff the saved file against, the
/// author word of each author of the file, the zone of the times, and the text that the field of a message had, with
/// its author, as a last block with no time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadFile {
    pub thread: u64,
    title: String,
    messages: Vec<Message>,
    /// The author word of the user, then of each person of the thread, then of each other author of a message. Only
    /// the first `members` words parse back to their author.
    names: Vec<(Author, String)>,
    members: usize,
    zone: Zone,
    typed: Option<(Author, String)>,
}

/// A block of the saved file: its heading with no ID, its author word, its time and its ID when it has them, and its
/// text with no blank line at its start or its end.
struct Block<'a> {
    heading: &'a str,
    word: &'a str,
    time: Option<&'a str>,
    id: Option<&'a str>,
    text: String,
}

impl ThreadFile {
    /// The file of the thread `thread` with `title` and the read `read`, with the persons of the store `persons`, the
    /// times in `zone`, and `typed` as its last block.
    pub fn new(
        thread: u64,
        title: &str,
        read: &ThreadMessages,
        persons: &[Person],
        zone: Zone,
        typed: Option<(Author, String)>,
    ) -> ThreadFile {
        let name = |id: u64| (Author::Person(id), person_name(id, persons).into_owned());
        let mut names = vec![(Author::User, YOU.to_owned())];
        names.extend(read.thread.persons.iter().map(|id| name(*id)));
        let members = names.len();
        for message in &read.messages {
            if let Author::Person(id) = message.from
                && !names.iter().any(|(author, _)| *author == message.from)
            {
                names.push(name(id));
            }
        }

        ThreadFile {
            thread,
            title: title.to_owned(),
            messages: read.messages.clone(),
            names,
            members,
            zone,
            typed,
        }
    }

    /// The author word of `author`: `you`, or the name of a person as `person_name` gives it.
    fn word(&self, author: Author) -> &str {
        self.names
            .iter()
            .find(|(known, _)| *known == author)
            .map_or("", |(_, word)| word.as_str())
    }

    /// The text of the file: `# <title>`, then for each message `## <author> · <day month year HH:MM> <!-- <id> -->`
    /// and its text, and the typed block last, with a heading of its author alone. Each text is escaped, so that no
    /// line of a text starts a block.
    pub fn text(&self) -> String {
        let mut text = format!("# {}\n", self.title);

        for message in &self.messages {
            let word = self.word(message.from);
            let at = day_year_time(message.at, self.zone);
            let _ = write!(
                text,
                "\n{HEADING}{word} · {at} <!-- {} -->\n\n{}\n",
                message.id,
                escaped(&message.text)
            );
        }
        if let Some((from, typed)) = &self.typed {
            let _ = write!(
                text,
                "\n{HEADING}{}\n\n{}\n",
                self.word(*from),
                escaped(typed)
            );
        }

        text
    }

    /// The author of the author word `word`: the user for `you`, else the first person of the thread with that name.
    fn author(&self, word: &str) -> Option<Author> {
        self.names[..self.members]
            .iter()
            .find(|(_, known)| known == word)
            .map(|(author, _)| *author)
    }

    /// The time of `time` in the zone of the file, when the block has a time.
    fn time(&self, time: Option<&str>) -> Result<Option<u64>, String> {
        time.map(|time| parse_day_year_time(time, self.zone).ok_or(format!("not a time: {time}")))
            .transpose()
    }

    /// The changes from the messages of the file to `saved`, in order: an edit for each block of a message whose text,
    /// author or time changed, a delete for each message that has no block, and a log for each block with no ID and
    /// with a text. A time in the same minute as that of its message is no change, and a block of a message with no
    /// time keeps its time. A block that does not parse, or whose ID the file does not have or has twice, gives an
    /// error that names it, and no change.
    pub fn changes(&self, saved: &str) -> Result<Vec<Change>, String> {
        let (mut edits, mut logs, mut seen) = (Vec::new(), Vec::new(), Vec::new());

        for block in blocks(saved)? {
            let fail = |reason: String| format!("block \"{}\": {reason}", block.heading);
            let at = self.time(block.time).map_err(fail)?;
            let author = |word: &str| {
                self.author(word)
                    .ok_or_else(|| fail(format!("no person {word} in this thread")))
            };
            let Some(id) = block.id else {
                if !block.text.is_empty() {
                    let from = author(block.word)?;
                    logs.push(Change::Log {
                        from,
                        at,
                        text: block.text,
                    });
                }
                continue;
            };
            let message = id
                .parse::<u64>()
                .ok()
                .and_then(|id| self.messages.iter().find(|message| message.id == id))
                .ok_or_else(|| fail(format!("no message {id} in this thread")))?;
            if seen.contains(&message.id) {
                return Err(fail(format!("message {id} twice")));
            }
            seen.push(message.id);
            if block.text.is_empty() {
                return Err(fail("no text: remove the block to delete it".to_owned()));
            }
            let from = if block.word == self.word(message.from) {
                None
            } else {
                Some(author(block.word)?).filter(|from| *from != message.from)
            };
            let at = at.filter(|at| at / 60_000 != message.at / 60_000);
            let same = block.text == trimmed(message.text.lines());
            if same && from.is_none() && at.is_none() {
                continue;
            }
            edits.push(Change::Edit {
                message: message.id,
                text: if same {
                    message.text.clone()
                } else {
                    block.text
                },
                at,
                from,
            });
        }
        let deletes = self
            .messages
            .iter()
            .filter(|message| !seen.contains(&message.id))
            .map(|message| Change::Delete {
                message: message.id,
            });

        Ok(edits.into_iter().chain(deletes).chain(logs).collect())
    }
}

/// The blocks of `saved`: each line that starts with `## ` starts a block, and the lines before the first one are the
/// title. The text of a block has its escapes removed. A heading that ends with `-->` and has no `<!--` gives an error.
fn blocks(saved: &str) -> Result<Vec<Block<'_>>, String> {
    let mut blocks = Vec::new();
    let mut lines = saved
        .lines()
        .skip_while(|line| !line.starts_with(HEADING))
        .peekable();

    while let Some(line) = lines.next() {
        let mut body = Vec::new();
        while let Some(next) = lines.next_if(|line| !line.starts_with(HEADING)) {
            body.push(next);
        }
        let line = line.trim_end();
        let (heading, id) = match line.strip_suffix("-->") {
            Some(start) => {
                let (heading, id) = start
                    .rsplit_once("<!--")
                    .ok_or_else(|| format!("block \"{line}\": no <!-- before -->"))?;
                (heading.trim_end(), Some(id.trim()))
            }
            None => (line, None),
        };
        let head = heading.get(HEADING.len()..).unwrap_or_default();
        let (word, time) = match head.split_once(" · ") {
            Some((word, time)) => (word.trim(), Some(time.trim())),
            None => (head.trim(), None),
        };
        blocks.push(Block {
            heading,
            word,
            time,
            id,
            text: trimmed(body.into_iter().map(unescaped)),
        });
    }

    Ok(blocks)
}

/// Whether `line` starts with `## ` after zero or more `\`.
fn escapes(line: &str) -> bool {
    line.trim_start_matches('\\').starts_with(HEADING)
}

/// `text` with a `\` before each line that starts with `## ` after zero or more `\`.
fn escaped(text: &str) -> String {
    text.split('\n')
        .map(|line| {
            if escapes(line) {
                format!("\\{line}")
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `line` with no first `\` when it starts with `\` and then `## ` after zero or more `\`.
fn unescaped(line: &str) -> &str {
    match line.strip_prefix('\\') {
        Some(rest) if escapes(rest) => rest,
        _ => line,
    }
}

/// `lines` joined with line breaks, with no blank line at the start or at the end.
fn trimmed<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    let lines: Vec<&str> = lines.collect();
    let blank = |line: &&str| line.trim().is_empty();
    let start = lines
        .iter()
        .position(|line| !blank(line))
        .unwrap_or(lines.len());
    let end = lines
        .iter()
        .rposition(|line| !blank(line))
        .map_or(start, |end| end + 1);

    lines[start..end].join("\n")
}
