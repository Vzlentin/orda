//! The parley view: the sketch and the question of the last answer of a parley agent, then its options, each with its
//! key, and the key of your own words.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::home::agent_place;
use super::{BACKGROUND, MUTED, TEXT, color, cut};
use crate::model::Role;
use crate::model::parley::{MY_PLAN, OWN_WORDS, ParleyState, ParleyView, Sent, ViewSize};

/// The columns before the body.
const INDENT: u16 = 2;

/// The top line, in `width` columns. Its left part is `parley` in bold, two spaces, and the work item, cut so that the
/// place fits after two spaces. Its right part is the place of the line of home of the parley, in the color of the mark
/// of the agent.
pub fn top(view: &ParleyView, width: usize, short: bool) -> (Line<'static>, Vec<Span<'static>>) {
    let place = agent_place(&view.agent, short);
    let word = Role::Parley.name();
    let used = word.width() + 2 + 2 + place.width();

    let path = Line::from(vec![
        Span::styled(word, Style::new().fg(TEXT).add_modifier(Modifier::BOLD)),
        Span::raw("  "),
        Span::raw(cut(&view.agent.title, width.saturating_sub(used), true)),
    ]);

    (
        path,
        vec![Span::styled(place, color(view.agent.state.mark()))],
    )
}

/// The key line: the keys that answer while the agent waits, else what it does.
pub fn keys(view: &ParleyView) -> String {
    match &view.state {
        ParleyState::Idle => {
            let letters: Vec<String> = view.letters().into_iter().map(String::from).collect();

            format!(
                "{} answer · ? explain · A artifact · esc back",
                letters.join(" ")
            )
        }
        ParleyState::Busy => match view.sent {
            Some(sent) => format!("sent {} · the parley works · esc back", sent_text(sent)),
            None => "the parley works · esc back".to_owned(),
        },
        ParleyState::Opening | ParleyState::Ended(_) => "esc back".to_owned(),
    }
}

/// The sent answer `sent` on the key line: the key of its option, `?`, `A`, or `your words`.
fn sent_text(sent: Sent) -> String {
    match sent {
        Sent::Option(key) => key.to_string(),
        Sent::Explain => "?".to_owned(),
        Sent::Page => "A".to_owned(),
        Sent::Own => "your words".to_owned(),
    }
}

/// `line` in lines of at most `width` columns, the first one in at most `first` columns: it breaks at the last space that
/// fits, and drops the spaces there, else at the last character that fits.
fn wrap(line: &str, first: usize, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest = line;

    loop {
        let room = if lines.is_empty() { first } else { width };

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
                lines.push(rest[..space].trim_end().to_owned());
                rest = rest[space..].trim_start_matches(' ');
            }
            None => {
                lines.push(rest[..end].to_owned());
                rest = &rest[end..];
            }
        }
    }

    lines.push(rest.to_owned());
    lines
}

/// The lines of the option `key` with `label` in `width` columns: the key, two spaces, and the label wrapped in the
/// room after them. The next lines start at the column of the label. The first line of the plan leaves room for
/// `my plan`, in the muted color at its right edge.
fn option_lines(key: char, label: &str, plan: bool, width: usize) -> Vec<Line<'static>> {
    let room = width.saturating_sub(3);
    let first = if plan {
        room.saturating_sub(2 + MY_PLAN.width())
    } else {
        room
    };

    wrap(label, first, room)
        .into_iter()
        .enumerate()
        .map(|(index, part)| match index {
            0 if plan => {
                let spaces = room.saturating_sub(part.width() + MY_PLAN.width());

                Line::from(vec![
                    Span::raw(format!("{key}  {part}{}", " ".repeat(spaces))),
                    Span::styled(MY_PLAN, Style::new().fg(MUTED)),
                ])
            }
            0 => Line::from(format!("{key}  {part}")),
            _ => Line::from(format!("   {part}")),
        })
        .collect()
}

/// The room of the answer in `body`, the body of the parley view: its columns after the indent, and its rows.
pub(super) fn room(body: Rect) -> ViewSize {
    ViewSize {
        columns: body.width.saturating_sub(INDENT),
        rows: body.height,
    }
}

/// Draws the question of `view` in `area`, after two columns: its text lines wrapped, a blank line, then the lines of
/// each option and of your own words. The lines of the sent option, or of your own words, have the background of the
/// cursor. When the lines do not fit, the first ones drop. While the agent is busy, all the lines are muted.
pub fn draw(frame: &mut Frame, area: Rect, view: &ParleyView) {
    let Some(ask) = &view.ask else {
        return;
    };
    let width = usize::from(room(area).columns);
    let own = view.own();
    let marked = view.sent.and_then(|sent| sent.key(own));

    // Each line carries whether it has the background of the cursor.
    let mut lines: Vec<(Line, bool)> = ask
        .text
        .iter()
        .flat_map(|line| wrap(line, width, width))
        .map(|line| (Line::from(line), false))
        .collect();

    let mut options: Vec<(Line, bool)> = ask
        .options
        .iter()
        .flat_map(|option| {
            let mark = Some(option.key) == marked;

            option_lines(option.key, &option.label, option.plan, width)
                .into_iter()
                .map(move |line| (line, mark))
        })
        .collect();

    if let Some(own) = own {
        let mark = Some(own) == marked;

        options.extend(
            option_lines(own, OWN_WORDS, false, width)
                .into_iter()
                .map(|line| (line, mark)),
        );
    }

    if !lines.is_empty() && !options.is_empty() {
        lines.push((Line::default(), false));
    }
    lines.extend(options);

    let first = lines.len().saturating_sub(usize::from(area.height));

    for ((line, mark), y) in lines.into_iter().skip(first).zip(area.top()..area.bottom()) {
        frame.render_widget(
            line,
            Rect::new(area.x + INDENT, y, area.width.saturating_sub(INDENT), 1),
        );

        if mark {
            frame.buffer_mut().set_style(
                Rect::new(area.x, y, area.width, 1),
                Style::new().bg(BACKGROUND),
            );
        }
    }

    if view.state == ParleyState::Busy {
        frame.buffer_mut().set_style(area, Style::new().fg(MUTED));
    }
}
