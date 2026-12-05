//! Home: one line for each degraded state of the host (a folder with no host, its start, a start that failed, a watch that ended, another
//! protocol number, no projects entry or one of another protocol number) and of the Git repository of the project
//! folder, each open rule, the notes that break the structure of the vault, each wait, each agent, each Pi session,
//! each open parley with no agent, each open ask with no parley and each run but those of another version of
//! workflows, with its mark, what runs it, its work item, where it is and from `SHORT` columns its age, the count of
//! the runs of another version, and the counts of the top line.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::{MUTED, NOTHING, SHORT, TEXT, color, cut, draw_rows, reading, runs};
use crate::day::{self, Zone, day_time};
use crate::model::home::HostLine;
use crate::model::lone::LoneAsk;
use crate::model::store::StoreLine;
use crate::model::{Agent, AgentPlace, HomeLine, Mark, Model, Place, Role, Session};

/// The keys of home on a draft and a sent message, then the end of their key line and its short form below `SHORT`
/// columns. From `SHORT` columns, `enter open` follows the keys of a wait.
const DRAFT_KEYS: &str = "y mark sent · x drop";
const SENT_KEYS: &str = "u mark draft";
const OPEN: &str = " · enter open";
/// The key of home on an open rule, before the end of the key line of the store lines.
const RULES: &str = "enter rules";
/// The key of home on the folder with no host, before the end of the key line of the store lines.
const CREATE: &str = "c create host";
const STORE_END: [&str; 2] = [
    " · n new · b board · K knowledge · tab library · q quit",
    " · tab library",
];

/// The key line of home for the line of the cursor of `model`, in its short form when `short`. Outside the store lines,
/// the open rules and the folder with no host, it keeps the order
/// `enter open · L land · n new · b board · K knowledge · t answer · o in Pi · x drop · tab library · q quit` with only
/// the keys that act on the line, and its short form is `[enter open · ]n new · tab library`,
/// `enter open · L land · tab library` on a run to land, or `enter open · x drop · tab library` on a parley to drop.
pub fn keys(model: &Model, short: bool) -> String {
    let line = model.home().get(model.home_cursor()).copied();

    let start = match line {
        Some(HomeLine::Store(line)) => Some(store_keys(line, short)),
        Some(HomeLine::Rule(_)) => Some(RULES.to_string()),
        Some(HomeLine::Host(HostLine::Unhosted(_))) => Some(CREATE.to_string()),
        _ => None,
    };
    if let Some(start) = start {
        return format!("{start}{}", STORE_END[usize::from(short)]);
    }
    let land = model.landable().is_some();
    let drop = model.droppable().is_some();
    let keys = [
        (line.and_then(HomeLine::opens).is_some(), "enter open"),
        (land, "L land"),
        (!(short && (land || drop)), "n new"),
        (!short, "b board"),
        (!short, "K knowledge"),
        (
            !short && line.and_then(HomeLine::answers).is_some(),
            "t answer",
        ),
        (!short && model.pi().is_some(), "o in Pi"),
        (drop, "x drop"),
        (true, "tab library"),
        (!short, "q quit"),
    ];

    keys.iter()
        .filter(|(shown, _)| *shown)
        .map(|(_, key)| *key)
        .collect::<Vec<_>>()
        .join(" · ")
}

/// The keys of the wait `line`, followed by `enter open` unless `short`.
fn store_keys(line: StoreLine, short: bool) -> String {
    let keys = match line {
        StoreLine::Draft(_) => DRAFT_KEYS,
        StoreLine::Sent(_) => SENT_KEYS,
    };
    if short {
        keys.to_owned()
    } else {
        format!("{keys}{OPEN}")
    }
}

/// The counts of the top line: what needs you, then the new lines that need you that the cursor of home has not
/// reached, `↑ <n> new` in the color of what needs you, with `↓` when they are all below the cursor and `↑↓` when they
/// are above and below it, then what is at work, then the live agents of the host, `1 live agent` or
/// `<n> live agents` in the text color. A count of 0 is left out.
pub fn counts(model: &Model) -> Vec<Span<'static>> {
    let lines = model.home();
    let count = |mark| lines.iter().filter(|line| line.mark() == mark).count();
    let news = model.news();
    let needs = count(Mark::NeedsYou);
    let work = count(Mark::AtWork);
    let live = model.live();
    let agents = if live == 1 {
        "live agent"
    } else {
        "live agents"
    };

    [
        (needs, format!("{needs} needs you"), color(Mark::NeedsYou)),
        (
            news.total(),
            format!("{} {} new", news.arrow(), news.total()),
            color(Mark::NeedsYou),
        ),
        (work, format!("{work} at work"), color(Mark::AtWork)),
        (live, format!("{live} {agents}"), TEXT),
    ]
    .into_iter()
    .filter(|(count, ..)| *count > 0)
    .map(|(_, text, color)| Span::styled(text, color))
    .collect()
}

/// Draws one line for each line of home of `model` in `area`, from the line that keeps the cursor in view. The line of
/// the cursor has the selected background, and keeps its colors. Until the first read of the runs ends, a muted
/// `reading…` comes first. After it, home with no line shows `NOTHING`, muted. From `SHORT` columns, when a line has a
/// time, the lines end with the column of the ages, muted and right-aligned, as wide as the widest age and with 2
/// spaces before it. A line with no time has blanks there. When home leaves out runs of another version of workflows,
/// a muted line with their count follows the last line that shows. It keeps its row, so the lines scroll in the rows
/// above it.
pub fn draw(frame: &mut Frame, area: Rect, model: &Model, wide: bool) {
    let lines = model.home();
    let other = model.other_versions();
    let dim = (other > 0).then(|| {
        Line::styled(
            format!("{} of another version", runs(other)),
            Style::new().fg(MUTED),
        )
    });
    let room = area.height.saturating_sub(u16::from(dim.is_some()));
    let age = |line: &HomeLine| {
        (area.width >= SHORT)
            .then(|| line.since())
            .flatten()
            .map(|at| day::age(at, model.now()))
    };
    let (rows, cursor): (Vec<Line>, _) = if !model.reading() && lines.is_empty() {
        (vec![Line::styled(NOTHING, Style::new().fg(MUTED))], None)
    } else {
        let age_width = lines.iter().filter_map(age).map(|age| age.width()).max();
        let marked = lines.iter().map(|line| (Some(line.mark()), line.what()));
        let columns = Columns::aged(area.width, wide, marked, age_width);
        let first = model.reading().then(reading);
        let rows = first
            .into_iter()
            .chain(
                lines
                    .iter()
                    .map(|line| columns.line(*line, age(line), model.zone())),
            )
            .collect();
        (
            rows,
            Some(model.home_cursor() + usize::from(model.reading())),
        )
    };

    let shown = rows.len().min(usize::from(room));
    draw_rows(
        frame,
        Rect::new(area.x, area.y, area.width, room),
        rows,
        cursor.unwrap_or(0),
        cursor,
    );
    if let Some(dim) = dim
        && area.height > 0
    {
        let y = area.y + u16::try_from(shown).unwrap_or(room);
        frame.render_widget(dim, Rect::new(area.x, y, area.width, 1));
    }
}

/// The spaces before the column of the ages of home.
const AGE_GAP: usize = 2;

/// The columns of the lines of home, of the knowledge screen, and of the work items of the new screen.
pub(super) struct Columns {
    /// The spaces between the mark and what runs it, or none when the lines have no mark column.
    gap: Option<usize>,
    /// The columns of what runs it, with the spaces after it.
    field: usize,
    /// The columns of the work item, the spaces and where it is.
    room: usize,
    short: bool,
    /// The columns of the widest age of home, or none when the lines end with no column of the ages.
    age: Option<usize>,
}

impl Columns {
    /// The columns of `lines`, each with its mark and what runs it, in `width` columns, with the short places below
    /// `SHORT`. When each line has a mark, the lines start with a mark and 2 spaces when `wide`, else 1. The field of
    /// what runs it has 10 columns when `wide`, else 8, or more for a longer one, with 2 spaces after it.
    pub(super) fn new<'a>(
        width: u16,
        wide: bool,
        lines: impl Iterator<Item = (Option<Mark>, &'a str)>,
    ) -> Columns {
        let (marks, longest) = lines.fold((true, 0), |(marks, longest), (mark, what)| {
            (marks && mark.is_some(), longest.max(what.width() + 2))
        });
        let gap = marks.then_some(if wide { 2 } else { 1 });
        let field = longest.max(if wide { 10 } else { 8 });
        let room = usize::from(width).saturating_sub(gap.map_or(0, |gap| 1 + gap) + field);

        Columns {
            gap,
            field,
            room,
            short: width < SHORT,
            age: None,
        }
    }

    /// The columns of the lines of home: the columns of `new`, and when `age` is some, a column of the ages at the end of
    /// each line, `age` columns wide with `AGE_GAP` spaces before it. This column comes out of the room of the work item
    /// and where it is. The short places stay as the full width gives them.
    fn aged<'a>(
        width: u16,
        wide: bool,
        lines: impl Iterator<Item = (Option<Mark>, &'a str)>,
        age: Option<usize>,
    ) -> Columns {
        let columns = Columns::new(width, wide, lines);
        let held = age.map_or(0, |age| AGE_GAP + age);

        Columns {
            room: columns.room.saturating_sub(held),
            age,
            ..columns
        }
    }

    /// The columns before the work item: the mark, the gap and the field of what runs it.
    pub(super) fn before(&self) -> usize {
        self.gap.map_or(0, |gap| 1 + gap) + self.field
    }

    /// The line of `line`. With a column of the ages, the line ends with `AGE_GAP` spaces and `age` right-aligned in it,
    /// muted, or blanks when `line` has no age.
    pub(super) fn line(&self, line: HomeLine, age: Option<String>, zone: Zone) -> Line<'static> {
        let mut row = self.row(
            Some(line.mark()),
            line.what(),
            &line.title(),
            place(line, self.short, zone),
            false,
        );
        if let Some(width) = self.age {
            let cell = format!("{}{:>width$}", " ".repeat(AGE_GAP), age.unwrap_or_default());
            row.spans.push(Span::styled(cell, MUTED));
        }
        row
    }

    /// The line of a work item with `mark`, what runs it `what`, and `title`, with 2 spaces between the work item and
    /// where it is, `place`, with its color, when it is somewhere. Where it is keeps up to half of the room, or the
    /// whole room when `whole_place`, the work item gets the rest, and where it is gets what the work item leaves.
    /// Where it is ends at the last column. With a mark column, the line starts with its mark and the gap.
    pub(super) fn row(
        &self,
        mark: Option<Mark>,
        what: &str,
        title: &str,
        place: Option<(String, Color)>,
        whole_place: bool,
    ) -> Line<'static> {
        let mut spans = Vec::new();

        if let (Some(gap), Some(mark)) = (self.gap, mark) {
            spans.push(Span::styled(mark.symbol(), color(mark)));
            spans.push(Span::raw(" ".repeat(gap)));
        }
        spans.extend(self.cells(what, title, place, whole_place));

        Line::from(spans)
    }

    /// The spans of a line after its mark: what runs it in its field, the title, and where it is at the end, which keeps
    /// the whole room when `whole_place`, else half of it.
    fn cells(
        &self,
        what: &str,
        title: &str,
        place: Option<(String, Color)>,
        whole_place: bool,
    ) -> Vec<Span<'static>> {
        // A line that is nowhere, such as an open rule, needs no spaces before where it is.
        let (title_width, place) = match place {
            Some((place, place_color)) => {
                let held = if whole_place {
                    self.room
                } else {
                    self.room / 2
                };
                let keep = place.width().min(held);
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

/// The place of a run that `R` starts, until a read has it.
const STARTING: &str = "starting…";

/// The place of an open parley that no envoy asks, and of an ask that no khan of home asks.
pub(super) const NO_AGENT: &str = "no agent";

/// Where an ask with no parley is: `khan` when a khan of home asks it, else `no agent`.
pub(super) fn ask_place(ask: &LoneAsk) -> &'static str {
    match ask.khan {
        Some(_) => Role::Khan.name(),
        None => NO_AGENT,
    }
}

/// The place of a run that ended with `word`: `word` when `short`, else `<judge> · <word>`, or `<status> · <word>` when
/// the run has no judge.
fn ended(judge: &Option<String>, status: &str, word: &str, short: bool) -> String {
    match judge {
        _ if short => word.to_owned(),
        Some(judge) => format!("{judge} · {word}"),
        None => format!("{status} · {word}"),
    }
}

/// Where `line` is, in its short form when `short`, and its color: the muted color for a run that is not on main, for a
/// run whose work item is done and for a run that starts, else the color of the mark of the line. An open parley that
/// no envoy asks is at `no agent`,
/// and an ask with no parley at `khan` or `no agent`. A Pi session is at `busy` or `idle`. A work item is at its stage, in both forms. An open
/// rule and a line of the host are nowhere. A draft is `not sent`, and a sent message is at `sent <day> <month> <HH:MM>`, without `sent` in its short
/// form.
fn place(line: HomeLine, short: bool, zone: Zone) -> Option<(String, Color)> {
    let mark = color(line.mark());

    let place = match line {
        HomeLine::Agent(agent) => (agent_place(agent, short), mark),
        HomeLine::Session(session) => (session_place(session).to_owned(), mark),
        HomeLine::Run(run) => match &run.place {
            Place::Steps(steps) if short => (steps.last().cloned().unwrap_or_default(), mark),
            Place::Steps(steps) => (steps.join(" › "), mark),
            Place::Question(ask) => (ask.line().to_owned(), mark),
            Place::NotOnMain(judge) => (
                ended(judge, run.status.as_str(), "not on main", short),
                MUTED,
            ),
            Place::ItemDone(judge) => {
                (ended(judge, run.status.as_str(), "item done", short), MUTED)
            }
            Place::Status => (run.status.as_str().to_owned(), mark),
        },
        HomeLine::Store(StoreLine::Draft(_)) => ("not sent".to_owned(), mark),
        HomeLine::Store(StoreLine::Sent(wait)) if short => (day_time(wait.message.at, zone), mark),
        HomeLine::Store(StoreLine::Sent(wait)) => {
            (format!("sent {}", day_time(wait.message.at, zone)), mark)
        }
        HomeLine::Starting(_) => (STARTING.to_owned(), MUTED),
        HomeLine::Parley(_) => (NO_AGENT.to_owned(), mark),
        HomeLine::Ask(ask) => (ask_place(ask).to_owned(), mark),
        HomeLine::Item(item) => (item.stage.as_str().to_owned(), mark),
        HomeLine::Rule(_) | HomeLine::Host(_) | HomeLine::Vault(_) => {
            return None;
        }
    };

    Some(place)
}

/// Where a Pi session is: `busy`, else `idle`, also in a state that Orda does not know.
fn session_place(session: &Session) -> &'static str {
    if session.busy { "busy" } else { "idle" }
}

/// The place of a parley that reads its terms back.
pub(super) const READ_BACK: &str = "read-back";

/// Where `agent` is, in its short form when `short`: the text of its `doing` todo, its question, the read-back, or its
/// state.
pub(super) fn agent_place(agent: &Agent, short: bool) -> String {
    match &agent.place {
        AgentPlace::ReadBack => READ_BACK.to_owned(),
        AgentPlace::Doing(text) => text.clone(),
        AgentPlace::Question { n, m } if short => format!("{n} of {m}"),
        AgentPlace::Question { n, m } => format!("question {n} of {m}"),
        AgentPlace::State => agent.state.as_str().to_owned(),
    }
}
