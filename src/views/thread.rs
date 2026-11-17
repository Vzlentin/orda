//! The thread view: the messages of a thread, oldest first, each with its author, its time and the state of a message
//! out, or its list of persons, to add with `+` or to pick the author of a message with `r`; and the view of the source
//! of a rule: its message, drawn as in a thread.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::boxes::{self, LIST_KEYS};
use super::{MUTED, TEXT, cut, draw_rows, marks, reading};
use crate::day::day_time;
use crate::model::Model;
use crate::model::read::Read;
use crate::model::store::author_name;
use crate::model::thread::{Purpose, SourceView, ThreadView};
use crate::project::{Direction, Message, MessageState, Person};

/// The key line of the view of a source.
pub const KEYS: &str = "esc back";

/// The key line of the thread view with its list of persons closed.
const THREAD_KEYS: &str = "t you said · r reply · + add · e edit · esc back";

/// The key line of the thread view with its list of persons closed, below 60 columns.
const SHORT_THREAD_KEYS: &str = "t you said · r reply · + add · e edit";

/// The key line of the list of `r`, which picks the author of a message.
const PICK_KEYS: &str = "↑↓ select · enter pick · esc back";

/// The columns before the text of a message.
const INDENT: usize = 2;

/// The top line in `width` columns: `word` in bold, two spaces and `title`, cut with `…`.
fn top(word: &'static str, title: &str, width: usize) -> Line<'static> {
    let room = width.saturating_sub(word.width() + 2);

    Line::from(vec![
        Span::styled(word, Style::new().fg(TEXT).add_modifier(Modifier::BOLD)),
        Span::raw("  "),
        Span::raw(cut(title, room, true)),
    ])
}

/// The top line of the thread view in `width` columns: `thread` and its title.
pub fn thread_top(view: &ThreadView, width: usize) -> Line<'static> {
    top("thread", &view.title, width)
}

/// The top line of the view of a source in `width` columns: `source` and the name of its rule.
pub fn source_top(view: &SourceView, width: usize) -> Line<'static> {
    top("source", &view.name, width)
}

/// The key line of the thread view: of its list of persons while it is open, else with no `esc back` when `short`.
pub fn thread_keys(view: &ThreadView, short: bool) -> &'static str {
    match view.list.as_ref().map(|list| list.purpose) {
        Some(Purpose::Join) => LIST_KEYS,
        Some(Purpose::Author) => PICK_KEYS,
        None if short => SHORT_THREAD_KEYS,
        None => THREAD_KEYS,
    }
}

/// Draws the list of persons in `area`: a line for each person of `persons`, with its name and the description of
/// its note at the end, muted, and the selected background on the line `at` of the cursor.
fn draw_join(frame: &mut Frame, area: Rect, model: &Model, persons: Vec<&Person>, at: usize) {
    let entries = persons
        .into_iter()
        .enumerate()
        .map(|(index, person)| {
            let about = model.person_description(person).unwrap_or_default();
            (
                vec![Span::raw(person.name.clone())],
                about.to_owned(),
                index == at,
            )
        })
        .collect();

    boxes::list(frame, area, entries);
}

/// Draws the list of persons of `view` in `area` while it is open, else the messages of `view`: for each one, its
/// author in bold, its time, and the state of a message out, muted, then the lines of its text wrapped `INDENT` columns
/// in, with a blank row between two messages. When they do not fit, the first rows drop. A thread that reads draws a
/// muted `reading…`, and one that failed draws nothing.
pub fn draw_thread(frame: &mut Frame, area: Rect, model: &Model, view: &ThreadView) {
    if let Some((persons, at)) = model.person_list(view) {
        draw_join(frame, area, model, persons, at);
        return;
    }
    let messages = match &view.read {
        Read::Reading => {
            draw_rows(frame, area, vec![reading()], 0, None);
            return;
        }
        Read::Failed(_) => return,
        Read::Ready(read) => &read.messages,
    };
    let width = usize::from(area.width);
    let mut rows = Vec::new();

    for (index, message) in messages.iter().enumerate() {
        if index > 0 {
            rows.push(Line::default());
        }
        rows.extend(message_rows(message, model, width));
    }

    let last = rows.len().saturating_sub(1);
    draw_rows(frame, area, rows, last, None);
}

/// The rows of `message` in `width` columns: its header, then the lines of its text wrapped `INDENT` columns in.
fn message_rows(message: &Message, model: &Model, width: usize) -> Vec<Line<'static>> {
    let mut rows = vec![header(message, model, width)];

    rows.extend(
        marks::wrapped(&message.text, width.saturating_sub(INDENT))
            .into_iter()
            .map(|line| Line::raw(format!("{:INDENT$}{line}", ""))),
    );
    rows
}

/// The header of `message` in `width` columns: its author in bold, two spaces and its time, then for a message out
/// of a state that Orda knows, two spaces and its state, muted.
fn header(message: &Message, model: &Model, width: usize) -> Line<'static> {
    let mut place = day_time(message.at, model.zone());

    if message.direction == Direction::Out
        && let Some(state) = state(message.state)
    {
        place = format!("{place}  {state}");
    }
    let author = author_name(message.from, model.persons()).into_owned();

    Line::from(super::cut_spans(
        vec![
            Span::styled(author, Style::new().fg(TEXT).add_modifier(Modifier::BOLD)),
            Span::raw("  "),
            Span::styled(place, Style::new().fg(MUTED)),
        ],
        width,
        true,
    ))
}

fn state(state: MessageState) -> Option<&'static str> {
    match state {
        MessageState::Received => Some("received"),
        MessageState::Draft => Some("draft"),
        MessageState::Sent => Some("sent"),
        MessageState::Answered => Some("answered"),
        MessageState::Dropped => Some("dropped"),
        MessageState::Unknown => None,
    }
}

/// Draws the source of `view` in `area`: its message as the thread view draws a message. While the read runs, it
/// draws a muted `reading…`, when the rule has no thread or its thread does not have the message, a muted
/// `message <id> is in no thread`, and after a failed read, nothing.
pub fn draw_source(frame: &mut Frame, area: Rect, model: &Model, view: &SourceView) {
    let rows = match &view.read {
        Read::Reading => vec![reading()],
        Read::Failed(_) => return,
        Read::Ready(found) => match found.as_ref() {
            None => vec![Line::styled(
                format!("message {} is in no thread", view.source),
                Style::new().fg(MUTED),
            )],
            Some(message) => message_rows(message, model, usize::from(area.width)),
        },
    };

    draw_rows(frame, area, rows, 0, None);
}
