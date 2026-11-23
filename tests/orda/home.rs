use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use orda::app::{App, Flow};
use orda::model::{HomeKey, HomeLine};
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Color, Modifier};
use serde_json::json;

use crate::support::{
    Host, READ, Sandbox, aged, check_screens, copy, draw, fixture, fixtures_with,
    knowledge_app_with, press, replace, rows, screen, screen_of, terminal, through, unstarted,
    wait_until,
};

/// The app on the project `orda` of the fixtures of `home`, with its first read taken and the start of the host that
/// failed, and the cursor on the first line that can be selected, below the host line.
fn start(sandbox: &Sandbox) -> App {
    let repo = sandbox.home_host();
    let mut app = App::start(sandbox.fake(&repo, &fixture("home")), None).unwrap();

    wait_until(&mut app, "the first read", |model| !model.reading());
    assert_eq!(app.model().error(), None);
    unstarted(&mut app);
    app
}

/// The host line of home after a start of the host that failed, at `width` columns, 40 or 100.
fn no_host(width: u16) -> String {
    screen(&format!(
        "Home with a host that did not start ({width} columns)"
    ))[2]
        .clone()
}

/// `row` with its right part replaced by `right` and the margin.
fn with_right(row: &str, right: &str) -> String {
    let left = split(row).0.trim_end();
    let width = row.chars().count();
    let gap = width - left.chars().count() - right.chars().count() - 1;

    format!("{left}{}{right} ", " ".repeat(gap))
}

/// `row` cut at its right part: after the last two spaces of the row without its margin.
fn split(row: &str) -> (&str, &str) {
    let at = row.trim_end().rfind("  ").unwrap() + 2;
    row.split_at(at)
}

/// The home screen of `width` columns, 100 or 160, without the lines of the store, with the host line first and
/// the data of the fixtures: the counts, the steps of the running runs, the age of each run, and the keys
/// `enter open · n new · b board · K knowledge · t answer · o in Pi · tab library · q quit`.
fn expected(width: usize) -> Vec<String> {
    let screen = screen(&format!("Home ({width} columns)"));
    let mut rows = vec![
        with_right(&screen[0], "2 needs you · 2 at work"),
        screen[1].clone(),
        format!("{:width$}", no_host(100).trim_end()),
    ];
    for (row, title, place) in [
        (4, "shades", "question 3 of 4"),
        (5, "view", "item 2/2: Add the view › implement"),
        (6, "harness", "research"),
        (7, "script", "judge 1.00 · not on main"),
    ] {
        rows.push(aged(width, through(&screen[row], title), place, "3d", 2));
    }
    rows.push(format!(
        "{:width$}",
        " enter open · n new · b board · K knowledge · t answer · o in Pi · tab library · q quit"
    ));
    rows
}

#[test]
fn draws_home_at_100_columns() {
    let sandbox = Sandbox::new();
    let app = start(&sandbox);

    assert_eq!(screen_of(&app, 100, 8), expected(100));
}

#[test]
fn draws_home_at_160_columns_with_more_room() {
    let sandbox = Sandbox::new();
    let app = start(&sandbox);

    assert_eq!(screen_of(&app, 160, 8), expected(160));
}

#[test]
fn draws_home_at_40_columns_with_cut_titles_and_short_places() {
    let sandbox = Sandbox::new();
    let app = start(&sandbox);

    let expected: Vec<String> = [
        "Orda  orda  main             2 needs you",
        "",
        "? host    host did not start: no harness",
        "? parley  Decide the l…  question 3 of 4",
        "◉ khan    orda: agents, a to…  implement",
        "◉ ship    Fix the flaky lock…   research",
        "✓ ship    Add the todo ver…  not on main",
        "",
        "",
        "enter open · n new · tab library",
    ]
    .iter()
    .map(|row| format!("{row:40}"))
    .collect();

    assert_eq!(screen_of(&app, 40, 10), expected);
}

#[test]
fn draws_home_at_60_columns_with_the_ages_and_each_place_keeping_up_to_half_of_the_room() {
    let sandbox = Sandbox::new();
    let app = start(&sandbox);

    assert_eq!(
        screen_of(&app, 60, 8)[3..7],
        [
            "? parley  Decide the levels and shades   question 3 of 4  3d",
            "◉ khan    orda: agents, a todo…  item 2/2: Add the view…  3d",
            "◉ ship    Fix the flaky lock test of harness    research  3d",
            "✓ ship    Add the todo verbs t…  judge 1.00 · not on ma…  3d",
        ]
    );
}

#[test]
fn the_ages_start_at_60_columns() {
    let sandbox = Sandbox::new();
    let app = start(&sandbox);

    assert_eq!(
        screen_of(&app, 59, 8)[3..7],
        [
            "? parley  Decide the levels and shades      question 3 of 4",
            "◉ khan    orda: agents, a todo and a view         implement",
            "◉ ship    Fix the flaky lock test of harness       research",
            "✓ ship    Add the todo verbs to a script        not on main",
        ]
    );
    assert!(
        screen_of(&app, 60, 8)[3..7]
            .iter()
            .all(|row| row.ends_with("  3d"))
    );
}

/// The app on the fixtures of `home` with the title `from` replaced by `to`, with its first read taken.
fn start_with_title(sandbox: &Sandbox, from: &str, to: &str) -> App {
    let repo = sandbox.home_host();
    let fixtures = copy(sandbox, "home");
    replace(&fixtures.join("list.json"), from, to);
    let mut app = App::start(sandbox.fake(&repo, &fixtures), None).unwrap();
    wait_until(&mut app, "the first read", |model| !model.reading());
    unstarted(&mut app);
    app
}

#[test]
fn a_title_that_fills_the_room_at_60_columns_leaves_the_place_in_full() {
    let sandbox = Sandbox::new();
    let app = start_with_title(
        &sandbox,
        "Fix the flaky lock test of harness",
        "Fix the flaky lock test of harness, and the slow one of workflows",
    );

    assert_eq!(
        screen_of(&app, 60, 8)[5],
        "◉ ship    Fix the flaky lock test of harness,…  research  3d"
    );
}

#[test]
fn a_title_that_fills_the_room_at_100_columns_leaves_the_place_in_full() {
    let sandbox = Sandbox::new();
    let title = "orda: agents, a todo and a view, and the levels and shades of the map of each run of the campaign";
    let app = start_with_title(&sandbox, "orda: agents, a todo and a view", title);

    // The room is 81 columns, 85 less the age and its 2 spaces: the place keeps its 34 columns, and the title is cut
    // to the 45 columns of the rest.
    assert_eq!(
        screen_of(&app, 100, 8)[4],
        " ◉  khan      orda: agents, a todo and a view, and the lev…  item 2/2: Add the view › implement  3d "
    );
}

#[test]
fn draws_the_colors_of_the_design() {
    let sandbox = Sandbox::new();
    let app = start(&sandbox);
    let mut terminal = terminal(100, 8);
    draw(&mut terminal, &app);
    let buffer = terminal.backend().buffer();
    let rows = rows(&terminal);

    let warning = Color::Rgb(0xb3, 0xa9, 0x50);
    let accent = Color::Rgb(0xc0, 0xa1, 0x72);
    let success = Color::Rgb(0xa2, 0xaf, 0x5f);
    let muted = Color::Rgb(0xb2, 0xa4, 0x92);
    let white = Color::Rgb(0xff, 0xff, 0xff);

    // The column of the first character of `text` in row `y`.
    let column = |y: usize, text: &str| -> u16 {
        let at = rows[y].find(text).unwrap();
        rows[y][..at].chars().count() as u16
    };

    assert_eq!(buffer[(column(0, "2 needs"), 0)].fg, warning);
    assert_eq!(buffer[(column(0, "·"), 0)].fg, muted);
    assert_eq!(buffer[(column(0, "2 at"), 0)].fg, accent);

    for (y, mark, place) in [
        (3, warning, warning),
        (4, accent, accent),
        (6, success, muted),
    ] {
        assert_eq!(buffer[(1, y)].fg, mark, "row {y}");
        assert_eq!(buffer[(94, y)].fg, place, "row {y}");
        assert_eq!(buffer[(98, y)].fg, muted, "row {y}");
        assert_eq!(buffer[(4, y)].fg, white, "row {y}");
        assert!(buffer[(4, y)].modifier.contains(Modifier::BOLD), "row {y}");
        assert_eq!(buffer[(14, y)].fg, Color::Reset, "row {y}");
    }
}

#[test]
fn a_read_blocks_no_key() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let wait = sandbox.home.join("workflows.wait");
    fs::write(&wait, "").unwrap();

    let mut app = App::start(sandbox.fake(&repo, &fixture("home")), None).unwrap();
    let q = Event::Key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE));

    assert_eq!(app.update(&q), Flow::Quit);
    assert!(!app.receive(Duration::ZERO));
    assert!(app.model().runs().is_empty());
    assert_eq!(screen_of(&app, 40, 6)[2], format!("{:40}", "reading…"));

    fs::remove_file(&wait).unwrap();
    wait_until(&mut app, "the read", |model| !model.reading());
    assert_eq!(app.model().runs().len(), 4);
    assert!(!app.model().reading());
}

#[test]
fn a_return_to_a_project_shows_its_last_runs_while_it_reads_them_again() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let mut app = App::start(sandbox.fake(&repo, &fixture("home")), None).unwrap();
    wait_until(&mut app, "the first read", |model| !model.reading());
    let wait = sandbox.home.join("workflows.wait");
    fs::write(&wait, "").unwrap();

    press(&mut app, KeyCode::Char('2'));
    assert_eq!(app.model().selected_host().name, "main");
    assert!(app.model().reading());
    assert!(app.model().runs().is_empty());

    press(&mut app, KeyCode::Char('1'));
    assert_eq!(app.model().selected_host().name, "orda");
    assert!(!app.model().reading());
    assert_eq!(app.model().runs().len(), 4);
    assert_ne!(screen_of(&app, 40, 6)[2], format!("{:40}", "reading…"));

    fs::remove_file(&wait).unwrap();
}

/// The app on the project `orda` of the fixtures of `home` with the host of the fixtures, whose first read of the runs
/// waits, once the agents came.
pub fn reading(sandbox: &Sandbox) -> (Host, App) {
    let repo = sandbox.home_host();
    fs::write(sandbox.home.join("workflows.wait"), "").unwrap();
    let host = Host::serve(sandbox, "orda", &fixture("host"));
    let mut app = App::start(sandbox.fake(&repo, &fixture("home")), None).unwrap();
    wait_until(&mut app, "the agents and the store", |model| {
        model.agents().len() == 2 && !model.parleys().is_empty()
    });

    (host, app)
}

#[test]
fn home_and_the_library_say_reading_in_the_muted_color_until_the_first_read_ends() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = reading(&sandbox);
    assert!(app.model().reading());

    for (view, widths) in [("Home", [40, 100, 160]), ("Library", [40, 100, 160])] {
        if view == "Library" {
            press(&mut app, KeyCode::Tab);
        }
        for width in widths {
            let heading = format!("{view} while it reads ({width} columns)");
            let screen = screen(&heading);
            let mut terminal = terminal(width, screen.len() as u16);
            draw(&mut terminal, &app);
            assert_eq!(rows(&terminal), screen, "{heading}");
            let x = u16::from(width >= 100);
            assert_eq!(
                terminal.backend().buffer()[(x, 2)].fg,
                Color::Rgb(0xb2, 0xa4, 0x92),
                "{heading}"
            );
        }
    }

    fs::remove_file(sandbox.home.join("workflows.wait")).unwrap();
    wait_until(&mut app, "the first read", |model| !model.reading());
    assert!(screen_of(&app, 100, 8)[0].ends_with("library · 4 runs "));
}

#[test]
fn a_first_read_that_fails_ends_the_reading() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    fs::write(sandbox.home.join("workflows.fail"), "workflows: locked\n").unwrap();
    let mut app = App::start(sandbox.fake(&repo, &fixture("home")), None).unwrap();

    wait_until(&mut app, "the first read", |model| !model.reading());
    unstarted(&mut app);
    assert_eq!(app.model().error(), Some("workflows: locked"));
    assert_eq!(screen_of(&app, 40, 6)[2], no_host(40));
}

#[test]
fn a_failed_read_shows_its_error_on_the_key_line_and_keeps_the_runs() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox);
    let before = screen_of(&app, 100, 8);

    fs::write(
        sandbox.home.join("workflows.fail"),
        "workflows: the store of orda is locked\n",
    )
    .unwrap();
    assert!(app.receive(READ));

    let mut terminal = terminal(100, 8);
    draw(&mut terminal, &app);
    let after = rows(&terminal);

    assert_eq!(after[..7], before[..7]);
    assert_eq!(
        after[7],
        format!("{:100}", " workflows: the store of orda is locked")
    );
    assert_eq!(
        terminal.backend().buffer()[(1, 7)].fg,
        Color::Rgb(0xe9, 0x87, 0x7f)
    );
}

#[test]
fn a_project_change_empties_home_and_reads_the_new_project() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox);
    let two = Event::Key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE));

    app.update(&two);
    assert_eq!(app.model().selected_host().name, "main");
    assert!(app.model().runs().is_empty());
    assert!(app.model().reading());

    wait_until(&mut app, "the read of main", |model| !model.reading());
    assert_eq!(app.model().runs().len(), 4);
    assert!(!app.model().reading());
    assert!(
        sandbox
            .log()
            .iter()
            .any(|line| line.starts_with(&format!("{} main ", sandbox.home.display())))
    );
}

#[test]
fn draws_the_runs_at_any_size() {
    let sandbox = Sandbox::new();
    let app = start(&sandbox);

    for (width, height) in [
        (0, 0),
        (0, 4),
        (1, 1),
        (1, 8),
        (5, 3),
        (12, 4),
        (30, 8),
        (59, 8),
        (99, 3),
        (100, 1),
        (100, 4),
    ] {
        screen_of(&app, width, height);
    }
}

#[test]
fn the_cursor_has_the_selected_background_and_the_lines_scroll_to_keep_it_in_view() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox);
    let full = screen_of(&app, 100, 8);
    let selected = Color::Rgb(0x54, 0x37, 0x1d);

    let mut full_terminal = terminal(100, 8);
    draw(&mut full_terminal, &app);
    let buffer = full_terminal.backend().buffer();
    assert_eq!(buffer[(1, 3)].bg, selected);
    assert_eq!(buffer[(98, 3)].bg, selected);
    assert_eq!(buffer[(1, 3)].fg, Color::Rgb(0xb3, 0xa9, 0x50));
    assert_eq!(buffer[(1, 2)].bg, Color::Reset);
    assert_eq!(buffer[(1, 4)].bg, Color::Reset);

    let down = Event::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    for _ in 0..4 {
        app.update(&down);
    }
    assert_eq!(app.model().home_cursor(), 4);

    let mut short = terminal(100, 6);
    draw(&mut short, &app);
    assert_eq!(rows(&short)[2..5], full[4..7]);
    assert_eq!(short.backend().buffer()[(1, 4)].bg, selected);
}

#[test]
fn the_key_line_has_only_the_keys_that_act_on_the_line_of_the_cursor() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox);
    let all =
        " enter open · n new · b board · K knowledge · t answer · o in Pi · tab library · q quit";
    let no_answer = " enter open · n new · b board · K knowledge · o in Pi · tab library · q quit";
    let land =
        " enter open · L land · n new · b board · K knowledge · o in Pi · tab library · q quit";
    let mut keys = Vec::new();

    // A parley, a busy khan, a running run and a run that ended with a branch: only the parley takes `t`, and only the
    // run at `not on main` takes `L`.
    for _ in 0..4 {
        keys.push(screen_of(&app, 100, 8)[7].trim_end().to_owned());
        press(&mut app, KeyCode::Down);
    }

    assert_eq!(keys, [all, no_answer, no_answer, land]);
    assert_eq!(
        screen_of(&app, 40, 8)[7],
        format!("{:40}", "enter open · L land · tab library")
    );
}

/// The host fixtures with a `hello` that says `version`.
fn speaks(sandbox: &Sandbox, version: u64) -> PathBuf {
    let hello = json!({
        "ok": true,
        "value": { "version": version, "pid": 4242, "entries": { "projects": 1 } },
    });
    fixtures_with(sandbox, "hello", &format!("{hello}\n"))
}

/// The app on the project `orda` of the fixtures of `home`, with the host of the fixtures that says `version` in its
/// `hello`, once the agents, the runs and the watch of the store came.
fn speaking(sandbox: &Sandbox, version: u64) -> (Host, App) {
    let repo = sandbox.home_host();
    let fixtures = speaks(sandbox, version);
    let host = Host::serve(sandbox, "orda", &fixtures);
    let mut app = App::start(sandbox.fake(&repo, &fixture("home")), None).unwrap();
    wait_until(&mut app, "the agents and the runs", |model| {
        model.agents().len() == 2
            && model.runs().len() == 4
            && host
                .requests()
                .contains(&json!({ "type": "watch-project" }))
    });

    (host, app)
}

#[test]
fn home_shows_a_first_line_when_the_host_speaks_another_protocol_number_and_goes_on() {
    let sandbox = Sandbox::new();
    let (host, app) = speaking(&sandbox, 35);

    assert_eq!(app.model().home()[0].key(), HomeKey::Protocol);
    assert!(screen_of(&app, 100, 20)[2].contains("protocol: Orda 44, host 35"));
    assert!(host.requests().contains(&json!({ "type": "watch-tree" })));
}

#[test]
fn home_shows_no_line_of_the_protocol_when_the_host_speaks_its_version() {
    let sandbox = Sandbox::new();
    let (_host, app) = speaking(&sandbox, orda::host::VERSION);

    assert!(
        app.model()
            .home()
            .iter()
            .all(|line| line.key() != HomeKey::Protocol)
    );
}

/// The line of `watch-project` of a store with nothing in it.
const EMPTY_STORE: &str = "{\"ok\":true,\"value\":{\"persons\":[],\"rules\":[],\"threads\":[],\"held\":[],\"parleys\":[],\"asks\":[],\"items\":[],\"degraded\":[]}}\n";

#[test]
fn home_with_another_protocol_matches_the_screens() {
    let sandbox = Sandbox::new();
    let fixtures = speaks(&sandbox, 30);
    fs::copy(
        fixture("store/watch-tree.jsonl"),
        fixtures.join("watch-tree.jsonl"),
    )
    .unwrap();
    fs::write(fixtures.join("watch-project.jsonl"), EMPTY_STORE).unwrap();
    let (_host, mut app) = knowledge_app_with(&sandbox, fixtures);
    wait_until(&mut app, "first read", |model| !model.reading());

    for width in [40, 100, 160] {
        let heading = format!("Home with another protocol ({width} columns)");
        let screen = screen(&heading);
        let mut terminal = terminal(width, screen.len() as u16);
        draw(&mut terminal, &app);

        assert_eq!(rows(&terminal), screen, "{heading}");
    }
}

#[test]
fn a_run_that_ended_blocked_has_the_muted_stopped_mark_and_no_count() {
    let sandbox = Sandbox::new();
    let app = start_with_title(
        &sandbox,
        r#""result":{"status":"shipped","code":0,"score":1},"branch":"ship/add-the-todo-verbs""#,
        r#""result":{"status":"blocked","code":1},"branch":"ship/add-the-todo-verbs""#,
    );
    let other = Sandbox::new();
    let shipped = start(&other);
    let muted = Color::Rgb(0xb2, 0xa4, 0x92);

    for (width, x) in [(40, 0), (100, 1), (160, 1)] {
        let mut terminal = terminal(width, 8);
        draw(&mut terminal, &app);
        let rows = rows(&terminal);
        let y = rows
            .iter()
            .position(|row| row.contains("Add the todo"))
            .unwrap() as u16;
        let mark = &terminal.backend().buffer()[(x, y)];

        assert_eq!(mark.symbol(), "·", "{width} columns");
        assert_eq!(mark.fg, muted, "{width} columns");
        assert_eq!(rows[0], screen_of(&shipped, width, 8)[0], "{width} columns");
    }
}

/// The app on the project `orda` with an empty store and tree, whose `workflows list --json` prints `list`, after its
/// first read.
fn start_listed(sandbox: &Sandbox, list: &str) -> (Host, App) {
    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    sandbox.write_hosts(&json!({ "orda": repo }).to_string());
    let fixtures = fixtures_with(
        sandbox,
        "watch-tree",
        "{\"ok\":true,\"value\":{\"nodes\":[]}}\n",
    );
    fs::write(fixtures.join("watch-project.jsonl"), EMPTY_STORE).unwrap();
    fs::write(fixtures.join("list.json"), list).unwrap();
    let host = Host::serve(sandbox, "orda", &fixtures);
    let mut app = App::start(sandbox.fake(&repo, &fixtures), None).unwrap();
    wait_until(&mut app, "the watches and the first read", |model| {
        !model.reading() && model.host().watched().is_some() && model.store().watched().is_some()
    });
    (host, app)
}

/// Checks the screens `<name> (40|100|160 columns)` against `app`, and that the row `dim` of each has the muted color.
fn check_dim(app: &App, name: &str, dim: usize) {
    check_screens(app, name);
    for width in [40, 100, 160] {
        let heading = format!("{name} ({width} columns)");
        let mut terminal = terminal(width, screen(&heading).len() as u16);
        draw(&mut terminal, app);

        assert_eq!(
            terminal.backend().buffer()[(u16::from(width >= 100), dim as u16)].fg,
            Color::Rgb(0xb2, 0xa4, 0x92),
            "{heading}"
        );
    }
}

#[test]
fn home_with_only_a_run_of_another_version_says_that_nothing_needs_you_and_counts_it() {
    let sandbox = Sandbox::new();
    let list = r#"[{"runId":"20261110T100001-a1b2c301","workflow":"campaign","title":"campaign","state":"earlier-version","startedAt":"2026-11-10T10:00:01Z","repository":null,"steps":[]}]"#;
    let (_host, app) = start_listed(&sandbox, list);

    assert_eq!(app.model().runs().len(), 1);
    assert!(app.model().home().is_empty());
    assert_eq!(app.model().other_versions(), 1);
    check_dim(&app, "Home with only runs of another version", 3);
}

#[test]
fn home_folds_the_runs_of_another_version_into_one_dim_line_after_its_lines() {
    let sandbox = Sandbox::new();
    let list = fs::read_to_string(fixture("home-versions/list.json")).unwrap();
    let (_host, mut app) = start_listed(&sandbox, &list);
    let model = app.model();

    assert_eq!(model.runs().len(), 3);
    assert_eq!(model.other_versions(), 2);
    let lines = model.home();
    assert_eq!(lines.len(), 1);
    assert!(matches!(
        lines[0],
        HomeLine::Run(run) if run.id == "20261110T100002-a1b2c302"
    ));
    check_dim(&app, "Home with runs of another version", 3);

    // The dim line takes no cursor: down stays on the one line of home.
    press(&mut app, KeyCode::Down);
    assert_eq!(app.model().home_cursor(), 0);
}
