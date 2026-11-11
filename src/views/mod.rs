//! The frame of every view: the top line, the view, and the key line on the last line. Views do no I/O.

mod agent;
mod boxes;
mod home;
mod library;
mod map;
mod new;
mod parley;
mod preview;

use ratatui::Frame;
use ratatui::layout::{Position, Rect, Size};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::model::agent::Note;
use crate::model::parley::ViewSize;
use crate::model::reply::Draft;
use crate::model::{Classifier, Host, Mark, Model, View};

/// From this width, the frame has a margin of one column on each side, as the screens of 100 and 160 columns.
pub const WIDE: u16 = 100;

/// Below this width, the views have their short forms: the short places of home, and the map as a list.
const SHORT: u16 = 60;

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
/// The background of the cursor.
const BACKGROUND: Color = Color::Rgb(0x54, 0x37, 0x1d);
const SELECTED: Style = Style::new().fg(TEXT).bg(BACKGROUND);

/// Draws the frame of `model` on the whole terminal, with its view.
pub fn draw(frame: &mut Frame, model: &Model) {
    let area = frame.area();

    if area.height == 0 {
        return;
    }

    let wide = area.width >= WIDE;
    let Rect { x, width, .. } = inner(area);

    let short = width < SHORT;
    let (top, parts, keys) = match model.view() {
        View::Home => (
            orda(model, wide),
            home::counts(model),
            home::keys(short).to_owned(),
        ),
        View::Library(_) => (
            orda(model, wide),
            library::counts(model),
            library::KEYS.to_owned(),
        ),
        View::Map(map) => (
            map::path(map, usize::from(width)),
            map::outcome(map, short),
            map::keys(short).to_owned(),
        ),
        View::Agent(view) => (
            agent::path(view, usize::from(width)),
            agent::status(view, short),
            agent::KEYS.to_owned(),
        ),
        View::Parley(view) => {
            let (path, place) = parley::top(view, usize::from(width), short);
            (path, place, parley::keys(view))
        }
        View::New(_) => (new::top(), Vec::new(), new::KEYS.to_owned()),
        View::Preview(preview) => {
            let (path, repo) = preview::top(preview, usize::from(width), short);
            (path, repo, preview::keys(preview, short).to_owned())
        }
    };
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
        let note = model.note().map(|note| match note {
            Note::Hint(hint) => (hint.as_str(), MUTED),
            Note::Failed(error) => (error.as_str(), ERROR),
        });
        let alert = note.or(model.alert().map(|alert| (alert, ERROR)));
        let keys = match (model.draft(), alert, notice) {
            (Some(draft), ..) => draft_line(draft, usize::from(width)),
            (None, Some((text, color)), _) => Line::styled(text, Style::new().fg(color)),
            (None, None, Some(notice)) => {
                Line::styled(format!("{keys} · {notice}"), Style::new().fg(MUTED))
            }
            (None, None, None) => Line::styled(keys, Style::new().fg(MUTED)),
        };

        frame.render_widget(keys, Rect::new(x, area.bottom() - 1, width, 1));
    }

    if let Some(body) = body(area) {
        match model.view() {
            View::Home => home::draw(frame, body, model, wide),
            View::Library(library) => library::draw(frame, body, model, library, wide),
            View::Map(map) => map::draw(frame, body, map, short),
            View::Agent(view) => agent::draw(frame, body, view),
            View::Parley(view) => parley::draw(frame, body, view),
            View::New(view) => new::draw(frame, body, model, view, wide),
            View::Preview(preview) => preview::draw(frame, body, preview, short),
        }
    }
}

/// The frame in `area` inside its margins: one column on each side from `WIDE` columns, else none.
fn inner(area: Rect) -> Rect {
    let margin = u16::from(area.width >= WIDE);

    Rect::new(
        area.x + margin,
        area.y,
        area.width.saturating_sub(2 * margin),
        area.height,
    )
}

/// The body of the frame in `area`: the rows between the top line and its blank row, and the key line, inside the
/// margins. A frame of 3 rows or fewer has none.
fn body(area: Rect) -> Option<Rect> {
    let inner = inner(area);

    (inner.height > 3).then(|| Rect::new(inner.x, inner.y + 2, inner.width, inner.height - 3))
}

/// The room where the parley view draws the answer of its agent in a terminal of `terminal`. A terminal with no body
/// gives no room.
pub fn parley_size(terminal: Size) -> ViewSize {
    body(Rect::from((Position::ORIGIN, terminal))).map_or_else(ViewSize::default, parley::room)
}

/// The draft line in `width` columns: its prompt in the muted color, two spaces, and its text. A text that does not fit
/// shows its end after `…`.
fn draft_line(draft: &Draft, width: usize) -> Line<'static> {
    let prompt = cut(&draft.prompt, width, true);
    let text = tail(&draft.text, width.saturating_sub(prompt.width() + 2));

    Line::from(vec![
        Span::styled(prompt, Style::new().fg(MUTED)),
        Span::raw("  "),
        Span::styled(text, Style::new().fg(TEXT)),
    ])
}

/// `text` in at most `width` columns: the whole text when it fits, else its end after `…`.
fn tail(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_owned();
    }

    let mut used = 1;
    let mut start = text.len();

    for (at, char) in text.char_indices().rev() {
        used += char.width().unwrap_or(0);

        if used > width {
            break;
        }
        start = at;
    }

    format!("…{}", &text[start..])
}

/// The left part of the top line of home and the library: `Orda`, the project, and its branch.
fn orda(model: &Model, wide: bool) -> Line<'static> {
    let mut top = vec![
        Span::styled("Orda", Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)),
        Span::raw(if wide { "  " } else { " " }),
        Span::styled(format!(" {} ", model.project().name), SELECTED),
    ];

    if let Some(branch) = model.branch() {
        top.extend([Span::raw(" "), Span::raw(branch.to_owned())]);
    }

    Line::from(top)
}

/// The place of a level or of an agent of a run in `width` columns: `first` in bold, then each word of `rest` after
/// ` › `, with `›` in the muted color.
fn path(first: &str, rest: &[String], width: usize) -> Line<'static> {
    let mut spans = vec![Span::styled(
        first.to_owned(),
        Style::new().fg(TEXT).add_modifier(Modifier::BOLD),
    )];

    for word in rest {
        spans.extend([
            Span::styled(" › ", Style::new().fg(MUTED)),
            Span::raw(word.clone()),
        ]);
    }

    Line::from(cut_spans(spans, width, true))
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

/// `text` in at most `width` columns, as `cut_spans` cuts it.
fn cut(text: &str, width: usize, trim: bool) -> String {
    cut_spans(vec![Span::raw(text.to_owned())], width, trim)
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

/// `spans` in at most `width` columns. Wider spans keep the start that fits before `…`, then `…` in the style of the
/// span that it cuts. When `trim`, the cut span also loses its trailing spaces.
fn cut_spans(spans: Vec<Span<'static>>, width: usize, trim: bool) -> Vec<Span<'static>> {
    if spans.iter().map(Span::width).sum::<usize>() <= width {
        return spans;
    }

    // The ellipsis takes one column.
    let Some(room) = width.checked_sub(1) else {
        return Vec::new();
    };
    let mut kept = Vec::new();
    let mut used = 0;

    for span in spans {
        if used + span.width() <= room {
            used += span.width();
            kept.push(span);
            continue;
        }

        let mut text = String::new();

        for char in span.content.chars() {
            used += char.width().unwrap_or(0);

            if used > room {
                break;
            }
            text.push(char);
        }

        let text = if trim { text.trim_end() } else { &text };

        kept.push(Span::styled(text.to_owned(), span.style));
        kept.push(Span::styled("…", span.style));
        break;
    }

    kept
}

fn color(mark: Mark) -> Color {
    match mark {
        Mark::AtWork => ACCENT,
        Mark::NeedsYou => WARNING,
        Mark::EndedWell => SUCCESS,
        Mark::Failed => ERROR,
        Mark::Open | Mark::Stopped => MUTED,
    }
}
