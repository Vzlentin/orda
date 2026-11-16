use std::fs;

use orda::app::App;
use orda::model::map::Move;
use orda::model::page::{ListKind, StoreView};
use orda::model::{Model, Open, View};
use orda::watch::Link;
use ratatui::crossterm::event::KeyCode;
use serde_json::{Value, json};

use crate::support::{
    Host, Sandbox, fixtures_from, model_screen, page_app, page_app_with, page_model, page_store,
    press, presses, screen, screen_of, shown_page, wait_until,
};

/// The IDs of the `thread` reads that the host got, once `count` came.
fn reads(host: &Host, app: &mut App, count: usize) -> Vec<u64> {
    host.requests_of("thread", app, count)
        .iter()
        .map(|request| request["id"].as_u64().unwrap())
        .collect()
}

/// Whether the view of `model` is a thread or a source whose read ended.
fn read_ended(model: &Model) -> bool {
    match model.view() {
        View::Store(view) => match view.as_ref() {
            StoreView::Thread(view) => view.read.ready().is_some() || view.read.error().is_some(),
            StoreView::Source(view) => view.read.ready().is_some() || view.read.error().is_some(),
            StoreView::Page(_) => false,
        },
        _ => false,
    }
}

/// Checks the screens `<name> (40|100|160 columns)` against the app.
fn check_screens(app: &App, name: &str) {
    for width in [40, 100, 160] {
        let heading = format!("{name} ({width} columns)");
        let expected = screen(&heading);

        assert_eq!(
            screen_of(app, width, expected.len() as u16),
            expected,
            "{heading}"
        );
    }
}

#[test]
fn enter_on_a_draft_of_home_reads_and_draws_its_thread_and_esc_goes_back() {
    let sandbox = Sandbox::new();
    let (host, mut app) = page_app(&sandbox);

    // Below the held action and the open rules 5 and 6, on the draft of thread 9.
    presses(&mut app, &[KeyCode::Down; 3]);
    press(&mut app, KeyCode::Enter);
    assert!(screen_of(&app, 100, 9)[2].starts_with(" reading… "));
    wait_until(&mut app, "thread", read_ended);

    assert_eq!(reads(&host, &mut app, 1), [9]);
    check_screens(&app, "Thread");

    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), View::Home);
}

#[test]
fn enter_on_a_thread_of_the_list_opens_it_and_esc_goes_back_to_the_list() {
    let sandbox = Sandbox::new();
    let (host, mut app) = page_app(&sandbox);

    presses(
        &mut app,
        &[
            KeyCode::Char('P'),
            KeyCode::Char('c'),
            KeyCode::Down,
            KeyCode::Down,
            KeyCode::Enter,
        ],
    );
    wait_until(&mut app, "thread", read_ended);
    assert_eq!(reads(&host, &mut app, 1), [10]);
    assert!(screen_of(&app, 100, 9)[0].starts_with(" thread  Sam, Benoit · send window "));

    press(&mut app, KeyCode::Esc);
    assert!(
        shown_page(app.model())
            .and_then(|page| page.list())
            .map(|list| list.kind)
            == Some(ListKind::Threads)
    );
}

#[test]
fn enter_on_a_rule_searches_the_threads_newest_first_and_shows_its_source() {
    let sandbox = Sandbox::new();
    let (host, mut app) = page_app(&sandbox);

    presses(
        &mut app,
        &[
            KeyCode::Char('P'),
            KeyCode::Down,
            KeyCode::Down,
            KeyCode::Down,
            KeyCode::Enter,
        ],
    );
    wait_until(&mut app, "source", read_ended);

    assert_eq!(reads(&host, &mut app, 2), [9, 8]);
    check_screens(&app, "Source");

    press(&mut app, KeyCode::Esc);
    assert!(shown_page(app.model()).is_some_and(|page| page.list().is_none()));
}

#[test]
fn a_source_that_no_thread_has_says_so_after_the_threads_with_a_last_message() {
    let sandbox = Sandbox::new();
    let (host, mut app) = page_app(&sandbox);

    presses(&mut app, &[KeyCode::Char('P'), KeyCode::Char('r')]);
    presses(&mut app, &[KeyCode::Down; 5]);
    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "source", read_ended);

    assert_eq!(reads(&host, &mut app, 3), [9, 8, 10]);
    assert_eq!(
        screen_of(&app, 40, 6)[2],
        format!("{:40}", "message 99 is in no thread")
    );
}

#[test]
fn a_read_that_fails_shows_its_error_on_the_key_line() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures_from(&sandbox, "page");
    fs::write(
        fixtures.join("thread-9.jsonl"),
        "{\"ok\":false,\"error\":\"Unknown thread: 9\"}\n",
    )
    .unwrap();
    let (_host, mut app) = page_app_with(&sandbox, fixtures);

    presses(&mut app, &[KeyCode::Down; 3]);
    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "failed read", read_ended);
    let screen = screen_of(&app, 100, 9);
    assert_eq!(screen[2].trim(), "");
    assert_eq!(screen[8].trim(), "Unknown thread: 9");

    // The search of a source ends at a read that fails.
    presses(
        &mut app,
        &[
            KeyCode::Esc,
            KeyCode::Char('P'),
            KeyCode::Down,
            KeyCode::Down,
            KeyCode::Down,
            KeyCode::Enter,
        ],
    );
    wait_until(&mut app, "failed search", read_ended);
    assert_eq!(screen_of(&app, 100, 9)[8].trim(), "Unknown thread: 9");
}

#[test]
fn the_model_takes_a_read_only_for_the_thread_that_shows_and_reads() {
    let mut model = page_model();
    // Below the line of no host, the held action and the open rules 5 and 6, on the draft of thread 9.
    for _ in 0..4 {
        model.move_cursor(Move::Down);
    }
    assert_eq!(model.open(), Some(Open::Thread(9)));
    let read: Value = serde_json::from_str(
        &fs::read_to_string(crate::support::fixture("page/thread-9.jsonl")).unwrap(),
    )
    .unwrap();
    let read = || serde_json::from_value(read["value"].clone()).unwrap();

    assert!(!model.read_thread("other", 9, Ok(read())));
    assert!(!model.read_thread("orda", 8, Ok(read())));
    assert!(model.read_thread("orda", 9, Ok(read())));
    assert!(!model.read_thread("orda", 9, Err("late".to_owned())));
    assert!(model_screen(&model, 100, 9)[2].starts_with(" Benoit  12 Nov 10:45 "));

    model.back();
    assert!(!model.read_thread("orda", 9, Ok(read())));
    assert_eq!(*model.view(), View::Home);
}

#[test]
fn the_model_takes_a_search_only_for_the_source_that_shows_and_searches() {
    let mut model = page_model();
    model.open_page();
    model.open_list(ListKind::Rules);

    assert_eq!(
        model.open(),
        Some(Open::Source {
            rule: 1,
            message: 16,
            threads: vec![9, 8, 10],
        })
    );
    assert!(!model.found("other", 1, Ok(None)));
    assert!(!model.found("orda", 2, Ok(None)));
    assert!(model.found("orda", 1, Ok(None)));
    assert!(!model.found("orda", 1, Err("late".to_owned())));

    model.back();
    assert!(
        shown_page(&model)
            .and_then(|page| page.list())
            .map(|list| list.kind)
            == Some(ListKind::Rules)
    );
}

#[test]
fn enter_does_nothing_on_a_held_action_and_on_a_rule_with_no_source() {
    let mut model = page_model();
    let mut store = page_store();
    let rule = store.rules.iter_mut().find(|rule| rule.id == 7).unwrap();
    (rule.source, rule.thread) = (None, None);
    model.set_store(Link::Watched(store));
    model.open_page();
    assert_eq!(model.open(), None);

    // The fourth line of the page is rule 7, which has no source: no key of its own.
    for _ in 0..3 {
        model.move_cursor(Move::Down);
    }
    assert_eq!(model.open(), None);
    assert_eq!(
        model_screen(&model, 100, 13)[12].trim_end(),
        " r rules · c threads · esc home"
    );

    // In the list of the rules, the key line follows the cursor: rule 2 has a source, and rule 7 has none.
    model.open_list(ListKind::Rules);
    model.move_cursor(Move::Down);
    assert_eq!(
        model_screen(&model, 100, 13)[12].trim_end(),
        " enter source · esc page"
    );
    model.move_cursor(Move::Down);
    assert_eq!(model.open(), None);
    assert_eq!(model_screen(&model, 100, 13)[12].trim_end(), " esc page");
    assert!(shown_page(&model).is_some());
}

#[test]
fn a_project_change_goes_back_to_home_from_a_thread_and_a_source() {
    let mut model = page_model();
    for _ in 0..4 {
        model.move_cursor(Move::Down);
    }
    assert_eq!(model.open(), Some(Open::Thread(9)));
    assert!(model.select(1, None));
    assert_eq!(*model.view(), View::Home);

    let mut model = page_model();
    model.open_page();
    model.move_cursor(Move::Down);
    model.move_cursor(Move::Down);
    model.move_cursor(Move::Down);
    assert!(matches!(model.open(), Some(Open::Source { rule: 7, .. })));
    assert!(model.select(1, None));
    assert_eq!(*model.view(), View::Home);
    assert_eq!(*model.store(), Link::Absent);
}

#[test]
fn a_message_of_a_state_or_a_direction_that_orda_does_not_know_shows_no_state() {
    let mut model = page_model();
    // Below the line of no host, the held action and the open rules 5 and 6, on the draft of thread 9.
    for _ in 0..4 {
        model.move_cursor(Move::Down);
    }
    assert_eq!(model.open(), Some(Open::Thread(9)));
    let mut read: Value = serde_json::from_str(
        &fs::read_to_string(crate::support::fixture("page/thread-9.jsonl")).unwrap(),
    )
    .unwrap();
    let messages = &mut read["value"]["messages"];
    messages[0]["direction"] = json!("sideways");
    messages[0]["state"] = json!("sent");
    messages[1]["state"] = json!("queued");
    assert!(model.read_thread(
        "orda",
        9,
        Ok(serde_json::from_value(read["value"].clone()).unwrap())
    ));

    let rows = model_screen(&model, 100, 9);
    assert_eq!(rows[2].trim_end(), " Benoit  12 Nov 10:45");
    let user = rows.iter().find(|row| row.starts_with(" user ")).unwrap();
    assert_eq!(user.trim_end(), " user  13 Nov 13:20");
}
