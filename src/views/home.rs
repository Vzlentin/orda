//! Home: one line for each run, with its mark, what runs it, its work item and where it is, and the counts of the top
//! line.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::{ACCENT, ERROR, MUTED, SUCCESS, TEXT, WARNING};
use crate::model::{Mark, Model, Place, Run};

/// Below this width, a line shows where a run is in its short form, with up to half of the room for it. From this
/// width, a line shows the full work item when the room holds it.
const SHORT: u16 = 60;

/// The counts of the top line: what needs you, then what is at work. A count of 0 is left out.
pub fn counts(model: &Model) -> Vec<Span<'static>> {
    [(Mark::NeedsYou, "needs you"), (Mark::AtWork, "at work")]
        .into_iter()
        .filter_map(|(mark, words)| {
            let count = model
                .runs()
                .iter()
                .filter(|run| run.status.mark() == mark)
                .count();

            (count > 0).then(|| Span::styled(format!("{count} {words}"), color(mark)))
        })
        .collect()
}

/// Draws one line for each run of `model` in `area`, from its top row, while rows remain.
pub fn draw(frame: &mut Frame, area: Rect, model: &Model, wide: bool) {
    let columns = Columns::new(area.width, wide, model.runs());

    for (run, y) in model.runs().iter().zip(area.top()..area.bottom()) {
        frame.render_widget(columns.line(run), Rect::new(area.x, y, area.width, 1));
    }
}

/// The columns of the lines of home.
struct Columns {
    /// The spaces between the mark and what runs it.
    gap: usize,
    /// The columns of what runs it, with the spaces after it.
    field: usize,
    /// The columns of the work item, the spaces and where it is.
    room: usize,
    short: bool,
}

impl Columns {
    /// The columns of `runs` in `width` columns: the workflow field has 10 columns when `wide`, else 8, or more for a
    /// longer workflow, with 2 spaces after it.
    fn new(width: u16, wide: bool, runs: &[Run]) -> Columns {
        let gap = if wide { 2 } else { 1 };
        let longest = runs.iter().map(|run| run.workflow.width() + 2).max();
        let field = longest.unwrap_or(0).max(if wide { 10 } else { 8 });

        Columns {
            gap,
            field,
            room: usize::from(width).saturating_sub(1 + gap + field),
            short: width < SHORT,
        }
    }

    /// The line of `run`, with 2 spaces between the work item and where it is. From 60 columns, the work item comes
    /// first, and where it is gets the rest. Below 60, where it is keeps up to half of the room, and the work item gets
    /// the rest. Where it is ends at the last column.
    fn line(&self, run: &Run) -> Line<'static> {
        let mark = run.status.mark();
        let place = place(run, self.short);

        let keep = if self.short {
            place.width().min(self.room / 2)
        } else {
            0
        };
        let title_width = run.title.width().min(self.room.saturating_sub(2 + keep));
        let place_width = place.width().min(self.room.saturating_sub(2 + title_width));
        let title = cut(&run.title, title_width);
        let place = cut(&place, place_width);
        let spaces = self.room.saturating_sub(title.width() + place.width());

        let place_color = match run.place {
            Place::NotOnMain(_) => MUTED,
            _ => color(mark),
        };

        Line::from(vec![
            Span::styled(mark.symbol(), color(mark)),
            Span::raw(" ".repeat(self.gap)),
            Span::styled(
                run.workflow.clone(),
                Style::new().fg(TEXT).add_modifier(Modifier::BOLD),
            ),
            Span::raw(" ".repeat(self.field.saturating_sub(run.workflow.width()))),
            Span::raw(title),
            Span::raw(" ".repeat(spaces)),
            Span::styled(place, place_color),
        ])
    }
}

/// Where `run` is, in its short form when `short`.
fn place(run: &Run, short: bool) -> String {
    match &run.place {
        Place::Steps(steps) if short => steps.last().cloned().unwrap_or_default(),
        Place::Steps(steps) => steps.join(" › "),
        Place::Question(question) => question.clone(),
        Place::NotOnMain(_) if short => "not on main".to_owned(),
        Place::NotOnMain(judge) => format!(
            "{} · not on main",
            judge.as_deref().unwrap_or(run.status.as_str())
        ),
        Place::Status => run.status.as_str().to_owned(),
    }
}

/// `text` in at most `width` columns. A text that is wider loses its end and its trailing spaces, and gets `…`.
fn cut(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_owned();
    }

    // The ellipsis takes one column.
    let Some(room) = width.checked_sub(1) else {
        return String::new();
    };
    let mut kept = String::new();
    let mut used = 0;

    for char in text.chars() {
        used += char.width().unwrap_or(0);

        if used > room {
            break;
        }
        kept.push(char);
    }

    format!("{}…", kept.trim_end())
}

fn color(mark: Mark) -> Color {
    match mark {
        Mark::AtWork => ACCENT,
        Mark::NeedsYou => WARNING,
        Mark::EndedWell => SUCCESS,
        Mark::Failed => ERROR,
        Mark::Open => MUTED,
    }
}
