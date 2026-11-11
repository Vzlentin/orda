//! The frame of every view: the top line, the view, and the key line on the last line. Views do no I/O.

mod home;
mod library;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::model::{Classifier, Host, Mark, Model, View};

/// From this width, the frame has a margin of one column on each side, as the screens of 100 and 160 columns.
pub const WIDE: u16 = 100;

/// What the key line of home adds after the keys when no host runs.
const NO_HOST: &str = "no host";

/// What the key line of home adds after the keys when the last request to the classifier of the todos failed.
const NO_CLASSIFIER: &str = "no classifier";

const ACCENT: Color = Color::Rgb(0xc0, 0xa1, 0x72);
const MUTED: Color = Color::Rgb(0xb2, 0xa4, 0x92);
const WARNING: Color = Color::Rgb(0xb3, 0xa9, 0x50);
const SUCCESS: Color = Color::Rgb(0xa2, 0xaf, 0x5f);
const ERROR: Color = Color::Rgb(0xe9, 0x87, 0x7f);
const TEXT: Color = Color::Rgb(0xff, 0xff, 0xff);
const SELECTED: Style = Style::new().fg(TEXT).bg(Color::Rgb(0x54, 0x37, 0x1d));

/// Draws the frame of `model` on the whole terminal, with its view.
pub fn draw(frame: &mut Frame, model: &Model) {
    let area = frame.area();

    if area.height == 0 {
        return;
    }

    let wide = area.width >= WIDE;
    let margin = u16::from(wide);
    let width = area.width.saturating_sub(2 * margin);
    let x = area.x + margin;

    let mut top = vec![
        Span::styled("Orda", Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)),
        Span::raw(if wide { "  " } else { " " }),
        Span::styled(format!(" {} ", model.project().name), SELECTED),
    ];

    if let Some(branch) = model.branch() {
        top.extend([Span::raw(" "), Span::raw(branch)]);
    }

    let (parts, keys) = match model.view() {
        View::Home => (home::counts(model), home::KEYS),
        View::Library(_) => (library::counts(model), library::KEYS),
    };
    let top = Line::from(top);
    let right = right_part(top.width(), parts, usize::from(width));

    frame.render_widget(top, Rect::new(x, area.y, width, 1));
    frame.render_widget(right.right_aligned(), Rect::new(x, area.y, width, 1));

    if area.height > 1 {
        let notice = match model.host() {
            _ if *model.view() != View::Home => None,
            Host::Absent => Some(NO_HOST),
            Host::Watched(watch) if watch.classifier == Classifier::Missing => Some(NO_CLASSIFIER),
            Host::Watched(_) | Host::Error(_) => None,
        };
        let keys = match (model.alert(), notice) {
            (Some(alert), _) => Line::styled(alert, Style::new().fg(ERROR)),
            (None, Some(notice)) => {
                Line::styled(format!("{keys} · {notice}"), Style::new().fg(MUTED))
            }
            (None, None) => Line::styled(keys, Style::new().fg(MUTED)),
        };

        frame.render_widget(keys, Rect::new(x, area.bottom() - 1, width, 1));
    }

    if area.height > 3 {
        let body = Rect::new(x, area.y + 2, width, area.height - 3);

        match model.view() {
            View::Home => home::draw(frame, body, model, wide),
            View::Library(library) => library::draw(frame, body, model, library, wide),
        }
    }
}

/// The parts of the right of the top line, joined with ` · `. It drops parts from the end while they do not fit in
/// `width` with two spaces after the left part of `left` columns.
fn right_part(left: usize, mut parts: Vec<Span<'static>>, width: usize) -> Line<'static> {
    let joined = |parts: &[Span]| -> usize {
        parts.iter().map(Span::width).sum::<usize>() + 3 * parts.len().saturating_sub(1)
    };

    while !parts.is_empty() && left + 2 + joined(&parts) > width {
        parts.pop();
    }

    let mut spans = Vec::with_capacity(2 * parts.len());

    for (index, part) in parts.into_iter().enumerate() {
        if index > 0 {
            spans.push(Span::styled(" · ", Style::new().fg(MUTED)));
        }
        spans.push(part);
    }

    Line::from(spans)
}

/// `text` in at most `width` columns. A text that is wider keeps the start that fits before `…`, then `…`. When `trim`,
/// that start also loses its trailing spaces.
fn cut(text: &str, width: usize, trim: bool) -> String {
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

    let kept = if trim { kept.trim_end() } else { &kept };

    format!("{kept}…")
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
