//! The frame of every view: the top line, the view, and the key line on the last line. Views do no I/O.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use crate::model::Model;

/// From this width, the frame has a margin of one column on each side, as the screens of 100 and 160 columns.
pub const WIDE: u16 = 100;

const ACCENT: Color = Color::Rgb(0xc0, 0xa1, 0x72);
const MUTED: Color = Color::Rgb(0xb2, 0xa4, 0x92);
const SELECTED: Style = Style::new()
    .fg(Color::Rgb(0xff, 0xff, 0xff))
    .bg(Color::Rgb(0x54, 0x37, 0x1d));

/// Draws the frame of `model` on the whole terminal.
pub fn draw(frame: &mut Frame, model: &Model) {
    let area = frame.area();

    if area.height == 0 {
        return;
    }

    let wide = area.width >= WIDE;
    let margin = u16::from(wide);
    let width = area.width.saturating_sub(2 * margin);

    let mut top = vec![
        Span::styled("Orda", Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)),
        Span::raw(if wide { "  " } else { " " }),
        Span::styled(format!(" {} ", model.project().name), SELECTED),
    ];

    if let Some(branch) = model.branch() {
        top.extend([Span::raw(" "), Span::raw(branch)]);
    }

    frame.render_widget(
        Line::from(top),
        Rect::new(area.x + margin, area.y, width, 1),
    );

    if area.height > 1 {
        frame.render_widget(
            Line::styled("q quit", Style::new().fg(MUTED)),
            Rect::new(area.x + margin, area.bottom() - 1, width, 1),
        );
    }
}
