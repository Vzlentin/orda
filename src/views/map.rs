//! The map of a run: the boxes of the steps of one level in rows, with the tries of each box and the rows of the
//! rounds, and at the root level the muted boxes of the workflows of a chain that it did not start, or below 60 columns
//! one line for each box and each try, the report of a run that ended with an exit code other than 0 under them, and
//! the top line with the outcome and the status word of the run.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::boxes::{self, Entry, GAP, PAD, Placed};
use super::marks;
use super::{ERROR, MUTED, TEXT, color, cut_spans, reading, tail};
use crate::model::Mark;
use crate::model::map::{Level, Stage, Try};
use crate::model::read::Read;
use crate::model::walk::{Cursor, Map, Walk};

/// The key line of the map.
const KEYS: &str = "←→ ↑↓ move · enter down · esc up";

/// The key line of the map below 60 columns, where the boxes are a list.
const SHORT_KEYS: &str = "enter down · esc up";

/// The key line of the map of a run that `R` resumes.
const RESUME_KEYS: &str = "←→ ↑↓ move · enter down · esc up · R resume";

/// The key line of the map of a run that `R` resumes, below 60 columns.
const SHORT_RESUME_KEYS: &str = "enter down · esc up · R resume";

/// The key line of `map`, in its short form when `short`.
pub fn keys(map: &Map, short: bool) -> &'static str {
    match (map.resumable(), short) {
        (true, true) => SHORT_RESUME_KEYS,
        (true, false) => RESUME_KEYS,
        (false, true) => SHORT_KEYS,
        (false, false) => KEYS,
    }
}

/// The top line, in `width` columns. Its left part is the workflow in bold, two spaces and the title at the root level,
/// else the workflow and the place of the level that shows, joined with ` › `, cut so that the first right part fits
/// after two spaces. Its right part, while the map reads none: the mark, the status word of the run and the judge
/// score, in the color of the mark, then the duration and the commit, muted. The mark and the score are those of the
/// level that shows. When `short`, the right part is only the mark and the word.
pub fn top(map: &Map, width: usize, short: bool) -> (Line<'static>, Vec<Span<'static>>) {
    let Some(walk) = map.state.ready() else {
        return (left(map, &[], width), Vec::new());
    };

    let outcome = walk.outcome();
    let mut first = format!("{} {}", outcome.mark.symbol(), walk.tree.word);

    if !short && let Some(score) = &outcome.score {
        first.push(' ');
        first.push_str(score);
    }

    let room = width.saturating_sub(first.width() + 2);
    let muted = Style::new().fg(MUTED);
    let mut parts = vec![Span::styled(first, color(outcome.mark))];

    if !short {
        parts.extend(outcome.took.map(|took| Span::styled(took.long(), muted)));
        parts.extend(
            outcome
                .head
                .map(|head| Span::styled(format!("commit {head}"), muted)),
        );
    }

    (left(map, &walk.here(), room), parts)
}

/// The left part of the top line, in `width` columns: the workflow in bold, two spaces and the title at the root level,
/// where `here` is empty, else the workflow and the place `here` of the level that shows, joined with ` › `.
fn left(map: &Map, here: &[String], width: usize) -> Line<'static> {
    if here.is_empty() {
        let spans = vec![
            Span::styled(
                map.workflow.clone(),
                Style::new().fg(TEXT).add_modifier(Modifier::BOLD),
            ),
            Span::raw("  "),
            Span::raw(map.title.clone()),
        ];
        return Line::from(cut_spans(spans, width, true));
    }

    super::path(&map.workflow, here, width)
}

/// Draws the level of `map` that shows in `area`: as boxes, or as a list when `short`. A map that reads draws a muted
/// `reading…` on its first row, `PAD` columns in, or at the first column when `short`, and a level with no box of a run
/// that failed draws its error there in the error color, its end after `…` when it is too long. At the root level, the
/// report of the tree follows the boxes after a blank row, wrapped, until the bottom of `area`. A map that failed draws
/// nothing.
pub fn draw(frame: &mut Frame, area: Rect, map: &Map, short: bool) {
    let indent = if short { 0 } else { PAD };
    let body = Rect {
        x: area.x + indent,
        width: area.width.saturating_sub(indent * 2),
        ..area
    };
    let row = Rect {
        height: area.height.min(1),
        ..body
    };
    let walk = match &map.state {
        Read::Reading => {
            frame.render_widget(reading(), row);
            return;
        }
        Read::Failed(_) => return,
        Read::Ready(walk) => walk,
    };

    if walk.level().row.is_empty()
        && let Some(error) = &walk.tree.error
    {
        let text = tail(error, usize::from(row.width));
        frame.render_widget(Line::styled(text, Style::new().fg(ERROR)), row);
        return;
    }

    let root = walk.here().is_empty();
    let unstarted: &[String] = if root { &walk.tree.unstarted } else { &[] };
    let used = if short {
        list(frame, area, walk, unstarted)
    } else {
        boxes(frame, area, walk, unstarted)
    };

    if root {
        report(frame, body, &walk.tree.report, used);
    }
}

/// Draws the lines of `report` in `body` in the default color, one blank row below the `used` rows of the boxes, or
/// from the first row when they use none, each wrapped as typed at the width of `body`. It stops at the bottom of `body`.
fn report(frame: &mut Frame, body: Rect, report: &[String], used: u16) {
    let width = body.width;
    let start = if used == 0 { 0 } else { used.saturating_add(1) };
    let lines = marks::typed(report.iter().map(String::as_str), usize::from(width));

    for (line, y) in lines.into_iter().zip(start..body.height) {
        frame.render_widget(line, Rect::new(body.x, body.y + y, width, 1));
    }
}

/// The mark and the label of `stage`.
fn stage_spans(stage: &Stage) -> [Span<'static>; 2] {
    [
        Span::styled(stage.mark().symbol(), color(stage.mark())),
        Span::raw(format!(" {}", stage.label)),
    ]
}

/// The muted mark `○` and the name of a workflow that the chain did not start.
fn unstarted_span(name: &str) -> Span<'static> {
    Span::styled(
        format!("{} {name}", Mark::Open.symbol()),
        Style::new().fg(MUTED),
    )
}

/// The mark of `attempt` and `try <n>`, with `index` from 0.
fn try_spans(attempt: &Try, index: usize) -> [Span<'static>; 2] {
    [
        Span::styled(attempt.mark.symbol(), color(attempt.mark)),
        Span::raw(format!(" try {}", index + 1)),
    ]
}

/// The box content of `stage`: its mark and label, its title, its facts, and its tries after a blank line when it
/// shows them, with the index of the line of each try. The box is not muted.
fn content(stage: &Stage) -> Content {
    let mut lines = vec![Line::from(stage_spans(stage).to_vec())];
    lines.extend(stage.title.clone().map(Line::raw));
    lines.extend(
        stage
            .facts()
            .into_iter()
            .map(|fact| Line::raw(format!("  {fact}"))),
    );
    let mut tries = Vec::new();

    if stage.shows_tries() {
        lines.push(Line::raw(""));

        for (index, attempt) in stage.tries.iter().enumerate() {
            tries.push(lines.len());
            let facts: String = attempt
                .facts()
                .iter()
                .map(|fact| format!(" {fact}"))
                .collect();
            let mut spans = try_spans(attempt, index).to_vec();
            spans.push(Span::raw(facts));
            lines.push(Line::from(spans));
        }
    }

    Content {
        lines,
        tries,
        muted: false,
    }
}

/// The boxes of `level` at their places from the top left corner of a view of `width` columns, then the muted boxes of
/// the workflows `unstarted` at the end of the main row, and the labels of the rows of the rounds. A box is 4
/// columns wider than its widest line, or than the widest first fact of the boxes that show no tries and one more
/// column. From 98 columns, the boxes get wider with the view, while the main row fits.
fn layout(
    level: &Level,
    unstarted: &[String],
    width: u16,
) -> (Vec<Placed>, Vec<(u16, u16, String)>) {
    let rows: Vec<&[Stage]> = (0..=level.rounds.len())
        .map(|row| level.stages(row))
        .collect();
    let least = rows
        .iter()
        .flat_map(|stages| stages.iter())
        .filter(|stage| !stage.shows_tries())
        .filter_map(|stage| stage.facts().first().map(|fact| 3 + fact.width()))
        .max()
        .unwrap_or(0);
    let mut contents: Vec<Vec<Content>> = rows
        .iter()
        .map(|stages| stages.iter().map(content).collect())
        .collect();
    contents[0].extend(unstarted.iter().map(|name| Content {
        lines: vec![Line::from(unstarted_span(name))],
        tries: Vec::new(),
        muted: true,
    }));
    let natural: Vec<Vec<usize>> = contents
        .iter()
        .map(|boxes| {
            boxes
                .iter()
                .map(|content| 4 + content.width().max(least))
                .collect()
        })
        .collect();

    let widths = boxes::scale(natural, width);

    let mut placed = Vec::new();
    let mut labels = Vec::new();
    let mut bottom: u16 = 0;
    let mut anchor = PAD;

    for (row, (boxes, widths)) in contents.into_iter().zip(widths).enumerate() {
        let (mut x, y) = if row == 0 {
            (PAD, 0)
        } else {
            labels.push((
                anchor + 2,
                bottom,
                format!("round {}", level.rounds[row - 1].number),
            ));
            (anchor, bottom + 1)
        };

        for (column, (content, width)) in boxes.into_iter().zip(widths).enumerate() {
            let width = u16::try_from(width).unwrap_or(u16::MAX);
            let height = u16::try_from(content.lines.len() + 2).unwrap_or(u16::MAX);

            if row == 0 && column == level.anchor {
                anchor = x;
            }
            bottom = bottom.max(y.saturating_add(height));
            placed.push(Placed {
                rect: Rect::new(x, y, width, height),
                lines: content.lines,
                tries: content.tries,
                row,
                column,
                muted: content.muted,
            });
            x = x.saturating_add(width).saturating_add(GAP);
        }
    }

    (placed, labels)
}

/// What a box shows: its lines, the index of the line of each try, and whether it is muted.
struct Content {
    lines: Vec<Line<'static>>,
    tries: Vec<usize>,
    muted: bool,
}

impl Content {
    /// The width of the widest line.
    fn width(&self) -> usize {
        self.lines.iter().map(Line::width).max().unwrap_or(0)
    }
}

/// Draws the boxes of the level of `walk` in `area`, with the labels of the rounds, and the muted boxes of the
/// workflows `unstarted` that the chain did not start, which are none below the root level. It draws them in a buffer
/// of their own, and copies the part that keeps the box of the cursor in view. It gives the rows that they take.
fn boxes(frame: &mut Frame, area: Rect, walk: &Walk, unstarted: &[String]) -> u16 {
    let cursor = walk.cursor();
    let (placed, labels) = layout(walk.level(), unstarted, area.width);
    boxes::paint(frame, area, &placed, &labels, cursor)
}

/// Draws the level of `walk` as a list in `area`, from the line that keeps the cursor in view: one line for each box of
/// the main row, with its first fact or the title of a box with tries on the right, and its tries under it, indented
/// by 3. The boxes of the rounds come after the round anchor, indented by 3. A muted `○ <name>` line for each workflow
/// `unstarted` that the chain did not start, which are none below the root level, ends the list. The line of the box
/// of the cursor and the line of its selected try have the selected background. It gives the rows that the lines take.
fn list(frame: &mut Frame, area: Rect, walk: &Walk, unstarted: &[String]) -> u16 {
    let level = walk.level();
    let cursor = walk.cursor();
    let mut entries = Vec::new();

    for (row, column, stage) in level.order() {
        let indent = if row == 0 { 0 } else { 3 };
        entry(&mut entries, stage, indent, row, column, cursor);
    }

    for name in unstarted {
        entries.push((vec![unstarted_span(name)], String::new(), false));
    }

    boxes::list(frame, area, entries)
}

/// Adds the lines of the box `column` of the row `row`, `stage`, with `indent` spaces to `entries`.
fn entry(
    entries: &mut Vec<Entry>,
    stage: &Stage,
    indent: usize,
    row: usize,
    column: usize,
    cursor: Cursor,
) {
    let here = cursor.on(row, column);
    let right = if stage.shows_tries() {
        stage.title.clone().unwrap_or_default()
    } else {
        stage.facts().into_iter().next().unwrap_or_default()
    };
    entries.push((
        [Span::raw(" ".repeat(indent))]
            .into_iter()
            .chain(stage_spans(stage))
            .collect(),
        right,
        here,
    ));

    if stage.shows_tries() {
        for (index, attempt) in stage.tries.iter().enumerate() {
            entries.push((
                [Span::raw(" ".repeat(indent + 3))]
                    .into_iter()
                    .chain(try_spans(attempt, index))
                    .collect(),
                attempt.facts().join(" "),
                here && cursor.attempt == index,
            ));
        }
    }
}
