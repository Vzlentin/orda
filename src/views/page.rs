//! The page of the project: its held actions and waits as on home, a blank row, and the rules that changed last; and
//! its lists of the rules and the threads.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use super::home::{Columns, store_keys};
use super::{MUTED, NOTHING, TEXT, draw_empty, draw_rows};
use crate::day::day;
use crate::model::page::{List, ListKind, ListLine, Page, PageLine};
use crate::model::store::{author_name, thread_title};
use crate::model::{HomeLine, Mark, Model};
use crate::project::{Rule, RuleKind, RuleStatus};

/// The key line of the page with no line, then its short form below `SHORT`.
const LISTS: [&str; 2] = ["r rules · c threads · esc home", "r rules · c threads"];

/// The end of the key line of the page after the keys of its line, then its short form below `SHORT`.
const ENDS: [&str; 2] = [" · r rules · c threads · esc home", " · esc home"];

/// The name of the list `kind`.
fn name(kind: ListKind) -> &'static str {
    match kind {
        ListKind::Rules => "rules",
        ListKind::Threads => "threads",
    }
}

/// The right part of the top line: the name of the open list, else `page`.
pub fn right(page: &Page) -> Vec<Span<'static>> {
    let name = page.list().map_or("page", |list| name(list.kind));

    vec![Span::styled(
        name,
        Style::new().fg(TEXT).add_modifier(Modifier::BOLD),
    )]
}

/// The key line of `page`, in its short form when `short`: the keys of the line of the cursor and those of the lists,
/// or of the open list. A rule of the page has no key of its own.
pub fn keys(model: &Model, page: &Page, short: bool) -> String {
    if let Some(list) = page.list() {
        return match (list.kind, list.confirm()) {
            (ListKind::Threads, _) => "enter open · esc page".to_owned(),
            (ListKind::Rules, Some(name)) => format!("delete {name}? y/n"),
            (ListKind::Rules, None) => rules_keys(model.list_line(list), short),
        };
    }

    let line = match model.page().get(model.page_cursor(page)) {
        Some(PageLine::Store(line)) => store_keys(*line, short),
        Some(PageLine::Rule(_)) | None => return LISTS[usize::from(short)].to_owned(),
    };

    format!("{line}{}", ENDS[usize::from(short)])
}

/// The key line of the list of the rules with the cursor on `line`, in its short form when `short`: `y validate` on an
/// open rule, the keys of a rule, `enter source` on a rule with a source, `c new`, and `esc back`. The short form has
/// no `enter source` and no `c new`.
fn rules_keys(line: Option<ListLine>, short: bool) -> String {
    let rule = match line {
        Some(ListLine::Rule(rule)) => Some(rule),
        Some(ListLine::Thread(_)) | None => None,
    };
    let mut keys = Vec::new();

    if let Some(rule) = rule {
        if rule.status == RuleStatus::Open {
            keys.push("y validate");
        }
        keys.extend(["x retire", "t edit", "d delete"]);
    }
    if !short {
        if rule.is_some_and(|rule| rule.source.is_some()) {
            keys.push("enter source");
        }
        keys.push("c new");
    }
    keys.push("esc back");

    keys.join(" · ")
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
        if model.store().watched().is_some() {
            draw_empty(frame, area, NOTHING.to_owned());
        }
        return;
    }

    let columns = Columns::new(
        area.width,
        wide,
        lines.iter().map(|line| match line {
            PageLine::Store(line) => (Some(HomeLine::Store(*line).mark()), line.what()),
            PageLine::Rule(rule) => (Some(rule_mark(rule)), kind(rule.kind)),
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
            PageLine::Store(line) => columns.line(HomeLine::Store(line), None, model.zone()),
            PageLine::Rule(rule) => cells(ListLine::Rule(rule), model).row(&columns),
        });
    }

    draw_rows(frame, area, rows, selected, Some(selected));
}

/// Draws the lines of `list` in `area`, from the one that keeps the cursor in view, or a muted line when it has none.
fn draw_list(frame: &mut Frame, area: Rect, model: &Model, list: &List, wide: bool) {
    let cells: Vec<Cells> = model
        .list(list.kind)
        .into_iter()
        .map(|line| cells(line, model))
        .collect();

    if cells.is_empty() {
        draw_empty(frame, area, format!("No {}.", name(list.kind)));
        return;
    }

    let marked = cells.iter().map(|cell| (cell.mark, cell.what.as_str()));
    let columns = Columns::new(area.width, wide, marked);
    let rows = cells.iter().map(|cell| cell.row(&columns)).collect();

    let cursor = model.list_cursor(list);
    draw_rows(frame, area, rows, cursor, Some(cursor));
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
    /// The row of the cells in `columns`.
    fn row(&self, columns: &Columns) -> Line<'static> {
        columns.row(self.mark, &self.what, &self.title, self.place.clone())
    }
}

/// The texts of `line` of `model`. A rule has the mark `✓` decided or `○` open, its kind, `<name> · <value>`, and who
/// said it and the day of its change, muted. A thread is the day of its last message, its title. Only a rule has a
/// mark.
fn cells(line: ListLine, model: &Model) -> Cells {
    let persons = model.persons();

    match line {
        ListLine::Rule(rule) => Cells {
            mark: Some(rule_mark(rule)),
            what: kind(rule.kind).to_owned(),
            title: format!("{} · {}", rule.name, rule.value),
            place: Some((
                format!(
                    "{} · {}",
                    author_name(rule.said_by, persons),
                    day(rule.at, model.zone())
                ),
                MUTED,
            )),
        },
        ListLine::Thread(thread) => Cells {
            mark: None,
            what: thread
                .thread
                .last
                .map(|at| day(at, model.zone()))
                .unwrap_or_default(),
            title: thread_title(&thread.thread, persons),
            place: None,
        },
    }
}

/// The mark of `rule`: `✓` decided, else `○` open.
fn rule_mark(rule: &Rule) -> Mark {
    match rule.status {
        RuleStatus::Decided => Mark::EndedWell,
        RuleStatus::Open | RuleStatus::Retired => Mark::Open,
    }
}

fn kind(kind: RuleKind) -> &'static str {
    match kind {
        RuleKind::Conduct => "conduct",
        RuleKind::Domain => "domain",
        RuleKind::Unknown => "other",
    }
}
