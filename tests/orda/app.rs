use orda::app::{App, Flow};
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};

use crate::support::{Sandbox, draw, rows, terminal};

fn key(code: char, modifiers: KeyModifiers) -> Event {
    Event::Key(KeyEvent::new(KeyCode::Char(code), modifiers))
}

/// The app on `orda` (a repository on `main`) of the projects `orda` and `other` (a repository on `topic`).
fn start(sandbox: &Sandbox) -> App {
    let orda = sandbox.dir("orda");
    let other = sandbox.dir("other");
    sandbox.repo(&orda, "main");
    sandbox.repo(&other, "topic");
    sandbox.write_projects(&serde_json::json!({ "orda": orda, "other": other }).to_string());

    App::start(sandbox.env(&sandbox.home), Some("orda")).unwrap()
}

fn shown(app: &App) -> (&str, Option<&str>) {
    (app.model().project().name.as_str(), app.model().branch())
}

#[test]
fn a_digit_selects_the_project_at_its_place() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox);
    assert_eq!(shown(&app), ("orda", Some("main")));

    assert_eq!(app.update(&key('2', KeyModifiers::NONE)), Flow::Continue);
    assert_eq!(shown(&app), ("other", Some("topic")));

    let mut terminal = terminal(100, 8);
    draw(&mut terminal, &app);
    assert_eq!(rows(&terminal)[0].trim_end(), " Orda   other  topic");

    app.update(&key('3', KeyModifiers::NONE));
    assert_eq!(shown(&app), ("main", None));

    let before = app.model().clone();
    app.update(&key('9', KeyModifiers::NONE));
    app.update(&key('1', KeyModifiers::ALT));
    assert_eq!(app.model(), &before);

    app.update(&key('1', KeyModifiers::NONE));
    assert_eq!(shown(&app), ("orda", Some("main")));
}

#[test]
fn q_quits_and_ctrl_c_does_nothing() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox);
    let before = app.model().clone();

    assert_eq!(app.update(&key('c', KeyModifiers::CONTROL)), Flow::Continue);
    assert_eq!(app.update(&Event::Resize(40, 10)), Flow::Continue);
    assert_eq!(app.update(&key('q', KeyModifiers::NONE)), Flow::Quit);
    assert_eq!(app.model(), &before);
}
