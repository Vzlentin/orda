//! The frame of every view: the top line, the view, or in place of the board the start of the host or why it did not
//! start, in place of the board and the parley why the host does not serve the store, and the key line on the last
//! line, or in its place the field of a message, which grows up from it, with a note under it. Views do no I/O.

pub mod agent;
mod board;
mod boxes;
pub mod field;
mod flowchart;
mod home;
mod knowledge;
mod library;
pub mod log;
mod map;
mod marks;
mod new;
pub mod note;
pub mod parley;
mod preview;
mod structure;
mod thread;
mod wrap;

use std::ops::Range;

use ratatui::Frame;
use ratatui::layout::{Position, Rect, Size};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::model::agent::Note;
use crate::model::confirm::Question;
use crate::model::knowledge::StoreView;
use crate::model::parley::ViewSize;
use crate::model::reply::Draft;
use crate::model::scroll::Scroll;
use crate::model::{Mark, Model, View};
use crate::watch::Link;

/// From this width, the frame has a margin of one column on each side, as the screens of 100 and 160 columns.
pub const WIDE: u16 = 100;

/// Below this width, the views have their short forms: the short places of home, and the map as a list.
const SHORT: u16 = 60;

/// What the key line of the knowledge screen adds after the keys when no host runs.
const NO_HOST: &str = "no host";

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

    let short = short(area.width);
    let (top, parts, keys) = match model.view() {
        View::Home => (
            orda(model, wide),
            home::counts(model),
            home::keys(model, short),
        ),
        View::Board(_) => (
            orda(model, wide),
            board::counts(model),
            board::keys(model, short),
        ),
        View::Library(_) => (
            orda(model, wide),
            library::counts(model),
            library::KEYS.to_owned(),
        ),
        View::Map(map) => {
            let (path, outcome) = map::top(map, usize::from(width), short);
            (
                path,
                outcome,
                map::keys(
                    map,
                    short,
                    model.stoppable().is_some(),
                    model.resume().is_some(),
                ),
            )
        }
        View::Log(view) => (
            path("log", &view.path(), usize::from(width)),
            Vec::new(),
            log::keys(view).to_owned(),
        ),
        View::Agent(view) => (
            agent::path(view, usize::from(width)),
            agent::status(view, short),
            agent::keys(short, model.stoppable().is_some()).to_owned(),
        ),
        View::Parley(view) => {
            let agent = view.agent.as_deref().and_then(|id| model.home_agent(id));
            let (path, place) = parley::top(view, agent, usize::from(width), short);
            (path, place, parley::keys(view, parley_size(area.as_size())))
        }
        View::New(view) => (new::top(), Vec::new(), new::keys(model, view, short)),
        View::Preview(preview) => {
            let (path, repo) = preview::top(preview, usize::from(width), short);
            (path, repo, preview::keys(preview, short).to_owned())
        }
        View::Store(stack) => match stack.top() {
            StoreView::Knowledge(knowledge) => (
                orda(model, wide),
                knowledge::right(knowledge, short),
                knowledge::keys(model, knowledge, short),
            ),
            StoreView::Note(view) => (
                note::top(view, usize::from(width)),
                note::right(view),
                note::keys(model, view, short),
            ),
            StoreView::Thread(view) => (
                thread::thread_top(view, usize::from(width)),
                Vec::new(),
                thread::thread_keys(view, short).to_owned(),
            ),
            StoreView::Source(view) => (
                thread::source_top(view, usize::from(width)),
                Vec::new(),
                thread::KEYS.to_owned(),
            ),
            StoreView::Breaks(_) => (
                structure::top(usize::from(width)),
                Vec::new(),
                structure::KEYS.to_owned(),
            ),
        },
    };
    let keys = model.confirming().map_or(keys, |confirming| {
        ask(confirming.question(), usize::from(width))
    });
    let right = right_part(top.width(), parts, usize::from(width));

    frame.render_widget(top, Rect::new(x, area.y, width, 1));
    frame.render_widget(right.right_aligned(), Rect::new(x, area.y, width, 1));

    // The rows of the key line, and of the field above it, which the body gives up.
    let mut above = 0;
    if area.height > 1 {
        let notice = match model.view() {
            View::Store(stack)
                if stack.top().knowledge().is_some()
                    && matches!(model.store(), Link::Absent | Link::Unstarted(_)) =>
            {
                Some(NO_HOST)
            }
            _ => None,
        };
        let line = |(text, color): (&str, Color)| {
            Line::styled(tail(text, usize::from(width)), Style::new().fg(color))
        };
        let note = model.note().map(|note| match note {
            Note::Hint(hint) => (hint.as_str(), MUTED),
            Note::Failed(error) => (error.as_str(), ERROR),
        });
        let alert = note.or(model.alert().map(|alert| (alert, ERROR)));
        let rows = match (model.draft(), alert, notice) {
            (Some(draft), ..) => {
                let mut rows = draft_rows(draft, area);
                if draft.to.keeps_breaks() {
                    rows.extend(note.map(line));
                }
                rows
            }
            (None, Some((text, color)), _) => wrapped(text, usize::from(width), field_room(area))
                .into_iter()
                .map(|row| Line::styled(row, Style::new().fg(color)))
                .collect(),
            (None, None, Some(notice)) => vec![Line::styled(
                format!("{keys} · {notice}"),
                Style::new().fg(MUTED),
            )],
            (None, None, None) => vec![Line::styled(keys, Style::new().fg(MUTED))],
        };
        above = u16::try_from(rows.len().saturating_sub(1)).unwrap_or(0);
        let first = area.bottom() - 1 - above;

        for (line, y) in rows.into_iter().zip(first..area.bottom()) {
            frame.render_widget(line, Rect::new(x, y, width, 1));
        }
    }

    if let Some(body) = body(area) {
        let body = Rect {
            height: body.height.saturating_sub(above),
            ..body
        };
        match model.view() {
            View::Home => home::draw(frame, body, model, wide),
            View::Board(_) | View::Parley(_) if let Some(unserved) = model.unserved() => {
                draw_empty(frame, body, unserved.to_string());
            }
            View::Board(_) if let Some(line) = model.host_start() => {
                draw_empty(frame, body, line.title())
            }
            View::Board(_) => board::draw(frame, body, model, wide),
            View::Library(library) => library::draw(frame, body, model, library, wide),
            View::Map(map) => map::draw(frame, body, map, short),
            View::Log(view) => log::draw(frame, body, view),
            View::Agent(view) => agent::draw(frame, body, view),
            View::Parley(view) => parley::draw(frame, body, view),
            View::New(view) => new::draw(frame, body, model, view, wide),
            View::Preview(preview) => preview::draw(frame, body, preview, short),
            View::Store(stack) => match stack.top() {
                StoreView::Knowledge(knowledge) => {
                    knowledge::draw(frame, body, model, knowledge, wide);
                }
                StoreView::Note(view) => note::draw(frame, body, model, view, wide),
                StoreView::Thread(view) => thread::draw_thread(frame, body, model, view),
                StoreView::Source(view) => thread::draw_source(frame, body, model, view),
                StoreView::Breaks(list) => structure::draw(frame, body, model, list),
            },
        }
    }
}

/// The line of home when it has nothing for the user.
const NOTHING: &str = "Nothing needs you here.";

/// `<count> runs`, or `1 run`.
fn runs(count: usize) -> String {
    if count == 1 {
        "1 run".to_owned()
    } else {
        format!("{count} runs")
    }
}

/// Draws `text` muted on the first row of `area`.
fn draw_empty(frame: &mut Frame, area: Rect, text: String) {
    frame.render_widget(
        Line::styled(text, Style::new().fg(MUTED)),
        Rect::new(area.x, area.y, area.width, area.height.min(1)),
    );
}

/// Draws `rows` in `area` from the row that keeps the row `shown` in view. The row `cursor`, when there is one, has the
/// selected background and keeps its colors.
fn draw_rows(
    frame: &mut Frame,
    area: Rect,
    rows: Vec<Line<'static>>,
    shown: usize,
    cursor: Option<usize>,
) {
    draw_selected(
        frame,
        area,
        rows,
        shown,
        cursor.map(|cursor| cursor..cursor + 1),
    );
}

/// Draws `rows` in `area` from the row that keeps the row `shown` in view. The rows of `selected`, when there are some,
/// have the selected background and keep their colors.
fn draw_selected(
    frame: &mut Frame,
    area: Rect,
    rows: Vec<Line<'static>>,
    shown: usize,
    selected: Option<Range<usize>>,
) {
    let first = (shown + 1).saturating_sub(usize::from(area.height));

    for ((index, line), y) in rows
        .into_iter()
        .enumerate()
        .skip(first)
        .zip(area.top()..area.bottom())
    {
        let row = Rect::new(area.x, y, area.width, 1);
        frame.render_widget(line, row);

        if selected
            .as_ref()
            .is_some_and(|range| range.contains(&index))
        {
            frame
                .buffer_mut()
                .set_style(row, Style::new().bg(BACKGROUND));
        }
    }
}

/// Draws `rows` in `area` from the first row that shows at the scroll `scroll`.
fn draw_scrolled(frame: &mut Frame, area: Rect, rows: Vec<Line<'static>>, scroll: Scroll) {
    let (first, _) = first_row(scroll, rows.len(), usize::from(area.height));

    for (line, y) in rows.into_iter().skip(first).zip(area.top()..area.bottom()) {
        frame.render_widget(line, Rect::new(area.x, y, area.width, 1));
    }
}

/// The rows of a view that scrolls in the body of a terminal of `terminal`, of the `count` rows that it gives for the
/// width of that body, at the scroll `scroll`: the first row that shows, and the rows that do not fit. A terminal with
/// no body gives none.
fn shown(terminal: Size, scroll: Scroll, count: impl FnOnce(usize) -> usize) -> (usize, usize) {
    body(Rect::from((Position::ORIGIN, terminal))).map_or((0, 0), |body| {
        first_row(
            scroll,
            count(usize::from(body.width)),
            usize::from(body.height),
        )
    })
}

/// The first row that shows of `rows` rows in `height` rows at the scroll `scroll`, and the rows that do not fit. The
/// first row stops when the last row shows, and the last rows follow the end.
fn first_row(scroll: Scroll, rows: usize, height: usize) -> (usize, usize) {
    let over = rows.saturating_sub(height);
    let first = match scroll {
        Scroll::Row(row) => row.min(over),
        Scroll::Last => over,
    };

    (first, over)
}

/// Whether a terminal of `width` columns shows the short forms of the views.
pub fn short(width: u16) -> bool {
    inner(Rect::new(0, 0, width, 1)).width < SHORT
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

/// The rows of `draft` in the frame of `area`, in the width of the frame. A draft that keeps line breaks gives the
/// rows of `field::lines`: at most half of the rows of the body and the key line, and at least one. Another draft
/// gives its draft line.
fn draft_rows(draft: &Draft, area: Rect) -> Vec<Line<'static>> {
    let width = usize::from(inner(area).width);

    if draft.to.keeps_breaks() {
        field::lines(&draft.prompt, &draft.text, width, field_room(area))
    } else {
        vec![draft_line(draft, width)]
    }
}

/// The rows of a field of several lines, and of a wrapped note, in the frame of `area`: half of the rows of the body,
/// and at least one.
fn field_room(area: Rect) -> usize {
    body(area).map_or(1, |body| usize::from(body.height).div_ceil(2))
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

/// The rows of `text` in at most `width` columns and at most `room` rows, at least one: it breaks at spaces, and a text
/// that needs more rows ends its last row in `…`, so that its start shows.
fn wrapped(text: &str, width: usize, room: usize) -> Vec<String> {
    let breaks = wrap::breaks(text, width, width);
    let room = room.max(1);

    breaks
        .iter()
        .take(room)
        .enumerate()
        .map(|(row, range)| {
            if row + 1 == room && breaks.len() > room {
                cut(&text[range.start..], width, true)
            } else {
                text[range.clone()].to_owned()
            }
        })
        .collect()
}

/// The question of a confirm in at most `width` columns: whole when it fits, else its free text cut with `…` between
/// the whole fixed words, else, when the fixed words alone do not fit, its end after `…`.
fn ask(question: Question, width: usize) -> String {
    let whole = question.to_string();
    if whole.width() <= width {
        return whole;
    }

    match width.checked_sub(question.before.width() + question.after.width()) {
        Some(room) if room >= 1 => Question {
            text: &cut(question.text, room, true),
            ..question
        }
        .to_string(),
        _ => tail(&whole, width),
    }
}

/// `text` in at most `width` columns, as `tail_spans` cuts it.
fn tail(text: &str, width: usize) -> String {
    tail_spans(vec![Span::raw(text.to_owned())], width)
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

/// `spans` in at most `width` columns: all the spans when they fit, else their end that fits after `…`, which has the
/// style of the span that it cuts.
fn tail_spans(spans: Vec<Span<'static>>, width: usize) -> Vec<Span<'static>> {
    if spans.iter().map(Span::width).sum::<usize>() <= width {
        return spans;
    }

    // The ellipsis takes one column.
    let mut used = 1;
    let mut kept = Vec::new();

    for span in spans.into_iter().rev() {
        if used + span.width() <= width {
            used += span.width();
            kept.push(span);
            continue;
        }

        let mut start = span.content.len();
        for (at, char) in span.content.char_indices().rev() {
            used += char.width().unwrap_or(0);

            if used > width {
                break;
            }
            start = at;
        }

        kept.push(Span::styled(span.content[start..].to_owned(), span.style));
        if width > 0 {
            kept.push(Span::styled("…", span.style));
        }
        break;
    }

    kept.reverse();
    kept
}

/// The left part of the top line of home, the library and the knowledge screen: `Orda`, the project, and its branch.
fn orda(model: &Model, wide: bool) -> Line<'static> {
    let mut top = vec![
        Span::styled("Orda", Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)),
        Span::raw(if wide { "  " } else { " " }),
        Span::styled(format!(" {} ", model.selected_host().name), SELECTED),
    ];

    if let Some(branch) = model.branch() {
        top.extend([Span::raw(" "), Span::raw(branch.to_owned())]);
    }

    Line::from(top)
}

/// The place of a level or of an agent of a run in `width` columns: `first` in bold, then each word of `rest` after
/// ` › `, with `›` in the muted color.
fn path(first: &str, rest: &[String], width: usize) -> Line<'static> {
    Line::from(cut_spans(path_spans(first, rest), width, true))
}

/// The spans of the place `first`, then each word of `rest` after ` › `, as `path` shows them.
fn path_spans(first: &str, rest: &[String]) -> Vec<Span<'static>> {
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

    spans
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

/// The muted line of a view whose read runs.
fn reading() -> Line<'static> {
    Line::styled("reading…", Style::new().fg(MUTED))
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
