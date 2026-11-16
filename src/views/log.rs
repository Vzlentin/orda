//! The log view: the lines of the log of a step with the cursor on a line, or the lines of the log of a call with its
//! scroll, each line as `workflows log` gives it, cut at the width.

use ratatui::Frame;
use ratatui::layout::{Rect, Size};
use ratatui::text::Line;

use super::{cut, draw_rows, draw_scrolled, reading};
use crate::model::log::LogView;
use crate::model::read::Read;

/// The key line of the log of a step whose cursor is on a call line.
const CALL_KEYS: &str = "↑↓ move · enter call · esc up";

/// The key line of the log of a step whose cursor is on another line.
const STEP_KEYS: &str = "↑↓ move · esc up";

/// The key line of the log of a call.
const SCROLL_KEYS: &str = "↑↓ scroll · esc up";

/// The key line of `view`.
pub fn keys(view: &LogView) -> &'static str {
    match (&view.call, view.selected_call()) {
        (Some(_), _) => SCROLL_KEYS,
        (None, Some(_)) => CALL_KEYS,
        (None, None) => STEP_KEYS,
    }
}

/// The rows of the log of a call of `view` in a terminal of `terminal`, while it shows: the first row that shows, and
/// the rows that do not fit. A terminal with no body gives none.
pub fn shown(view: &LogView, terminal: Size) -> Option<(usize, usize)> {
    let call = view.call.as_ref()?;

    Some(super::shown(terminal, call.scroll, |_| {
        call.lines.state.ready().map_or(0, Vec::len)
    }))
}

/// Draws the page of `view` that shows in `area`: a muted `reading…` while it reads, nothing when its read failed, else
/// its lines, each cut at the width. The log of a step keeps its cursor line in view, with the selected background. The
/// log of a call shows from the first row that shows.
pub fn draw(frame: &mut Frame, area: Rect, view: &LogView) {
    let lines = match view.lines() {
        Read::Reading => {
            frame.render_widget(
                reading(),
                Rect {
                    height: area.height.min(1),
                    ..area
                },
            );
            return;
        }
        Read::Failed(_) => return,
        Read::Ready(lines) => lines,
    };
    let width = usize::from(area.width);
    let rows: Vec<Line<'static>> = lines
        .iter()
        .map(|line| Line::raw(cut(line, width, false)))
        .collect();

    match &view.call {
        Some(call) => draw_scrolled(frame, area, rows, call.scroll),
        None => draw_rows(frame, area, rows, view.step.cursor, Some(view.step.cursor)),
    }
}
