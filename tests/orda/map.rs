use std::collections::HashMap;
use std::fs;
use std::time::Duration;

use orda::app::App;
use orda::day::Zone;
use orda::host::VERSION;
use orda::model::agent::Note;
use orda::model::map::{self, Move, Phase, Session, Source, Took};
use orda::model::read::Read;
use orda::model::walk::{Cursor, Walk};
use orda::model::{HarnessHost, HomeKey, Model, Place, Run, Runs, State, View, Watch};
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Size;
use ratatui::style::Color;

use crate::support::{
    Host, NOW, Sandbox, copy, draw, first_read, fixture, model_screen, press, presses, replace,
    rows, screen, screen_of, select, status, terminal, until, wait_until,
};

const SELECTED: Color = Color::Rgb(0x54, 0x37, 0x1d);
const ERROR: Color = Color::Rgb(0xe9, 0x87, 0x7f);
const MUTED: Color = Color::Rgb(0xb2, 0xa4, 0x92);

/// Whether the model shows a map that ended its read.
fn read(model: &Model) -> bool {
    matches!(model.view(), View::Map(map) if map.walk.state != Read::Reading)
}

/// The app on home, on the project `orda` of `Sandbox::home_host`, with the campaign of the fixtures of `map` and
/// its first read taken, and the cursor on the run, which it starts on, below the host line.
fn home(sandbox: &Sandbox) -> App {
    let repo = sandbox.home_host();
    let mut app = App::start(sandbox.fake(&repo, &fixture("map")), None).unwrap();

    first_read(&mut app);
    assert_eq!(app.model().runs().len(), 1);
    app
}

/// Opens the map of the line of the cursor, and waits for its read.
fn open(app: &mut App) {
    press(app, KeyCode::Enter);
    wait_until(app, "read of the map", read);
}

/// The app with the map of the campaign open, on `item 1`.
fn campaign(sandbox: &Sandbox) -> App {
    let mut app = home(sandbox);
    open(&mut app);
    press(&mut app, KeyCode::Right);
    app
}

/// The app with the map of the ship of try 1 of `item 1` open, on `implement`.
fn ship(sandbox: &Sandbox) -> App {
    let mut app = campaign(sandbox);
    presses(&mut app, &[KeyCode::Enter, KeyCode::Right, KeyCode::Right]);
    app
}

fn padded(rows: &[&str], width: usize) -> Vec<String> {
    rows.iter().map(|row| format!("{row:width$}")).collect()
}

#[test]
fn a_map_that_reads_says_so_in_the_muted_color_on_its_first_row() {
    let sandbox = Sandbox::new();
    let mut app = home(&sandbox);
    press(&mut app, KeyCode::Enter);
    // The map takes its read only in `receive`, so it still reads.
    assert!(!read(app.model()));

    for (width, row) in [(100, "   reading…"), (40, "reading…")] {
        let mut terminal = terminal(width, 8);
        draw(&mut terminal, &app);
        let rows = rows(&terminal);
        assert_eq!(
            rows[2],
            format!("{row:0$}", usize::from(width)),
            "{rows:#?}"
        );
        assert!(
            rows[3..7].iter().all(|row| row.trim().is_empty()),
            "{rows:#?}"
        );

        let x = u16::try_from(row.find('r').unwrap()).unwrap();
        assert_eq!(terminal.backend().buffer()[(x, 2)].fg, MUTED);
    }
}

#[test]
fn draws_the_campaign_map_at_100_columns() {
    let sandbox = Sandbox::new();
    let app = campaign(&sandbox);

    assert_eq!(
        screen_of(&app, 100, 15),
        screen("Campaign map (100 columns)")
    );
}

#[test]
fn draws_the_ship_map_at_100_columns() {
    let sandbox = Sandbox::new();
    let app = ship(&sandbox);

    assert_eq!(screen_of(&app, 100, 15), screen("Ship map (100 columns)"));
}

#[test]
fn draws_the_ship_map_at_40_columns() {
    let sandbox = Sandbox::new();
    let app = ship(&sandbox);

    assert_eq!(screen_of(&app, 40, 10), screen("Ship map (40 columns)"));
}

#[test]
fn draws_the_campaign_map_at_40_columns_with_the_tries_under_their_items() {
    let sandbox = Sandbox::new();
    let app = campaign(&sandbox);

    assert_eq!(screen_of(&app, 40, 14), screen("Campaign map (40 columns)"));

    let mut terminal = terminal(40, 14);
    draw(&mut terminal, &app);
    let buffer = terminal.backend().buffer();
    let selected: Vec<u16> = (0..14).filter(|&y| buffer[(0, y)].bg == SELECTED).collect();
    assert_eq!(selected, [3, 4]);
}

#[test]
fn draws_the_ship_map_at_160_columns() {
    let sandbox = Sandbox::new();
    let app = ship(&sandbox);

    assert_eq!(screen_of(&app, 160, 14), screen("Ship map (160 columns)"));
}

/// The cursor of the map that shows.
fn cursor(app: &App) -> (usize, usize, usize) {
    let View::Map(map) = app.model().view() else {
        panic!("no map");
    };
    let Cursor {
        row,
        column,
        attempt,
    } = map.walk.state.ready().expect("a read map").cursor();
    (row, column, attempt)
}

#[test]
fn below_60_columns_up_and_down_go_through_the_lines_of_the_list_of_the_campaign() {
    let sandbox = Sandbox::new();
    let mut app = campaign(&sandbox);
    app.resize(Size::new(40, 14));
    press(&mut app, KeyCode::Left);
    assert_eq!(cursor(&app), (0, 0, 0));

    let lines = [
        (0, 1, 0),
        (0, 1, 1),
        (0, 1, 2),
        (0, 2, 0),
        (0, 3, 0),
        (0, 4, 0),
    ];

    for line in lines {
        press(&mut app, KeyCode::Down);
        assert_eq!(cursor(&app), line);
    }
    press(&mut app, KeyCode::Down);
    assert_eq!(cursor(&app), (0, 4, 0));

    for line in lines.iter().rev().skip(1).chain([&(0, 0, 0)]) {
        press(&mut app, KeyCode::Up);
        assert_eq!(cursor(&app), *line);
    }
    press(&mut app, KeyCode::Up);
    assert_eq!(cursor(&app), (0, 0, 0));
}

#[test]
fn a_key_that_comes_while_the_map_reads_acts_when_the_read_ends() {
    let sandbox = Sandbox::new();
    let mut app = home(&sandbox);
    app.resize(Size::new(40, 14));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Down);
    assert!(!read(app.model()));

    wait_until(&mut app, "read of the map", read);
    assert_eq!(cursor(&app), (0, 1, 0));
}

#[test]
fn esc_while_the_map_reads_drops_the_keys_that_came_before_it() {
    let sandbox = Sandbox::new();
    let mut app = home(&sandbox);
    presses(&mut app, &[KeyCode::Enter, KeyCode::Right, KeyCode::Esc]);
    assert_eq!(*app.model().view(), View::Home);

    open(&mut app);
    assert_eq!(cursor(&app), (0, 0, 0));
}

#[test]
fn below_60_columns_down_goes_through_the_rounds_of_the_ship_to_its_judge_and_the_first_up_goes_back()
 {
    for width in [40, 50] {
        let sandbox = Sandbox::new();
        let mut app = ship(&sandbox);
        app.resize(Size::new(width, 10));
        assert_eq!(cursor(&app), (0, 2, 0), "{width} columns");

        for line in [(0, 3, 0), (1, 0, 0), (1, 1, 0), (0, 4, 0)] {
            press(&mut app, KeyCode::Down);
            assert_eq!(cursor(&app), line, "{width} columns");
        }

        let rows = screen_of(&app, width, 10);
        assert!(rows[8].starts_with("✓ judge"), "{width} columns: {rows:?}");
        let mut terminal = terminal(width, 10);
        draw(&mut terminal, &app);
        assert_eq!(
            terminal.backend().buffer()[(0, 8)].bg,
            SELECTED,
            "{width} columns"
        );

        press(&mut app, KeyCode::Down);
        assert_eq!(cursor(&app), (0, 4, 0), "{width} columns");
        press(&mut app, KeyCode::Up);
        assert_eq!(cursor(&app), (1, 1, 0), "{width} columns");
    }
}

#[test]
fn draws_the_campaign_map_at_160_columns_with_wider_boxes() {
    let sandbox = Sandbox::new();
    let app = campaign(&sandbox);
    let design = screen("Campaign map (160 columns)");
    let rows = screen_of(&app, 160, 13);

    assert_eq!(rows[0], design[0]);
    assert_eq!(rows[12], design[12]);
    assert_eq!(
        rows[1..12],
        padded(
            &[
                "",
                "   ╭───────────────╮   ┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓   ╭──────────────────────────────╮   ╭──────────────────────────────╮   ╭───────────────╮",
                "   │ ✓ split       │───┃ ✓ item 1                     ┃───│ ✓ item 2                     │───│ ✓ item 3                     │───│ ✓ judge       │",
                "   │   59s         │   ┃ toolchain, shell             ┃   │ board, keys                  │   │ detail pane                  │   │   1.00        │",
                "   ╰───────────────╯   ┃                              ┃   │                              │   │                              │   ╰───────────────╯",
                "                       ┃ ✗ try 1 0.00 39m             ┃   │ ✓ try 1 0.83 30m             │   │ ✓ try 1 1.00 25m             │",
                "                       ┃ ✗ try 2 0.00 12m             ┃   ╰──────────────────────────────╯   ╰──────────────────────────────╯",
                "                       ┃ ✓ try 3 1.00 10m             ┃",
                "                       ┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛",
                "",
                "",
            ],
            160
        )
    );
}

#[test]
fn the_selected_try_has_the_selected_background_inside_its_box() {
    let sandbox = Sandbox::new();
    let mut app = campaign(&sandbox);
    press(&mut app, KeyCode::Down);

    let mut terminal = terminal(100, 15);
    draw(&mut terminal, &app);
    let buffer = terminal.backend().buffer();
    let selected = |y: u16| -> Vec<u16> {
        (0..100)
            .filter(|&x| buffer[(x, y)].bg == SELECTED)
            .collect()
    };

    assert_eq!(selected(6), Vec::<u16>::new());
    assert_eq!(selected(7), (18..36).collect::<Vec<u16>>());
}

#[test]
fn walks_down_and_up_the_levels() {
    let sandbox = Sandbox::new();
    let mut app = campaign(&sandbox);

    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        screen_of(&app, 100, 15)[0],
        format!(
            " campaign › item 1 › try 2 › ship{}✗ done 0.00 · 12m 25s · commit 492063a ",
            " ".repeat(28)
        )
    );

    press(&mut app, KeyCode::Esc);
    presses(&mut app, &[KeyCode::Up, KeyCode::Enter]);
    let ship = screen_of(&app, 100, 15);
    assert!(ship[0].starts_with(" campaign › item 1 › try 1 › ship "));

    // research has its agent under it, and esc goes back to the same place.
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.model().view(), View::Agent(_)));
    assert!(
        screen_of(&app, 100, 15)[0].starts_with(" campaign › item 1 › try 1 › ship › research ")
    );
    press(&mut app, KeyCode::Esc);
    assert_eq!(screen_of(&app, 100, 15), ship);

    presses(
        &mut app,
        &[
            KeyCode::Right,
            KeyCode::Right,
            KeyCode::Right,
            KeyCode::Down,
        ],
    );
    let round = screen_of(&app, 100, 15);
    assert_eq!(
        round[8].chars().skip(56).collect::<String>(),
        "┏━━━━━━━━━━━━━┓   ╭────────────╮            "
    );

    press(&mut app, KeyCode::Up);
    assert!(screen_of(&app, 100, 15)[2].contains("┏━━━━━━━━━━━━┓"));

    press(&mut app, KeyCode::Esc);
    assert_eq!(
        screen_of(&app, 100, 15)[0],
        screen("Campaign map (100 columns)")[0]
    );
    assert!(screen_of(&app, 100, 15)[2].contains("┏━━━━━━━━━━━━━━━━━━┓"));

    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), View::Home);
    assert_eq!(app.model().home_cursor(), 1);
}

#[test]
fn a_digit_that_changes_the_project_goes_back_to_the_view_that_opened_the_map() {
    let sandbox = Sandbox::new();
    let mut app = campaign(&sandbox);

    press(&mut app, KeyCode::Char('2'));
    assert_eq!(app.model().selected_host().name, "main");
    assert_eq!(*app.model().view(), View::Home);
}

#[test]
fn tab_does_nothing_on_the_map() {
    let sandbox = Sandbox::new();
    let mut app = campaign(&sandbox);
    let before = screen_of(&app, 100, 15);

    press(&mut app, KeyCode::Tab);
    assert_eq!(screen_of(&app, 100, 15), before);
}

#[test]
fn esc_from_the_map_goes_back_to_the_library_with_its_filter_and_cursor() {
    let sandbox = Sandbox::new();
    let mut app = home(&sandbox);
    press(&mut app, KeyCode::Tab);
    presses(
        &mut app,
        &[
            KeyCode::Char('/'),
            KeyCode::Char('c'),
            KeyCode::Char('a'),
            KeyCode::Char('m'),
        ],
    );
    let library = app.model().view().clone();

    open(&mut app);
    assert!(screen_of(&app, 100, 15)[0].starts_with(" campaign  Orda: move to Vite+"));

    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), library);
    assert_eq!(screen_of(&app, 100, 15)[13], format!("{:100}", " / cam"));
}

#[test]
fn a_read_that_fails_shows_its_error_on_the_key_line() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let fixtures = copy(&sandbox, "map");
    fs::remove_file(fixtures.join("show-20261109T074611-83f4987b.json")).unwrap();
    let mut app = App::start(sandbox.fake(&repo, &fixtures), None).unwrap();
    first_read(&mut app);
    press(&mut app, KeyCode::Down);

    open(&mut app);

    let mut terminal = terminal(100, 15);
    draw(&mut terminal, &app);
    let rows = rows(&terminal);
    assert!(rows[0].starts_with(" campaign  Orda: move to Vite+ and build the page on Vite "));
    assert_eq!(
        rows[14],
        format!("{:100}", " workflows: no run 20261109T074611-83f4987b")
    );
    assert_eq!(terminal.backend().buffer()[(1, 14)].fg, ERROR);
    assert!(
        sandbox
            .log()
            .iter()
            .any(|line| line.ends_with(" show 20261109T074611-83f4987b --json"))
    );
}

#[test]
fn the_map_draws_at_any_size() {
    let sandbox = Sandbox::new();
    let mut app = campaign(&sandbox);

    for _ in 0..2 {
        for (width, height) in [
            (0, 0),
            (0, 4),
            (1, 1),
            (1, 8),
            (5, 3),
            (12, 4),
            (30, 8),
            (59, 5),
            (60, 5),
            (61, 30),
            (99, 3),
            (100, 1),
            (100, 4),
            (100, 9),
            (160, 6),
        ] {
            screen_of(&app, width, height);
        }

        presses(
            &mut app,
            &[
                KeyCode::Enter,
                KeyCode::Right,
                KeyCode::Right,
                KeyCode::Right,
                KeyCode::Down,
            ],
        );
    }

    let blocked = blocked(&Sandbox::new(), "20261116T133947-9f34716b");

    for (width, height) in [(1, 1), (30, 6), (59, 5), (60, 7), (100, 8), (160, 3)] {
        screen_of(&blocked, width, height);
    }
}

/// The number of shows of the campaign in the log of the fake `workflows`: one for each read of its map.
fn map_reads(sandbox: &Sandbox) -> usize {
    sandbox
        .log()
        .iter()
        .filter(|line| line.ends_with(" show 20261109T074611-83f4987b --json"))
        .count()
}

/// Pushes a change of the run node of the tree of the fixtures of `host`, which reads the runs.
fn push_run_node(host: &Host) {
    host.push(
        "watch-tree",
        &serde_json::json!({ "event": { "nodes": [
            { "id": "task:wf:20261110T100001-a1b2c301#1", "name": "wf 20261110T100001-a1b2c301#1", "kind": "run", "state": "running", "todos": [] }
        ] } })
        .to_string(),
    );
}

/// The boxes of the root level, the column of the cursor and whether the run ended, of the map that shows.
fn followed(model: &Model) -> Option<(usize, usize, bool)> {
    let View::Map(map) = model.view() else {
        return None;
    };
    let walk = map.walk.state.ready()?;

    Some((
        walk.tree.level.row.len(),
        walk.cursor().column,
        walk.tree.ended,
    ))
}

#[test]
fn the_map_of_a_running_run_is_read_again_at_each_read_of_the_runs_until_the_run_ended() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let fixtures = copy(&sandbox, "map");
    let show = fixtures.join("show-20261109T074611-83f4987b.json");
    replace(
        &fixtures.join("list.json"),
        r#""state":"done""#,
        r#""state":"running""#,
    );
    replace(&show, r#""state":"done""#, r#""state":"running""#);
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = App::start(sandbox.fake(&repo, &fixtures), None).unwrap();
    wait_until(&mut app, "runs and host", |model| {
        model.runs().len() == 1 && model.agents().len() == 2
    });
    select(
        &mut app,
        HomeKey::Run("20261109T074611-83f4987b".to_owned()),
    );
    open(&mut app);
    presses(&mut app, &[KeyCode::Right, KeyCode::Right]);
    assert_eq!(followed(app.model()), Some((5, 2, false)));
    assert_eq!(map_reads(&sandbox), 1);

    replace(
        &show,
        r#""✓ judge  1m51s","  judge 1.00"]"#,
        r#""✓ judge  1m51s","  judge 1.00","◉ land"]"#,
    );
    push_run_node(&host);
    wait_until(&mut app, "the new box", |model| {
        followed(model) == Some((6, 2, false))
    });
    assert_eq!(map_reads(&sandbox), 2);

    replace(&show, r#""state":"running""#, r#""state":"done""#);
    push_run_node(&host);
    wait_until(&mut app, "the end of the run", |model| {
        followed(model) == Some((6, 2, true))
    });
    assert_eq!(map_reads(&sandbox), 3);

    let lists = |sandbox: &Sandbox| {
        sandbox
            .log()
            .iter()
            .filter(|line| line.ends_with(" list --json"))
            .count()
    };
    let before = lists(&sandbox);
    push_run_node(&host);
    until(
        || {
            if lists(&sandbox) > before {
                return Some(());
            }
            app.receive(Duration::from_millis(50));
            None
        },
        || "no read of the runs".to_owned(),
    );
    app.receive(Duration::from_millis(200));
    assert_eq!(map_reads(&sandbox), 3);
}

/// The model on the map of a ship that works at `implement`, which started 12 minutes and 34 seconds before the read.
pub fn at_work() -> Model {
    at_work_with(Vec::new())
}

/// The model of `at_work`, with `sessions` under `implement`.
pub fn at_work_with(sessions: Vec<Session>) -> Model {
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: "/orda".into(),
    };
    let mut model = Model::new(
        vec![project],
        0,
        Some("main".to_owned()),
        Zone::Fixed(0),
        NOW,
    );
    model.read(
        "orda",
        Ok(Runs {
            home: vec![Run {
                id: "20261113T120000-0a1b2c3d".to_owned(),
                workflow: "ship".to_owned(),
                title: "Follow a running run on home and on the map".to_owned(),
                status: status(State::Running),
                place: Place::Steps(vec!["implement".to_owned()]),
                started: None,
                labels: Vec::new(),
                branch: None,
            }],
            ended: Vec::new(),
        }),
    );
    model.move_cursor(Move::Down);
    model.open();
    let steps = [
        "✓ research  5m24s",
        "✓ plan  10m43s",
        "◉ implement",
        "  +120 -14 in 6 files",
    ];
    let tree = map::tree(&Source {
        step_names: Vec::new(),
        id: "20261113T120000-0a1b2c3d".to_owned(),
        workflow: "ship".to_owned(),
        status: status(State::Running),
        steps: steps.map(String::from).to_vec(),
        runs: 0,
        phases: vec![Phase {
            text: "implement".to_owned(),
            child: None,
            sessions,
            elapsed: Some(Took(754)),
        }],
        report: Vec::new(),
        items: HashMap::new(),
        error: None,
    });
    assert!(model.opened("orda", "20261113T120000-0a1b2c3d", Ok(tree)));
    model.move_cursor(Move::Right);
    model.move_cursor(Move::Right);
    model
}

#[test]
fn a_box_at_work_shows_the_time_since_its_start_as_its_first_fact() {
    let model = at_work();

    for width in [40, 100, 160] {
        let heading = format!("Map at work ({width} columns)");
        let screen = screen(&heading);
        assert_eq!(
            model_screen(&model, width, screen.len() as u16),
            screen,
            "{heading}"
        );
    }
}

#[test]
fn the_map_of_a_running_run_never_offers_r() {
    // With no host, the watch of the tree starts the host, and the run goes on by itself.
    let keys = [
        (40, "enter down · esc up"),
        (100, " ←→ ↑↓ move · enter down · esc up"),
        (160, " ←→ ↑↓ move · enter down · esc up"),
    ];

    for host in [
        orda::model::Host::Absent,
        orda::model::Host::Watched(Watch {
            agents: Vec::new(),
            children: Vec::new(),
            version: VERSION,
            live: 0,
            sessions: Vec::new(),
        }),
    ] {
        let mut model = at_work();
        model.set_host(host);
        assert_eq!(model.note(), None);

        assert_eq!(model.resume(), None);
        for (width, keys) in keys {
            let screen = model_screen(&model, width, 12);
            assert_eq!(screen[11], format!("{keys:0$}", usize::from(width)));
        }
        model.refuse_resume();
        assert_eq!(
            model.note(),
            Some(&Note::Hint("R does not resume a running run".to_owned()))
        );
    }
}

/// The head of the campaign of the fixtures of `map`, in its list and its show.
const DONE_HEAD: &str = r#""state":"done","result":{"status":"done","code":0,"score":1}"#;

/// The app on home as `home` gives it, with the head of the campaign `head` in its list and its show.
fn home_with(sandbox: &Sandbox, head: &str) -> App {
    home_listed(sandbox, head, head)
}

/// The app on home as `home` gives it, with the head of the campaign `listed` in its list and `shown` in its show.
fn home_listed(sandbox: &Sandbox, listed: &str, shown: &str) -> App {
    let repo = sandbox.home_host();
    let fixtures = copy(sandbox, "map");
    replace(&fixtures.join("list.json"), DONE_HEAD, listed);
    replace(
        &fixtures.join("show-20261109T074611-83f4987b.json"),
        DONE_HEAD,
        shown,
    );
    let mut app = App::start(sandbox.fake(&repo, &fixtures), None).unwrap();

    first_read(&mut app);
    assert_eq!(app.model().runs().len(), 1);
    press(&mut app, KeyCode::Down);
    app
}

/// The number of reads of the runs in the log of the fake `workflows`.
fn lists(sandbox: &Sandbox) -> usize {
    sandbox
        .log()
        .iter()
        .filter(|line| line.ends_with(" list --json"))
        .count()
}

/// Presses `R`, and gives the calls of the fake `workflows` that resumed a run after a wait.
fn press_r(app: &mut App, sandbox: &Sandbox) -> Vec<String> {
    press(app, KeyCode::Char('R'));
    app.receive(Duration::from_millis(200));
    sandbox.resumes()
}

#[test]
fn r_on_the_map_of_a_failed_run_resumes_it_in_the_background_then_reads_the_runs() {
    let sandbox = Sandbox::new();
    // The show of the run has no `resumable`, as the show of workflows `main` has none.
    let mut app = home_with(&sandbox, r#""state":"failed""#);
    let show = fs::read_to_string(crate::support::fixture(
        "map/show-20261109T074611-83f4987b.json",
    ));
    assert!(!show.unwrap().contains("resumable"));
    open(&mut app);
    // `R` works on any level of the map, and resumes the root run.
    presses(&mut app, &[KeyCode::Right, KeyCode::Enter]);
    let before = lists(&sandbox);

    press(&mut app, KeyCode::Char('R'));
    wait_until(&mut app, "the resume", |_| {
        sandbox.home.join("resume.args").exists()
    });

    let args = fs::read_to_string(sandbox.home.join("resume.args")).unwrap();
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        ["resume", "20261109T074611-83f4987b", "--background"]
    );
    let log = sandbox.resumes();
    assert_eq!(log.len(), 1);
    let repo = sandbox.home.join("orda");
    assert!(
        log[0].starts_with(&format!("{} orda ", repo.display())),
        "{log:?}"
    );
    // The read of the runs after the resume comes before the next read of the timer, `PERIOD` after the last one.
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while lists(&sandbox) == before {
        assert!(
            std::time::Instant::now() < deadline,
            "no read of the runs after the resume"
        );
        app.receive(Duration::from_millis(50));
    }
    assert_eq!(app.model().note(), None);
}

#[test]
fn r_while_the_map_reads_resumes_the_run_when_the_read_ends() {
    let sandbox = Sandbox::new();
    let mut app = home_with(&sandbox, r#""state":"failed""#);

    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('R'));
    assert!(!read(app.model()), "the map read before `R`");
    assert_eq!(sandbox.resumes(), Vec::<String>::new());

    wait_until(&mut app, "the resume", |_| {
        sandbox.home.join("resume.args").exists()
    });
    assert!(read(app.model()));
    let args = fs::read_to_string(sandbox.home.join("resume.args")).unwrap();
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        ["resume", "20261109T074611-83f4987b", "--background"]
    );
    assert_eq!(app.model().note(), None);
}

#[test]
fn a_move_then_r_while_the_map_reads_moves_the_cursor_and_resumes_the_run_when_the_read_ends() {
    let sandbox = Sandbox::new();
    let mut app = home_with(&sandbox, r#""state":"failed""#);

    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Char('R'));
    assert!(!read(app.model()), "the map read before `R`");

    wait_until(&mut app, "the resume", |_| {
        sandbox.home.join("resume.args").exists()
    });
    assert_eq!(cursor(&app), (0, 1, 0));
    assert_eq!(app.model().note(), None);
}

#[test]
fn r_while_the_map_of_a_waiting_run_reads_says_why_when_the_read_ends() {
    let sandbox = Sandbox::new();
    let mut app = home_with(
        &sandbox,
        r#""state":"waiting","question":"question 1 of 1\nWhich shade?""#,
    );

    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('R'));
    wait_until(&mut app, "the note of `R`", |model| model.note().is_some());

    assert_eq!(
        app.model().note(),
        Some(&Note::Hint(
            "R does not resume a waiting run: answer it with t".to_owned()
        ))
    );
    let screen = screen_of(&app, 100, 20);
    assert_eq!(
        screen[19].trim(),
        "R does not resume a waiting run: answer it with t"
    );
    app.receive(Duration::from_millis(200));
    assert_eq!(sandbox.resumes(), Vec::<String>::new());
}

#[test]
fn r_while_the_map_reads_is_forgotten_when_the_read_fails() {
    let sandbox = Sandbox::new();
    let mut app = home_with(&sandbox, r#""state":"failed""#);
    let fail = sandbox.home.join("workflows.fail");
    fs::write(&fail, "workflows: no run\n").unwrap();

    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('R'));
    wait_until(&mut app, "read of the map", read);
    fs::remove_file(&fail).unwrap();

    let View::Map(map) = app.model().view() else {
        panic!("no map");
    };
    assert_eq!(map.walk.state.error(), Some("workflows: no run"));
    app.receive(Duration::from_millis(200));
    assert!(!sandbox.home.join("resume.args").exists());
}

#[test]
fn a_resume_from_the_map_that_fails_leaves_its_error_on_the_key_line() {
    let sandbox = Sandbox::new();
    let mut app = home_with(&sandbox, r#""state":"failed""#);
    open(&mut app);
    fs::write(
        sandbox.home.join("workflows.fail"),
        "The run is not resumable\n",
    )
    .unwrap();

    press(&mut app, KeyCode::Char('R'));
    wait_until(&mut app, "the error", |model| model.note().is_some());

    assert_eq!(
        app.model().note(),
        Some(&Note::Failed("The run is not resumable".to_owned()))
    );
}

#[test]
fn r_does_not_resume_a_waiting_run_and_its_map_keeps_its_key_line() {
    let sandbox = Sandbox::new();
    let mut app = home_with(
        &sandbox,
        r#""state":"waiting","question":"question 1 of 1\nWhich shade?""#,
    );
    open(&mut app);

    for (width, keys) in [
        (40, "enter down · l log · esc up"),
        (100, " ←→ ↑↓ move · enter down · l log · esc up"),
        (160, " ←→ ↑↓ move · enter down · l log · esc up"),
    ] {
        let screen = screen_of(&app, width, 20);
        assert_eq!(screen[19], format!("{keys:0$}", usize::from(width)));
    }
    assert_eq!(press_r(&mut app, &sandbox), Vec::<String>::new());
}

#[test]
fn r_does_not_resume_a_run_of_another_version() {
    for state in ["earlier-version", "later-version"] {
        let sandbox = Sandbox::new();
        let mut app = home_listed(&sandbox, DONE_HEAD, &format!(r#""state":"{state}""#));
        open(&mut app);

        let screen = screen_of(&app, 100, 20);
        assert_eq!(
            screen[19].trim(),
            "←→ ↑↓ move · enter down · l log · esc up",
            "{state}"
        );
        assert_eq!(press_r(&mut app, &sandbox), Vec::<String>::new(), "{state}");
    }
}

#[test]
fn r_on_home_resumes_no_run() {
    let sandbox = Sandbox::new();
    let mut app = home_with(&sandbox, r#""state":"failed""#);

    assert_eq!(press_r(&mut app, &sandbox), Vec::<String>::new());
    assert_eq!(*app.model().view(), View::Home);
}

/// The model on the map of a ship that failed at `implement`, which `R` resumes.
fn failed() -> Model {
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: "/orda".into(),
    };
    let mut model = Model::new(
        vec![project],
        0,
        Some("main".to_owned()),
        Zone::Fixed(0),
        NOW,
    );
    model.read(
        "orda",
        Ok(Runs {
            home: vec![Run {
                id: "20261113T120000-0a1b2c3d".to_owned(),
                workflow: "ship".to_owned(),
                title: "Resume a run from its map".to_owned(),
                status: status(State::Failed),
                place: Place::NotOnMain(None),
                started: None,
                labels: Vec::new(),
                branch: None,
            }],
            ended: Vec::new(),
        }),
    );
    model.move_cursor(Move::Down);
    model.open();
    let steps = ["✓ research  5m24s", "✓ plan  10m43s", "✗ implement  12m34s"];
    let tree = map::tree(&Source {
        step_names: Vec::new(),
        id: "20261113T120000-0a1b2c3d".to_owned(),
        workflow: "ship".to_owned(),
        status: status(State::Failed),
        steps: steps.map(String::from).to_vec(),
        runs: 0,
        phases: Vec::new(),
        report: Vec::new(),
        items: HashMap::new(),
        error: None,
    });
    assert!(model.opened("orda", "20261113T120000-0a1b2c3d", Ok(tree)));
    model.move_cursor(Move::Right);
    model.move_cursor(Move::Right);
    model
}

#[test]
fn the_map_of_a_run_that_failed_at_its_start_shows_its_error_under_the_title() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "map");
    fs::write(
        fixtures.join("list.json"),
        r#"[{"runId":"20261116T070900-5e6f7a8b","workflow":"ship","title":"--version flag for the CLI","state":"failed","startedAt":"2026-11-16T07:09:00.000Z","repository":"@HOME@/orda","steps":[]}]"#,
    )
    .unwrap();
    let mut app = App::start(sandbox.fake(&sandbox.home_host(), &fixtures), None).unwrap();
    first_read(&mut app);
    press(&mut app, KeyCode::Down);
    open(&mut app);

    for width in [40, 50, 100, 160] {
        let heading = format!("Map of a run that failed at its start ({width} columns)");
        let screen = screen(&heading);
        assert_eq!(
            screen_of(&app, width, screen.len() as u16),
            screen,
            "{heading}"
        );
    }
    let mut terminal = terminal(100, 6);
    draw(&mut terminal, &app);
    assert_eq!(terminal.backend().buffer()[(3, 2)].fg, ERROR);
}

#[test]
fn the_map_of_a_resumable_run_names_r_on_its_key_line() {
    let model = failed();

    for width in [40, 100, 160] {
        let heading = format!("Map of a failed run ({width} columns)");
        let screen = screen(&heading);
        assert_eq!(
            model_screen(&model, width, screen.len() as u16),
            screen,
            "{heading}"
        );
    }
}

/// The app with the map of the blocked chain `id` of the fixtures of `map` open: the recorded line of `workflows list`
/// of `20261116T133947-9f34716b` with the run ID `id`, and its show `show-<id>.json`.
pub fn blocked(sandbox: &Sandbox, id: &str) -> App {
    let fixtures = copy(sandbox, "map");
    fs::write(
        fixtures.join("list.json"),
        r#"[{"runId":"20261116T133947-9f34716b","workflow":"chain","title":"{","state":"done","result":{"status":"blocked","code":1},"branch":"chain/20261116T133947-9f34716b","startedAt":"2026-11-16T13:39:47.653Z","item":"@STATE@/orda/items/test.md","repository":"@HOME@/orda","steps":["✓ research  13s","✓ plan  18s","✓ implement  17s"]}]"#
            .replace("20261116T133947-9f34716b", id),
    )
    .unwrap();
    let mut app = App::start(sandbox.fake(&sandbox.home_host(), &fixtures), None).unwrap();
    first_read(&mut app);
    press(&mut app, KeyCode::Down);
    open(&mut app);
    app
}

#[test]
fn the_map_of_a_blocked_run_has_its_word_on_the_top_line_and_its_report_under_the_boxes() {
    let sandbox = Sandbox::new();
    let app = blocked(&sandbox, "20261116T133947-9f34716b");

    for width in [40, 100, 160] {
        let heading = format!("Map of a blocked run ({width} columns)");
        let screen = screen(&heading);
        assert_eq!(
            screen_of(&app, width, screen.len() as u16),
            screen,
            "{heading}"
        );
    }

    let mut terminal = terminal(100, 14);
    draw(&mut terminal, &app);
    let buffer = terminal.backend().buffer();
    // `·` of `· blocked · 48s`, and `b` of the report line `blocked {`.
    assert_eq!(buffer[(84, 0)].fg, MUTED);
    assert_eq!(buffer[(3, 7)].fg, Color::Reset);
}

#[test]
fn the_report_of_a_blocked_run_stops_at_the_key_line() {
    let sandbox = Sandbox::new();
    let app = blocked(&sandbox, "20261116T133947-9f34716b");
    let rows = screen_of(&app, 100, 10);

    assert_eq!(
        rows[8],
        format!(
            "{:100}",
            "   Dry run done. I changed nothing: no file, test, runner or dependency was added, and I made no"
        ),
        "{rows:#?}"
    );
    assert_eq!(
        rows[9],
        screen("Map of a blocked run (100 columns)")
            .last()
            .unwrap()
            .clone()
    );
}

#[test]
fn the_map_of_a_chain_that_stopped_has_muted_boxes_for_the_workflows_that_it_did_not_start() {
    let sandbox = Sandbox::new();
    let mut app = blocked(&sandbox, "20261116T150000-7c0d1e2f");

    for width in [40, 100, 160] {
        let heading = format!("Map of a chain that stopped ({width} columns)");
        let screen = screen(&heading);
        assert_eq!(
            screen_of(&app, width, screen.len() as u16),
            screen,
            "{heading}"
        );
    }

    let mut terminal = terminal(100, 14);
    draw(&mut terminal, &app);
    let buffer = terminal.backend().buffer();
    // `○` of `○ judge`, the top left corner of its box, and the `───` into it.
    assert_eq!(buffer[(53, 3)].fg, MUTED);
    assert_eq!(buffer[(51, 2)].fg, MUTED);
    assert_eq!(buffer[(48, 3)].fg, MUTED);

    // The cursor stops on the last box that ran.
    presses(&mut app, &[KeyCode::Right; 3]);
    let rows = screen_of(&app, 100, 14);
    assert!(
        rows[3].contains("┃ ✓ implement ┃───│ ○ judge │"),
        "{rows:#?}"
    );
}

/// The walk of a new map of a run of `workflow` in the state `state`, with the step lines `steps` and `runs` calls of
/// `run`.
fn walk_of(workflow: &str, state: State, steps: &[&str], runs: usize) -> Walk {
    Walk::new(map::tree(&Source {
        step_names: Vec::new(),
        id: "20261113T120000-0a1b2c3d".to_owned(),
        workflow: workflow.to_owned(),
        status: status(state),
        steps: steps.iter().map(|step| (*step).to_owned()).collect(),
        runs,
        phases: Vec::new(),
        report: Vec::new(),
        items: HashMap::new(),
        error: None,
    }))
}

#[test]
fn a_map_opens_down_while_its_level_has_one_box_with_one_try_and_a_level_under_it() {
    // One box with a level under it: the map opens on that level, and esc goes up to the box.
    let mut walk = walk_of(
        "ship",
        State::Running,
        &["✓ rpi  1m", "  ✓ research  20s", "  ◉ plan"],
        0,
    );
    assert_eq!(walk.here(), ["rpi", "try 1"]);
    assert!(walk.up());
    assert_eq!(walk.cursor(), Cursor::default());
    assert!(!walk.up());

    // Two single boxes in a chain: the map opens 2 levels down.
    let walk = walk_of(
        "ship",
        State::Running,
        &[
            "✓ rpi  1m",
            "  ✓ implement  40s",
            "    ✓ code  30s",
            "    ✓ test  10s",
        ],
        0,
    );
    assert_eq!(walk.here(), ["rpi", "try 1", "implement", "try 1"]);
}

#[test]
fn a_map_stays_on_a_level_whose_one_box_has_two_tries_or_no_level_under_it() {
    let walk = walk_of(
        "ship",
        State::Running,
        &[
            "✓ rpi  1m",
            "  ✓ research  20s",
            "✓ rpi  1m",
            "  ◉ research",
        ],
        0,
    );
    assert!(walk.here().is_empty());

    let walk = walk_of("ship", State::Running, &["◉ research"], 0);
    assert!(walk.here().is_empty());
}

#[test]
fn the_muted_boxes_of_a_chain_that_ended_count_as_boxes_of_its_level() {
    let steps = |plan: &str| {
        [
            plan.to_owned(),
            "✓ ship  1m".to_owned(),
            "  ✓ research  20s".to_owned(),
            "  ✓ plan  40s".to_owned(),
        ]
    };

    // judge did not start, so the level has 2 boxes.
    let two = steps(r#"chain ["ship","judge"]"#);
    let walk = walk_of("chain", State::Done, &two.each_ref().map(String::as_str), 1);
    assert!(walk.here().is_empty());

    let one = steps(r#"chain ["ship"]"#);
    let walk = walk_of("chain", State::Done, &one.each_ref().map(String::as_str), 1);
    assert_eq!(walk.here(), ["ship", "try 1"]);
}
