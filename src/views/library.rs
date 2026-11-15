//! The library: one line for each run that ended, the newest first, with when it started, what ran it, its result, the
//! folder of its repository and its work item, and the count of the top line.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::{MUTED, SELECTED, TEXT, color, cut, reading};
use crate::model::library::Library;
use crate::model::{Ended, Model};

/// The key line of the library.
pub const KEYS: &str = "enter open · / filter · tab esc runs";

/// The columns of when a run started: `MM-DD HH:MM`.
const WHEN: usize = 11;

/// The header words of the texts of a line.
const HEADER: [&str; 5] = ["when", "workflow", "result", "in", "title"];

/// The right part of the top line: `library`, and the count of the runs that ended, after the first read.
pub fn counts(model: &Model) -> Vec<Span<'static>> {
    let library = Span::styled(
        "library",
        Style::new().fg(TEXT).add_modifier(Modifier::BOLD),
    );

    if model.reading() {
        return vec![library];
    }
    vec![
        library,
        Span::styled(runs(model.ended().len()), Style::new().fg(MUTED)),
    ]
}

/// `<count> runs`, or `1 run`.
fn runs(count: usize) -> String {
    if count == 1 {
        "1 run".to_owned()
    } else {
        format!("{count} runs")
    }
}

/// Draws `library` with the runs of `model` in `area`, or a muted `reading…` until the first read ends: the header, the lines from the one that keeps the cursor in
/// view, and the line of the runs of a script from stdin after the last line that shows. The stdin line keeps its row,
/// so the lines scroll in the rows above it. The open filter line takes the last row.
pub fn draw(frame: &mut Frame, area: Rect, model: &Model, library: &Library, wide: bool) {
    let row = |y: u16| Rect::new(area.x, y, area.width, 1);
    let mut list = area;

    if let Some(filter) = library.filter()
        && area.height > 0
    {
        list.height -= 1;
        frame.render_widget(Line::raw(format!("/ {filter}")), row(list.bottom()));
    }

    if list.height == 0 {
        return;
    }
    if model.reading() {
        frame.render_widget(reading(), row(list.y));
        return;
    }

    let columns = Columns::new(area.width, wide, model);
    frame.render_widget(columns.header(), row(list.y));

    let lines = library.lines(model.ended());
    let cursor = library.cursor(&lines);
    let stdin = model.ended().len() - model.library().count();
    let mut rows = list.y + 1..list.bottom();
    let room = rows.len().saturating_sub(usize::from(stdin > 0));
    let first = (cursor + 1).saturating_sub(room);

    let shown = lines.iter().enumerate().skip(first).take(room);

    for ((index, run), y) in shown.zip(&mut rows) {
        frame.render_widget(columns.line(run, index == cursor), row(y));
    }

    if stdin > 0
        && let Some(y) = rows.next()
    {
        let text = format!("and {} of a script from stdin", runs(stdin));
        frame.render_widget(Line::styled(text, Style::new().fg(MUTED)), row(y));
    }
}

/// The columns of the lines of the library.
struct Columns {
    /// The spaces after each field.
    gap: usize,
    workflow: usize,
    result: usize,
    folder: usize,
    title: usize,
}

impl Columns {
    /// The columns of the library of `model` in `width` columns. Each field has the columns of its widest value in the
    /// library with no filter, or of its header, and `gap` spaces after it: 2 when `wide`, else 1. The title gets the
    /// rest. When the rest is narrower than the header of the title, workflow, result and in get at most the same
    /// number of columns each: the largest number that leaves the title the columns of its header. So the widest
    /// fields lose columns first, and the line fits.
    fn new(width: u16, wide: bool, model: &Model) -> Columns {
        let gap = if wide { 2 } else { 1 };
        let mut widths = HEADER.map(UnicodeWidthStr::width);

        for run in model.library() {
            for (width, text) in widths.iter_mut().zip(run.texts()) {
                *width = (*width).max(text.width());
            }
        }

        let [_, workflow, result, folder, _] = widths;
        let fixed = WHEN + 4 * gap;
        let room = usize::from(width).saturating_sub(fixed + HEADER[4].width());
        let fields = [workflow, result, folder];
        let most = (0..=room)
            .rev()
            .find(|&most| fields.iter().map(|&field| field.min(most)).sum::<usize>() <= room)
            .unwrap_or_default();
        let [workflow, result, folder] = fields.map(|field| field.min(most));

        Columns {
            gap,
            workflow,
            result,
            folder,
            title: usize::from(width).saturating_sub(fixed + workflow + result + folder),
        }
    }

    fn header(&self) -> Line<'static> {
        Line::styled(self.cells(HEADER).concat(), Style::new().fg(MUTED))
    }

    /// The line of `run`, under the cursor when `selected`.
    fn line(&self, run: &Ended, selected: bool) -> Line<'static> {
        let cells = self.cells(run.texts());

        if selected {
            Line::from_iter(cells.map(Span::raw)).style(SELECTED)
        } else {
            let styles = [
                Style::new().fg(MUTED),
                Style::new(),
                Style::new().fg(color(run.status.mark())),
                Style::new().fg(MUTED),
                Style::new(),
            ];

            Line::from_iter(
                cells
                    .into_iter()
                    .zip(styles)
                    .map(|(text, style)| Span::styled(text, style)),
            )
        }
    }

    /// The texts of a line in their columns: when, workflow, result and in, each cut to its columns, with the spaces up
    /// to its columns and the gap, and the title, cut to its columns.
    fn cells(&self, [when, workflow, result, folder, title]: [&str; 5]) -> [String; 5] {
        [
            self.pad(when, WHEN),
            self.pad(workflow, self.workflow),
            self.pad(result, self.result),
            self.pad(folder, self.folder),
            cut(title, self.title, false),
        ]
    }

    /// `text` cut to `width` columns, the spaces up to `width` columns, then the gap.
    fn pad(&self, text: &str, width: usize) -> String {
        let text = cut(text, width, false);

        format!(
            "{text}{}",
            " ".repeat(width.saturating_sub(text.width()) + self.gap)
        )
    }
}
