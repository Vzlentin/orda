//! The thread view: the messages of a thread, oldest first, each with its author, its time and the state of a message
//! out; and the view of the source of a rule: the rule, who said it, and its message with its thread.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::home::{day, day_time};
use super::map::READING;
use super::{MUTED, TEXT, cut, wrap};
use crate::model::Model;
use crate::model::read::Read;
use crate::model::store::{author_name, thread_title};
use crate::model::thread::{SourceView, ThreadView};
use crate::project::{Direction, Message, MessageState, Person};

/// The key line of the thread view and of the view of a source.
pub const KEYS: &str = "esc back";

/// The columns before the text of a message.
const INDENT: usize = 2;

/// The columns of a label of the view of a source, with the spaces after it.
const LABEL: usize = 9;

/// The left part of the top line, in `width` columns, with room for `right` columns after it: `word` in bold, two
/// spaces and `title`, cut with `…`.
fn top(word: &'static str, title: &str, width: usize, right: usize) -> Line<'static> {
    let room = width.saturating_sub(word.width() + 2 + if right > 0 { right + 2 } else { 0 });

    Line::from(vec![
        Span::styled(word, Style::new().fg(TEXT).add_modifier(Modifier::BOLD)),
        Span::raw("  "),
        Span::raw(cut(title, room, true)),
    ])
}

/// The top line of the thread view in `width` columns: `thread` and its title, then the count of its messages, muted,
/// after the read.
pub fn thread_top(view: &ThreadView, width: usize) -> (Line<'static>, Vec<Span<'static>>) {
    let count = view.read.ready().map(|read| match read.messages.len() {
        1 => "1 message".to_owned(),
        count => format!("{count} messages"),
    });
    let right = count.as_deref().map_or(0, UnicodeWidthStr::width);
    let parts = count
        .into_iter()
        .map(|count| Span::styled(count, Style::new().fg(MUTED)))
        .collect();

    (top("thread", &view.title, width, right), parts)
}

/// The top line of the view of a source in `width` columns: `source` and the name of its rule.
pub fn source_top(view: &SourceView, width: usize) -> Line<'static> {
    top("source", &view.rule.name, width, 0)
}

/// Draws the messages of `view` in `area`: for each one, its author in bold, its time, and the state of a message out,
/// muted, then the lines of its text wrapped `INDENT` columns in, with a blank row between two messages. When they do
/// not fit, the first rows drop. A thread that reads draws a muted `reading…`, and one that failed draws nothing.
pub fn draw_thread(frame: &mut Frame, area: Rect, model: &Model, view: &ThreadView) {
    let messages = match &view.read {
        Read::Reading => {
            draw_rows(frame, area, vec![reading()]);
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
        rows.push(header(message, model.persons(), width));
        rows.extend(
            text(&message.text, width.saturating_sub(INDENT))
                .into_iter()
                .map(|line| Line::raw(format!("{:INDENT$}{line}", ""))),
        );
    }

    let skip = rows.len().saturating_sub(usize::from(area.height));
    draw_rows(frame, area, rows.into_iter().skip(skip).collect());
}

/// The header of `message` in `width` columns: its author in bold, two spaces and its time, then for a message out,
/// two spaces and its state, muted.
fn header(message: &Message, persons: &[Person], width: usize) -> Line<'static> {
    let mut place = day_time(message.at);

    if message.direction == Direction::Out {
        place = format!("{place}  {}", state(message.state));
    }
    let author = author_name(message.from, persons).into_owned();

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

fn state(state: MessageState) -> &'static str {
    match state {
        MessageState::Received => "received",
        MessageState::Draft => "draft",
        MessageState::Sent => "sent",
        MessageState::Answered => "answered",
        MessageState::Dropped => "dropped",
    }
}

/// The lines of `text` in `width` columns: each of its lines wrapped.
fn text(text: &str, width: usize) -> Vec<String> {
    text.lines()
        .flat_map(|line| wrap(line, width, width))
        .collect()
}

/// Draws the source of `view` in `area`, each line after its label in the muted color: `rule` with its name and its
/// value, `said by` with who said it and the day of its change, then the `thread`, the author and the time of the
/// message (`from`) and its `text`. While the search runs, a muted `reading…` follows `said by`, and when no thread
/// has the message, a muted `message <id> is in no thread`.
pub fn draw_source(frame: &mut Frame, area: Rect, model: &Model, view: &SourceView) {
    let persons = model.persons();
    let room = usize::from(area.width).saturating_sub(LABEL);
    let rule = &view.rule;
    let mut rows = field(
        "rule",
        &text(&format!("{} · {}", rule.name, rule.value), room),
    );
    rows.extend(field(
        "said by",
        &[cut(
            &format!("{} · {}", author_name(rule.said_by, persons), day(rule.at)),
            room,
            true,
        )],
    ));

    match &view.read {
        Read::Reading => rows.push(reading()),
        Read::Failed(_) => {}
        Read::Ready(found) => match found.as_ref() {
            None => rows.push(Line::styled(
                format!("message {} is in no thread", rule.source),
                Style::new().fg(MUTED),
            )),
            Some(found) => {
                let title = thread_title(&found.thread, persons);
                let from = format!(
                    "{} · {}",
                    author_name(found.message.from, persons),
                    day_time(found.message.at)
                );
                rows.extend(field("thread", &[cut(&title, room, true)]));
                rows.extend(field("from", &[cut(&from, room, true)]));
                rows.extend(field("text", &text(&found.message.text, room)));
            }
        },
    }

    draw_rows(frame, area, rows);
}

/// The rows of `lines` after `label` in the muted color, in a column of `LABEL` columns: the label on the first row
/// only.
fn field(label: &str, lines: &[String]) -> Vec<Line<'static>> {
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let label = if index == 0 { label } else { "" };
            Line::from(vec![
                Span::styled(format!("{label:LABEL$}"), Style::new().fg(MUTED)),
                Span::raw(line.clone()),
            ])
        })
        .collect()
}

fn reading() -> Line<'static> {
    Line::styled(READING, Style::new().fg(MUTED))
}

/// Draws `rows` from the first row of `area`, as many as fit.
fn draw_rows(frame: &mut Frame, area: Rect, rows: Vec<Line<'static>>) {
    for (line, y) in rows.into_iter().zip(area.top()..area.bottom()) {
        frame.render_widget(line, Rect::new(area.x, y, area.width, 1));
    }
}
