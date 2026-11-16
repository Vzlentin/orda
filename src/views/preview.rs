//! The map before a run: the chain of its workflows, or the steps of a workflow, as boxes in a row, or below 60 columns
//! one line for each box.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::boxes::{self, GAP, PAD, Placed};
use super::{MUTED, TEXT, cut_spans};
use crate::model::preview::{Node, Outline, Preview};
use crate::model::walk::Cursor;

/// The key line of the chain of a map before a run, of the list of `+`, and of a level under the chain, with the short
/// forms of the chain and of a level below 60 columns.
const CHAIN_KEYS: &str = "+ add · - remove · enter down · R run · s save";
const SHORT_CHAIN_KEYS: &str = "+ add · - remove · R run · s save";
const LIST_KEYS: &str = "↑↓ select · enter add · esc back";
const LEVEL_KEYS: &str = "m model · p prompt · e editor · esc up · R run · s save";
const SHORT_LEVEL_KEYS: &str = "m model · p prompt · e editor · s save";

/// The mark of the top line of a map before a run whose folder has changes.
const CHANGED: &str = "● changed, for this run";

/// What ends the chain from 60 columns: `+` after the last box, or alone for an empty chain.
const ADD: &str = "+";
const LINK: &str = "───";

/// The key line of `preview`, in its short form when `short`: of the list of `+` while it is open, else of the level
/// that shows.
pub fn keys(preview: &Preview, short: bool) -> &'static str {
    match preview.state.ready() {
        Some(chain) if chain.adding().is_some() => LIST_KEYS,
        Some(chain) if !chain.on_chain() && short => SHORT_LEVEL_KEYS,
        Some(chain) if !chain.on_chain() => LEVEL_KEYS,
        _ if short => SHORT_CHAIN_KEYS,
        _ => CHAIN_KEYS,
    }
}

/// The word of the new screen, first on the top line.
const NEW: &str = "new";

/// The top line in `width` columns, with no right part when `short`: on the chain, `new` in bold, two spaces and the
/// work item, and the repository of the run on the right, muted; on a level under it, `new` and the levels down to
/// that level, joined with ` › `. The right part ends with the muted mark of a folder with changes.
pub fn top(preview: &Preview, width: usize, short: bool) -> (Line<'static>, Vec<Span<'static>>) {
    let (path, repo) = preview.state.ready().map_or((Vec::new(), None), |chain| {
        (chain.path(), chain.repo().map(String::from))
    });
    let mark = (!preview.changes.is_empty()).then(|| CHANGED.to_owned());
    let muted = |part: String| Span::styled(part, Style::new().fg(MUTED));

    if !path.is_empty() {
        let right = mark.filter(|_| !short).map(muted);
        return (super::path(NEW, &path, width), right.into_iter().collect());
    }

    let spans = vec![
        Span::styled(NEW, Style::new().fg(TEXT).add_modifier(Modifier::BOLD)),
        Span::raw("  "),
        Span::raw(preview.work.title().to_owned()),
    ];
    let right = [repo, mark]
        .into_iter()
        .flatten()
        .filter(|_| !short)
        .map(muted)
        .collect();

    (Line::from(cut_spans(spans, width, true)), right)
}

/// Draws the level of `preview` that shows in `area`: as boxes, or as a list when `short`. The chain ends with `+` from
/// 60 columns. The list of `+` shows the workflows of `outline`, with the labels of their steps, or the error of a bad
/// meta. A map that reads or failed draws nothing.
pub fn draw(frame: &mut Frame, area: Rect, preview: &Preview, short: bool) {
    let Some(chain) = preview.state.ready() else {
        return;
    };
    let nodes = chain.level();
    let cursor = chain.cursor();

    if let Some(adding) = chain.adding() {
        let entries = chain
            .plan
            .scripts
            .iter()
            .enumerate()
            .map(|(index, script)| {
                let about = script.outline().map_or_else(str::to_owned, Outline::labels);
                (
                    vec![Span::raw(script.workflow().to_owned())],
                    about,
                    index == adding,
                )
            })
            .collect();
        boxes::list(frame, area, entries);
    } else if short {
        let entries = nodes
            .iter()
            .enumerate()
            .map(|(column, node)| {
                let mut lines = node.lines();
                let left = lines.next().unwrap_or_default().to_owned();
                let right = lines.next().unwrap_or_default().to_owned();
                (vec![Span::raw(left)], right, column == cursor)
            })
            .collect();
        boxes::list(frame, area, entries);
    } else {
        let placed = layout(&nodes, area.width);
        let cursor = Cursor {
            row: 0,
            column: cursor,
            attempt: 0,
        };
        let labels = match placed.last() {
            Some(last) if chain.on_chain() => vec![(last.rect.right(), 1, format!("{LINK}{ADD}"))],
            None if chain.on_chain() => {
                let add = Rect::new(area.x + PAD, area.y + 1, 1, 1).intersection(area);
                frame.render_widget(Span::styled(ADD, Style::new().fg(MUTED)), add);
                return;
            }
            _ => Vec::new(),
        };
        boxes::paint(frame, area, &placed, &labels, cursor);
    }
}

/// The boxes `nodes` in a row from the top left corner of a view of `width` columns. A box is 4 columns wider than its
/// widest line, and than the widest role, model or thinking line of the level. From 98 columns, the boxes get wider
/// with the view, while the row fits.
fn layout(nodes: &[Node], width: u16) -> Vec<Placed> {
    let least = nodes
        .iter()
        .flat_map(|node| node.role.iter().map(|line| line.width()))
        .max()
        .unwrap_or(0);
    let natural: Vec<usize> = nodes
        .iter()
        .map(|node| 4 + node.lines().map(str::width).max().unwrap_or(0).max(least))
        .collect();
    let widths = boxes::scale(vec![natural], width).remove(0);
    let mut x = PAD;

    nodes
        .iter()
        .zip(widths)
        .enumerate()
        .map(|(column, (node, width))| {
            let lines: Vec<Line<'static>> = node
                .lines()
                .map(|line| Line::raw(line.to_owned()))
                .collect();
            let width = u16::try_from(width).unwrap_or(u16::MAX);
            let height = u16::try_from(lines.len() + 2).unwrap_or(u16::MAX);
            let rect = Rect::new(x, 0, width, height);
            x = x.saturating_add(width).saturating_add(GAP);

            Placed {
                rect,
                lines,
                tries: Vec::new(),
                row: 0,
                column,
                muted: false,
            }
        })
        .collect()
}
