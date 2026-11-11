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
use crate::model::parley::{MY_PLAN, OWN_WORDS, ParleyState, ParleyView, Sent};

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

/// `line` in lines of at most `width` columns: it breaks at the last space that fits, and drops the spaces there, else
/// at the last character that fits.
fn wrap(line: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest = line;

    while rest.width() > width {
        let mut used = 0;
        let mut end = 0;
        let mut space = None;

        for (at, char) in rest.char_indices() {
            used += char.width().unwrap_or(0);

            // A space just after the room is a place to break too.
            if char == ' ' {
                space = Some(at);
            }
            if used > width {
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

/// Draws the question of `view` in `area`, after two columns: its text lines wrapped, a blank line, then one line for
/// each option and one for your own words. The line of the sent option, or of your own words, has the background of
/// the cursor. When the lines do not fit, the first ones drop. While the agent is busy, all the lines are muted.
pub fn draw(frame: &mut Frame, area: Rect, view: &ParleyView) {
    let Some(ask) = &view.ask else {
        return;
    };
    let width = usize::from(area.width.saturating_sub(INDENT));
    let own = view.own();
    let marked = view.sent.and_then(|sent| sent.key(own));

    // Each line carries whether it has the background of the cursor.
    let mut lines: Vec<(Line, bool)> = ask
        .text
        .iter()
        .flat_map(|line| wrap(line, width))
        .map(|line| (Line::from(line), false))
        .collect();

    let mut options: Vec<(Line, bool)> = ask
        .options
        .iter()
        .map(|option| {
            let room = width.saturating_sub(3);
            let mark = Some(option.key) == marked;

            if !option.plan {
                let line = Line::from(format!(
                    "{}  {}",
                    option.key,
                    cut(&option.label, room, true)
                ));
                return (line, mark);
            }

            let label = cut(
                &option.label,
                room.saturating_sub(2 + MY_PLAN.width()),
                true,
            );
            let spaces = room.saturating_sub(label.width() + MY_PLAN.width());
            let line = Line::from(vec![
                Span::raw(format!("{}  {label}{}", option.key, " ".repeat(spaces))),
                Span::styled(MY_PLAN, Style::new().fg(MUTED)),
            ]);

            (line, mark)
        })
        .collect();

    if let Some(own) = own {
        let line = Line::from(format!(
            "{own}  {}",
            cut(OWN_WORDS, width.saturating_sub(3), true)
        ));
        options.push((line, Some(own) == marked));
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
