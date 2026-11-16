//! The parley view: the sketch and the question of the last answer of a parley agent, its aside, then its options, each
//! with its key, and the key of your own words. On the read-back, the goal of the parley file, then its terms. On the
//! contract, its terms.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::home::{READ_BACK, agent_place};
use super::marks::{self, Marked};
use super::{BACKGROUND, MUTED, TEXT, color, cut};
use crate::model::ask::Ask;
use crate::model::parley::{
    Aside, Asked, MY_PLAN, OWN_WORDS, ParleyScroll, ParleyState, ParleyView, Sent, ViewSize,
    ViewStage,
};
use crate::model::{Mark, Role};
use crate::parley::Term;

/// The columns before the body.
const INDENT: u16 = 2;

/// The right part of the top line of a contract.
const CONTRACT: &str = "contract";

/// The mark before the words of a term.
const YOU_SAID: &str = "you said";

/// The mark before the goal of a parley file.
const GOAL: &str = "goal";

/// The first row of the view while the agent works before its first answer, the row under the label of a sent `?` or
/// `A` until its answer, and the only row while the view is behind its agent.
const WORKING: &str = "working…";

/// What the key line says while the agent works, or while the view is behind its agent.
const WORKS: &str = "the parley works · esc back";

/// The label of an answer to a `?` or an `A` of the view, before its key.
const ANSWER_TO: &str = "answer to";

/// The top line, in `width` columns. Its left part is `parley` in bold, two spaces, and the work item of the view, cut
/// so that the place fits after two spaces. Its right part is the place: of the line of home of the parley in the color
/// of the mark of the agent on a question, `read-back` in that color on the read-back, and `contract` in the color of a
/// run that ended well.
pub fn top(view: &ParleyView, width: usize, short: bool) -> (Line<'static>, Vec<Span<'static>>) {
    let agent = view
        .agent
        .as_ref()
        .map_or(MUTED, |agent| color(agent.state.mark()));
    let (place, place_color) = match view.stage() {
        ViewStage::Question | ViewStage::Behind => (
            view.agent
                .as_ref()
                .map(|agent| agent_place(agent, short))
                .unwrap_or_default(),
            agent,
        ),
        ViewStage::ReadBack => (READ_BACK.to_owned(), agent),
        ViewStage::Contract => (CONTRACT.to_owned(), color(Mark::EndedWell)),
    };
    let word = Role::Parley.name();
    let used = word.width() + 2 + 2 + place.width();

    let path = Line::from(vec![
        Span::styled(word, Style::new().fg(TEXT).add_modifier(Modifier::BOLD)),
        Span::raw("  "),
        Span::raw(cut(view.title(), width.saturating_sub(used), true)),
    ]);

    (
        path,
        vec![Span::styled(place, Style::new().fg(place_color))],
    )
}

/// The key line: on the contract, what `enter` and `esc` do. Else the keys that answer while the agent waits, and what
/// it does while it works, or while the view is behind its agent. On a question whose lines do not fit in `room`, the
/// keys that scroll it.
pub fn keys(view: &ParleyView, room: ViewSize) -> String {
    match (view.stage(), &view.state) {
        (ViewStage::Contract, _) => "enter build · esc back".to_owned(),
        (ViewStage::Behind, ParleyState::Idle) => WORKS.to_owned(),
        (ViewStage::ReadBack, ParleyState::Idle) => {
            "enter ok · t correct · ? explain · A artifact · ↑↓ scroll · esc back".to_owned()
        }
        (ViewStage::Question, ParleyState::Idle) => {
            let letters: Vec<String> = view.letters().into_iter().map(String::from).collect();
            let scroll = if shown(view, room).1 > 0 {
                " · ↑↓ scroll"
            } else {
                ""
            };

            format!(
                "{} answer · ? explain · A artifact{scroll} · esc back",
                letters.join(" ")
            )
        }
        (_, ParleyState::Busy) => match &view.sent {
            Some(sent) => format!("sent {} · {WORKS}", sent_text(sent)),
            None => WORKS.to_owned(),
        },
        (_, ParleyState::Opening | ParleyState::Ended(_)) => "esc back".to_owned(),
    }
}

/// The sent answer `sent` on the key line: the key of its option, `?`, `A`, `your words` or `ok`.
fn sent_text(sent: &Sent) -> String {
    match sent {
        Sent::Option(key) => key.to_string(),
        Sent::Asked(asked) => asked.key().to_string(),
        Sent::Own(_) => "your words".to_owned(),
        Sent::Ok => "ok".to_owned(),
    }
}

/// The label of an answer to `asked`, in the muted color: `answer to ?` or `answer to A`.
fn label(asked: Asked) -> (Line<'static>, bool) {
    (
        Line::styled(
            format!("{ANSWER_TO} {}", asked.key()),
            Style::new().fg(MUTED),
        ),
        false,
    )
}

/// The lines of the draft `text` in `width` columns, as `marks::typed` gives them, each with the background of the
/// cursor.
fn draft_lines<'a>(
    text: impl IntoIterator<Item = &'a str>,
    width: usize,
) -> impl Iterator<Item = (Line<'static>, bool)> {
    marks::typed(text, width)
        .into_iter()
        .map(|line| (line, true))
}

/// The lines of the text of an answer `text` in `width` columns, with its bold and its tables, as `marks::marked`
/// gives them.
fn marked_lines<'a>(
    text: impl IntoIterator<Item = &'a str>,
    width: usize,
) -> impl Iterator<Item = (Line<'static>, bool)> {
    marks::marked(text, width)
        .into_iter()
        .map(|line| (line, false))
}

/// The lines of `term` in `width` columns: its number, two spaces, its title, `: ` and its label, wrapped with the next
/// lines at the column of the title, then each of its words under it in the muted color, at the same column, after
/// `you said` and two spaces. The next lines of words start at the column of the words.
fn term_lines(term: &Term, width: usize) -> Vec<Line<'static>> {
    let key = format!("{}  ", term.n);
    let said = format!("{}{YOU_SAID}  ", " ".repeat(key.width()));
    let rows = Marked::parse(&format!("{key}{}: {}", term.title, term.label)).rows(&key, width);
    let words = term
        .words
        .iter()
        .flat_map(|words| Marked::parse(&format!("{said}{words}")).rows(&said, width))
        .map(|line| line.style(Style::new().fg(MUTED)));

    rows.into_iter().chain(words).collect()
}

/// The lines of the goal of the parley file of `view` in `width` columns, then a blank line, or none when the file has
/// no goal: `goal` in the muted color, two spaces, and the goal wrapped in the room after them. The next lines start at
/// the column of the goal.
fn goal(view: &ParleyView, width: usize) -> Vec<(Line<'static>, bool)> {
    let Some(goal) = view.file.as_ref().and_then(|file| file.goal.as_deref()) else {
        return Vec::new();
    };
    let lead = " ".repeat(GOAL.len() + 2);
    let mut rows = Marked::parse(&format!("{lead}{goal}")).rows(&lead, width);

    if let Some(first) = rows.first_mut()
        && let Some(span) = first.spans.first_mut()
    {
        span.content = span.content[lead.len()..].to_owned().into();
        first.spans.insert(0, Span::raw("  "));
        first
            .spans
            .insert(0, Span::styled(GOAL, Style::new().fg(MUTED)));
    }
    rows.into_iter()
        .chain([Line::default()])
        .map(|line| (line, false))
        .collect()
}

/// The lines of the option `key` with `label` in `width` columns: the key, two spaces, and the label wrapped in the
/// room after them. The next lines start at the column of the label. The plan has `my plan` in the muted color at the
/// right edge of its last line: when that line has no room for two spaces and `my plan`, it wraps again in the room
/// less them.
fn option_lines(key: char, label: &str, plan: bool, width: usize) -> Vec<Line<'static>> {
    let lead = format!("{key}  ");
    let text = Marked::plain(&format!("{lead}{label}"));

    if !plan {
        return text.rows(&lead, width);
    }
    let mut rows = text.rows_before(&lead, width, 2 + MY_PLAN.width());
    if let Some(last) = rows.last_mut() {
        let spaces = width.saturating_sub(last.width() + MY_PLAN.width());
        last.spans.push(Span::raw(" ".repeat(spaces)));
        last.spans
            .push(Span::styled(MY_PLAN, Style::new().fg(MUTED)));
    }
    rows
}

/// The room of the answer in `body`, the body of the parley view: its columns after the indent, and its rows.
pub(super) fn room(body: Rect) -> ViewSize {
    ViewSize {
        columns: body.width.saturating_sub(INDENT),
        rows: body.height,
    }
}

/// The lines of `view` in `width` columns, each with whether it has the background of the cursor. While the view is
/// behind its agent, only `working…`. While the agent works before its first answer, the first line says so. The aside
/// block is the aside under the label of the key that it answers, then a blank line. While the agent works on a sent
/// `?` or `A`, the label of its answer and `working…` are the aside block, in place of the aside. On a question, its
/// text lines, a blank line, the aside block, then the lines of each option and of your own words, which show the sent
/// draft. When the question answers a key, its label comes above the question, also while the agent works on a sent `?`
/// or `A`. On the read-back and on the contract, the aside block comes first when it answers a `?` or an `A` of the
/// view, and the label of the question does not show. On the read-back, the goal and a blank line next. On the
/// read-back and on the contract, the terms with a blank line between two, then the sent draft.
fn lines(view: &ParleyView, width: usize) -> Vec<(Line<'static>, bool)> {
    let stage = view.stage();

    let working_line = || (Line::styled(WORKING, Style::new().fg(MUTED)), false);
    let busy = view.state == ParleyState::Busy;
    let asked = view.sent.as_ref().and_then(Sent::asked).filter(|_| busy);
    let head: Vec<_> = match &view.question {
        None if busy && asked.is_none() => vec![working_line()],
        question => question
            .as_ref()
            .and_then(|question| question.answers)
            .filter(|_| stage == ViewStage::Question)
            .map(label)
            .into_iter()
            .collect(),
    };
    let shown = |aside: &&Aside| stage == ViewStage::Question || aside.answers.is_some();
    let aside: Vec<_> = match (asked, view.aside.as_ref().filter(shown)) {
        (Some(asked), _) => vec![label(asked), working_line(), (Line::default(), false)],
        (None, _) if view.question.is_none() && busy => Vec::new(),
        (None, Some(aside)) => aside
            .answers
            .map(label)
            .into_iter()
            .chain(marked_lines(aside.text.lines(), width))
            .chain([(Line::default(), false)])
            .collect(),
        (None, None) => Vec::new(),
    };
    let draft = match &view.sent {
        Some(Sent::Own(text)) => Some(text.as_str()),
        _ => None,
    };
    let body = match stage {
        ViewStage::Question => match view.ask() {
            Some(ask) => question(view, ask, aside, draft, width),
            None => aside,
        },
        ViewStage::Behind => return vec![working_line()],
        ViewStage::ReadBack => aside
            .into_iter()
            .chain(goal(view, width))
            .chain(terms(view, draft, width))
            .collect(),
        ViewStage::Contract => aside.into_iter().chain(terms(view, draft, width)).collect(),
    };

    let mut lines: Vec<(Line, bool)> = head.into_iter().chain(body).collect();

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
        lines.extend(draft_lines(draft.lines(), width));
    }
    lines
}

/// The lines of the question `ask` of `view` in `width` columns: its text lines, a blank line, the lines of `aside`,
/// then the lines of each option and of your own words, or of the sent `draft`. The lines of the sent option, or of
/// the sent draft, have the background of the cursor.
fn question(
    view: &ParleyView,
    ask: &Ask,
    aside: Vec<(Line<'static>, bool)>,
    draft: Option<&str>,
    width: usize,
) -> Vec<(Line<'static>, bool)> {
    let own = view.own();
    let marked = view.sent.as_ref().and_then(|sent| sent.key(own));

    let mut lines: Vec<(Line, bool)> = marked_lines(ask.title.lines(), width).collect();

    let mut options: Vec<(Line, bool)> = ask
        .options
        .iter()
        .flat_map(|option| {
            let mark = Some(option.key) == marked;

            option_lines(
                option.key,
                &option.label,
                ask.plan == Some(option.key),
                width,
            )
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

    if !lines.is_empty() && !(aside.is_empty() && options.is_empty()) {
        lines.push((Line::default(), false));
    }
    lines.extend(aside);
    lines.extend(options);
    lines
}

/// The rows of the lines of `view` in `room`: the first row that shows, and the rows that do not fit.
pub fn shown(view: &ParleyView, room: ViewSize) -> (usize, usize) {
    first_row(
        view.scroll,
        &lines(view, usize::from(room.columns)),
        usize::from(room.rows),
    )
}

/// The rows of `lines` in `rows` rows at the scroll `scroll`: the first row that shows, which stops when the last line
/// shows, and the rows that do not fit. From the label, it is the row of the last label of an answer at most.
fn first_row(scroll: ParleyScroll, lines: &[(Line<'static>, bool)], rows: usize) -> (usize, usize) {
    let over = lines.len().saturating_sub(rows);
    let first = match scroll {
        ParleyScroll::Row(row) => row.min(over),
        ParleyScroll::Last => over,
        ParleyScroll::FromLabel => {
            let labels = [Asked::Explain, Asked::Page].map(|asked| label(asked).0);
            lines
                .iter()
                .rposition(|(line, _)| labels.contains(line))
                .map_or(over, |row| row.min(over))
        }
    };

    (first, over)
}

/// Draws the lines of `view` in `area`, after two columns. The marked lines have the background of the cursor across
/// the view. The lines start at the first row that shows. While the agent is busy, all the lines are muted.
pub fn draw(frame: &mut Frame, area: Rect, view: &ParleyView) {
    let lines = lines(view, usize::from(room(area).columns));
    let (first, _) = first_row(view.scroll, &lines, usize::from(area.height));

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
