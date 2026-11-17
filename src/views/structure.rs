//! The list of the notes that break the structure of the vault: `vault › structure` on the top line, and one row for
//! each note, with what it lacks.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Line;

use super::knowledge::entry_row;
use super::{draw_empty, draw_rows, path};
use crate::model::Model;
use crate::model::knowledge::BreakList;
use crate::model::wiki::Entry;

/// The key line of the list.
pub const KEYS: &str = "↑↓ move · esc back";

/// The muted line of the list with no note.
const CLEAN: &str = "Every note follows the structure.";

/// The top line: `vault` in bold, then `structure` after ` › `.
pub fn top(width: usize) -> Line<'static> {
    path("vault", &["structure".to_owned()], width)
}

/// Draws the notes that break the structure in `area`, from the one that keeps the cursor of `list` in view: the name
/// of each note, then two spaces and what it lacks joined with ` · `, muted. With no note, a muted line.
pub fn draw(frame: &mut Frame, area: Rect, model: &Model, list: &BreakList) {
    let breaks = model.breaks();

    if breaks.is_empty() {
        draw_empty(frame, area, CLEAN.to_owned());
        return;
    }

    let rows = breaks
        .iter()
        .map(|note| {
            let lacks: Vec<&str> = note.lacks.iter().map(|lack| lack.text()).collect();
            let entry = Entry {
                note: note.note.clone(),
                about: lacks.join(" · "),
                found: true,
            };
            entry_row(&entry, usize::from(area.width))
        })
        .collect();

    let cursor = model.break_cursor(list);
    draw_rows(frame, area, rows, cursor, Some(cursor));
}
