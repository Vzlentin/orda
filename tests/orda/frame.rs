use orda::app::App;
use ratatui::style::{Color, Modifier};

use crate::support::{Sandbox, draw, headings, rows, screen, terminal, wait_until};

/// The app on the project `orda`, a Git repository on `main`, started in its directory, after its first read.
fn start(sandbox: &Sandbox) -> App {
    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    sandbox.write_projects(&serde_json::json!({ "orda": repo }).to_string());

    let mut app = App::start(sandbox.env(&repo), None).unwrap();
    wait_until(&mut app, "first read", |model| !model.reading());
    app
}

/// The frame of a terminal of the size of the screen `keys`: the top line of row 0 of the home screen `top` up to the
/// branch, a blank row, `Nothing needs you here.` muted, empty rows, and the keys of home with `no host` and the margin of the key line of `keys`, cut to the width.
/// Below 60 columns, the keys of home have their short form.
fn expected(top: &str, keys: &str) -> Vec<String> {
    let home = &screen(top)[0];
    let top = &home[..home.find("main").unwrap() + "main".len()];
    let reference = screen(keys);
    let width = reference[0].chars().count();
    let last = reference.last().unwrap();
    let margin = " ".repeat(last.len() - last.trim_start().len());

    let mut frame = vec![format!("{top:width$}")];
    frame.push(" ".repeat(width));
    frame.push(format!(
        "{:width$}",
        format!("{margin}Nothing needs you here.")
    ));
    frame.resize(reference.len() - 1, " ".repeat(width));
    // With no line under the cursor, only the keys that need no line show.
    let keys = if width < 60 {
        "n new · tab library"
    } else {
        "n new · P page · tab library · q quit"
    };
    frame.push(format!(
        "{:width$.width$}",
        format!("{margin}{keys} · no host")
    ));
    frame
}

#[test]
fn every_screen_has_the_width_of_its_heading() {
    let headings = headings();
    assert_eq!(headings.len(), 74);

    for heading in headings {
        screen(&heading);
    }
}

#[test]
fn draws_the_top_line_and_the_key_line_at_40_100_and_160_columns() {
    let sandbox = Sandbox::new();
    let app = start(&sandbox);

    let cases = [
        ("Home (40 columns)", "Home (40 columns)"),
        ("Home (100 columns)", "Home (100 columns)"),
        ("Home (100 columns)", "Campaign map (160 columns)"),
    ];

    for (top, keys) in cases {
        let frame = expected(top, keys);
        let mut terminal = terminal(frame[0].len() as u16, frame.len() as u16);
        draw(&mut terminal, &app);

        assert_eq!(rows(&terminal), frame, "{keys}");
    }
}

#[test]
fn home_with_no_line_says_that_nothing_needs_you() {
    let sandbox = Sandbox::new();
    let app = start(&sandbox);

    for width in [40, 100, 160] {
        let heading = format!("Empty home ({width} columns)");
        let mut terminal = terminal(width, 6);
        draw(&mut terminal, &app);

        assert_eq!(rows(&terminal), screen(&heading), "{heading}");
        assert_eq!(
            terminal.backend().buffer()[(u16::from(width >= 100), 2)].fg,
            Color::Rgb(0xb2, 0xa4, 0x92)
        );
    }
}

#[test]
fn draws_the_styles_of_the_design() {
    let sandbox = Sandbox::new();
    let app = start(&sandbox);
    let mut terminal = terminal(100, 8);
    draw(&mut terminal, &app);
    let buffer = terminal.backend().buffer();

    for x in 1..5 {
        assert_eq!(buffer[(x, 0)].fg, Color::Rgb(0xc0, 0xa1, 0x72));
        assert!(buffer[(x, 0)].modifier.contains(Modifier::BOLD));
    }

    for x in 7..13 {
        assert_eq!(buffer[(x, 0)].bg, Color::Rgb(0x54, 0x37, 0x1d));
        assert_eq!(buffer[(x, 0)].fg, Color::Rgb(0xff, 0xff, 0xff));
    }

    assert_eq!(buffer[(14, 0)].bg, Color::Reset);
    assert_eq!(buffer[(1, 7)].fg, Color::Rgb(0xb2, 0xa4, 0x92));
}

#[test]
fn draws_again_at_the_new_size() {
    let sandbox = Sandbox::new();
    let app = start(&sandbox);
    let mut terminal = terminal(100, 8);
    draw(&mut terminal, &app);

    terminal.backend_mut().resize(40, 11);
    draw(&mut terminal, &app);

    assert_eq!(
        rows(&terminal),
        expected("Home (40 columns)", "Home (40 columns)")
    );
}

#[test]
fn draws_at_any_size() {
    let sandbox = Sandbox::new();
    let app = start(&sandbox);

    for (width, height) in [
        (0, 0),
        (0, 3),
        (1, 1),
        (5, 1),
        (12, 2),
        (99, 3),
        (100, 1),
        (100, 2),
    ] {
        let mut terminal = terminal(width, height);
        draw(&mut terminal, &app);
    }
}
