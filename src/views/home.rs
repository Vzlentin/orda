//! Home: one line for each held action, each wait, each agent, each run and each open todo of the project, with its
//! mark, what runs it, its work item and where it is, and the counts of the top line.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::{MUTED, SHORT, TEXT, color, cut, draw_rows};
use crate::model::store::StoreLine;
use crate::model::{Agent, AgentPlace, HomeLine, Mark, Model, Place};

/// The key line of home, then its short form below `SHORT` columns.
const KEYS: [&str; 2] = [
    "enter open · n new · P page · t answer · o in Pi · tab library · q quit",
    "enter open · n new · tab library",
];

/// The keys of home on a held action, a draft and a sent message, then the end of their key line and its short form
/// below `SHORT` columns. From `SHORT` columns, `enter open` follows the keys of a wait.
const HELD_KEYS: &str = "y approve · x drop";
const DRAFT_KEYS: &str = "y mark sent · x drop";
const SENT_KEYS: &str = "u mark draft";
const OPEN: &str = " · enter open";
const STORE_END: [&str; 2] = [" · n new · P page · tab library · q quit", " · tab library"];

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The key line of home for the line of the cursor of `model`, in its short form when `short`.
pub fn keys(model: &Model, short: bool) -> String {
    match model.home().get(model.home_cursor()) {
        Some(HomeLine::Store(line)) => {
            format!(
                "{}{}",
                store_keys(*line, short),
                STORE_END[usize::from(short)]
            )
        }
        Some(HomeLine::Agent(_) | HomeLine::Run(_) | HomeLine::Todo(_)) | None => {
            KEYS[usize::from(short)].to_owned()
        }
    }
}

/// The keys of `line`, with `enter open` on a wait unless `short`.
pub(super) fn store_keys(line: StoreLine, short: bool) -> String {
    let (keys, open) = match line {
        StoreLine::Held(..) => (HELD_KEYS, false),
        StoreLine::Draft(_) => (DRAFT_KEYS, true),
        StoreLine::Sent(_) => (SENT_KEYS, true),
    };

    if open && !short {
        format!("{keys}{OPEN}")
    } else {
        keys.to_owned()
    }
}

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
    let columns = Columns::new(area.width, wide, lines.iter().map(HomeLine::what));
    let rows = lines.into_iter().map(|line| columns.line(line)).collect();

    draw_rows(frame, area, rows, model.home_cursor());
}

/// The columns of the lines of home, of the page and its lists, and of the work items of the new screen.
pub(super) struct Columns {
    /// The spaces between the mark and what runs it, none for lines with no mark.
    gap: Option<usize>,
    /// The columns of what runs it, with the spaces after it.
    field: usize,
    /// The columns of the work item, the spaces and where it is.
    room: usize,
    short: bool,
}

impl Columns {
    /// The columns of lines with a mark and what runs them `whats` in `width` columns, with the short places below
    /// `SHORT`: the field of what runs it has 10 columns when `wide`, else 8, or more for a longer one, with 2 spaces
    /// after it.
    pub(super) fn new<'a>(width: u16, wide: bool, whats: impl Iterator<Item = &'a str>) -> Columns {
        Columns::with(Some(if wide { 2 } else { 1 }), width, wide, whats)
    }

    /// The columns of lines with no mark, as `new` gives them without the mark and its gap.
    pub(super) fn bare<'a>(
        width: u16,
        wide: bool,
        whats: impl Iterator<Item = &'a str>,
    ) -> Columns {
        Columns::with(None, width, wide, whats)
    }

    fn with<'a>(
        gap: Option<usize>,
        width: u16,
        wide: bool,
        whats: impl Iterator<Item = &'a str>,
    ) -> Columns {
        let longest = whats.map(|what| what.width() + 2).max();
        let field = longest.unwrap_or(0).max(if wide { 10 } else { 8 });
        let mark = gap.map_or(0, |gap| 1 + gap);

        Columns {
            gap,
            field,
            room: usize::from(width).saturating_sub(mark + field),
            short: width < SHORT,
        }
    }

    /// The columns before the work item: the mark, the gap and the field of what runs it.
    pub(super) fn before(&self) -> usize {
        self.gap.map_or(0, |gap| 1 + gap) + self.field
    }

    /// The line of `line`.
    pub(super) fn line(&self, line: HomeLine) -> Line<'static> {
        self.row(
            line.mark(),
            line.what(),
            &line.title(),
            place(line, self.short),
        )
    }

    /// The line of a work item with `mark`, what runs it `what`, and `title`, with 2 spaces between the work item and
    /// where it is, `place`, with its color, when it is somewhere. Where it is keeps up to half of the room, the work
    /// item gets the rest, and where it is gets what the work item leaves. Where it is ends at the last column.
    pub(super) fn row(
        &self,
        mark: Mark,
        what: &str,
        title: &str,
        place: Option<(String, Color)>,
    ) -> Line<'static> {
        let mut spans = vec![
            Span::styled(mark.symbol(), color(mark)),
            Span::raw(" ".repeat(self.gap.unwrap_or(1))),
        ];
        spans.extend(self.cells(what, title, place));

        Line::from(spans)
    }

    /// The line of `what`, `title` and `place` with no mark, as `row` gives it.
    pub(super) fn bare_row(
        &self,
        what: &str,
        title: &str,
        place: Option<(String, Color)>,
    ) -> Line<'static> {
        Line::from(self.cells(what, title, place))
    }

    /// The spans of a line after its mark: what runs it in its field, the title, and where it is at the end.
    fn cells(&self, what: &str, title: &str, place: Option<(String, Color)>) -> Vec<Span<'static>> {
        // A line that is nowhere, such as a todo, needs no spaces before where it is.
        let (title_width, place) = match place {
            Some((place, place_color)) => {
                let keep = place.width().min(self.room / 2);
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

        vec![
            Span::styled(
                what.to_owned(),
                Style::new().fg(TEXT).add_modifier(Modifier::BOLD),
            ),
            Span::raw(" ".repeat(self.field.saturating_sub(what.width()))),
            Span::raw(title),
            Span::raw(" ".repeat(spaces)),
            place,
        ]
    }
}

/// Where `line` is, in its short form when `short`, and its color: the muted color for a run that is not on main, else
/// the color of the mark of the line. A todo is nowhere. A held action is at the name of the rule that it breaks, else
/// at its reason, a draft is `not sent`, and a sent message is at `sent <day> <month> <HH:MM>`, without `sent` in its
/// short form.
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
        HomeLine::Store(StoreLine::Held(held, rule)) => {
            (rule.map_or(&held.reason, |rule| &rule.name).clone(), mark)
        }
        HomeLine::Store(StoreLine::Draft(_)) => ("not sent".to_owned(), mark),
        HomeLine::Store(StoreLine::Sent(wait)) if short => (day_time(wait.message.at), mark),
        HomeLine::Store(StoreLine::Sent(wait)) => {
            (format!("sent {}", day_time(wait.message.at)), mark)
        }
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

/// `<day> <month> <HH:MM>` in UTC of the epoch milliseconds `at`, such as `13 Nov 13:12`.
pub fn day_time(at: u64) -> String {
    let minutes = at / 60_000;

    format!("{} {:02}:{:02}", day(at), minutes / 60 % 24, minutes % 60)
}

/// `<day> <month>` in UTC of the epoch milliseconds `at`, such as `13 Nov`.
pub fn day(at: u64) -> String {
    // The civil date of a count of days since 1970-01-01, in eras of 400 years that start on 1 March.
    let shifted = at / 86_400_000 + 719_468;
    let of_era = shifted % 146_097;
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let from_march = (5 * of_year + 2) / 153;
    let day = of_year - (153 * from_march + 2) / 5 + 1;
    let month = (from_march + 2) % 12;

    format!("{day} {}", MONTHS[month as usize])
}
