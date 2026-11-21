use std::path::Path;

use orda::app::{App, Flow};
use orda::day::Zone;
use orda::model::View;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Color, Modifier};

use crate::support::{
    READ, Sandbox, copy, draw, fixture, press, replace, rows, screen, screen_of, terminal,
};

const SELECTED: Color = Color::Rgb(0x54, 0x37, 0x1d);

/// The full titles of the lines of the library screen, from the design.
const TITLES: [&str; 9] = [
    "Show nothing in the subagents widget when no host runs",
    "Make the workflows tests pass on Node 26, on old Git and under load",
    "Remove the worker cap and fix the slow optimize test under load",
    "Make the harness tests pass under load and check import order again",
    "Make the workflows tests pass on Node 26, on old Git and under load",
    "Move the harness toolchain to Vite+",
    "Fix the SIGTERM race of harness inspect that turns CI red",
    "Move the workflows toolchain to Vite+",
    "Orda: move to Vite+ and build the page on Vite",
];

/// The app on home, on the project `orda` of `Sandbox::home_project`, with the runs of the fixtures `fixtures` and its
/// first read taken.
fn start(sandbox: &Sandbox, fixtures: &Path) -> App {
    let repo = sandbox.home_project();
    let mut app = App::start(sandbox.fake(&repo, fixtures), None).unwrap();

    assert!(app.receive(READ));
    assert_eq!(app.model().error(), None);
    app
}

/// The app of `start` with the runs of the library screen, in the library.
fn library(sandbox: &Sandbox) -> App {
    let mut app = start(sandbox, &fixture("library"));
    press(&mut app, KeyCode::Tab);
    app
}

/// Types `text`, with Shift for a capital letter.
fn type_text(app: &mut App, text: &str) {
    for char in text.chars() {
        let modifiers = if char.is_uppercase() {
            KeyModifiers::SHIFT
        } else {
            KeyModifiers::NONE
        };

        assert_eq!(
            app.update(&Event::Key(KeyEvent::new(KeyCode::Char(char), modifiers))),
            Flow::Continue
        );
    }
}

/// The library screen of 100 columns, with the top line of the frame (the project, not the branch, is selected) and
/// only the keys that exist.
fn expected_100() -> Vec<String> {
    let mut rows = screen("Library (100 columns)");
    rows[0] = rows[0].replacen("orda   main", "orda  main ", 1);
    rows[14] = format!("{:100}", " enter open · / filter · tab esc runs");
    rows
}

/// The rows of the terminal whose first column of the view has the selected background.
fn selected(app: &App, width: u16, height: u16) -> Vec<u16> {
    let mut terminal = terminal(width, height);
    draw(&mut terminal, app);
    let buffer = terminal.backend().buffer();

    (0..height)
        .filter(|&y| buffer[(1, y)].bg == SELECTED)
        .collect()
}

#[test]
fn draws_the_library_at_100_columns() {
    let sandbox = Sandbox::new();
    let app = library(&sandbox);

    assert_eq!(screen_of(&app, 100, 15), expected_100());
}

#[test]
fn draws_the_library_at_160_columns_with_the_full_titles() {
    let sandbox = Sandbox::new();
    let app = library(&sandbox);

    let expected: Vec<String> = expected_100()
        .iter()
        .enumerate()
        .map(|(index, row)| match index {
            0 => {
                let (left, right) = row.split_at(row.trim_end().rfind("  ").unwrap() + 2);
                format!("{left}{}{right}", " ".repeat(60))
            }
            3..=11 => format!("{:160}", format!("{}{}", &row[..47], TITLES[index - 3])),
            _ => format!("{row:160}"),
        })
        .collect();

    assert_eq!(screen_of(&app, 160, 15), expected);
}

#[test]
fn draws_the_library_at_40_columns_with_cut_titles_and_fields_so_that_each_line_fits() {
    let sandbox = Sandbox::new();
    let app = library(&sandbox);

    let expected: Vec<String> = [
        "Orda  orda  main       library · 16 runs",
        "",
        "when        workf… result in     title",
        "11-10 13:24 ship   shipp… harne… Show n…",
        "11-09 16:52 judge  judged        Make t…",
        "11-09 16:12 therm… appro…        Remove…",
        "11-09 12:36 ship   shipp… harne… Make t…",
        "11-09 12:33 ship   shipp… workf… Make t…",
        "11-09 11:20 ship   shipp… harne… Move t…",
        "11-09 10:40 ship   shipp… harne… Fix th…",
        "11-09 10:40 ship   shipp… workf… Move t…",
        "11-09 07:46 campa… done   orda   Orda: …",
        "and 7 runs of a script from stdin",
        "",
        "enter open · / filter · tab esc runs",
    ]
    .iter()
    .map(|row| format!("{row:40}"))
    .collect();

    assert_eq!(screen_of(&app, 40, 15), expected);
}

#[test]
fn draws_the_library_at_40_columns_with_whole_fields_when_the_title_keeps_its_header() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox, &fixture("home"));
    press(&mut app, KeyCode::Tab);

    let expected: Vec<String> = [
        "Orda  orda  main        library · 4 runs",
        "",
        "when        workflow result  in   title",
        "11-10 10:00 judge    judged       Judge…",
        "11-10 10:00 ship     shipped orda Remov…",
        "11-10 10:00 ship     shipped orda Renam…",
        "11-10 10:00 ship     shipped orda Add t…",
        "",
        "",
        "enter open · / filter · tab esc runs",
    ]
    .iter()
    .map(|row| format!("{row:40}"))
    .collect();

    assert_eq!(screen_of(&app, 40, 10), expected);
}

#[test]
fn the_runs_of_a_script_from_stdin_have_one_line() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "home");
    replace(
        &fixtures.join("list.json"),
        r#""runId":"20261110T100007-a1b2c307","workflow":"judge""#,
        r#""runId":"20261110T100007-a1b2c307","workflow":"stdin""#,
    );
    let mut app = start(&sandbox, &fixtures);
    press(&mut app, KeyCode::Tab);

    let rows = screen_of(&app, 100, 10);

    assert!(rows[0].ends_with("  library · 4 runs "), "{}", rows[0]);
    assert_eq!(
        rows[2..8],
        [
            " when         workflow  result   in    title",
            " 11-10 10:00  ship      shipped  orda  Remove the old todo file",
            " 11-10 10:00  ship      shipped  orda  Rename the todo states",
            " 11-10 10:00  ship      shipped  orda  Add the todo verbs to a script",
            " and 1 run of a script from stdin",
            "",
        ]
        .map(|row| format!("{row:100}"))
    );
}

#[test]
fn the_filter_keeps_the_lines_with_each_word_in_any_case() {
    let sandbox = Sandbox::new();
    let mut app = library(&sandbox);
    let full = expected_100();

    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "vITE SHIP");

    let mut filtered = [0, 1, 2, 8, 10, 12].map(|row| full[row].clone()).to_vec();
    filtered.resize(13, " ".repeat(100));
    filtered.push(format!("{:100}", " / vITE SHIP"));
    filtered.push(full[14].clone());
    assert_eq!(screen_of(&app, 100, 15), filtered);

    // `q` and the digits type in the filter line, and do not quit or select a project.
    type_text(&mut app, "q2");
    assert_eq!(app.model().project().name, "orda");
    let rows = screen_of(&app, 100, 15);
    assert_eq!(rows[3], full[12]);
    assert_eq!(rows[13], format!("{:100}", " / vITE SHIPq2"));

    press(&mut app, KeyCode::Backspace);
    assert_eq!(
        screen_of(&app, 100, 15)[13],
        format!("{:100}", " / vITE SHIPq")
    );
    press(&mut app, KeyCode::Backspace);
    assert_eq!(screen_of(&app, 100, 15), filtered);

    // The first `esc` clears the filter and stays in the library, and the second goes back to home.
    press(&mut app, KeyCode::Esc);
    assert_eq!(screen_of(&app, 100, 15), full);
    assert!(matches!(app.model().view(), View::Library(library) if library.filter().is_none()));
    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), View::Home);
    assert_eq!(press(&mut app, KeyCode::Char('q')), Flow::Quit);
}

#[test]
fn esc_with_no_filter_line_goes_back_to_home() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox, &fixture("home"));
    let home = screen_of(&app, 100, 8);

    press(&mut app, KeyCode::Tab);
    assert!(matches!(app.model().view(), View::Library(_)));
    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), View::Home);
    assert_eq!(screen_of(&app, 100, 8), home);
}

#[test]
fn the_filter_looks_at_when_the_result_and_the_folder() {
    let sandbox = Sandbox::new();
    let mut app = library(&sandbox);
    let full = expected_100();

    press(&mut app, KeyCode::Char('/'));
    // The title of the line of 11-10 does not have `harness`, its folder.
    type_text(&mut app, "11-10 13:24 Harness Shipped");

    assert_eq!(
        screen_of(&app, 100, 15)[3..5],
        [full[3].as_str(), full[12].as_str()]
    );
}

#[test]
fn the_library_shows_when_a_run_started_in_the_time_zone_and_filters_on_it() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_project();
    let mut env = sandbox.fake(&repo, &fixture("library"));
    env.zone = Zone::Fixed(19_800);
    let mut app = App::start(env, None).unwrap();
    assert!(app.receive(READ));
    press(&mut app, KeyCode::Tab);

    let mut row = expected_100()
        .into_iter()
        .find(|row| row.starts_with(" 11-09 07:46"))
        .unwrap();
    row.replace_range(1..12, "11-09 13:16");
    assert!(screen_of(&app, 100, 15).contains(&row), "{row}");

    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "11-09 13:16");
    assert_eq!(screen_of(&app, 100, 15)[3], row);
}

#[test]
fn tab_opens_the_library_and_goes_back_to_home() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox, &fixture("home"));
    let home = screen_of(&app, 100, 8);
    assert!(
        home[0].ends_with("  2 needs you · 2 at work "),
        "{}",
        home[0]
    );
    assert_eq!(
        home[7],
        format!(
            "{:100}",
            " enter open · n new · b board · K knowledge · t answer · o in Pi · tab library · q quit"
        )
    );

    press(&mut app, KeyCode::Tab);
    let library = screen_of(&app, 100, 8);
    assert!(
        library[0].ends_with("  library · 4 runs "),
        "{}",
        library[0]
    );
    assert_eq!(&library[3][..13], " 11-10 10:00 ");
    assert_eq!(
        library[7],
        format!("{:100}", " enter open · / filter · tab esc runs")
    );

    // `tab` drops the filter: the next library has none.
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "judge");
    press(&mut app, KeyCode::Tab);
    assert_eq!(screen_of(&app, 100, 8), home);

    press(&mut app, KeyCode::Tab);
    assert_eq!(screen_of(&app, 100, 8), library);

    // One read of the runs serves both views.
    let lists = sandbox
        .log()
        .iter()
        .filter(|line| line.ends_with(" list --json"))
        .count();
    assert_eq!(lists, 1);
}

#[test]
fn the_cursor_moves_between_the_first_and_the_last_line() {
    let sandbox = Sandbox::new();
    let mut app = library(&sandbox);
    assert_eq!(selected(&app, 100, 15), [3]);

    press(&mut app, KeyCode::Up);
    assert_eq!(selected(&app, 100, 15), [3]);

    for _ in 0..8 {
        press(&mut app, KeyCode::Down);
    }
    assert_eq!(selected(&app, 100, 15), [11]);

    press(&mut app, KeyCode::Down);
    assert_eq!(selected(&app, 100, 15), [11]);
}

#[test]
fn the_lines_scroll_above_the_stdin_line_to_keep_the_cursor_in_view() {
    let sandbox = Sandbox::new();
    let mut app = library(&sandbox);
    let full = expected_100();

    assert_eq!(
        screen_of(&app, 100, 8)[2..7],
        [&full[2..6], &full[12..13]].concat()
    );

    for _ in 0..5 {
        press(&mut app, KeyCode::Down);
    }

    assert_eq!(
        screen_of(&app, 100, 8)[3..7],
        [&full[6..9], &full[12..13]].concat()
    );
    assert_eq!(selected(&app, 100, 8), [5]);

    for _ in 0..3 {
        press(&mut app, KeyCode::Down);
    }

    assert_eq!(
        screen_of(&app, 100, 8)[3..7],
        [&full[9..12], &full[12..13]].concat()
    );
    assert_eq!(selected(&app, 100, 8), [5]);
}

#[test]
fn draws_the_colors_of_the_design() {
    let sandbox = Sandbox::new();
    let mut app = library(&sandbox);

    for _ in 0..8 {
        press(&mut app, KeyCode::Down);
    }

    let mut terminal = terminal(100, 15);
    draw(&mut terminal, &app);
    let buffer = terminal.backend().buffer();
    let rows = rows(&terminal);

    let success = Color::Rgb(0xa2, 0xaf, 0x5f);
    let muted = Color::Rgb(0xb2, 0xa4, 0x92);
    let white = Color::Rgb(0xff, 0xff, 0xff);

    // The column of the first character of `text` in row `y`.
    let column = |y: usize, text: &str| -> u16 {
        let at = rows[y].find(text).unwrap();
        rows[y][..at].chars().count() as u16
    };

    let library = column(0, "library");
    assert_eq!(buffer[(library, 0)].fg, white);
    assert!(buffer[(library, 0)].modifier.contains(Modifier::BOLD));
    assert_eq!(buffer[(column(0, "·"), 0)].fg, muted);
    assert_eq!(buffer[(column(0, "16 runs"), 0)].fg, muted);

    for x in [1, 14, 26, 36, 47] {
        assert_eq!(buffer[(x, 2)].fg, muted, "header {x}");
    }

    for y in 3..5 {
        assert_eq!(buffer[(1, y)].fg, muted, "when {y}");
        assert_eq!(buffer[(14, y)].fg, Color::Reset, "workflow {y}");
        assert_eq!(buffer[(26, y)].fg, success, "result {y}");
        assert_eq!(buffer[(47, y)].fg, Color::Reset, "title {y}");
        assert_eq!(buffer[(1, y)].bg, Color::Reset, "row {y}");
    }
    assert_eq!(buffer[(36, 3)].fg, muted);

    for x in 1..99 {
        assert_eq!(buffer[(x, 11)].bg, SELECTED, "cursor {x}");
        assert_eq!(buffer[(x, 11)].fg, white, "cursor {x}");
    }
    for x in [0, 99] {
        assert_eq!(buffer[(x, 11)].bg, Color::Reset, "margin {x}");
    }

    assert_eq!(buffer[(1, 12)].fg, muted);
    assert_eq!(buffer[(1, 14)].fg, muted);
}

#[test]
fn draws_the_library_at_any_size() {
    let sandbox = Sandbox::new();
    let mut app = library(&sandbox);
    let sizes = [
        (0, 0),
        (0, 4),
        (1, 1),
        (1, 8),
        (5, 3),
        (5, 4),
        (12, 5),
        (30, 8),
        (59, 8),
        (99, 3),
        (100, 1),
        (100, 4),
        (100, 5),
    ];

    for (width, height) in sizes {
        screen_of(&app, width, height);
    }

    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "ship");

    for (width, height) in sizes {
        screen_of(&app, width, height);
    }
}

#[test]
fn the_result_of_a_run_that_ended_blocked_is_muted() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "library");
    replace(
        &fixtures.join("list.json"),
        r#"{"status":"judged","code":0}"#,
        r#"{"status":"blocked","code":1}"#,
    );
    let mut app = start(&sandbox, &fixtures);
    press(&mut app, KeyCode::Tab);
    let muted = Color::Rgb(0xb2, 0xa4, 0x92);

    for width in [40, 100, 160] {
        let mut terminal = terminal(width, 16);
        draw(&mut terminal, &app);
        let rows = rows(&terminal);
        let (y, row) = rows
            .iter()
            .enumerate()
            .find(|(_, row)| row.contains("block"))
            .unwrap();
        let x = row[..row.find("block").unwrap()].chars().count() as u16;

        assert_eq!(
            terminal.backend().buffer()[(x, y as u16)].fg,
            muted,
            "{width} columns"
        );
    }
}

#[test]
fn the_filter_line_shows_on_the_row_above_the_key_line_of_a_tall_terminal() {
    for width in [50, 100] {
        let sandbox = Sandbox::new();
        let mut app = library(&sandbox);
        let keys = screen_of(&app, width, 34)[33].clone();

        press(&mut app, KeyCode::Char('/'));
        type_text(&mut app, "j");

        let rows = screen_of(&app, width, 34);
        assert_eq!(rows[32].trim(), "/ j", "{rows:#?}");
        assert_eq!(rows[33], keys);
        assert_eq!(keys.trim(), "enter open · / filter · tab esc runs");
        assert!(rows.iter().any(|row| row.contains("judge")), "{rows:#?}");
        assert!(
            !rows.iter().any(|row| row.contains("Move the ")),
            "{rows:#?}"
        );
        assert!(!rows.iter().any(|row| row.contains("shipped")), "{rows:#?}");
    }
}
