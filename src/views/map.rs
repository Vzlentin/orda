//! The map of a run: the boxes of the steps of one level in rows, with the tries of each box and the rows of the
//! rounds, or below 60 columns one line for each box and each try.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Widget};
use unicode_width::UnicodeWidthStr;

use super::{BACKGROUND, MUTED, SELECTED, TEXT, color, cut, cut_spans};
use crate::model::map::{Cursor, Level, Map, Stage, State, Try, Walk};

/// The key line of the map.
const KEYS: &str = "←→ ↑↓ move · enter down · esc up";

/// The key line of the map below 60 columns, where the boxes are a list.
const SHORT_KEYS: &str = "enter down · esc up";

/// The columns before the main row, and after the widest row.
const PAD: u16 = 2;

/// The columns between two boxes of a row.
const GAP: u16 = 3;

/// The width of the view for which the boxes have their natural width. A wider view makes the boxes wider.
const NATURAL: usize = 98;

/// The key line of the map, in its short form when `short`.
pub fn keys(short: bool) -> &'static str {
    if short { SHORT_KEYS } else { KEYS }
}

/// The left part of the top line, in `width` columns: the workflow in bold, two spaces and the title at the root level,
/// else the workflow and each step down to the level that shows, joined with ` › `.
pub fn path(map: &Map, width: usize) -> Line<'static> {
    let separator = || Span::styled(" › ", Style::new().fg(MUTED));
    let mut spans = vec![Span::styled(
        map.workflow.clone(),
        Style::new().fg(TEXT).add_modifier(Modifier::BOLD),
    )];
    let descents = match &map.state {
        State::Ready(walk) => walk.descents(),
        State::Reading | State::Failed(_) => Vec::new(),
    };

    if descents.is_empty() {
        spans.extend([Span::raw("  "), Span::raw(map.title.clone())]);
    }

    for descent in descents {
        if let Some(round) = descent.round {
            spans.extend([separator(), Span::raw(format!("round {round}"))]);
        }
        spans.extend([
            separator(),
            Span::raw(descent.label.to_owned()),
            separator(),
            Span::raw(format!("try {}", descent.attempt)),
        ]);
        if let Some(workflow) = descent.workflow {
            spans.extend([separator(), Span::raw(workflow.to_owned())]);
        }
    }

    Line::from(cut_spans(spans, width, true))
}

/// The right part of the top line, with none when `short`: the mark and the judge score in the color of the mark, then
/// the duration and the commit, muted.
pub fn outcome(map: &Map, short: bool) -> Vec<Span<'static>> {
    let State::Ready(walk) = &map.state else {
        return Vec::new();
    };

    if short {
        return Vec::new();
    }

    let outcome = walk.outcome();
    let first = match &outcome.score {
        Some(score) => format!("{} {score}", outcome.mark.symbol()),
        None => outcome.mark.symbol().to_owned(),
    };
    let muted = Style::new().fg(MUTED);

    [Span::styled(first, color(outcome.mark))]
        .into_iter()
        .chain(outcome.took.map(|took| Span::styled(took.long(), muted)))
        .chain(outcome.head.map(|head| Span::styled(head, muted)))
        .collect()
}

/// Draws the level of `map` that shows in `area`: as boxes, or as a list when `short`. A map that reads or failed
/// draws nothing.
pub fn draw(frame: &mut Frame, area: Rect, map: &Map, short: bool) {
    let State::Ready(walk) = &map.state else {
        return;
    };

    if short {
        list(frame, area, walk);
    } else {
        boxes(frame, area, walk);
    }
}

/// The mark and the label of `stage`.
fn stage_spans(stage: &Stage) -> [Span<'static>; 2] {
    [
        Span::styled(stage.mark().symbol(), color(stage.mark())),
        Span::raw(format!(" {}", stage.label)),
    ]
}

/// The mark of `attempt` and `try <n>`, with `index` from 0.
fn try_spans(attempt: &Try, index: usize) -> [Span<'static>; 2] {
    [
        Span::styled(attempt.mark.symbol(), color(attempt.mark)),
        Span::raw(format!(" try {}", index + 1)),
    ]
}

/// The text lines of the box of `stage`: its mark and label, its title, its facts, and its tries after a blank line
/// when it shows them. It also gives the index of the line of each try.
fn lines(stage: &Stage) -> (Vec<Line<'static>>, Vec<usize>) {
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

    (lines, tries)
}

/// A box of the map at its place.
struct Placed {
    rect: Rect,
    lines: Vec<Line<'static>>,
    tries: Vec<usize>,
    row: usize,
    column: usize,
}

/// The boxes of `level` at their places from the top left corner of a view of `width` columns, and the labels of the
/// rows of the rounds. A box is 4 columns wider than its widest line, or than the widest first fact of the boxes that
/// show no tries and one more column. From 98 columns, the boxes get wider with the view, while the main row fits.
fn layout(level: &Level, width: u16) -> (Vec<Placed>, Vec<(u16, u16, String)>) {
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
    let contents: Vec<Vec<(Vec<Line<'static>>, Vec<usize>)>> = rows
        .iter()
        .map(|stages| stages.iter().map(lines).collect())
        .collect();
    let natural: Vec<Vec<usize>> = contents
        .iter()
        .map(|boxes| {
            boxes
                .iter()
                .map(|(lines, _)| 4 + lines.iter().map(Line::width).max().unwrap_or(0).max(least))
                .collect()
        })
        .collect();

    let body = usize::from(width);
    let span = |widths: &[usize]| -> usize {
        widths.iter().sum::<usize>() + usize::from(GAP) * widths.len().saturating_sub(1)
    };
    let scaled: Vec<Vec<usize>> = natural
        .iter()
        .map(|widths| widths.iter().map(|width| width * body / NATURAL).collect())
        .collect();
    let widths = if body > NATURAL && span(&scaled[0]) + 2 * usize::from(PAD) <= body {
        scaled
    } else {
        natural
    };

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

        for (column, ((lines, tries), width)) in boxes.into_iter().zip(widths).enumerate() {
            let width = u16::try_from(width).unwrap_or(u16::MAX);
            let height = u16::try_from(lines.len() + 2).unwrap_or(u16::MAX);

            if row == 0 && column == level.anchor {
                anchor = x;
            }
            bottom = bottom.max(y.saturating_add(height));
            placed.push(Placed {
                rect: Rect::new(x, y, width, height),
                lines,
                tries,
                row,
                column,
            });
            x = x.saturating_add(width).saturating_add(GAP);
        }
    }

    (placed, labels)
}

/// Draws the boxes of the level of `walk` in `area`, with the labels of the rounds. It draws them in a buffer of their
/// own, and copies the part that keeps the box of the cursor in view.
fn boxes(frame: &mut Frame, area: Rect, walk: &Walk) {
    let cursor = walk.cursor();
    let (placed, labels) = layout(walk.level(), area.width);
    let Some(selected) = placed
        .iter()
        .find(|placed| cursor.on(placed.row, placed.column))
        .map(|placed| placed.rect)
    else {
        return;
    };

    let right = placed
        .iter()
        .map(|placed| placed.rect.right())
        .chain(labels.iter().map(|(x, _, label)| {
            x.saturating_add(u16::try_from(label.width()).unwrap_or(u16::MAX))
        }))
        .max()
        .unwrap_or(0);
    let bottom = placed
        .iter()
        .map(|placed| placed.rect.bottom())
        .max()
        .unwrap_or(0);
    let mut buffer = Buffer::empty(Rect::new(0, 0, right.saturating_add(PAD), bottom));

    for pair in placed.windows(2) {
        let [before, after] = pair else { continue };

        if before.row == after.row {
            let gap = after.rect.x.saturating_sub(before.rect.right());
            buffer.set_string(
                before.rect.right(),
                before.rect.y + 1,
                "─".repeat(usize::from(gap)),
                Style::new(),
            );
        }
    }

    for placed in &placed {
        draw_box(&mut buffer, placed, cursor);
    }

    for (x, y, label) in labels {
        buffer.set_string(x, y, label, Style::new().fg(MUTED));
    }

    let dx = selected.right().saturating_sub(area.width);
    let dy = selected.bottom().saturating_sub(area.height);
    let target = frame.buffer_mut();

    for y in 0..area.height {
        for x in 0..area.width {
            let source = buffer.cell((x.saturating_add(dx), y.saturating_add(dy)));

            if let (Some(source), Some(cell)) = (source, target.cell_mut((area.x + x, area.y + y)))
            {
                *cell = source.clone();
            }
        }
    }
}

/// Draws `placed` in `buffer`: thick when it has the cursor, with the selected background on the line of the selected
/// try, else rounded.
fn draw_box(buffer: &mut Buffer, placed: &Placed, cursor: Cursor) {
    let selected = cursor.on(placed.row, placed.column);
    let rect = placed.rect;
    let border = if selected {
        BorderType::Thick
    } else {
        BorderType::Rounded
    };
    Block::bordered().border_type(border).render(rect, buffer);

    let row = |line: usize| rect.y + 1 + u16::try_from(line).unwrap_or(u16::MAX);

    for (index, line) in placed.lines.iter().enumerate() {
        buffer.set_line(rect.x + 2, row(index), line, rect.width.saturating_sub(4));
    }

    if selected && let Some(&line) = placed.tries.get(cursor.attempt) {
        let inside = Rect::new(rect.x + 1, row(line), rect.width.saturating_sub(2), 1);
        buffer.set_style(inside, SELECTED);
    }
}

/// A line of the list of the map: its left part, its right part, and whether it has the cursor.
type Entry = (Vec<Span<'static>>, String, bool);

/// Draws the level of `walk` as a list in `area`, from the line that keeps the cursor in view: one line for each box of
/// the main row, with its first fact or the title of a box with tries on the right, and its tries under it, indented
/// by 3. The boxes of the rounds come after the round anchor, indented by 3. The line of the box of the cursor and the
/// line of its selected try have the selected background.
fn list(frame: &mut Frame, area: Rect, walk: &Walk) {
    let level = walk.level();
    let cursor = walk.cursor();
    let mut entries = Vec::new();

    for (column, stage) in level.row.iter().enumerate() {
        entry(&mut entries, stage, 0, 0, column, cursor);

        if column == level.anchor {
            for (index, round) in level.rounds.iter().enumerate() {
                for (column, stage) in round.stages.iter().enumerate() {
                    entry(&mut entries, stage, 3, index + 1, column, cursor);
                }
            }
        }
    }

    let target = entries
        .iter()
        .rposition(|(_, _, selected)| *selected)
        .unwrap_or(0);
    let first = (target + 1).saturating_sub(usize::from(area.height));

    for ((left, right, selected), y) in entries
        .into_iter()
        .skip(first)
        .zip(area.top()..area.bottom())
    {
        let row = Rect::new(area.x, y, area.width, 1);
        frame.render_widget(fit(left, &right, usize::from(area.width)), row);

        if selected {
            frame
                .buffer_mut()
                .set_style(row, Style::new().bg(BACKGROUND));
        }
    }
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

/// The line of `left` and `right` in `width` columns, with `right` at the end: `right` is cut to what `left` leaves
/// with one space, then `left` to what `right` leaves.
fn fit(left: Vec<Span<'static>>, right: &str, width: usize) -> Line<'static> {
    let left_width: usize = left.iter().map(Span::width).sum();
    let right = cut(right, width.saturating_sub(left_width + 1), true);
    let room = width.saturating_sub(right.width() + usize::from(!right.is_empty()));
    let mut spans = cut_spans(left, room, true);
    let used: usize = spans.iter().map(Span::width).sum();

    spans.push(Span::raw(
        " ".repeat(width.saturating_sub(used + right.width())),
    ));
    spans.push(Span::raw(right));
    Line::from(spans)
}
