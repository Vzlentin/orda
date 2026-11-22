//! The knowledge screen: the names of its sections on the top line, and the lines of the section that shows, the
//! entries of the vault, the rules, the threads of the messages or the people, or why the host does not serve the
//! store, with the keys of the section.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use super::home::Columns;
use super::{MUTED, TEXT, cut_spans, draw_empty, draw_rows};
use crate::day::day;
use crate::model::knowledge::{Knowledge, KnowledgeLine, PersonLine, SECTIONS, Section};
use crate::model::store::{author_name, thread_title};
use crate::model::wiki::Entry;
use crate::model::{Mark, Model};
use crate::project::{Rule, RuleKind, RuleStatus};

/// The end of each key line of the knowledge screen.
const END: &str = "tab · esc back";

/// The right part of the top line: the names of the sections, the one that shows in bold and the others muted, or in
/// its short form only the name of the section that shows.
pub fn right(knowledge: &Knowledge, short: bool) -> Vec<Span<'static>> {
    SECTIONS
        .into_iter()
        .filter(|section| !short || *section == knowledge.section)
        .map(|section| match section == knowledge.section {
            true => Span::styled(
                section.name(),
                Style::new().fg(TEXT).add_modifier(Modifier::BOLD),
            ),
            false => Span::styled(section.name(), MUTED),
        })
        .collect()
}

/// The key line of `knowledge`, in its short form when `short`: the keys of the rules, or `enter open` on a thread of
/// the messages, on a note of the vault and on a person, `n thread` on a person, and `c new` on the people, then
/// `tab · esc back`.
pub fn keys(model: &Model, knowledge: &Knowledge, short: bool) -> String {
    let open = model.knowledge_line(knowledge).is_some();

    match knowledge.section {
        Section::Rules => rules_keys(model.cursor_rule(), short),
        Section::People if open => format!("enter open · n thread · c new · {END}"),
        Section::People => format!("c new · {END}"),
        Section::Vault | Section::Messages if open => format!("enter open · {END}"),
        Section::Vault | Section::Messages => END.to_owned(),
    }
}

/// The key line of the rules with the cursor on `rule`, in its short form when `short`: `y validate` on an open rule,
/// the keys of a rule, `enter source` on a rule with a source, `c new`, then `tab · esc back`. The short form has no
/// `enter source` and no `c new`.
fn rules_keys(rule: Option<&Rule>, short: bool) -> String {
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
    keys.push(END);

    keys.join(" · ")
}

/// The muted line of a section with no line.
fn empty(section: Section) -> &'static str {
    match section {
        Section::Vault => "No notes.",
        Section::Rules => "No rules.",
        Section::Messages => "No messages.",
        Section::People => "No people.",
    }
}

/// Draws the lines of the section of `knowledge` in `area`, from the one that keeps the cursor in view, or a muted
/// line when it has none: why the host does not serve the store for a section of the store.
pub fn draw(frame: &mut Frame, area: Rect, model: &Model, knowledge: &Knowledge, wide: bool) {
    let lines = model.knowledge_lines(knowledge);

    if lines.is_empty() {
        let text = match (knowledge.section, model.unserved()) {
            (Section::Rules | Section::Messages | Section::People, Some(unserved)) => {
                unserved.to_string()
            }
            (section, _) => empty(section).to_owned(),
        };
        draw_empty(frame, area, text);
        return;
    }

    let rows = match knowledge.section {
        Section::Vault => knowledge
            .entries()
            .iter()
            .map(|entry| entry_row(entry, usize::from(area.width)))
            .collect(),
        Section::Rules | Section::Messages | Section::People => {
            rows(lines, model, area.width, wide)
        }
    };

    let cursor = model.knowledge_cursor(knowledge);
    draw_rows(frame, area, rows, cursor, Some(cursor));
}

/// The rows of `lines` of the rules, the messages or the people in `width` columns, in the columns of home. On the
/// people, the number of the threads and the day of the last message stay whole, and only the description is cut.
pub(super) fn rows(
    lines: Vec<KnowledgeLine>,
    model: &Model,
    width: u16,
    wide: bool,
) -> Vec<Line<'static>> {
    let cells: Vec<Cells> = lines
        .into_iter()
        .filter_map(|line| cells(line, model))
        .collect();
    let marked = cells.iter().map(|cell| (cell.mark, cell.what.as_str()));
    let columns = Columns::new(width, wide, marked);

    cells.iter().map(|cell| cell.row(&columns)).collect()
}

/// The row of `entry` of the vault in `width` columns: the name of its note, muted when the vault does not have it,
/// then two spaces and the text of its line of the index, muted, cut with `…`.
pub(super) fn entry_row(entry: &Entry, width: usize) -> Line<'static> {
    let name = match entry.found {
        true => Span::raw(entry.note.clone()),
        false => Span::styled(entry.note.clone(), MUTED),
    };
    let mut spans = vec![name];
    if !entry.about.is_empty() {
        spans.push(Span::styled(format!("  {}", entry.about), MUTED));
    }

    Line::from(cut_spans(spans, width, true))
}

/// The texts of a line of a section: its mark, if it has one, what is in the field, the title, and the place with its
/// color, and whether the place keeps the whole room, so that only the title is cut.
struct Cells {
    mark: Option<Mark>,
    what: String,
    title: String,
    place: Option<(String, Color)>,
    whole_place: bool,
}

impl Cells {
    /// The row of the cells in `columns`.
    fn row(&self, columns: &Columns) -> Line<'static> {
        columns.row(
            self.mark,
            &self.what,
            &self.title,
            self.place.clone(),
            self.whole_place,
        )
    }
}

/// The texts of `line` of `model`. A rule has the mark `✓` decided or `○` open, its kind, `<name> · <value>`, and who
/// said it and the day of its change, muted. A thread is the day of its last message, its title. A person is its name,
/// the description of its note, and the number of its threads with the day of their last message, muted, which stay
/// whole. Only a rule has a mark, and a note has no cells.
fn cells(line: KnowledgeLine, model: &Model) -> Option<Cells> {
    let persons = model.persons();

    Some(match line {
        KnowledgeLine::Rule(rule) => Cells {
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
            whole_place: false,
        },
        KnowledgeLine::Thread(thread) => Cells {
            mark: None,
            what: thread
                .thread
                .last
                .map(|at| day(at, model.zone()))
                .unwrap_or_default(),
            title: thread_title(&thread.thread, persons),
            place: None,
            whole_place: false,
        },
        KnowledgeLine::Person(person) => Cells {
            mark: None,
            what: person.person.name.clone(),
            title: model
                .person_description(person.person)
                .unwrap_or_default()
                .to_owned(),
            place: Some((threads(person, model), MUTED)),
            whole_place: true,
        },
        KnowledgeLine::Note(_) => return None,
    })
}

/// The threads of `person`: `1 thread` or `<n> threads`, then ` · last <day>` when a thread has a last message.
fn threads(person: PersonLine, model: &Model) -> String {
    let count = match person.threads {
        1 => "1 thread".to_owned(),
        count => format!("{count} threads"),
    };

    match person.last {
        Some(at) => format!("{count} · last {}", day(at, model.zone())),
        None => count,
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
