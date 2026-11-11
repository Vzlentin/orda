//! The map before a run: the chain of its workflows, or the steps of a workflow, as boxes in a row, or below 60 columns
//! one line for each box.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::boxes::{self, GAP, PAD, Placed};
use super::{MUTED, TEXT, cut_spans};
use crate::model::map::Cursor;
use crate::model::preview::{Node, Preview};

/// The key line of the map before a run.
pub const KEYS: &str = "enter down · esc up · R run";

/// The word of the new screen, first on the top line.
const NEW: &str = "new";

/// The top line in `width` columns, with no right part when `short`: on the chain, `new` in bold, two spaces and the
/// work item, and the repository of the run on the right, muted; on a level under it, `new` and the workflows down to
/// that level, joined with ` › `.
pub fn top(preview: &Preview, width: usize, short: bool) -> (Line<'static>, Vec<Span<'static>>) {
    let (path, repo) = preview.state.ready().map_or((Vec::new(), None), |chain| {
        (chain.path(), chain.plan.repo.clone())
    });

    if !path.is_empty() {
        return (super::path(NEW, &path, width), Vec::new());
    }

    let spans = vec![
        Span::styled(NEW, Style::new().fg(TEXT).add_modifier(Modifier::BOLD)),
        Span::raw("  "),
        Span::raw(preview.title.clone()),
    ];
    let right = repo
        .filter(|_| !short)
        .map(|repo| Span::styled(repo, Style::new().fg(MUTED)));

    (
        Line::from(cut_spans(spans, width, true)),
        right.into_iter().collect(),
    )
}

/// Draws the level of `preview` that shows in `area`: as boxes, or as a list when `short`. A map that reads or failed
/// draws nothing.
pub fn draw(frame: &mut Frame, area: Rect, preview: &Preview, short: bool) {
    let Some(chain) = preview.state.ready() else {
        return;
    };
    let nodes = chain.level();
    let cursor = chain.cursor();

    if short {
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
        boxes::paint(frame, area, &placed, &[], cursor);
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
            }
        })
        .collect()
}
