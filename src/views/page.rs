//! The page of the project: its held actions and waits as on home, a blank row, and the rules that changed last; and
//! its lists of the rules, the terms, the threads and the parts.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use super::home::{Columns, day, store_keys};
use super::{MUTED, TEXT, WARNING, color, draw_rows};
use crate::model::page::{List, ListKind, ListLine, Page, PageLine};
use crate::model::store::{author_name, thread_title};
use crate::model::{HomeLine, Mark, Model};
use crate::project::{Part, PartKind, RuleKind, RuleStatus};
use crate::watch::Link;

/// The key line of the page with no line, then its short form below `SHORT`.
const LISTS: [&str; 2] = [
    "r rules · g terms · c threads · v parts · esc home",
    "r rules · g terms · c threads · v parts",
];

/// The end of the key line of the page after the keys of its line, then its short form below `SHORT`.
const ENDS: [&str; 2] = [
    " · r rules · g terms · c threads · v parts · esc home",
    " · esc home",
];

/// The line that the page shows when its store has nothing for it.
const NOTHING: &str = "Nothing needs you here.";

/// The name of the list `kind`, and the words of its count for one and for more.
fn words(kind: ListKind) -> (&'static str, &'static str, &'static str) {
    match kind {
        ListKind::Rules => ("rules", "rule", "rules"),
        ListKind::Terms => ("terms", "term", "terms"),
        ListKind::Threads => ("threads", "thread", "threads"),
        ListKind::Parts => ("parts", "part", "parts"),
    }
}

/// The right part of the top line: `page` and the count of the lines that need you, or the name of the open list and
/// the count of its lines. A count of 0 that needs you is left out.
pub fn counts(model: &Model, page: &Page) -> Vec<Span<'static>> {
    let bold = Style::new().fg(TEXT).add_modifier(Modifier::BOLD);

    if let Some(list) = page.list() {
        let (name, one, more) = words(list.kind);
        let count = model.list(list.kind).len();
        let things = if count == 1 { one } else { more };

        return vec![
            Span::styled(name, bold),
            Span::styled(format!("{count} {things}"), Style::new().fg(MUTED)),
        ];
    }

    let needs = model
        .page()
        .iter()
        .filter(|line| matches!(line, PageLine::Store(line) if line.mark() == Mark::NeedsYou))
        .count();
    let mut parts = vec![Span::styled("page", bold)];

    if needs > 0 {
        parts.push(Span::styled(
            format!("{needs} needs you"),
            color(Mark::NeedsYou),
        ));
    }
    parts
}

/// The key line of `page`, in its short form when `short`: the keys of the line of the cursor and those of the lists,
/// or of the open list.
pub fn keys(model: &Model, page: &Page, short: bool) -> String {
    if let Some(list) = page.list() {
        return match list.kind {
            ListKind::Rules => "enter source · esc page",
            ListKind::Threads => "enter open · esc page",
            ListKind::Terms | ListKind::Parts => "esc page",
        }
        .to_owned();
    }

    let line = match model.page().get(model.page_cursor(page)) {
        Some(PageLine::Store(line)) => store_keys(*line, short),
        Some(PageLine::Rule(_)) => "enter source".to_owned(),
        None => return LISTS[usize::from(short)].to_owned(),
    };

    format!("{line}{}", ENDS[usize::from(short)])
}

/// Draws `page` of `model` in `area`: its open list, else its lines from the one that keeps the cursor in view, with a
/// blank row between the lines of the store and the rules. With a watched store and no line, it shows `NOTHING`.
pub fn draw(frame: &mut Frame, area: Rect, model: &Model, page: &Page, wide: bool) {
    if let Some(list) = page.list() {
        draw_list(frame, area, model, list, wide);
        return;
    }

    let lines = model.page();

    if lines.is_empty() {
        if matches!(model.store(), Link::Watched(_)) {
            draw_empty(frame, area, NOTHING.to_owned());
        }
        return;
    }

    let columns = Columns::new(
        area.width,
        wide,
        lines.iter().map(|line| match line {
            PageLine::Store(line) => line.what(),
            PageLine::Rule(rule) => kind(rule.kind),
        }),
    );
    let cursor = model.page_cursor(page);
    let mut rows = Vec::new();
    let mut selected = 0;

    for (index, line) in lines.iter().copied().enumerate() {
        let first_rule = index > 0 && matches!(lines[index - 1], PageLine::Store(_));
        if first_rule && matches!(line, PageLine::Rule(_)) {
            rows.push(Line::default());
        }
        if index == cursor {
            selected = rows.len();
        }
        rows.push(match line {
            PageLine::Store(line) => columns.line(HomeLine::Store(line)),
            PageLine::Rule(rule) => cells(ListLine::Rule(rule), model).row(&columns),
        });
    }

    draw_rows(frame, area, rows, selected);
}

/// Draws the lines of `list` in `area`, from the one that keeps the cursor in view, or a muted line when it has none.
fn draw_list(frame: &mut Frame, area: Rect, model: &Model, list: &List, wide: bool) {
    let cells: Vec<Cells> = model
        .list(list.kind)
        .into_iter()
        .map(|line| cells(line, model))
        .collect();

    if cells.is_empty() {
        draw_empty(frame, area, format!("No {}.", words(list.kind).0));
        return;
    }

    let whats = cells.iter().map(|cell| cell.what.as_str());
    let columns = if cells.iter().any(|cell| cell.mark.is_some()) {
        Columns::new(area.width, wide, whats)
    } else {
        Columns::bare(area.width, wide, whats)
    };
    let rows = cells.iter().map(|cell| cell.row(&columns)).collect();

    draw_rows(frame, area, rows, model.list_cursor(list));
}

/// Draws `text` muted on the first row of `area`.
fn draw_empty(frame: &mut Frame, area: Rect, text: String) {
    frame.render_widget(
        Line::styled(text, Style::new().fg(MUTED)),
        Rect::new(area.x, area.y, area.width, area.height.min(1)),
    );
}

/// The texts of a line of a list: its mark, if it has one, what is in the field, the title, and the place with its
/// color.
struct Cells {
    mark: Option<Mark>,
    what: String,
    title: String,
    place: Option<(String, Color)>,
}

impl Cells {
    /// The row of the cells in `columns`, with its mark when it has one.
    fn row(&self, columns: &Columns) -> Line<'static> {
        let place = self.place.clone();

        match self.mark {
            Some(mark) => columns.row(mark, &self.what, &self.title, place),
            None => columns.bare_row(&self.what, &self.title, place),
        }
    }
}

/// The texts of `line` of `model`. A rule has the mark `✓` decided or `○` open, its kind, `<name> · <value>`, and who
/// said it and the day of its change, muted. A term is its name, its meaning, and `avoid <words>`. A thread is the day
/// of its last message, its title. A part is its kind, its path, and the names of its rules and its terms, after
/// `stale · ` in the warning color when it is stale. Only a rule has a mark.
fn cells(line: ListLine, model: &Model) -> Cells {
    let persons = model.persons();

    match line {
        ListLine::Rule(rule) => Cells {
            mark: Some(match rule.status {
                RuleStatus::Decided => Mark::EndedWell,
                RuleStatus::Open | RuleStatus::Retired => Mark::Open,
            }),
            what: kind(rule.kind).to_owned(),
            title: format!("{} · {}", rule.name, rule.value),
            place: Some((
                format!("{} · {}", author_name(rule.said_by, persons), day(rule.at)),
                MUTED,
            )),
        },
        ListLine::Term(term) => Cells {
            mark: None,
            what: term.name.clone(),
            title: term.meaning.clone(),
            place: (!term.avoid.is_empty())
                .then(|| (format!("avoid {}", term.avoid.join(", ")), MUTED)),
        },
        ListLine::Thread(thread) => Cells {
            mark: None,
            what: thread.thread.last.map(day).unwrap_or_default(),
            title: thread_title(&thread.thread, persons),
            place: None,
        },
        ListLine::Part(part) => Cells {
            mark: None,
            what: part_kind(part.kind).to_owned(),
            title: part.path.clone(),
            place: Some(explains(part, model)),
        },
    }
}

/// What `part` explains: the names of its rules, then of its terms, joined with `, ` (`rule <id>` or `term <id>` for
/// one that the store does not have), muted, or after `stale · ` in the warning color when it is stale.
fn explains(part: &Part, model: &Model) -> (String, Color) {
    let rules = part.rules.iter().map(|id| {
        model
            .rule(*id)
            .map_or_else(|| format!("rule {id}"), |rule| rule.name.clone())
    });
    let terms = part.terms.iter().map(|id| {
        model
            .term(*id)
            .map_or_else(|| format!("term {id}"), |term| term.name.clone())
    });
    let names = rules.chain(terms).collect::<Vec<String>>().join(", ");

    if part.stale {
        (format!("stale · {names}"), WARNING)
    } else {
        (names, MUTED)
    }
}

fn kind(kind: RuleKind) -> &'static str {
    match kind {
        RuleKind::Conduct => "conduct",
        RuleKind::Domain => "domain",
    }
}

fn part_kind(kind: PartKind) -> &'static str {
    match kind {
        PartKind::Diagram => "diagram",
        PartKind::Table => "table",
        PartKind::Example => "example",
        PartKind::Widget => "widget",
    }
}
