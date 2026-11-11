//! Home: one line for each agent, each run and each open todo of the project, with its mark, what runs it, its work
//! item and where it is, and the counts of the top line.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::{BACKGROUND, MUTED, SHORT, TEXT, color, cut};
use crate::model::{Agent, AgentPlace, HomeLine, Mark, Model, Place};

/// The key line of home.
pub const KEYS: &str = "enter open · t answer · o in Pi · tab library · q quit";

/// The counts of the top line: what needs you, then what is at work. A count of 0 is left out.
pub fn counts(model: &Model) -> Vec<Span<'static>> {
    [(Mark::NeedsYou, "needs you"), (Mark::AtWork, "at work")]
        .into_iter()
        .filter_map(|(mark, words)| {
            let count = model
                .home()
                .iter()
                .filter(|line| line.mark() == mark)
                .count();

            (count > 0).then(|| Span::styled(format!("{count} {words}"), color(mark)))
        })
        .collect()
}

/// Draws one line for each line of home of `model` in `area`, from the line that keeps the cursor in view. The line of
/// the cursor has the selected background, and keeps its colors.
pub fn draw(frame: &mut Frame, area: Rect, model: &Model, wide: bool) {
    let lines = model.home();
    let columns = Columns::new(area.width, wide, &lines);
    let cursor = model.home_cursor();
    let first = (cursor + 1).saturating_sub(usize::from(area.height));
    let shown = lines.into_iter().enumerate().skip(first);

    for ((index, line), y) in shown.zip(area.top()..area.bottom()) {
        let row = Rect::new(area.x, y, area.width, 1);
        frame.render_widget(columns.line(line), row);

        if index == cursor {
            frame
                .buffer_mut()
                .set_style(row, Style::new().bg(BACKGROUND));
        }
    }
}

/// The columns of the lines of home.
struct Columns {
    /// The spaces between the mark and what runs it.
    gap: usize,
    /// The columns of what runs it, with the spaces after it.
    field: usize,
    /// The columns of the work item, the spaces and where it is.
    room: usize,
    short: bool,
}

impl Columns {
    /// The columns of `lines` in `width` columns, with the short places below `SHORT`: the field of what runs it has 10
    /// columns when `wide`, else 8, or more for a longer one, with 2 spaces after it.
    fn new(width: u16, wide: bool, lines: &[HomeLine]) -> Columns {
        let gap = if wide { 2 } else { 1 };
        let longest = lines.iter().map(|line| line.what().width() + 2).max();
        let field = longest.unwrap_or(0).max(if wide { 10 } else { 8 });

        Columns {
            gap,
            field,
            room: usize::from(width).saturating_sub(1 + gap + field),
            short: width < SHORT,
        }
    }

    /// The line of `line`, with 2 spaces between the work item and where it is, when it is somewhere. From 60 columns,
    /// the work item comes first, and where it is gets the rest. Below 60, where it is keeps up to half of the room, and
    /// the work item gets the rest. Where it is ends at the last column.
    fn line(&self, line: HomeLine) -> Line<'static> {
        let mark = line.mark();
        let what = line.what();
        let title = line.title();
        // A line that is nowhere, such as a todo, needs no spaces before where it is.
        let (title_width, place) = match place(line, self.short) {
            Some((place, place_color)) => {
                let keep = if self.short {
                    place.width().min(self.room / 2)
                } else {
                    0
                };
                let title_width = title.width().min(self.room.saturating_sub(2 + keep));
                let place_width = place.width().min(self.room.saturating_sub(2 + title_width));
                (
                    title_width,
                    Span::styled(cut(&place, place_width, true), place_color),
                )
            }
            None => (title.width().min(self.room), Span::raw("")),
        };
        let title = cut(title, title_width, true);
        let spaces = self.room.saturating_sub(title.width() + place.width());

        Line::from(vec![
            Span::styled(mark.symbol(), color(mark)),
            Span::raw(" ".repeat(self.gap)),
            Span::styled(
                what.to_owned(),
                Style::new().fg(TEXT).add_modifier(Modifier::BOLD),
            ),
            Span::raw(" ".repeat(self.field.saturating_sub(what.width()))),
            Span::raw(title),
            Span::raw(" ".repeat(spaces)),
            place,
        ])
    }
}

/// Where `line` is, in its short form when `short`, and its color: the muted color for a run that is not on main, else
/// the color of the mark of the line. A todo is nowhere.
fn place(line: HomeLine, short: bool) -> Option<(String, Color)> {
    let mark = color(line.mark());

    let place = match line {
        HomeLine::Agent(agent) => (agent_place(agent, short), mark),
        HomeLine::Run(run) => match &run.place {
            Place::Steps(steps) if short => (steps.last().cloned().unwrap_or_default(), mark),
            Place::Steps(steps) => (steps.join(" › "), mark),
            Place::Question(question) => (question.clone(), mark),
            Place::NotOnMain(_) if short => ("not on main".to_owned(), MUTED),
            Place::NotOnMain(judge) => (
                format!(
                    "{} · not on main",
                    judge.as_deref().unwrap_or(run.status.as_str())
                ),
                MUTED,
            ),
            Place::Status => (run.status.as_str().to_owned(), mark),
        },
        HomeLine::Todo(_) => return None,
    };

    Some(place)
}

/// Where `agent` is, in its short form when `short`: the text of its `doing` todo, its question, or its state.
pub(super) fn agent_place(agent: &Agent, short: bool) -> String {
    match &agent.place {
        AgentPlace::Doing(text) => text.clone(),
        AgentPlace::Question { n, m } if short => format!("{n} of {m}"),
        AgentPlace::Question { n, m } => format!("question {n} of {m}"),
        AgentPlace::State => agent.state.as_str().to_owned(),
    }
}
