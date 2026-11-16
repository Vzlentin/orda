//! The map of a chain that ended before it had a step box: the muted boxes of the workflows that it did not start.

use ratatui::style::Color;

use crate::map::blocked;
use crate::support::{Sandbox, draw, screen_of, terminal};

const MUTED: Color = Color::Rgb(0xb2, 0xa4, 0x92);

#[test]
fn a_chain_that_ended_with_no_step_box_draws_its_muted_boxes_from_the_top() {
    let sandbox = Sandbox::new();
    // The show of `20261116T150000-7c0d1e2f` with only its plan line: one `run` call, and no step.
    let app = blocked(&sandbox, "20261116T151000-3a4b5c6d");

    let rows = screen_of(&app, 40, 14);
    assert_eq!(rows[2].trim_end(), "○ judge", "{rows:#?}");
    assert_eq!(rows[4].trim_end(), "blocked {", "{rows:#?}");

    for (width, inner) in [(100, "○ judge "), (160, "○ judge       ")] {
        let rows = screen_of(&app, width, 14);
        let line = "─".repeat(inner.chars().count() + 1);
        assert_eq!(rows[2].trim_end(), format!("   ╭{line}╮"), "{rows:#?}");
        assert_eq!(rows[3].trim_end(), format!("   │ {inner}│"), "{rows:#?}");
        assert_eq!(rows[4].trim_end(), format!("   ╰{line}╯"), "{rows:#?}");
        assert_eq!(rows[6].trim_end(), "   blocked {", "{rows:#?}");
    }

    let mut terminal = terminal(100, 14);
    draw(&mut terminal, &app);
    let buffer = terminal.backend().buffer();
    // The top left corner of the box of `○ judge`, and its `○`: muted, with no thick border.
    assert_eq!(buffer[(3, 2)].fg, MUTED);
    assert_eq!(buffer[(5, 3)].fg, MUTED);
}
