//! The parley view: the view and the title of the open ask of a parley of the store, or of an ask with no parley, the
//! aside of the agent, then its options, each with its key and its view, and the key of your own words. While the
//! parley waits, the last answer of the envoy. On the read-back and on the contract, the aside, the goal of the
//! parley, then its terms. While the agent works on a `?` or an `A`, `working…` under the label of its answer. The
//! wiki links of the view and the title of the ask, of the views of its options, of the goal and of the terms, with the
//! selected one.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::home::{READ_BACK, agent_place, ask_place};
use super::marks::{self, Links, Marked};
use super::{BACKGROUND, MUTED, TEXT, color, cut};
use crate::model::ask::{Ask, Choice};
use crate::model::contract::{Stage, Term};
use crate::model::lone::ASK;
use crate::model::parley::{
    Aside, Asked, MY_PLAN, OWN_WORDS, ParleyScroll, ParleyState, ParleyView, Sent, ViewSize,
    ViewStage,
};
use crate::model::{Agent, Mark, Role};

/// The columns before the body.
const INDENT: u16 = 2;

/// The right part of the top line of a contract.
const CONTRACT: &str = "contract";

/// The mark before the words of a term.
const YOU_SAID: &str = "you said";

/// The mark before the goal of a parley.
const GOAL: &str = "goal";

/// The first row of the view while the envoy works and the parley waits with no answer to show, and the row under
/// the label of a sent `?` or `A` until its answer.
const WORKING: &str = "working…";

/// What the key line says while the envoy works, and while khan works on the ask view. An ask with no agent names no
/// agent while it writes its answer.
const WORKS: &str = "the parley works · esc back";
const KHAN_WORKS: &str = "khan works · esc back";
const BACK: &str = "esc back";

/// What the key line says while a link is selected.
const LINK: &str = "enter open · tab link · esc clear";

/// The label of an answer to a `?` or an `A` of the view, before its key.
const ANSWER_TO: &str = "answer to";

/// The top line, in `width` columns, with `agent` the line of home of its agent. Its left part is `parley` in bold, or
/// `ask` on an ask, two spaces, and the work item of the view, cut so that the place fits after two spaces. Its right
/// part is the place: of `agent` in the color of the mark of the agent on a question and while the parley waits,
/// `read-back` in that color on the read-back, `contract` in the color of a run that ended well, and on an ask `khan` in
/// the color of the mark of khan, or `no agent` in the color of `?` when no khan of home asks it. With no line of the
/// agent, its place is empty and its color muted.
pub fn top(
    view: &ParleyView,
    agent: Option<&Agent>,
    width: usize,
    short: bool,
) -> (Line<'static>, Vec<Span<'static>>) {
    let mark = agent.map_or(MUTED, |agent| color(agent.state.mark()));
    let (place, place_color) = match view.stage() {
        ViewStage::Ask(ask) => {
            let place_color = match ask.khan {
                Some(_) => mark,
                None => color(Mark::NeedsYou),
            };
            (ask_place(ask).to_owned(), place_color)
        }
        ViewStage::Parley(Stage::Question { .. } | Stage::Waiting) => (
            agent
                .map(|agent| agent_place(agent, short))
                .unwrap_or_default(),
            mark,
        ),
        ViewStage::Parley(Stage::ReadBack) => (READ_BACK.to_owned(), mark),
        ViewStage::Parley(Stage::Contract) => (CONTRACT.to_owned(), color(Mark::EndedWell)),
    };
    let word = match view.stage() {
        ViewStage::Ask(_) => ASK,
        ViewStage::Parley(_) => Role::Parley.name(),
    };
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

/// The key line: with a selected link, what `enter`, `tab` and `esc` do on it. On the contract, what `enter` and `esc`
/// do. Else the keys that answer while the agent waits, and what it does while it works. On a question, on an ask, or
/// while the parley waits, with lines that do not fit in `room`, the keys that scroll it, and `? explain` and
/// `A artifact` when the view takes them. When the view has links, `tab link` comes before the scroll and `esc back`
/// on the contract and while the agent waits.
pub fn keys(view: &ParleyView, room: ViewSize) -> String {
    if view.link.is_some() {
        return LINK.to_owned();
    }
    let tab = if view.links().is_empty() {
        ""
    } else {
        " · tab link"
    };
    let works = match (view.stage(), &view.agent) {
        (ViewStage::Parley(_), _) => WORKS,
        (ViewStage::Ask(_), Some(_)) => KHAN_WORKS,
        (ViewStage::Ask(_), None) => BACK,
    };

    match (view.stage(), &view.state) {
        (ViewStage::Parley(Stage::Contract), _) => format!("enter build{tab} · esc back"),
        (ViewStage::Parley(Stage::ReadBack), ParleyState::Idle) => {
            format!("enter ok · t correct · ? explain · A artifact{tab} · ↑↓ scroll · esc back")
        }
        (
            ViewStage::Parley(Stage::Question { .. } | Stage::Waiting) | ViewStage::Ask(_),
            ParleyState::Idle,
        ) => {
            let letters: Vec<String> = view.letters().into_iter().map(String::from).collect();
            let asked: String = [
                (Asked::Explain, " · ? explain"),
                (Asked::Page, " · A artifact"),
            ]
            .into_iter()
            .filter(|(asked, _)| view.takes(*asked))
            .map(|(_, text)| text)
            .collect();
            let scroll = if shown(view, room).1 > 0 {
                " · ↑↓ scroll"
            } else {
                ""
            };

            format!(
                "{} answer{asked}{tab}{scroll} · esc back",
                letters.join(" ")
            )
        }
        (_, ParleyState::Busy) => match &view.sent {
            Some(sent) => format!("sent {} · {works}", sent_text(sent)),
            None => works.to_owned(),
        },
        (_, ParleyState::Opening | ParleyState::Ended(_)) => BACK.to_owned(),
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
/// `you said` and two spaces. The next lines of words start at the column of the words. `links` counts its links.
fn term_lines(term: &Term, width: usize, links: &mut Links) -> Vec<Line<'static>> {
    let key = format!("{}  ", term.n);
    let said = format!("{}{YOU_SAID}  ", " ".repeat(key.width()));
    let rows = Marked::linked(&format!("{key}{}: {}", term.title, term.label), links);
    let mut lines = rows.rows(&key, width);

    for words in &term.words {
        let words = Marked::linked(&format!("{said}{words}"), links).rows(&said, width);
        lines.extend(
            words
                .into_iter()
                .map(|line| line.style(Style::new().fg(MUTED))),
        );
    }
    lines
}

/// The lines of the goal of the parley of `view` in `width` columns, then a blank line, or none before the store has the
/// parley: `goal` in the muted color, two spaces, and the goal wrapped in the room after them. The next lines start at
/// the column of the goal. `links` counts its links.
fn goal(view: &ParleyView, width: usize, links: &mut Links) -> Vec<(Line<'static>, bool)> {
    let Some(parley) = view.parley() else {
        return Vec::new();
    };
    let lead = " ".repeat(GOAL.len() + 2);
    let mut rows = Marked::linked(&format!("{lead}{}", parley.goal), links).rows(&lead, width);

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

/// The lead of the option `key`: the key and two spaces. Its width is the column of the label.
fn lead(key: char) -> String {
    format!("{key}  ")
}

/// The lines of the option `key` with `label` in `width` columns: the lead of the key, and the label wrapped in the
/// room after it. The next lines start at the column of the label. The plan has `my plan` in the muted color at the
/// right edge of its last line: when that line has no room for two spaces and `my plan`, it wraps again in the room
/// less them.
fn option_lines(key: char, label: &str, plan: bool, width: usize) -> Vec<Line<'static>> {
    let lead = lead(key);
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

/// The lines of `option` in `width` columns, each with whether it has the background of the cursor: its label lines,
/// which have it when `mark`, and `my plan` when `plan`. When it has a view, a blank line, the lines of the view at the
/// column of its label, and a blank line, none with the background. `links` counts the links of its view.
fn choice_lines(
    option: &Choice,
    plan: bool,
    mark: bool,
    width: usize,
    links: &mut Links,
) -> Vec<(Line<'static>, bool)> {
    let mut lines: Vec<(Line, bool)> = option_lines(option.key, &option.label, plan, width)
        .into_iter()
        .map(|line| (line, mark))
        .collect();

    if let Some(text) = &option.view {
        let indent = " ".repeat(lead(option.key).width());
        lines.push((Line::default(), false));
        lines.extend(
            marks::linked(text.lines(), width.saturating_sub(indent.width()), links)
                .into_iter()
                .map(|mut line| {
                    line.spans.insert(0, Span::raw(indent.clone()));
                    (line, false)
                }),
        );
        lines.push((Line::default(), false));
    }
    lines
}

/// The room of the answer in `body`, the body of the parley view: its columns after the indent, and its rows.
pub(super) fn room(body: Rect) -> ViewSize {
    ViewSize {
        columns: body.width.saturating_sub(INDENT),
        rows: body.height,
    }
}

/// The lines of `view` in `width` columns, each with whether it has the background of the cursor. The aside block is
/// the last answer of the envoy under the label of the key that it answers, then a blank line: while the parley
/// waits it always shows, and else only when it answers a `?` or an `A` of the view. While the agent works on a sent
/// `?` or `A`, the label of its answer and `working…` are the aside block, in place of the aside. While the parley
/// waits and the agent works with no aside, only `working…`. On a question and on an ask, its view and its title, a
/// blank line, the aside block, then the lines of each option with its view and of your own words, which show the
/// sent draft. While the parley waits, the aside block. On the read-back and the contract, the aside block, the goal
/// and a blank line, then the terms with a blank line between two, then the sent draft.
fn lines(view: &ParleyView, width: usize) -> Vec<(Line<'static>, bool)> {
    let stage = view.stage();

    let working_line = || (Line::styled(WORKING, Style::new().fg(MUTED)), false);
    let busy = view.state == ParleyState::Busy;
    let asked = view.sent.as_ref().and_then(Sent::asked).filter(|_| busy);
    let waiting = stage == ViewStage::Parley(Stage::Waiting);
    let shown = |aside: &&Aside| waiting || aside.answers.is_some();
    let aside: Vec<_> = match (asked, view.aside.as_ref().filter(shown)) {
        (Some(asked), _) => vec![label(asked), working_line(), (Line::default(), false)],
        (None, Some(aside)) => aside
            .answers
            .map(label)
            .into_iter()
            .chain(marked_lines(aside.text.lines(), width))
            .chain([(Line::default(), false)])
            .collect(),
        (None, None) if busy && waiting => vec![working_line()],
        (None, None) => Vec::new(),
    };
    let draft = match &view.sent {
        Some(Sent::Own(text)) => Some(text.as_str()),
        _ => None,
    };
    // The links count in the order of `ParleyView::links`.
    let links = &mut Links::new(view.link);
    let mut lines = match stage {
        ViewStage::Parley(Stage::Question { .. }) | ViewStage::Ask(_) => match view.ask() {
            Some(ask) => question(view, ask, aside, draft, width, links),
            None => aside,
        },
        ViewStage::Parley(Stage::Waiting) => aside,
        ViewStage::Parley(Stage::ReadBack | Stage::Contract) => {
            let goal = goal(view, width, links);
            aside
                .into_iter()
                .chain(goal)
                .chain(terms(view, draft, width, links))
                .collect()
        }
    };

    while lines.last().is_some_and(|(line, _)| line.width() == 0) {
        lines.pop();
    }
    lines
}

/// The lines of the terms of the parley of `view` in `width` columns, with a blank line between two, then the sent
/// `draft`, which has the background of the cursor. `links` counts their links.
fn terms(
    view: &ParleyView,
    draft: Option<&str>,
    width: usize,
    links: &mut Links,
) -> Vec<(Line<'static>, bool)> {
    let mut lines: Vec<(Line, bool)> = Vec::new();
    let terms = view.parley().into_iter().flat_map(|parley| parley.terms());

    for (index, term) in terms.enumerate() {
        if index > 0 {
            lines.push((Line::default(), false));
        }
        lines.extend(
            term_lines(&term, width, links)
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

/// The lines of the question `ask` of `view` in `width` columns: the lines of its view and a blank line when it has a
/// view, its title, a blank line, the lines of `aside`, then the lines of each option with its view and of your own
/// words, or of the sent `draft`. The label lines of the sent option, or the lines of the sent draft, have the
/// background of the cursor. `links` counts the links of the view, of the title, then of the view of each option.
fn question(
    view: &ParleyView,
    ask: &Ask,
    aside: Vec<(Line<'static>, bool)>,
    draft: Option<&str>,
    width: usize,
    links: &mut Links,
) -> Vec<(Line<'static>, bool)> {
    let own = view.own();
    let marked = view.sent.as_ref().and_then(|sent| sent.key(own));
    let linked = |text: &str, links: &mut Links| {
        marks::linked(text.lines(), width, links)
            .into_iter()
            .map(|line| (line, false))
            .collect::<Vec<_>>()
    };

    let mut lines: Vec<(Line, bool)> = ask
        .view
        .as_deref()
        .map(|text| linked(text, links))
        .unwrap_or_default();
    if !lines.is_empty() {
        lines.push((Line::default(), false));
    }
    lines.extend(linked(&ask.title, links));

    let mut options: Vec<(Line, bool)> = Vec::new();
    for option in &ask.options {
        let mark = Some(option.key) == marked;
        let plan = ask.plan == Some(option.key);
        options.extend(choice_lines(option, plan, mark, width, links));
    }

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
