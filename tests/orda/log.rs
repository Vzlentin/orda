use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use orda::app::App;

use orda::model::log::{self, LogView};
use orda::model::map::{self, Source};
use orda::model::read::Read;
use orda::model::{Model, State, View};
use orda::watch::Link;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Size;

use serde_json::json;

use crate::support::{
    Host, READ, Sandbox, copy, fixture, press, presses, replace, screen, screen_of, status, until,
    wait_until,
};

/// The run of the fixtures of `log`: a drive that ended, with the steps build, start, path and report.
const RUN: &str = "20261116T130809-20e6ac23";

/// The log view that shows, if one does.
fn log_view(app: &App) -> Option<&LogView> {
    match app.model().view() {
        View::Log(view) => Some(view),
        _ => None,
    }
}

/// The app on the map of the drive of the fixtures `fixtures`, opened from the library, on its first box.
fn drive_map(sandbox: &Sandbox, fixtures: &std::path::Path) -> App {
    let repo = sandbox.home_project();
    let mut app = App::start(sandbox.fake(&repo, fixtures), None).unwrap();

    assert!(app.receive(READ));
    presses(&mut app, &[KeyCode::Tab, KeyCode::Enter]);
    wait_until(
        &mut app,
        "read of the map",
        |model| matches!(model.view(), View::Map(map) if map.walk.state.ready().is_some()),
    );
    app
}

/// A copy of the fixtures of `log` in which the log of the step `path` has call lines.
///
/// `calls-s3.txt` is hand-written in the shape of `workflows log`: under the stack of `tools/stack.json`, each run of
/// the project `orda` is of an earlier version, and its recorded log has no call lines.
fn with_calls(sandbox: &Sandbox) -> PathBuf {
    let fixtures = copy(sandbox, "log");
    std::fs::rename(
        fixtures.join("calls-s3.txt"),
        fixtures.join(format!("log-{RUN}-s3.txt")),
    )
    .unwrap();
    fixtures
}

/// The app with the log of the step `path` of the drive open, and read.
fn path_log(sandbox: &Sandbox) -> App {
    let mut app = drive_map(sandbox, &with_calls(sandbox));
    presses(
        &mut app,
        &[KeyCode::Right, KeyCode::Right, KeyCode::Char('l')],
    );
    until_read(&mut app);
    app
}

/// Takes the messages of `app` until the page of its log view ended its read.
fn until_read(app: &mut App) {
    wait_until(
        app,
        "read of the log",
        |model| matches!(model.view(), View::Log(view) if *view.lines() != Read::Reading),
    );
}

/// The arguments of the calls of the fake `workflows` that read a log.
fn log_calls(sandbox: &Sandbox) -> Vec<String> {
    sandbox
        .log()
        .into_iter()
        .filter_map(|line| {
            line.split_once(" log ")
                .map(|(_, args)| format!("log {args}"))
        })
        .collect()
}

#[test]
fn the_map_offers_l_on_a_box_whose_step_has_a_log() {
    let sandbox = Sandbox::new();
    let app = drive_map(&sandbox, &fixture("log"));

    assert_eq!(
        screen_of(&app, 100, 10)[9].trim_end(),
        " ←→ ↑↓ move · enter down · l log · esc up"
    );
    assert_eq!(
        screen_of(&app, 40, 10)[9].trim_end(),
        "enter down · l log · esc up"
    );
}

#[test]
fn a_show_whose_step_names_do_not_pair_with_its_steps_offers_no_log() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "log");
    replace(
        &fixtures.join(format!("show-{RUN}.json")),
        r#""stepNames":["s1",null,null,null,"s2","s3","s4"]"#,
        r#""stepNames":["s1","s2","s3","s4"]"#,
    );
    let mut app = drive_map(&sandbox, &fixtures);

    assert_eq!(
        screen_of(&app, 100, 10)[9].trim_end(),
        " ←→ ↑↓ move · enter down · esc up"
    );
    press(&mut app, KeyCode::Char('l'));
    assert!(matches!(app.model().view(), View::Map(_)));
    assert_eq!(log_calls(&sandbox), Vec::<String>::new());
}

#[test]
fn l_reads_the_log_of_the_step_of_the_box_with_the_cursor_on_its_last_call() {
    let sandbox = Sandbox::new();
    let app = path_log(&sandbox);

    assert_eq!(log_calls(&sandbox), [format!("log {RUN} s3")]);
    let view = log_view(&app).unwrap();
    assert_eq!(view.step.cursor, 3);
    assert_eq!(view.selected_call(), Some("5456cd0201ef6713.1"));

    for width in [40, 100, 160] {
        let heading = format!("Log of a step ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
}

#[test]
fn enter_on_a_call_line_reads_the_log_of_that_call() {
    let sandbox = Sandbox::new();
    let mut app = path_log(&sandbox);
    presses(&mut app, &[KeyCode::Up, KeyCode::Up, KeyCode::Enter]);
    until_read(&mut app);

    assert_eq!(
        log_calls(&sandbox),
        [
            format!("log {RUN} s3"),
            format!("log {RUN} 3f1528d408ae2424.1")
        ]
    );
    for width in [40, 100, 160] {
        let heading = format!("Log of a call ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
}

#[test]
fn enter_on_a_line_that_names_no_call_does_nothing() {
    let sandbox = Sandbox::new();
    let mut app = path_log(&sandbox);
    presses(
        &mut app,
        &[KeyCode::Up, KeyCode::Up, KeyCode::Up, KeyCode::Up],
    );

    let view = log_view(&app).unwrap();
    assert_eq!(view.step.cursor, 0);
    assert_eq!(view.selected_call(), None);
    assert_eq!(screen_of(&app, 100, 8)[7].trim_end(), " ↑↓ move · esc up");

    press(&mut app, KeyCode::Enter);
    assert!(log_view(&app).unwrap().call.is_none());
    assert_eq!(log_calls(&sandbox), [format!("log {RUN} s3")]);
}

#[test]
fn esc_goes_back_from_a_call_to_its_step_and_from_the_step_to_the_map_on_its_box() {
    let sandbox = Sandbox::new();
    let mut app = drive_map(&sandbox, &with_calls(&sandbox));
    presses(&mut app, &[KeyCode::Right, KeyCode::Right]);
    let map = app.model().view().clone();
    press(&mut app, KeyCode::Char('l'));
    until_read(&mut app);
    presses(&mut app, &[KeyCode::Up, KeyCode::Enter]);
    until_read(&mut app);

    press(&mut app, KeyCode::Esc);
    let view = log_view(&app).unwrap();
    assert!(view.call.is_none());
    assert_eq!(view.step.cursor, 2);

    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), map);
}

#[test]
fn a_log_that_fails_shows_its_error_on_the_key_line() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "log");
    std::fs::remove_file(fixtures.join(format!("log-{RUN}-s3.txt"))).unwrap();
    let mut app = drive_map(&sandbox, &fixtures);
    presses(
        &mut app,
        &[KeyCode::Right, KeyCode::Right, KeyCode::Char('l')],
    );
    until_read(&mut app);

    let rows = screen_of(&app, 100, 6);
    assert_eq!(rows[2].trim(), "");
    assert_eq!(
        rows[5].trim_end(),
        format!(" workflows: no step|call s3 in {RUN}")
    );
}

#[test]
fn a_call_line_ends_with_the_name_of_a_call() {
    for (line, call) in [
        (
            "14:08:21  [drive] ask tester  9m51s  6.2 KB  5fc2dd74dac9ac5c.1",
            Some("5fc2dd74dac9ac5c.1"),
        ),
        (
            "14:08:21  [drive] sh x  failed  0s  exit 1  0 B  20261116T130900-0a1b2c3d/5fc2dd74dac9ac5c.12",
            Some("20261116T130900-0a1b2c3d/5fc2dd74dac9ac5c.12"),
        ),
        (
            "14:09:00  [ship/rpi] ask planner  running  20261116T130900-0a1b2c3d/0123456789abcdef.1",
            Some("20261116T130900-0a1b2c3d/0123456789abcdef.1"),
        ),
        ("14:08:21  [drive] start", None),
        ("14:08:21  [drive] path  9m51s  3 calls  6.2 KB  s3", None),
        ("14:18:13  [drive] done  6m58s", None),
        ("14:18:13  [drive] | error: the tester failed", None),
        ("14:08:21  [drive] ask tester  5fc2dd74dac9ac5c", None),
        ("14:08:21  [drive] ask tester  5FC2DD74DAC9AC5C.1", None),
        ("14:08:21  [drive] ask tester  5fc2dd74dac9ac5.1", None),
        ("14:08:21  [drive] ask tester  5fc2dd74dac9ac5c.", None),
        ("14:08:21  [drive] ask tester  /5fc2dd74dac9ac5c.1", None),
        ("5fc2dd74dac9ac5c.1", None),
    ] {
        assert_eq!(log::call(line), call, "{line}");
    }
}

#[test]
fn no_line_of_a_recorded_run_or_step_log_names_a_call() {
    let run = std::fs::read_to_string(fixture("log/log-20261117T003157-d9d86017.txt")).unwrap();
    let step = std::fs::read_to_string(fixture(&format!("log/log-{RUN}-s3.txt"))).unwrap();

    assert!(run.lines().count() > 2);
    assert_eq!(step.lines().count(), 1);
    for line in run.lines().chain(step.lines()) {
        assert_eq!(log::call(line), None, "{line}");
    }
}

/// A copy of the fixtures of `with_calls` in which the run still runs.
fn running(sandbox: &Sandbox) -> PathBuf {
    let fixtures = with_calls(sandbox);
    let ended = r#""state":"done","result":{"status":"passed","code":0}"#;
    replace(&fixtures.join("list.json"), ended, r#""state":"running""#);
    replace(
        &fixtures.join(format!("show-{RUN}.json")),
        ended,
        r#""state":"running""#,
    );
    fixtures
}

/// Adds a call line at the end of the log of the step `path` in `fixtures`.
fn add_call_line(fixtures: &Path) {
    let log = fixtures.join(format!("log-{RUN}-s3.txt"));
    let text = std::fs::read_to_string(&log).unwrap();
    std::fs::write(
        &log,
        format!("{text}14:18:16  [drive] sh true  running  0 B  0123456789abcdef.1\n"),
    )
    .unwrap();
}

/// Whether the log of the step that shows has the call line of `add_call_line`.
fn has_new_line(model: &Model) -> bool {
    matches!(model.view(), View::Log(view) if view.step.lines.state.ready().is_some_and(|lines| lines.len() == 5))
}

#[test]
fn the_log_of_a_running_run_is_read_again_at_each_read_of_the_runs_and_keeps_its_cursor() {
    let sandbox = Sandbox::new();
    let fixtures = running(&sandbox);
    let mut app = App::start(sandbox.fake(&sandbox.home_project(), &fixtures), None).unwrap();
    assert!(app.receive(READ));
    // The line of no host comes first.
    presses(&mut app, &[KeyCode::Down, KeyCode::Enter]);
    wait_until(
        &mut app,
        "read of the map",
        |model| matches!(model.view(), View::Map(map) if map.walk.state.ready().is_some()),
    );
    presses(
        &mut app,
        &[KeyCode::Right, KeyCode::Right, KeyCode::Char('l')],
    );
    until_read(&mut app);
    press(&mut app, KeyCode::Up);

    add_call_line(&fixtures);
    wait_until(&mut app, "the new call line", has_new_line);

    let view = log_view(&app).unwrap();
    assert_eq!(view.step.cursor, 2);
    assert!(
        log_calls(&sandbox)
            .iter()
            .all(|call| *call == format!("log {RUN} s3"))
    );
}

#[test]
fn the_log_of_a_running_run_is_read_again_at_each_update_of_the_tree() {
    let sandbox = Sandbox::new();
    let fixtures = running(&sandbox);
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = App::start(sandbox.fake(&sandbox.home_project(), &fixtures), None).unwrap();
    // While the tree is watched, the runs are not read on the timer.
    wait_until(
        &mut app,
        "watch of the tree and read of the runs",
        |model| matches!(model.host(), Link::Watched(_)) && !model.runs().is_empty(),
    );
    // The lines of the parley and of khan come first.
    presses(&mut app, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);
    wait_until(
        &mut app,
        "read of the map",
        |model| matches!(model.view(), View::Map(map) if map.walk.state.ready().is_some()),
    );
    presses(
        &mut app,
        &[KeyCode::Right, KeyCode::Right, KeyCode::Char('l')],
    );
    until_read(&mut app);

    add_call_line(&fixtures);
    let event = json!({ "event": { "nodes": [
        { "id": "7f3a9c01", "parent": "agent", "name": "khan", "kind": "agent", "serves": { "kind": "spawner" }, "state": "busy", "todos": [] }
    ] } })
    .to_string();
    until(
        || {
            if has_new_line(app.model()) {
                return Some(());
            }
            host.push("watch-tree", &event);
            app.receive(Duration::from_millis(50));
            None
        },
        || "no read of the log at an update of the tree".to_owned(),
    );
}

#[test]
fn the_log_of_a_call_scrolls_until_its_last_line_shows() {
    let sandbox = Sandbox::new();
    let mut app = path_log(&sandbox);
    app.resize(Size::new(40, 12));
    presses(&mut app, &[KeyCode::Up, KeyCode::Up, KeyCode::Enter]);
    until_read(&mut app);

    presses(&mut app, &[KeyCode::Down; 6]);
    let rows = screen_of(&app, 40, 12);
    assert_eq!(rows[2].trim_end(), "started 2026-11-16T13:08:21.450Z");
    assert_eq!(rows[10].trim_end(), "418");

    presses(&mut app, &[KeyCode::Up; 4]);
    assert_eq!(
        screen_of(&app, 40, 12)[2],
        screen("Log of a call (40 columns)")[2]
    );
}

#[test]
fn the_log_of_a_call_that_shows_its_last_line_follows_its_end_while_the_run_runs() {
    let sandbox = Sandbox::new();
    let fixtures = running(&sandbox);
    let mut app = App::start(sandbox.fake(&sandbox.home_project(), &fixtures), None).unwrap();
    assert!(app.receive(READ));
    // The line of no host comes first.
    presses(&mut app, &[KeyCode::Down, KeyCode::Enter]);
    wait_until(
        &mut app,
        "read of the map",
        |model| matches!(model.view(), View::Map(map) if map.walk.state.ready().is_some()),
    );
    presses(
        &mut app,
        &[KeyCode::Right, KeyCode::Right, KeyCode::Char('l')],
    );
    until_read(&mut app);
    app.resize(Size::new(40, 12));
    presses(&mut app, &[KeyCode::Up, KeyCode::Up, KeyCode::Enter]);
    until_read(&mut app);
    presses(&mut app, &[KeyCode::Down; 6]);
    assert_eq!(screen_of(&app, 40, 12)[10].trim_end(), "418");

    let log = fixtures.join(format!("log-{RUN}-3f1528d408ae2424.1.txt"));
    let text = std::fs::read_to_string(&log).unwrap();
    std::fs::write(&log, format!("{text}419\n")).unwrap();
    wait_until(
        &mut app,
        "the new line of the call",
        |model| matches!(model.view(), View::Log(view) if view.call.as_ref().is_some_and(|call| call.lines.state.ready().is_some_and(|lines| lines.last().is_some_and(|line| line == "419")))),
    );

    let rows = screen_of(&app, 40, 12);
    assert_eq!(rows[9].trim_end(), "418");
    assert_eq!(rows[10].trim_end(), "419");
}

#[test]
fn a_box_has_the_log_of_the_step_of_its_last_try() {
    let tree = map::tree(&Source {
        id: "r".to_owned(),
        workflow: "ship".to_owned(),
        status: status(State::Done),
        steps: ["✗ plan  1m", "  FIX", "✓ plan  2m", "✓ judge"]
            .map(String::from)
            .to_vec(),
        step_names: vec![
            Some("s1".to_owned()),
            None,
            Some("s2".to_owned()),
            Some("s3".to_owned()),
        ],
        runs: 0,
        phases: Vec::new(),
        items: HashMap::new(),
        report: Vec::new(),
        error: None,
    });
    let steps: Vec<_> = tree.level.row.iter().map(|stage| stage.step()).collect();

    assert_eq!(steps, [Some("s2"), Some("s3")]);
}
