//! The parley view: the sketch and the question of the last answer of a parley agent, then its options, each with its
//! key, and the key of your own words. On the read-back and on the contract, the terms of the parley file.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::home::{READ_BACK, agent_place};
use super::{BACKGROUND, MUTED, TEXT, color, cut, wrap};
use crate::model::parley::{Ask, MY_PLAN, OWN_WORDS, ParleyState, ParleyView, Sent, ViewSize};
use crate::model::{Mark, Role};
use crate::parley::{Stage, Term};

/// The columns before the body.
const INDENT: u16 = 2;

/// The right part of the top line of a contract.
const CONTRACT: &str = "contract";

/// The first row of the view while the agent works before its first answer.
const WORKING: &str = "working…";

/// The top line, in `width` columns. Its left part is `parley` in bold, two spaces, and the work item of the view, cut
/// so that the place fits after two spaces. Its right part is the place: of the line of home of the parley in the color
/// of the mark of the agent on a question, `read-back` in that color on the read-back, and `contract` in the color of a
/// run that ended well.
pub fn top(view: &ParleyView, width: usize, short: bool) -> (Line<'static>, Vec<Span<'static>>) {
    let agent = color(view.agent.state.mark());
    let (place, place_color) = match view.stage() {
        Stage::Question { .. } => (agent_place(&view.agent, short), agent),
        Stage::ReadBack => (READ_BACK.to_owned(), agent),
        Stage::Contract => (CONTRACT.to_owned(), color(Mark::EndedWell)),
    };
    let word = Role::Parley.name();
    let used = word.width() + 2 + 2 + place.width();

    let path = Line::from(vec![
        Span::styled(word, Style::new().fg(TEXT).add_modifier(Modifier::BOLD)),
        Span::raw("  "),
        Span::raw(cut(&view.title, width.saturating_sub(used), true)),
    ]);

    (
        path,
        vec![Span::styled(place, Style::new().fg(place_color))],
    )
}

/// The key line: on the contract, what `enter` and `esc` do. Else the keys that answer while the agent waits, and what
/// it does while it works.
pub fn keys(view: &ParleyView) -> String {
    match (view.stage(), &view.state) {
        (Stage::Contract, _) => "enter build · esc back".to_owned(),
        (Stage::ReadBack, ParleyState::Idle) => {
            "enter ok · type to correct · ? explain · A artifact · ↑↓ scroll · esc back".to_owned()
        }
        (Stage::Question { .. }, ParleyState::Idle) => {
            let letters: Vec<String> = view.letters().into_iter().map(String::from).collect();

            format!(
                "{} answer · ? explain · A artifact · esc back",
                letters.join(" ")
            )
        }
        (_, ParleyState::Busy) => match &view.sent {
            Some(sent) => format!("sent {} · the parley works · esc back", sent_text(sent)),
            None => "the parley works · esc back".to_owned(),
        },
        (_, ParleyState::Opening | ParleyState::Ended(_)) => "esc back".to_owned(),
    }
}

/// The sent answer `sent` on the key line: the key of its option, `?`, `A`, `your words` or `ok`.
fn sent_text(sent: &Sent) -> String {
    match sent {
        Sent::Option(key) => key.to_string(),
        Sent::Explain => "?".to_owned(),
        Sent::Page => "A".to_owned(),
        Sent::Own(_) => "your words".to_owned(),
        Sent::Ok => "ok".to_owned(),
    }
}

/// `line` in lines of at most `width` columns, as `wrap` breaks it, with each next line at the column of the first
/// character of `line` that is not a space.
fn wrap_kept(line: &str, width: usize) -> Vec<String> {
    let indent = line.len() - line.trim_start_matches(' ').len();

    if indent == 0 || indent >= width {
        return wrap(line, width, width);
    }
    let pad = " ".repeat(indent);

    wrap(&line[indent..], width - indent, width - indent)
        .into_iter()
        .map(|part| format!("{pad}{part}"))
        .collect()
}

/// The lines of `text` in `width` columns, each wrapped as `wrap_kept` wraps it, and each with `mark`, whether it has
/// the background of the cursor.
fn text_lines<'a>(
    text: impl IntoIterator<Item = &'a str>,
    width: usize,
    mark: bool,
) -> impl Iterator<Item = (Line<'static>, bool)> {
    text.into_iter()
        .flat_map(move |line| wrap_kept(line, width))
        .map(move |line| (Line::from(line), mark))
}

/// The lines of `term` in `width` columns: its number, two spaces, its title, `: ` and its label, wrapped with the next
/// lines at the column of the title, then each of its words under it in the muted color, at the same column.
fn term_lines(term: &Term, width: usize) -> Vec<Line<'static>> {
    let key = format!("{}  ", term.n);
    let pad = " ".repeat(key.width());
    let room = width.saturating_sub(key.width());
    let text = format!("{}: {}", term.title, term.label);

    let rows = wrap(&text, room, room)
        .into_iter()
        .enumerate()
        .map(|(index, part)| match index {
            0 => Line::from(format!("{key}{part}")),
            _ => Line::from(format!("{pad}{part}")),
        });
    let words = term.words.iter().flat_map(|words| {
        wrap(words, room, room)
            .into_iter()
            .map(|part| Line::styled(format!("{pad}{part}"), Style::new().fg(MUTED)))
    });

    rows.chain(words).collect()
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

/// The lines of `view` in `width` columns, each with whether it has the background of the cursor. While the agent works
/// before its first answer, the first line says so. The aside comes first: on a question, and on the terms when it
/// answers a `?` or an `A` of the view. On a question, its text lines, a blank line, then the lines of each option and
/// of your own words, which show the sent draft. On the read-back and on the contract, the terms with a blank line
/// between two, then the sent draft.
fn lines(view: &ParleyView, width: usize) -> Vec<(Line<'static>, bool)> {
    let stage = view.stage();

    let working = (view.ask.is_none() && view.state == ParleyState::Busy)
        .then(|| (Line::styled(WORKING, Style::new().fg(MUTED)), false));
    let aside = view
        .aside
        .as_ref()
        .filter(|aside| matches!(stage, Stage::Question { .. }) || aside.asked)
        .map(|aside| {
            text_lines(aside.text.lines(), width, false).chain([(Line::default(), false)])
        });
    let draft = match &view.sent {
        Some(Sent::Own(text)) => Some(text.as_str()),
        _ => None,
    };
    let body = match stage {
        Stage::Question { .. } => view
            .ask
            .as_ref()
            .map(|ask| question(view, ask, draft, width))
            .unwrap_or_default(),
        Stage::ReadBack | Stage::Contract => terms(view, draft, width),
    };

    let mut lines: Vec<(Line, bool)> = working
        .into_iter()
        .chain(aside.into_iter().flatten())
        .chain(body)
        .collect();

    while lines.last().is_some_and(|(line, _)| line.width() == 0) {
        lines.pop();
    }
    lines
}

/// The lines of the terms of the parley file of `view` in `width` columns, with a blank line between two, then the sent
/// `draft`, which has the background of the cursor.
fn terms(view: &ParleyView, draft: Option<&str>, width: usize) -> Vec<(Line<'static>, bool)> {
    let mut lines: Vec<(Line, bool)> = Vec::new();
    let terms = view.file.iter().flat_map(|file| file.terms());

    for (index, term) in terms.enumerate() {
        if index > 0 {
            lines.push((Line::default(), false));
        }
        lines.extend(
            term_lines(&term, width)
                .into_iter()
                .map(|line| (line, false)),
        );
    }

    if let Some(draft) = draft {
        lines.push((Line::default(), false));
        lines.extend(text_lines(draft.lines(), width, true));
    }
    lines
}

/// The lines of the question `ask` of `view` in `width` columns: its text lines, a blank line, then the lines of each
/// option and of your own words, or of the sent `draft`. The lines of the sent option, or of the sent draft, have the
/// background of the cursor.
fn question(
    view: &ParleyView,
    ask: &Ask,
    draft: Option<&str>,
    width: usize,
) -> Vec<(Line<'static>, bool)> {
    let own = view.own();
    let marked = view.sent.as_ref().and_then(|sent| sent.key(own));

    let mut lines: Vec<(Line, bool)> =
        text_lines(ask.text.iter().map(String::as_str), width, false).collect();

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
            option_lines(own, draft.unwrap_or(OWN_WORDS), false, width)
                .into_iter()
                .map(|line| (line, mark)),
        );
    }

    if !lines.is_empty() && !options.is_empty() {
        lines.push((Line::default(), false));
    }
    lines.extend(options);
    lines
}

/// The rows of the lines of `view` that do not fit in `room`.
pub fn overflow(view: &ParleyView, room: ViewSize) -> usize {
    lines(view, usize::from(room.columns))
        .len()
        .saturating_sub(usize::from(room.rows))
}

/// Draws the lines of `view` in `area`, after two columns. The marked lines have the background of the cursor across
/// the view. On a question, when the lines do not fit, the first ones drop, so the options stay in view. On the terms,
/// the lines start at the scroll of the view, which stops when the last line shows. While the agent is busy, all the
/// lines are muted.
pub fn draw(frame: &mut Frame, area: Rect, view: &ParleyView) {
    let lines = lines(view, usize::from(room(area).columns));
    let over = lines.len().saturating_sub(usize::from(area.height));
    let first = match view.stage() {
        Stage::Question { .. } => over,
        Stage::ReadBack | Stage::Contract => view.scroll.min(over),
    };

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
