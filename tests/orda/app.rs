use orda::app::{App, Flow};
use orda::keys::{self, Action};
use orda::model::Mode;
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
    sandbox.write_hosts(&serde_json::json!({ "orda": orda, "other": other }).to_string());

    App::start(sandbox.env(&sandbox.home), Some("orda")).unwrap()
}

fn shown(app: &App) -> (&str, Option<&str>) {
    (
        app.model().selected_host().name.as_str(),
        app.model().branch(),
    )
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
    assert!(rows(&terminal)[0].starts_with(" Orda   other  topic  "));

    app.update(&key('3', KeyModifiers::NONE));
    assert_eq!(shown(&app), ("main", None));

    let before = app.model().clone();
    app.update(&key('9', KeyModifiers::NONE));
    app.update(&key('1', KeyModifiers::CONTROL));
    assert_eq!(app.model(), &before);

    app.update(&key('1', KeyModifiers::NONE));
    assert_eq!(shown(&app), ("orda", Some("main")));
}

#[test]
fn q_quits_and_ctrl_c_quits_from_every_mode() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox);
    assert_eq!(app.update(&Event::Resize(40, 10)), Flow::Continue);
    assert_eq!(app.update(&key('q', KeyModifiers::NONE)), Flow::Quit);

    // The filter line of the library and the work item line of the new screen take `q` as text, not Ctrl-C.
    for open in [
        [KeyCode::Tab, KeyCode::Char('/')],
        [KeyCode::Char('n'), KeyCode::Null],
    ] {
        let mut app = start(&sandbox);

        for code in open {
            app.update(&Event::Key(KeyEvent::new(code, KeyModifiers::NONE)));
        }
        assert_eq!(app.model().mode(), Mode::Line);
        assert_eq!(app.update(&key('q', KeyModifiers::NONE)), Flow::Continue);
        assert_eq!(app.update(&key('c', KeyModifiers::CONTROL)), Flow::Quit);
    }

    for mode in [
        Mode::Commands,
        Mode::Line,
        Mode::Draft,
        Mode::Letters,
        Mode::Rules,
        Mode::Confirm,
    ] {
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        let ctrl_q = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL);

        assert_eq!(keys::action(&ctrl_c, mode), Some(Action::Quit), "{mode:?}");
        assert_eq!(keys::action(&ctrl_q, mode), None, "{mode:?}");
    }
}

#[test]
fn ctrl_e_opens_the_editor_only_in_a_field() {
    let ctrl_e = KeyEvent::new(KeyCode::Char('e'), KeyModifiers::CONTROL);
    let alt_e = KeyEvent::new(KeyCode::Char('e'), KeyModifiers::ALT);

    assert_eq!(keys::action(&ctrl_e, Mode::Draft), Some(Action::Editor));
    assert_eq!(keys::action(&alt_e, Mode::Draft), None);
    for mode in [
        Mode::Commands,
        Mode::Line,
        Mode::Letters,
        Mode::Rules,
        Mode::Confirm,
    ] {
        assert_eq!(keys::action(&ctrl_e, mode), None, "{mode:?}");
    }
}

#[test]
fn ctrl_v_pastes_an_image_only_in_a_field() {
    let ctrl_v = KeyEvent::new(KeyCode::Char('v'), KeyModifiers::CONTROL);
    let alt_v = KeyEvent::new(KeyCode::Char('v'), KeyModifiers::ALT);

    assert_eq!(keys::action(&ctrl_v, Mode::Draft), Some(Action::Image));
    assert_eq!(keys::action(&alt_v, Mode::Draft), None);
    for mode in [
        Mode::Commands,
        Mode::Line,
        Mode::Letters,
        Mode::Rules,
        Mode::Confirm,
    ] {
        assert_eq!(keys::action(&ctrl_v, mode), None, "{mode:?}");
    }
}

#[test]
fn a_key_with_alt_and_no_ctrl_splits_into_esc_and_the_key() {
    let alt_n = KeyEvent::new(KeyCode::Char('n'), KeyModifiers::ALT);
    let esc = KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);
    let n = KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE);
    assert_eq!(keys::split(&alt_n), vec![esc, n]);

    for key in [
        KeyEvent::new(
            KeyCode::Char('n'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        ),
        KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
        n,
    ] {
        assert_eq!(keys::split(&key), vec![key]);
    }

    let alt_left = KeyEvent::new(KeyCode::Left, KeyModifiers::ALT);
    assert_eq!(keys::split(&alt_left), vec![alt_left]);
    for mode in [
        Mode::Draft,
        Mode::Line,
        Mode::Letters,
        Mode::Commands,
        Mode::Rules,
        Mode::Confirm,
    ] {
        assert_eq!(keys::action(&alt_left, mode), None);
    }
}

#[test]
fn capital_l_lands_in_the_commands_and_types_on_a_line() {
    let l = KeyEvent::new(KeyCode::Char('L'), KeyModifiers::SHIFT);

    assert_eq!(keys::action(&l, Mode::Commands), Some(Action::Land));
    assert_eq!(
        keys::action(&l, Mode::Confirm),
        Some(Action::Confirm(false))
    );
    assert_eq!(keys::action(&l, Mode::Letters), Some(Action::Parley('L')));
}
